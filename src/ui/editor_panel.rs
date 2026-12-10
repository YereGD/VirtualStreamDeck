//! Panel de edición de un slot (se abre con clic derecho).

use super::widgets::{button, field_label, hint};
use super::{EDITOR_WIDTH, theme};
use crate::app::{ActionKind, Recording, SlotDraft, StreamDeck};
use crate::config::MediaKey;
use crate::input::keys;
use gpui::{
    Animation, AnimationExt, Context, Div, IntoElement, SharedString, div, ease_out_quint,
    prelude::*, px, rgb,
};
use std::time::Duration;

/// Tipos de acción en el orden en que se muestran.
const ACTION_KINDS: [(ActionKind, &str); 8] = [
    (ActionKind::None, "Ninguna"),
    (ActionKind::Open, "Abrir"),
    (ActionKind::Command, "Programa"),
    (ActionKind::Shell, "Comando / script"),
    (ActionKind::Media, "Multimedia"),
    (ActionKind::Shortcut, "Atajo"),
    (ActionKind::Text, "Texto"),
    (ActionKind::Audio, "Audio"),
];

const MEDIA_KEYS: [(MediaKey, &str); 7] = [
    (MediaKey::PlayPause, "Play / Pausa"),
    (MediaKey::Previous, "Anterior"),
    (MediaKey::Next, "Siguiente"),
    (MediaKey::Stop, "Stop"),
    (MediaKey::VolumeDown, "Vol −"),
    (MediaKey::VolumeUp, "Vol +"),
    (MediaKey::Mute, "Silenciar"),
];

/// Duración del fundido al abrir el panel.
const FADE_IN: Duration = Duration::from_millis(140);

impl StreamDeck {
    /// `full_width`: ocupa toda la vista (ventanas estrechas).
    pub(super) fn render_editor_panel(
        &self,
        draft: &SlotDraft,
        full_width: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let content = div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .rounded_lg()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::panel_border())
            .shadow_lg()
            .child(div().text_lg().child(format!("Editar slot {}", draft.index + 1)))
            .child(field_label("Nombre"))
            .child(self.inputs.label.clone())
            .child(field_label("Tecla"))
            .child(self.render_hotkey_row(draft, cx))
            .child(field_label("Acción"))
            .child(render_kind_picker(draft.kind, cx))
            .child(self.render_action_fields(draft, cx))
            .child(render_footer(cx));

        let panel = div().id("editor").flex_none().h_full().overflow_y_scroll();
        let panel = if full_width { panel.w_full() } else { panel.w(px(EDITOR_WIDTH)) };

        panel.child(content).with_animation(
            ("editor-in", self.editor_opens),
            Animation::new(FADE_IN).with_easing(ease_out_quint()),
            |el, t| el.opacity(t),
        )
    }

    /// Tecla actual + Grabar + Quitar.
    fn render_hotkey_row(&self, draft: &SlotDraft, cx: &mut Context<Self>) -> Div {
        let recording = self.recording == Some(Recording::SlotKey);
        let current = if recording {
            "Pulsa una tecla…".to_string()
        } else if draft.hotkey.is_empty() {
            "(sin tecla)".to_string()
        } else {
            keys::display_name(&draft.hotkey)
        };

        div()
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
                    .child(current),
            )
            .child(button("rec-slot", "Grabar", recording).on_click(cx.listener(
                |this, _, window, cx| this.start_recording(Recording::SlotKey, window, cx),
            )))
            .child(button("clear-slot", "Quitar", false).on_click(
                cx.listener(|this, _, _, cx| this.update_draft(cx, |d| d.hotkey.clear())),
            ))
    }

    /// Campos que dependen del tipo de acción elegido.
    fn render_action_fields(&self, draft: &SlotDraft, cx: &mut Context<Self>) -> Div {
        let fields = div().flex().flex_col().gap_2();

        let (label, placeholder) = match draft.kind {
            ActionKind::None => return fields.child(hint("Este botón no hace nada.")),
            ActionKind::Media => {
                return fields
                    .child(field_label("Tecla multimedia"))
                    .child(render_media_picker(draft.media, cx));
            }
            ActionKind::Audio if draft.stop_audio => {
                return fields
                    .child(render_audio_mode_picker(true, cx))
                    .child(hint("Corta todos los sonidos que estén sonando."));
            }
            ActionKind::Audio => ("Archivo de audio o vídeo", "C:\\sonidos\\aplauso.mp3"),
            ActionKind::Open => (
                "URL, archivo, carpeta o protocolo",
                "https://…  ·  C:\\ruta\\archivo  ·  spotify:",
            ),
            ActionKind::Command => ("Programa", "C:\\Program Files\\App\\app.exe"),
            ActionKind::Shell => ("Comando", "p. ej. shutdown /s /t 0  ·  .\\mi_script.ps1"),
            ActionKind::Shortcut => ("Combinación", "Ctrl+Shift+M"),
            ActionKind::Text => ("Texto a escribir", "Hola, ¿qué tal?"),
        };
        self.inputs.main.update(cx, |input, _| input.set_placeholder(placeholder));
        let fields = fields
            .when(draft.kind == ActionKind::Audio, |f| f.child(render_audio_mode_picker(false, cx)))
            .child(field_label(label))
            .child(self.inputs.main.clone());

        match draft.kind {
            ActionKind::Command => {
                fields.child(field_label("Argumentos")).child(self.inputs.args.clone())
            }
            ActionKind::Shortcut => {
                let recording = self.recording == Some(Recording::Shortcut);
                fields.child(button("rec-shortcut", "Grabar atajo", recording).on_click(
                    cx.listener(|this, _, window, cx| {
                        this.start_recording(Recording::Shortcut, window, cx)
                    }),
                ))
            }
            ActionKind::Shell => fields.child(render_shell_picker(draft.powershell, cx)),
            ActionKind::Audio => fields
                .child(
                    button("audio-file", "Elegir archivo…", false)
                        .on_click(cx.listener(|this, _, _, cx| this.pick_audio_file(cx))),
                )
                .child(hint(
                    "mp3, wav, ogg, flac, m4a o mp4 (de un vídeo suena solo el audio). \
                     Pulsar otra vez superpone el sonido.",
                )),
            _ => fields,
        }
    }
}

