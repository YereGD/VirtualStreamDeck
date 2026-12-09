// En release no abre consola en Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod actions;
mod config;
mod hotkeys;
mod text_input;
mod theme;
mod tray;

use config::{Action, Button, Config, MediaKey};
use gpui::{
    Animation, AnimationExt, App, Bounds, Context, Global, QuitMode, Div, Entity, FocusHandle, Focusable, KeyDownEvent, SharedString, Stateful, Window,
    WindowBounds, WindowOptions, div, prelude::*, px, size,
};
use gpui_platform::application;
use hotkeys::{Hotkeys, KeyEvent};
use std::time::{Duration, Instant};

/// Ancho del panel de edición.
const EDITOR_W: f32 = 380.;
/// Por debajo de este ancho de ventana el editor ocupa toda la vista.
const NARROW_W: f32 = 820.;
use text_input::TextInput;
use tray::{Tray, TrayCommand};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    None,
    Open,
    Command,
    Shell,
    Media,
    Shortcut,
    Text,
}

const KINDS: [(Kind, &str); 7] = [
    (Kind::None, "Ninguna"),
    (Kind::Open, "Abrir"),
    (Kind::Command, "Programa"),
    (Kind::Shell, "Comando / script"),
    (Kind::Media, "Multimedia"),
    (Kind::Shortcut, "Atajo"),
    (Kind::Text, "Texto"),
];

const MEDIA: [(MediaKey, &str); 7] = [
    (MediaKey::PlayPause, "Play / Pausa"),
    (MediaKey::Previous, "Anterior"),
    (MediaKey::Next, "Siguiente"),
    (MediaKey::Stop, "Stop"),
    (MediaKey::VolumeDown, "Vol −"),
    (MediaKey::VolumeUp, "Vol +"),
    (MediaKey::Mute, "Silenciar"),
];

/// Qué se está grabando con el teclado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Recording {
    SlotKey,
    ToggleKey,
    Shortcut,
}

/// Estado del editor de un slot (lo que aún no se ha guardado).
struct Editor {
    index: usize,
    hotkey: String,
    kind: Kind,
    media: MediaKey,
    powershell: bool,
}

struct StreamDeck {
    config: Config,
    hotkeys: Option<Hotkeys>,
    tray: Option<Tray>,
    flash: Option<(usize, Instant)>,
    status: SharedString,
    focus_handle: FocusHandle,
    editor: Option<Editor>,
    /// Se incrementa al abrir el editor para reiniciar su animación.
    editor_opens: usize,
    recording: Option<Recording>,
    label_input: Entity<TextInput>,
    main_input: Entity<TextInput>,
    args_input: Entity<TextInput>,
}

