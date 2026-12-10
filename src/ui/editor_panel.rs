//! Panel de edición de un slot (se abre con clic derecho).

use super::widgets::{button, field_label, hint};
use super::{EDITOR_WIDTH, theme};
use crate::app::{ActionKind, PathKind, Recording, SlotDraft, StreamDeck};
use crate::config::MediaKey;
use crate::input::keys;
use gpui::{
    Anchor, Animation, AnimationExt, Bounds, Context, Div, ElementId, IntoElement, Pixels,
    SharedString, Stateful, anchored, canvas, deferred, div, ease_out_quint, point, prelude::*, px,
    rgb, rgba,
};
use std::cell::Cell;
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
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .justify_between()
                    .items_center()
                    .child(div().text_lg().child(format!("Editar slot {}", draft.index + 1)))
                    .child(self.render_color_swatches(draft.color, cx)),
            )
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
            ActionKind::Open => fields.child(
                div()
                    .flex()
                    .gap_2()
                    .child(pick_button("open-file", "Elegir archivo…", PathKind::File, cx).flex_1())
                    .child(
                        pick_button("open-folder", "Elegir carpeta…", PathKind::Folder, cx)
                            .flex_1(),
                    ),
            ),
            ActionKind::Command => fields
                .child(pick_button("program-file", "Elegir programa…", PathKind::Program, cx))
                .child(field_label("Argumentos"))
                .child(self.inputs.args.clone()),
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
                .child(pick_button("audio-file", "Elegir archivo…", PathKind::Audio, cx))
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

/// Tamaño de cada muestra de color y separación entre ellas.
const SWATCH_SIZE: f32 = 15.;
const SWATCH_GAP: f32 = 4.;

thread_local! {
    /// Dónde se dibujó la muestra «+» en el último fotograma (coordenadas de
    /// la ventana): el selector flotante se coloca justo debajo.
    static PLUS_BOUNDS: Cell<Option<Bounds<Pixels>>> = const { Cell::new(None) };
}

impl StreamDeck {
    /// Color del slot: la primera muestra es el color del tema ("sin color"),
    /// después una por cada color de [`theme::SLOT_COLORS`] y al final «+»,
    /// que abre el selector para escoger cualquier color.
    fn render_color_swatches(&self, selected: Option<u32>, cx: &mut Context<Self>) -> Div {
        let choices = std::iter::once((None, "ninguno"))
            .chain(theme::SLOT_COLORS.iter().map(|&(color, name)| (Some(color), name)));
        let presets: Vec<_> = choices
            .map(|(color, name)| {
                let is_selected = selected == color;
                swatch(SharedString::from(format!("color-{name}")), is_selected)
                    .bg(color.map_or(theme::key_idle(), rgb))
                    .when(color.is_none() && !is_selected, |d| d.border_color(theme::key_border()))
                    .on_click(
                        cx.listener(move |this, _, _, cx| {
                            this.update_draft(cx, |d| d.color = color)
                        }),
                    )
            })
            .collect();

        // «+»: muestra el color elegido si no es de la paleta.
        let custom = selected.filter(|c| !theme::SLOT_COLORS.iter().any(|&(p, _)| p == *c));
        let picker_open = self.color_picker.is_some();
        let plus = swatch("color-custom", custom.is_some() || picker_open)
            .flex()
            .items_center()
            .justify_center()
            .bg(custom.map_or(theme::chip(), rgb))
            .child(plus_icon())
            .child(
                canvas(|bounds, _, _| PLUS_BOUNDS.set(Some(bounds)), |_, _, _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
            .on_click(cx.listener(|this, _, _, cx| this.open_color_picker(cx)))
            .when_some(self.color_picker.zip(PLUS_BOUNDS.get()), |d, (picker, plus)| {
                // Esquina superior derecha del selector bajo la esquina inferior derecha de «+».
                let corner = point(plus.right(), plus.bottom() + px(6.));
                d.child(
                    deferred(
                        anchored()
                            .position(corner)
                            .anchor(Anchor::TopRight)
                            .snap_to_window_with_margin(px(8.))
                            .child(self.render_color_popover(&picker, cx)),
                    )
                    .with_priority(1),
                )
            });

        div().flex().gap(px(SWATCH_GAP)).items_center().children(presets).child(plus)
    }
}

/// Cruz «+» dibujada con dos barras: con un carácter de texto quedaba
/// descentrada (la línea de texto es más alta que la muestra).
fn plus_icon() -> Div {
    const SIZE: f32 = 7.;
    const THICKNESS: f32 = 1.;
    let middle = (SIZE - THICKNESS) / 2.;
    let bar = || div().absolute().bg(theme::text());
    div()
        .relative()
        .flex_none()
        .size(px(SIZE))
        .child(bar().left_0().top(px(middle)).w(px(SIZE)).h(px(THICKNESS)))
        .child(bar().top_0().left(px(middle)).w(px(THICKNESS)).h(px(SIZE)))
}

/// Botón que abre el diálogo para elegir una ruta.
fn pick_button(
    id: &'static str,
    label: &str,
    kind: PathKind,
    cx: &mut Context<StreamDeck>,
) -> Stateful<Div> {
    button(id, label, false).on_click(cx.listener(move |this, _, _, cx| this.pick_path(kind, cx)))
}

/// Muestra de color cuadrada; la elegida lleva borde blanco.
fn swatch(id: impl Into<SharedString>, selected: bool) -> Stateful<Div> {
    div()
        .id(ElementId::Name(id.into()))
        .flex_none()
        .size(px(SWATCH_SIZE))
        .rounded_sm()
        .cursor_pointer()
        .border_2()
        .border_color(if selected { theme::text() } else { rgba(0) })
        .when(!selected, |d| d.hover(|s| s.border_color(theme::accent_soft())))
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
