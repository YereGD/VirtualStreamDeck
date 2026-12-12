//! Barra de título propia (solo Windows).
//!
//! En Windows se oculta la barra del sistema y se dibuja esta, con los
//! colores de la app. Las zonas se marcan con `window_control_area` para que
//! Windows las trate como las nativas: arrastrar, doble clic para maximizar,
//! Aero Snap y los botones de minimizar, maximizar y cerrar.

use super::{logo::logo, theme};
use crate::app::StreamDeck;
use gpui::{
    Div, FontWeight, Img, IntoElement, Stateful, StyledImage, Window, WindowControlArea, div,
    prelude::*, px,
};

/// Si la app dibuja su propia barra de título.
pub const CUSTOM_TITLE_BAR: bool = cfg!(windows);
/// Alto de la barra.
pub const TITLE_BAR_HEIGHT: f32 = 32.;
/// Ancho de cada botón de ventana (el mismo que usa Windows 11).
const CONTROL_WIDTH: f32 = 46.;
/// Tamaño del icono de la app en la barra.
const LOGO_SIZE: f32 = 20.;

/// Iconos de la fuente "Segoe MDL2 Assets", incluida en Windows 10 y 11.
const ICON_FONT: &str = "Segoe MDL2 Assets";
const ICON_MINIMIZE: &str = "\u{E921}";
const ICON_MAXIMIZE: &str = "\u{E922}";
const ICON_RESTORE: &str = "\u{E923}";
const ICON_CLOSE: &str = "\u{E8BB}";

impl StreamDeck {
    pub(super) fn render_title_bar(&self, window: &Window) -> impl IntoElement {
        let active = self.is_capture_active();
        let maximize_icon = if window.is_maximized() { ICON_RESTORE } else { ICON_MAXIMIZE };

        // Todo lo que no es un botón sirve para arrastrar la ventana.
        let drag_area = div()
            .id("title-drag")
            .window_control_area(WindowControlArea::Drag)
            .flex_1()
            .h_full()
            .flex()
            .items_center()
            .gap_2()
            .pl_3()
            .children(logo(LOGO_SIZE, window).map(|logo| dim_when_inactive(logo, active)))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::muted())
                    .child("Virtual StreamDeck"),
            );

        div()
            .h(px(TITLE_BAR_HEIGHT))
            .w_full()
            .flex_none()
            .flex()
            .items_center()
            .bg(theme::title_bar())
            .border_b_1()
            .border_color(theme::panel_border())
            .child(drag_area)
            .child(control("title-min", ICON_MINIMIZE, WindowControlArea::Min))
            .child(control("title-max", maximize_icon, WindowControlArea::Max))
            .child(
                control("title-close", ICON_CLOSE, WindowControlArea::Close)
                    .hover(|s| s.bg(theme::close_hover()).text_color(gpui::white())),
            )
    }
}

/// Las cerezas a todo color con la captura activa y en gris sin ella.
pub(super) fn dim_when_inactive(logo: Img, active: bool) -> Img {
    logo.grayscale(!active).opacity(if active { 1. } else { 0.6 })
}

/// Botón de ventana. El clic lo gestiona Windows a través de `area`.
fn control(id: &'static str, icon: &'static str, area: WindowControlArea) -> Stateful<Div> {
    div()
        .id(id)
        .window_control_area(area)
        .w(px(CONTROL_WIDTH))
        .h_full()
        .flex()
        .justify_center()
        .items_center()
        .font_family(ICON_FONT)
        .text_size(px(10.))
        .text_color(theme::muted())
        .hover(|s| s.bg(theme::title_button_hover()).text_color(theme::text()))
        .child(icon)
}