impl StreamDeck {
    fn new(cx: &mut Context<Self>) -> Self {
        let (config, mut status) = match Config::load_or_create() {
            Ok(c) => (c, format!("Config: {}", Config::path().display())),
            Err(e) => (Config::default(), format!("Error de config: {e:#}")),
        };
        let hotkeys = match Hotkeys::new() {
            Ok(mut h) => {
                let mut errors = h.configure(&config.toggle_hotkey, &slot_keys(&config));
                if config.start_active {
                    errors.extend(h.set_active(true));
                }
                if !errors.is_empty() {
                    status = errors.join(" · ");
                }
                Some(h)
            }
            Err(e) => {
                status = format!("Captura global no disponible: {e:#}");
                None
            }
        };

        let tray = Tray::new(config.start_active, config.start_hidden).ok();

        // Bucle que lee los eventos globales y los aplica en el hilo de la UI.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(15)).await;
                let Ok(()) = this.update(cx, |this, cx| this.poll(cx)) else { break };
            }
        })
        .detach();

        Self {
            config,
            hotkeys,
            tray,
            flash: None,
            status: status.into(),
            focus_handle: cx.focus_handle(),
            editor: None,
            editor_opens: 0,
            recording: None,
            label_input: cx.new(|cx| TextInput::new("Slot", cx)),
            main_input: cx.new(|cx| TextInput::new("", cx)),
            args_input: cx.new(|cx| TextInput::new("Argumentos (opcional)", cx)),
        }
    }

    fn set_status(&mut self, msg: impl Into<String>) {
        self.status = msg.into().into();
    }

    fn report(&mut self, ok: impl Into<String>, errors: Vec<String>) {
        if errors.is_empty() {
            self.set_status(ok);
        } else {
            self.set_status(errors.join(" · "));
        }
    }

    fn poll(&mut self, cx: &mut Context<Self>) {
        let events = self.hotkeys.as_ref().map(|h| h.drain()).unwrap_or_default();
        for ev in events {
            match ev {
                KeyEvent::Toggle => self.toggle(cx),
                KeyEvent::Button(i) => self.trigger(i, cx),
            }
        }
        let commands = self.tray.as_ref().map(|t| t.drain()).unwrap_or_default();
        for c in commands {
            match c {
                TrayCommand::Show => cx.defer(show_window),
                TrayCommand::ToggleCapture => self.toggle(cx),
                TrayCommand::ToggleStartHidden => {
                    self.config.start_hidden = !self.config.start_hidden;
                    if let Some(t) = &self.tray {
                        t.set_start_hidden(self.config.start_hidden);
                    }
                    self.apply_config(if self.config.start_hidden {
                        "La app arrancará oculta en la bandeja"
                    } else {
                        "La app arrancará con la ventana abierta"
                    });
                    cx.notify();
                }
                TrayCommand::Quit => cx.quit(),
            }
        }
        if let Some((_, t)) = self.flash {
            if t.elapsed() > Duration::from_millis(250) {
                self.flash = None;
                cx.notify();
            }
        }
    }

    fn active(&self) -> bool {
        self.hotkeys.as_ref().is_some_and(|h| h.is_active())
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        let next = !self.active();
        if let Some(h) = self.hotkeys.as_mut() {
            let errors = h.set_active(next);
            self.report(if next { "Captura activada" } else { "Captura desactivada" }, errors);
        }
        if let Some(t) = &self.tray {
            t.set_capture(self.active());
        }
        cx.notify();
    }

    fn trigger(&mut self, index: usize, cx: &mut Context<Self>) {
        let button = &self.config.buttons[index];
        let msg = match actions::run(&button.action) {
            Ok(()) => format!("{} → {}", key_label(button, index), slot_name(button, index)),
            Err(e) => format!("{} falló: {e}", key_label(button, index)),
        };
        self.set_status(msg);
        self.flash = Some((index, Instant::now()));
        cx.notify();
    }

    // ---------- Editor ----------

    fn open_editor(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_recording(cx);
        let b = self.config.buttons[index].clone();
        let (kind, main, args, media, powershell) = match &b.action {
            Action::None => (Kind::None, String::new(), String::new(), MediaKey::PlayPause, false),
            Action::Open { target } => (Kind::Open, target.clone(), String::new(), MediaKey::PlayPause, false),
            Action::Command { program, args } => {
                (Kind::Command, program.clone(), actions::join_args(args), MediaKey::PlayPause, false)
            }
            Action::Shell { command, powershell } => {
                (Kind::Shell, command.clone(), String::new(), MediaKey::PlayPause, *powershell)
            }
            Action::Media { key } => (Kind::Media, String::new(), String::new(), *key, false),
            Action::Shortcut { keys } => (Kind::Shortcut, keys.clone(), String::new(), MediaKey::PlayPause, false),
            Action::Text { text } => (Kind::Text, text.clone(), String::new(), MediaKey::PlayPause, false),
        };
        self.label_input.update(cx, |t, cx| {
            t.set_placeholder(&format!("Slot {}", index + 1));
            t.set_text(&b.label, cx)
        });
        self.main_input.update(cx, |t, cx| t.set_text(&main, cx));
        self.args_input.update(cx, |t, cx| t.set_text(&args, cx));
        if self.editor.is_none() {
            self.editor_opens += 1;
        }
        self.editor = Some(Editor { index, hotkey: b.hotkey, kind, media, powershell });
        window.focus(&self.label_input.read(cx).focus_handle(cx), cx);
        cx.notify();
    }

    fn add_slot(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.config.buttons.push(Button::empty());
        let n = self.config.buttons.len();
        self.apply_config(&format!("Slot {n} añadido"));
        self.open_editor(n - 1, window, cx);
    }

    fn remove_slot(&mut self, cx: &mut Context<Self>) {
        let Some(ed) = self.editor.as_ref() else { return };
        if self.config.buttons.len() <= 1 {
            self.set_status("Tiene que quedar al menos un slot");
            cx.notify();
            return;
        }
        let index = ed.index;
        self.stop_recording(cx);
        self.config.buttons.remove(index);
        self.editor = None;
        self.apply_config(&format!("Slot {} eliminado", index + 1));
        cx.notify();
    }

    fn close_editor(&mut self, cx: &mut Context<Self>) {
        self.stop_recording(cx);
        self.editor = None;
        cx.notify();
    }

    /// Construye la acción a partir de lo que hay en el editor.
    fn draft_action(&self, cx: &App) -> Option<Action> {
        let ed = self.editor.as_ref()?;
        let main = self.main_input.read(cx).text().trim().to_string();
        let args = self.args_input.read(cx).text();
        Some(match ed.kind {
            Kind::None => Action::None,
            Kind::Open => Action::Open { target: main },
            Kind::Command => Action::Command { program: main, args: actions::split_args(&args) },
            Kind::Shell => Action::Shell { command: main, powershell: ed.powershell },
            Kind::Media => Action::Media { key: ed.media },
            Kind::Shortcut => Action::Shortcut { keys: main },
            Kind::Text => Action::Text { text: self.main_input.read(cx).text() },
        })
    }

    fn test_draft(&mut self, cx: &mut Context<Self>) {
        if let Some(action) = self.draft_action(cx) {
            let msg = match actions::run(&action) {
                Ok(()) => "Prueba ejecutada".to_string(),
                Err(e) => format!("La prueba falló: {e}"),
            };
            self.set_status(msg);
            cx.notify();
        }
    }

    fn save_editor(&mut self, cx: &mut Context<Self>) {
        let Some(action) = self.draft_action(cx) else { return };
        let Some(ed) = self.editor.as_ref() else { return };
        let index = ed.index;
        let hotkey = ed.hotkey.clone();
        if !hotkey.is_empty() {
            if let Err(e) = hotkeys::parse(&hotkey) {
                self.set_status(e.to_string());
                cx.notify();
                return;
            }
        }
        let label = self.label_input.read(cx).text();
        self.config.buttons[index] = Button { label, hotkey, action };
        self.apply_config("Slot guardado");
        self.editor = None;
        cx.notify();
    }

    /// Guarda en disco y vuelve a registrar las teclas.
    fn apply_config(&mut self, ok: &str) {
        let mut errors = Vec::new();
        if let Err(e) = self.config.save() {
            errors.push(format!("No se pudo guardar: {e}"));
        }
        if let Some(h) = self.hotkeys.as_mut() {
            errors.extend(h.configure(&self.config.toggle_hotkey, &slot_keys(&self.config)));
        }
        self.report(ok, errors);
    }

    fn start_recording(&mut self, what: Recording, window: &mut Window, cx: &mut Context<Self>) {
        // Se liberan las teclas globales para que la pulsación llegue a la ventana.
        if let Some(h) = self.hotkeys.as_mut() {
            h.suspend();
        }
        self.recording = Some(what);
        window.focus(&self.focus_handle, cx);
        self.set_status("Pulsa la tecla o combinación… (Esc cancela)");
        cx.notify();
    }

    fn stop_recording(&mut self, cx: &mut Context<Self>) {
        if self.recording.take().is_some() {
            if let Some(h) = self.hotkeys.as_mut() {
                let errors = h.resume();
                self.report("", errors);
            }
            cx.notify();
        }
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(what) = self.recording else { return };
        cx.stop_propagation();
        let ks = &ev.keystroke;
        let no_mods = !(ks.modifiers.control || ks.modifiers.alt || ks.modifiers.shift || ks.modifiers.platform);
        if ks.key == "escape" && no_mods {
            self.stop_recording(cx);
            self.set_status("Grabación cancelada");
            return;
        }
        let Some(combo) = hotkeys::keystroke_to_string(ks, what != Recording::Shortcut) else { return };
        self.stop_recording(cx);
        match what {
            Recording::SlotKey => {
                if let Some(ed) = self.editor.as_mut() {
                    ed.hotkey = combo.clone();
                }
                self.set_status(format!("Tecla del slot: {} (pulsa Guardar)", hotkeys::display_name(&combo)));
            }
            Recording::Shortcut => {
                self.main_input.update(cx, |t, cx| t.set_text(&combo, cx));
                self.set_status(format!("Atajo: {combo}"));
            }
            Recording::ToggleKey => match hotkeys::parse(&combo) {
                Ok(_) => {
                    self.config.toggle_hotkey = combo.clone();
                    self.apply_config(&format!("Tecla de activación: {}", hotkeys::display_name(&combo)));
                }
                Err(e) => self.set_status(e.to_string()),
            },
        }
        cx.notify();
    }

    // ---------- Render ----------

    fn render_editor(&self, ed: &Editor, full_width: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let recording = self.recording;
        let kind = ed.kind;

        let key_row = div()
            .flex()
            .gap_2()
            .items_center()
            .child(
                div()
                    .px_3()
                    .py_1()
                    .min_w(px(120.))
                    .rounded_md()
                    .bg(theme::input_bg())
                    .border_1()
                    .border_color(theme::input_border())
                    .text_color(theme::accent_soft())
                    .child(if recording == Some(Recording::SlotKey) {
                        "Pulsa una tecla…".to_string()
                    } else if ed.hotkey.is_empty() {
                        "(sin tecla)".to_string()
                    } else {
                        hotkeys::display_name(&ed.hotkey)
                    }),
            )
            .child(
                button("rec-slot", "Grabar", recording == Some(Recording::SlotKey)).on_click(
                    cx.listener(|this, _, window, cx| this.start_recording(Recording::SlotKey, window, cx)),
                ),
            )
            .child(button("clear-slot", "Quitar", false).on_click(cx.listener(|this, _, _, cx| {
                if let Some(ed) = this.editor.as_mut() {
                    ed.hotkey.clear();
                }
                cx.notify();
            })));

        let kinds = div().flex().flex_wrap().gap_2().children(KINDS.iter().map(|(k, name)| {
            let k = *k;
            button(SharedString::from(format!("kind-{name}")), name, kind == k).on_click(cx.listener(
                move |this, _, _, cx| {
                    if let Some(ed) = this.editor.as_mut() {
                        ed.kind = k;
                    }
                    cx.notify();
                },
            ))
        }));

        let (main_label, placeholder) = match kind {
            Kind::Open => ("URL, archivo, carpeta o protocolo", "https://…  ·  C:\\ruta\\archivo  ·  spotify:"),
            Kind::Command => ("Programa", "C:\\Program Files\\App\\app.exe"),
            Kind::Shell => ("Comando", "p. ej. shutdown /s /t 0  ·  .\\mi_script.ps1"),
            Kind::Shortcut => ("Combinación", "Ctrl+Shift+M"),
            Kind::Text => ("Texto a escribir", "Hola, ¿qué tal?"),
            Kind::None | Kind::Media => ("", ""),
        };
        self.main_input.update(cx, |t, _| t.set_placeholder(placeholder));

        let mut fields = div().flex().flex_col().gap_2();
        match kind {
            Kind::None => {
                fields = fields.child(hint("Este botón no hace nada."));
            }
            Kind::Media => {
                fields = fields.child(field_label("Tecla multimedia")).child(
                    div().flex().flex_wrap().gap_2().children(MEDIA.iter().map(|(m, name)| {
                        let m = *m;
                        button(SharedString::from(format!("media-{name}")), name, ed.media == m).on_click(
                            cx.listener(move |this, _, _, cx| {
                                if let Some(ed) = this.editor.as_mut() {
                                    ed.media = m;
                                }
                                cx.notify();
                            }),
                        )
                    })),
                );
            }
            _ => {
                fields = fields.child(field_label(main_label)).child(self.main_input.clone());
                if kind == Kind::Command {
                    fields = fields.child(field_label("Argumentos")).child(self.args_input.clone());
                }
                if kind == Kind::Shortcut {
                    fields = fields.child(
                        button("rec-shortcut", "Grabar atajo", recording == Some(Recording::Shortcut))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.start_recording(Recording::Shortcut, window, cx)
                            })),
                    );
                }
                if kind == Kind::Shell {
                    fields = fields.child(
                        div()
                            .flex()
                            .gap_2()
                            .child(button("sh-cmd", "cmd", !ed.powershell).on_click(cx.listener(
                                |this, _, _, cx| {
                                    if let Some(ed) = this.editor.as_mut() {
                                        ed.powershell = false;
                                    }
                                    cx.notify();
                                },
                            )))
                            .child(button("sh-ps", "PowerShell", ed.powershell).on_click(cx.listener(
                                |this, _, _, cx| {
                                    if let Some(ed) = this.editor.as_mut() {
                                        ed.powershell = true;
                                    }
                                    cx.notify();
                                },
                            ))),
                    );
                }
            }
        }

        let panel = div().id("editor").flex_none().h_full().overflow_y_scroll();
        let panel = if full_width { panel.w_full() } else { panel.w(px(EDITOR_W)) };
        panel.child(
        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded_lg()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::panel_border())
            .shadow_lg()
            .child(div().text_lg().child(format!("Editar slot {}", ed.index + 1)))
            .child(field_label("Nombre"))
            .child(self.label_input.clone())
            .child(field_label("Tecla"))
            .child(key_row)
            .child(field_label("Acción"))
            .child(kinds)
            .child(fields)
            .child(
                div()
                    .flex()
                    .gap_2()
                    .pt_2()
                    .child(button("save", "Guardar", true).on_click(cx.listener(|this, _, _, cx| this.save_editor(cx))))
                    .child(button("test", "Probar", false).on_click(cx.listener(|this, _, _, cx| this.test_draft(cx))))
                    .child(button("cancel", "Cancelar", false).on_click(cx.listener(|this, _, _, cx| this.close_editor(cx))))
                    .child(div().flex_1())
                    .child(
                        button("remove", "Eliminar slot", false)
                            .text_color(gpui::rgb(0xfca5a5))
                            .on_click(cx.listener(|this, _, _, cx| this.remove_slot(cx))),
                    ),
            ),
        )
        // Aparición suave del panel.
        .with_animation(
            ("editor-in", self.editor_opens),
            Animation::new(Duration::from_millis(140)).with_easing(gpui::ease_out_quint()),
            |el, t| el.opacity(t),
        )
    }
}

