//! Estado y lógica de la aplicación.
//!
//! [`StreamDeck`] es la única vista de la app: guarda la configuración, los
//! servicios del sistema (teclas globales y bandeja) y el estado de la
//! interfaz. Aquí solo hay lógica; cómo se dibuja está en [`crate::ui`].
//!
//! - [`editor`]: edición de un slot (borrador, guardar, probar…).
//! - [`recording`]: grabar una tecla pulsándola.
//! - [`color_picker`]: selector de color propio del editor.

mod color_picker;
mod editor;
mod recording;

pub use crate::file_dialog::PathKind;
pub use color_picker::{ColorPicker, PickerPart, hsv_to_rgb};
pub use editor::{ActionKind, EditorInputs, SlotDraft};
pub use recording::Recording;

use crate::actions;
use crate::autostart;
use crate::config::{self, Button, Config};
use crate::icons;
use crate::input::{HotkeyEvent, Hotkeys, keys};
use crate::tray::{Tray, TrayCommand};
use crate::window;
use gpui::{Context, FocusHandle, RenderImage, SharedString};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Cada cuánto se leen las pulsaciones globales y los clics de la bandeja.
const POLL_INTERVAL: Duration = Duration::from_millis(15);
/// Cuánto tiempo se resalta un slot al ejecutarse.
const FLASH_DURATION: Duration = Duration::from_millis(250);

pub struct StreamDeck {
    // --- Datos ---
    pub config: Config,

    // --- Servicios del sistema (pueden no estar disponibles) ---
    hotkeys: Option<Hotkeys>,
    pub tray: Option<Tray>,

    // --- Estado de la interfaz ---
    /// Mensaje de la barra inferior.
    pub status: SharedString,
    /// Slot resaltado tras ejecutarse, y desde cuándo.
    pub flash: Option<(usize, Instant)>,
    /// Slot que se está arrastrando para cambiarlo de sitio.
    pub dragging: Option<usize>,
    /// Slot en edición (borrador sin guardar).
    pub editor: Option<SlotDraft>,
    /// Campos de texto del editor (se crean una vez y se reutilizan).
    pub inputs: EditorInputs,
    /// Se incrementa al abrir el editor para reiniciar su animación.
    pub editor_opens: usize,
    /// Qué se está grabando con el teclado, si algo.
    pub recording: Option<Recording>,
    /// Foco de la vista: recibe las teclas mientras se graba.
    pub focus_handle: FocusHandle,
    /// Selector de color abierto (muestra «+» del editor), si lo hay.
    pub color_picker: Option<ColorPicker>,
    /// Iconos ya pedidos, por clave de [`icons::key`]. `None` = cargando o sin icono.
    icons: HashMap<String, Option<Arc<RenderImage>>>,
}

impl StreamDeck {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let (config, mut status) = match Config::load_or_create() {
            Ok(config) => (config, format!("Config: {}", Config::path().display())),
            Err(e) => (Config::default(), format!("Error de config: {e:#}")),
        };

        let hotkeys = match Hotkeys::new() {
            Ok(mut hotkeys) => {
                let mut errors = hotkeys.configure(&config.toggle_hotkey, &config.slot_hotkeys());
                if config.start_active {
                    errors.extend(hotkeys.set_active(true));
                }
                if !errors.is_empty() {
                    status = errors.join(" · ");
                }
                Some(hotkeys)
            }
            Err(e) => {
                status = format!("Captura global no disponible: {e:#}");
                None
            }
        };

        let tray = Tray::new(
            config.start_active,
            config.capture_sound,
            config.start_hidden,
            autostart::is_enabled(),
        )
        .ok();

        Self::spawn_poll_loop(cx);

        // El campo #rrggbb del selector de color: se aplica según se escribe.
        let inputs = EditorInputs::new(cx);
        cx.observe(&inputs.hex, |this, _, cx| this.hex_edited(cx)).detach();

