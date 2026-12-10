//! Grabar una tecla pulsándola.
//!
//! Al empezar se liberan las teclas globales (si no, el sistema se quedaría
//! la pulsación) y se da el foco a la vista; la siguiente tecla que llegue a
//! la ventana se convierte en texto y se aplica a lo que se estuviera grabando.

use super::StreamDeck;
use crate::input::{hotkeys, keys};
use gpui::{Context, KeyDownEvent, Window};

/// Qué se está grabando.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recording {
    /// La tecla del slot en edición.
    SlotKey,
    /// La tecla de activación de la captura.
    ToggleKey,
    /// El atajo que envía una acción "Atajo".
    Shortcut,
}

impl StreamDeck {
    pub fn start_recording(
        &mut self,
        what: Recording,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(hotkeys) = self.hotkeys.as_mut() {
            hotkeys.suspend();
        }
        self.recording = Some(what);
        window.focus(&self.focus_handle, cx);
        self.set_status("Pulsa la tecla o combinación… (Esc cancela)");
        cx.notify();
    }

    pub fn stop_recording(&mut self, cx: &mut Context<Self>) {
        if self.recording.take().is_none() {
            return;
        }
        if let Some(hotkeys) = self.hotkeys.as_mut() {
            let errors = hotkeys.resume();
            self.report("", errors);
        }
        cx.notify();
    }

    /// Recibe las teclas pulsadas en la ventana (solo actúa si se está grabando).
    pub fn on_key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(what) = self.recording else { return };
        cx.stop_propagation();

        let keystroke = &event.keystroke;
        if keystroke.key == "escape" && !keys::has_modifiers(keystroke) {
            self.stop_recording(cx);
            self.set_status("Grabación cancelada");
            return;
        }

        // Las teclas globales se guardan por posición física; los atajos, tal cual.
        let physical = what != Recording::Shortcut;
        let Some(combo) = keys::keystroke_to_string(keystroke, physical) else {
            return; // solo un modificador: se sigue esperando
        };

        self.stop_recording(cx);
        self.apply_recorded(what, combo, cx);
        cx.notify();
    }

    fn apply_recorded(&mut self, what: Recording, combo: String, cx: &mut Context<Self>) {
        let shown = keys::display_name(&combo);
        match what {
            Recording::SlotKey => {
                if let Some(draft) = self.editor.as_mut() {
                    draft.hotkey = combo;
                }
                self.set_status(format!("Tecla del slot: {shown} (pulsa Guardar)"));
            }
            Recording::Shortcut => {
                self.inputs.main.update(cx, |input, cx| input.set_text(&combo, cx));
                self.set_status(format!("Atajo: {combo}"));
            }
            Recording::ToggleKey => match hotkeys::parse(&combo) {
                Ok(_) => {
                    self.config.toggle_hotkey = combo;
                    self.save_config(&format!("Tecla de activación: {shown}"));
                }
                Err(e) => self.set_status(e.to_string()),
            },
        }
    }
}