/// Elige columnas y alto de casilla para que `n` casillas llenen el espacio,
/// buscando que queden lo más grandes posible y con forma razonable.
fn fit_grid(n: usize, w: f32, h: f32) -> (u16, f32) {
    const GAP: f32 = 12.;
    const MIN_H: f32 = 80.;
    let mut best = (2u16, MIN_H, f32::MIN);
    for cols in 2..=8usize {
        let rows = n.div_ceil(cols);
        let tw = (w - GAP * (cols - 1) as f32) / cols as f32;
        let th = (h - GAP * (rows - 1) as f32) / rows as f32;
        if tw < 110. {
            break;
        }
        // La casilla más grande posible sin que quede demasiado alargada.
        let score = tw.min(th.max(MIN_H) * 1.6);
        if score > best.2 {
            best = (cols as u16, th.max(MIN_H), score);
        }
    }
    (best.0, best.1)
}

fn slot_keys(config: &Config) -> Vec<String> {
    config.buttons.iter().map(|b| b.hotkey.clone()).collect()
}

fn key_label(b: &Button, index: usize) -> String {
    if b.hotkey.is_empty() { format!("Slot {}", index + 1) } else { hotkeys::display_name(&b.hotkey) }
}

fn slot_name(b: &Button, index: usize) -> String {
    b.name(index)
}

