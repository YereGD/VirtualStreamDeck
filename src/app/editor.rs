//! Edición de un slot.
//!
//! Mientras se edita, los cambios viven en un borrador ([`SlotDraft`] más los
//! campos de texto de [`EditorInputs`]); solo al pulsar *Guardar* se copian
//! a la configuración.

use super::StreamDeck;
use crate::actions;
use crate::config::{Action, Button, MediaKey, format_color};
use crate::file_dialog::{self, PathKind};
use crate::input::hotkeys;
use crate::ui::text_input::TextInput;
use gpui::{App, AppContext as _, Context, Entity, Focusable as _, Window};

/// Tipo de acción elegido en el editor (sin sus datos).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    None,
    Open,
    Command,
    Shell,
    Media,
    Shortcut,
    Text,
    Audio,
}

impl ActionKind {
    pub fn of(action: &Action) -> Self {
        match action {
            Action::None => Self::None,
            Action::Open { .. } => Self::Open,
            Action::Command { .. } => Self::Command,
            Action::Shell { .. } => Self::Shell,
            Action::Media { .. } => Self::Media,
            Action::Shortcut { .. } => Self::Shortcut,
            Action::Text { .. } => Self::Text,
            Action::PlayAudio { .. } | Action::StopAudio => Self::Audio,
        }
    }
}

/// Lo que se está editando y aún no se ha guardado (salvo los textos, que
/// están en [`EditorInputs`]).
pub struct SlotDraft {
    /// Posición del slot en `config.buttons`.
    pub index: usize,
    pub hotkey: String,
    /// Color de fondo (`0xrrggbb`); `None` = el del tema.
    pub color: Option<u32>,
    pub kind: ActionKind,
    /// Tecla elegida si `kind` es `Media`.
    pub media: MediaKey,
    /// Intérprete elegido si `kind` es `Shell`.
    pub powershell: bool,
    /// Si `kind` es `Audio`: parar todos los sonidos en vez de reproducir.
    pub stop_audio: bool,
}

/// Campos de texto del editor.
///
/// `main` cambia de significado según el tipo de acción: destino (Abrir),
/// programa, comando, atajo, texto o archivo de audio. `args` solo se usa con Programa.
pub struct EditorInputs {
    pub label: Entity<TextInput>,
    pub main: Entity<TextInput>,
    pub args: Entity<TextInput>,
    /// Código `#rrggbb` del selector de color.
    pub hex: Entity<TextInput>,
}

impl EditorInputs {
    pub fn new(cx: &mut App) -> Self {
        Self {
            label: cx.new(|cx| TextInput::new("Slot", cx)),
            main: cx.new(|cx| TextInput::new("", cx)),
            args: cx.new(|cx| TextInput::new("Argumentos (opcional)", cx)),
            hex: cx.new(|cx| TextInput::new("#rrggbb", cx)),
        }
    }
}

impl StreamDeck {
    pub fn open_editor(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.stop_recording(cx);
        self.color_picker = None;
        let button = self.config.buttons[index].clone();

        // Rellena los campos de texto según la acción guardada.
        let (main, args) = match &button.action {
            Action::Open { target } => (target.clone(), String::new()),
            Action::Command { program, args } => (program.clone(), actions::join_args(args)),
            Action::Shell { command, .. } => (command.clone(), String::new()),
            Action::Shortcut { keys } => (keys.clone(), String::new()),
            Action::Text { text } => (text.clone(), String::new()),
            Action::PlayAudio { source } => (source.clone(), String::new()),
            Action::None | Action::Media { .. } | Action::StopAudio => {
                (String::new(), String::new())
            }
        };
        self.inputs.label.update(cx, |input, cx| {
            input.set_placeholder(&format!("Slot {}", index + 1));
            input.set_text(&button.label, cx);
        });
        self.inputs.main.update(cx, |input, cx| input.set_text(&main, cx));
        self.inputs.args.update(cx, |input, cx| input.set_text(&args, cx));

        if self.editor.is_none() {
            self.editor_opens += 1;
        }
        self.editor = Some(SlotDraft {
            index,
            color: button.color_rgb(),
            hotkey: button.hotkey,
            kind: ActionKind::of(&button.action),
            media: match button.action {
                Action::Media { key } => key,
                _ => MediaKey::PlayPause,
            },
            powershell: matches!(button.action, Action::Shell { powershell: true, .. }),
            stop_audio: matches!(button.action, Action::StopAudio),
        });

        window.focus(&self.inputs.label.read(cx).focus_handle(cx), cx);
        cx.notify();
    }