fn render_kind_picker(selected: ActionKind, cx: &mut Context<StreamDeck>) -> Div {
    div().flex().flex_wrap().gap_2().children(ACTION_KINDS.iter().map(|&(kind, name)| {
        button(SharedString::from(format!("kind-{name}")), name, kind == selected)
            .on_click(cx.listener(move |this, _, _, cx| this.update_draft(cx, |d| d.kind = kind)))
    }))
}

fn render_media_picker(selected: MediaKey, cx: &mut Context<StreamDeck>) -> Div {
    div().flex().flex_wrap().gap_2().children(MEDIA_KEYS.iter().map(|&(key, name)| {
        button(SharedString::from(format!("media-{name}")), name, key == selected)
            .on_click(cx.listener(move |this, _, _, cx| this.update_draft(cx, |d| d.media = key)))
    }))
}

fn render_shell_picker(powershell: bool, cx: &mut Context<StreamDeck>) -> Div {
    let choice = |id: &'static str, label: &str, value: bool, cx: &mut Context<StreamDeck>| {
        button(id, label, powershell == value).on_click(
            cx.listener(move |this, _, _, cx| this.update_draft(cx, |d| d.powershell = value)),
        )
    };
    div().flex().gap_2().child(choice("sh-cmd", "cmd", false, cx)).child(choice(
        "sh-ps",
        "PowerShell",
        true,
        cx,
    ))
}

/// Reproducir este sonido / Parar todos los sonidos.
fn render_audio_mode_picker(stop: bool, cx: &mut Context<StreamDeck>) -> Div {
    let choice = |id: &'static str, label: &str, value: bool, cx: &mut Context<StreamDeck>| {
        button(id, label, stop == value).on_click(
            cx.listener(move |this, _, _, cx| this.update_draft(cx, |d| d.stop_audio = value)),
        )
    };
    div().flex().gap_2().child(choice("audio-play", "Reproducir", false, cx)).child(choice(
        "audio-stop",
        "Parar todos los sonidos",
        true,
        cx,
    ))
}

/// Guardar · Probar · Cancelar ··· Eliminar slot
fn render_footer(cx: &mut Context<StreamDeck>) -> Div {
    div()
        .flex()
        .gap_2()
        .pt_2()
        .child(
            button("save", "Guardar", true)
                .on_click(cx.listener(|this, _, _, cx| this.save_draft(cx))),
        )
        .child(
            button("test", "Probar", false)
                .on_click(cx.listener(|this, _, _, cx| this.test_draft(cx))),
        )
        .child(
            button("cancel", "Cancelar", false)
                .on_click(cx.listener(|this, _, _, cx| this.close_editor(cx))),
        )
        .child(div().flex_1())
        .child(
            button("remove", "Eliminar slot", false)
                .text_color(rgb(0xfca5a5))
                .on_click(cx.listener(|this, _, _, cx| this.remove_edited_slot(cx))),
        )
}