fn button(id: impl Into<SharedString>, label: &str, selected: bool) -> Stateful<Div> {
    div()
        .id(gpui::ElementId::Name(id.into()))
        .px_3()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .text_sm()
        .bg(if selected { theme::accent_strong() } else { theme::chip() })
        .hover(move |s| s.bg(if selected { theme::accent() } else { theme::chip_hover() }))
        .child(label.to_string())
}

fn field_label(text: &str) -> Div {
    div().text_xs().text_color(theme::muted()).child(text.to_string())
}

fn hint(text: &str) -> Div {
    div().text_sm().text_color(theme::muted()).child(text.to_string())
}

impl Render for StreamDeck {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.active();
        let width = f32::from(window.viewport_size().width);
        let narrow = width < NARROW_W;
        // Columnas según el espacio libre: 2 a 6, ~170 px por botón.
        let grid_w = width - 32. - if self.editor.is_some() && !narrow { EDITOR_W + 16. } else { 0. };
        // Alto libre: ventana menos cabecera, pie, márgenes y separaciones.
        let grid_h = f32::from(window.viewport_size().height) - 130.;
        let (cols, tile_h) = fit_grid(self.config.buttons.len() + 1, grid_w, grid_h);
        let flashed = self.flash.map(|(i, _)| i);
        let editing = self.editor.as_ref().map(|e| e.index);