    pub fn close_editor(&mut self, cx: &mut Context<Self>) {
        self.stop_recording(cx);
        self.color_picker = None;
        self.editor = None;
        cx.notify();
    }

    /// Modifica el borrador (si hay uno abierto) y redibuja.
    pub fn update_draft(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut SlotDraft)) {
        if let Some(draft) = self.editor.as_mut() {
            change(draft);
        }
        cx.notify();
    }

    /// Ejecuta la acción del borrador sin guardarla.
    pub fn test_draft(&mut self, cx: &mut Context<Self>) {
        let Some(action) = self.draft_action(cx) else { return };
        let message = match actions::run(&action) {
            Ok(()) => "Prueba ejecutada".to_string(),
            Err(e) => format!("La prueba falló: {e}"),
        };
        self.set_status(message);
        cx.notify();
    }

    /// Copia el borrador a la configuración y la guarda.
    pub fn save_draft(&mut self, cx: &mut Context<Self>) {
        let Some(action) = self.draft_action(cx) else { return };
        let Some(draft) = self.editor.as_ref() else { return };

        if !draft.hotkey.is_empty()
            && let Err(e) = hotkeys::parse(&draft.hotkey)
        {
            self.set_status(e.to_string());
            cx.notify();
            return;
        }

        let index = draft.index;
        self.config.buttons[index] = Button {
            label: self.inputs.label.read(cx).text(),
            hotkey: draft.hotkey.clone(),
            color: draft.color.map(format_color),
            action,
        };
        self.save_config("Slot guardado");
        self.color_picker = None;
        self.refresh_icons(cx);
        self.editor = None;
        cx.notify();
    }

    /// Construye la acción a partir del borrador y los campos de texto.
    fn draft_action(&self, cx: &App) -> Option<Action> {
        let draft = self.editor.as_ref()?;
        let main_raw = self.inputs.main.read(cx).text();
        let main = main_raw.trim().to_string();

        Some(match draft.kind {
            ActionKind::None => Action::None,
            ActionKind::Open => Action::Open { target: main },
            ActionKind::Command => Action::Command {
                program: main,
                args: actions::split_args(&self.inputs.args.read(cx).text()),
            },
            ActionKind::Shell => Action::Shell { command: main, powershell: draft.powershell },
            ActionKind::Media => Action::Media { key: draft.media },
            ActionKind::Shortcut => Action::Shortcut { keys: main },
            // El texto se escribe tal cual, con sus espacios.
            ActionKind::Text => Action::Text { text: main_raw },
            ActionKind::Audio if draft.stop_audio => Action::StopAudio,
            ActionKind::Audio => Action::PlayAudio { source: main },
        })
    }

    /// Abre el diálogo para elegir un archivo, carpeta o programa y pone la
    /// ruta en el campo principal. Un acceso directo elegido como programa se
    /// cambia por su programa y sus argumentos.
    pub fn pick_path(&mut self, kind: PathKind, cx: &mut Context<Self>) {
        let current = self.inputs.main.read(cx).text();
        let picked = file_dialog::pick(kind, &current, cx);
        cx.spawn(async move |this, cx| {
            let Some(picked) = picked.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.inputs.main.update(cx, |input, cx| input.set_text(&picked.path, cx));
                if let Some(args) = &picked.args {
                    this.inputs.args.update(cx, |input, cx| input.set_text(args, cx));
                }
                if kind == PathKind::Program && file_dialog::is_shortcut(&picked.path) {
                    this.set_status(
                        "Ese acceso directo no apunta a un programa: usa la acción «Abrir»",
                    );
                }
                cx.notify();
            });
        })
        .detach();
    }
}