        let mut deck = Self {
            config,
            hotkeys,
            tray,
            status: status.into(),
            flash: None,
            dragging: None,
            editor: None,
            inputs,
            editor_opens: 0,
            recording: None,
            focus_handle: cx.focus_handle(),
            color_picker: None,
            icons: HashMap::new(),
        };
        deck.refresh_icons(cx);
        deck
    }

    /// Bucle en segundo plano que llama a [`Self::poll`] mientras la vista exista.
    fn spawn_poll_loop(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(POLL_INTERVAL).await;
                if this.update(cx, |this, cx| this.poll(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Procesa lo ocurrido fuera de la ventana: teclas globales y bandeja.
    fn poll(&mut self, cx: &mut Context<Self>) {
        let hotkey_events = self.hotkeys.as_ref().map(Hotkeys::drain).unwrap_or_default();
        for event in hotkey_events {
            match event {
                HotkeyEvent::Toggle => self.toggle_capture_from_outside(cx),
                HotkeyEvent::Slot(index) => self.run_slot(index, cx),
            }
        }

        let tray_commands = self.tray.as_ref().map(Tray::drain).unwrap_or_default();
        for command in tray_commands {
            self.handle_tray_command(command, cx);
        }

        let audio_errors = actions::drain_audio_errors();
        if !audio_errors.is_empty() {
            self.set_status(audio_errors.join(" · "));
            cx.notify();
        }

        if self.flash.is_some_and(|(_, since)| since.elapsed() > FLASH_DURATION) {
            self.flash = None;
            cx.notify();
        }
    }

    fn handle_tray_command(&mut self, command: TrayCommand, cx: &mut Context<Self>) {
        match command {
            // Se aplaza porque abrir la ventana necesita leer esta vista.
            TrayCommand::Show => cx.defer(window::show),
            TrayCommand::ToggleCapture => self.toggle_capture_from_outside(cx),
            TrayCommand::ToggleCaptureSound => self.toggle_capture_sound(cx),
            TrayCommand::ToggleStartHidden => self.toggle_start_hidden(cx),
            TrayCommand::ToggleAutostart => self.toggle_autostart(cx),
            TrayCommand::Quit => cx.quit(),
        }
    }

    // -----------------------------------------------------------------------
    // Captura y ejecución
    // -----------------------------------------------------------------------

    pub fn is_capture_active(&self) -> bool {
        self.hotkeys.as_ref().is_some_and(Hotkeys::is_active)
    }

    pub fn toggle_capture(&mut self, cx: &mut Context<Self>) {
        let active = !self.is_capture_active();
        if let Some(hotkeys) = self.hotkeys.as_mut() {
            let errors = hotkeys.set_active(active);
            self.report(if active { "Captura activada" } else { "Captura desactivada" }, errors);
        }
        if let Some(tray) = &self.tray {
            tray.set_capture(self.is_capture_active());
        }
        cx.notify();
    }

    /// Cambia la captura con la tecla de activación o desde la bandeja. Como
    /// puede que la ventana no se vea, si no está delante suena un aviso
    /// (si está activado en la bandeja).
    fn toggle_capture_from_outside(&mut self, cx: &mut Context<Self>) {
        let was_active = self.is_capture_active();
        self.toggle_capture(cx);
        let active = self.is_capture_active();
        if active != was_active && self.config.capture_sound && !window::is_in_front(cx) {
            actions::play_capture_cue(active);
        }
    }

    /// Ejecuta la acción de un slot y lo resalta un momento.
    pub fn run_slot(&mut self, index: usize, cx: &mut Context<Self>) {
        let button = &self.config.buttons[index];
        let key = slot_key_label(button, index);
        let message = match actions::run(&button.action) {
            Ok(()) => format!("{key} → {}", button.name(index)),
            Err(e) => format!("{key} falló: {e}"),
        };
        self.set_status(message);
        self.flash = Some((index, Instant::now()));
        cx.notify();
    }

    // -----------------------------------------------------------------------
    // Slots y opciones
    // -----------------------------------------------------------------------

    pub fn add_slot(&mut self, window: &mut gpui::Window, cx: &mut Context<Self>) {
        self.config.buttons.push(Button::empty());
        let count = self.config.buttons.len();
        self.save_config(&format!("Slot {count} añadido"));
        self.open_editor(count - 1, window, cx);
    }

    /// Mueve un slot arrastrado a la posición `to` (ver [`Config::move_button`]).
    /// Si el editor está abierto sigue al mismo slot.
    pub fn move_slot(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        self.dragging = None;
        if self.config.move_button(from, to) {
            if let Some(draft) = self.editor.as_mut() {
                draft.index = config::moved_index(draft.index, from, to);
            }
            self.flash = None;
            self.save_config(&format!("Slot {} movido a la posición {}", from + 1, to + 1));
        }
        cx.notify();
    }

    /// Elimina el slot que se está editando.
    pub fn remove_edited_slot(&mut self, cx: &mut Context<Self>) {
        let Some(index) = self.editor.as_ref().map(|d| d.index) else { return };
        if self.config.buttons.len() <= 1 {
            self.set_status("Tiene que quedar al menos un slot");
            cx.notify();
            return;
        }
        self.stop_recording(cx);
        self.config.buttons.remove(index);
        self.editor = None;
        self.save_config(&format!("Slot {} eliminado", index + 1));
        cx.notify();
    }

    fn toggle_capture_sound(&mut self, cx: &mut Context<Self>) {
        self.config.capture_sound = !self.config.capture_sound;
        if let Some(tray) = &self.tray {
            tray.set_capture_sound(self.config.capture_sound);
        }
        self.save_config(if self.config.capture_sound {
            "Sonará un aviso al cambiar la captura con la ventana sin ver"
        } else {
            "Ya no sonará el aviso al cambiar la captura"
        });
        cx.notify();
    }

    fn toggle_start_hidden(&mut self, cx: &mut Context<Self>) {
        self.config.start_hidden = !self.config.start_hidden;
        if let Some(tray) = &self.tray {
            tray.set_start_hidden(self.config.start_hidden);
        }
        self.save_config(if self.config.start_hidden {
            "La app arrancará oculta en la bandeja"
        } else {
            "La app arrancará con la ventana abierta"
        });
        cx.notify();
    }

    /// Añade o quita la app de las aplicaciones de arranque de Windows.
    fn toggle_autostart(&mut self, cx: &mut Context<Self>) {
        let on = !autostart::is_enabled();
        match autostart::set_enabled(on) {
            Ok(()) if on => self.set_status("La app arrancará con Windows"),
            Ok(()) => self.set_status("La app ya no arrancará con Windows"),
            Err(e) => self.set_status(format!("Arrancar con Windows: {e:#}")),
        }
        // Se vuelve a leer: la casilla muestra lo que de verdad hay en el registro.
        if let Some(tray) = &self.tray {
            tray.set_autostart(autostart::is_enabled());
        }
        cx.notify();
    }

    /// Guarda la configuración en disco y vuelve a registrar las teclas.
    /// Muestra `ok_message` o los errores que haya habido.
    pub fn save_config(&mut self, ok_message: &str) {
        let mut errors = Vec::new();
        if let Err(e) = self.config.save() {
            errors.push(format!("No se pudo guardar: {e}"));
        }
        if let Some(hotkeys) = self.hotkeys.as_mut() {
            errors
                .extend(hotkeys.configure(&self.config.toggle_hotkey, &self.config.slot_hotkeys()));
        }
        self.report(ok_message, errors);
    }

    // -----------------------------------------------------------------------
    // Iconos
    // -----------------------------------------------------------------------

    /// Icono del slot, si su acción abre un programa o archivo y ya está cargado.
    pub fn slot_icon(&self, button: &Button) -> Option<Arc<RenderImage>> {
        self.icons.get(icons::key(&button.action)?)?.clone()
    }

    /// Carga en segundo plano los iconos de los slots que aún no se han pedido.
    pub fn refresh_icons(&mut self, cx: &mut Context<Self>) {
        for button in &self.config.buttons {
            let Some(key) = icons::key(&button.action) else { continue };
            if self.icons.contains_key(key) {
                continue;
            }
            let key = key.to_string();
            self.icons.insert(key.clone(), None);
            cx.spawn(async move |this, cx| {
                let lookup = key.clone();
                let icon =
                    cx.background_executor().spawn(async move { icons::load(&lookup) }).await;
                if icon.is_some() {
                    let _ = this.update(cx, |this, cx| {
                        this.icons.insert(key, icon);
                        cx.notify();
                    });
                }
            })
            .detach();
        }
    }

    // -----------------------------------------------------------------------
    // Mensajes de estado
    // -----------------------------------------------------------------------

    pub fn set_status(&mut self, message: impl Into<String>) {
        self.status = message.into().into();
    }

    /// Muestra `ok_message` si no hay errores, o los errores si los hay.
    fn report(&mut self, ok_message: impl Into<String>, errors: Vec<String>) {
        if errors.is_empty() {
            self.set_status(ok_message);
        } else {
            self.set_status(errors.join(" · "));
        }
    }
}

/// Cómo se nombra un slot en los mensajes: su tecla o, si no tiene, "Slot N".
fn slot_key_label(button: &Button, index: usize) -> String {
    if button.hotkey.is_empty() {
        format!("Slot {}", index + 1)
    } else {
        keys::display_name(&button.hotkey)
    }
}