        let header = div()
            .flex()
            .justify_between()
            .items_center()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().size_3().rounded_full().bg(if active { theme::key_flash() } else { theme::accent() }))
                    .child(div().text_xl().font_weight(gpui::FontWeight::SEMIBOLD).child("Virtual StreamDeck")),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(
                        div()
                            .id("toggle")
                            .px_3()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .bg(if active { theme::capture_on() } else { theme::capture_off() })
                            .hover(move |s| s.bg(if active { theme::accent() } else { theme::chip_hover() }))
                            .child(if active { "● Captura activa" } else { "○ Captura inactiva" })
                            .on_click(cx.listener(|this, _, _, cx| this.toggle(cx))),
                    )
                    .child(
                        button(
                            "rec-toggle",
                            &if self.recording == Some(Recording::ToggleKey) {
                                "Pulsa una tecla…".to_string()
                            } else {
                                format!("Activar con: {}", hotkeys::display_name(&self.config.toggle_hotkey))
                            },
                            false,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.start_recording(Recording::ToggleKey, window, cx)
                        })),
                    ),
            );

        let grid = div().w_full().grid().grid_cols(cols).gap_3().children(
            self.config.buttons.iter().enumerate().map(|(i, b)| {
                let is_flash = flashed == Some(i);
                let bg = if is_flash {
                    theme::key_flash()
                } else if active {
                    theme::key_armed()
                } else {
                    theme::key_idle()
                };
                div()
                    .id(("btn", i))
                    .h(px(tile_h))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .items_center()
                    .gap_1()
                    .p_1()
                    .rounded_xl()
                    .border_2()
                    .border_color(if editing == Some(i) { theme::accent() } else { theme::key_border() })
                    .bg(bg)
                    .shadow_md()
                    .when(is_flash, |d| d.text_color(theme::key_flash_text()))
                    .cursor_pointer()
                    .hover(|s| s.border_color(theme::accent_soft()))
                    .child(div().text_color(if is_flash { theme::key_flash_text() } else { theme::accent_soft() }).child(if b.hotkey.is_empty() {
                        "—".to_string()
                    } else {
                        hotkeys::display_name(&b.hotkey)
                    }))
                    .child(
                        div()
                            .w_full()
                            .px_2()
                            .text_center()
                            .truncate()
                            .child(slot_name(b, i)),
                    )
                    // Clic izquierdo: ejecutar. Clic derecho: editar.
                    .on_click(cx.listener(move |this, _, _, cx| this.trigger(i, cx)))
                    .on_mouse_down(
                        gpui::MouseButton::Right,
                        cx.listener(move |this, _, window, cx| this.open_editor(i, window, cx)),
                    )
            }),
        )
        // Casilla para añadir slots.
        .child(
            div()
                .id("add-slot")
                .h(px(tile_h))
                .flex()
                .justify_center()
                .items_center()
                .rounded_xl()
                .border_2()
                .border_dashed()
                .border_color(theme::key_border())
                .text_color(theme::muted())
                .cursor_pointer()
                .hover(|s| s.border_color(theme::accent_soft()).text_color(theme::accent_soft()))
                .child("+ Añadir slot")
                .on_click(cx.listener(|this, _, window, cx| this.add_slot(window, cx))),
        );

        let grid_area = div()
            .id("grid-area")
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_y_scroll()
            .child(grid);
        let mut body = div().flex().gap_4().flex_1().min_h_0();
        match self.editor.as_ref() {
            // Ventana estrecha: el editor ocupa toda la vista.
            Some(ed) if narrow => body = body.child(self.render_editor(ed, true, cx)),
            Some(ed) => body = body.child(grid_area).child(self.render_editor(ed, false, cx)),
            None => body = body.child(grid_area),
        }

        div()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .flex()
            .flex_col()
            .gap_4()
            .p_4()
            .bg(theme::bg())
            .text_color(theme::text())
            .child(header.flex_wrap().gap_2())
            .child(body)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .text_xs()
                    .text_color(theme::muted())
                    .child(self.status.clone())
                    .child("Clic: ejecutar · Clic derecho: editar"),
            )
    }
}

