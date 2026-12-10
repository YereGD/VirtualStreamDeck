//! Piezas pequeñas de interfaz reutilizadas en varias zonas.

use super::theme;
use gpui::{Div, ElementId, SharedString, Stateful, div, prelude::*};

/// Botón tipo "chip". `selected` lo pinta con el color de acento.
pub fn button(id: impl Into<SharedString>, label: &str, selected: bool) -> Stateful<Div> {
    div()
        .id(ElementId::Name(id.into()))
        .px_3()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .text_sm()
        .bg(if selected { theme::accent_strong() } else { theme::chip() })
        .hover(move |s| s.bg(if selected { theme::accent() } else { theme::chip_hover() }))
        .child(label.to_string())
}

/// Título pequeño encima de un campo.
pub fn field_label(text: &str) -> Div {
    div().text_xs().text_color(theme::muted()).child(text.to_string())
}

/// Texto de ayuda.
pub fn hint(text: &str) -> Div {
    div().text_sm().text_color(theme::muted()).child(text.to_string())
}