/// Guarda cualquier panic en un log (en release no hay consola donde verlo).
fn install_panic_log() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let path = Config::path().with_file_name("error.log");
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let bt = std::backtrace::Backtrace::force_capture();
        let _ = std::fs::write(&path, format!("{info}\n\n{bt}"));
        default(info);
    }));
}

/// La vista vive aunque se cierre la ventana (la app sigue en la bandeja).
struct Deck(Entity<StreamDeck>);
impl Global for Deck {}

/// Muestra la ventana: la trae al frente si existe o la vuelve a abrir.
fn show_window(cx: &mut App) {
    if let Some(window) = cx.windows().first().copied() {
        let _ = window.update(cx, |_, window, _| window.activate_window());
        cx.activate(true);
        return;
    }
    let deck = cx.global::<Deck>().0.clone();
    let bounds = Bounds::centered(None, size(px(1100.), px(640.)), cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(480.), px(400.))),
            ..Default::default()
        },
        move |_, _| deck,
    )
    .detach_and_log_err(cx);
    cx.activate(true);
}

fn main() {
    install_panic_log();
    application().run(|cx: &mut App| {
        text_input::bind_keys(cx);
        let deck = cx.new(StreamDeck::new);
        let has_tray = deck.read(cx).tray.is_some();
        let start_hidden = deck.read(cx).config.start_hidden;
        cx.set_global(Deck(deck));
        if has_tray {
            // Con bandeja, cerrar la ventana solo la oculta; se sale desde el menú.
            cx.set_quit_mode(QuitMode::Explicit);
        }
        if !(has_tray && start_hidden) {
            show_window(cx);
        }
    });
}
