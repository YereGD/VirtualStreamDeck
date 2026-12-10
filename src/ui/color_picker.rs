//! Selector de color flotante (muestra «+» del editor).
//!
//! ```text
//! ┌──────────────────────────┐
//! │ ░░░░░░ cuadro ░░░░░░░░ ○ │  saturación → / brillo ↓
//! │ ▬▬▬▬▬ barra de tono ▬▬▬▬ │
//! │ ■ [#7c3aed]      [Listo] │
//! └──────────────────────────┘
//! ```
//!
//! El arrastre se escucha con un `canvas` encima de cada zona, que conoce sus
//! límites y registra los eventos del ratón de la ventana: así se puede
//! seguir arrastrando aunque el cursor salga del cuadro.

use super::{theme, widgets::button};
use crate::app::{ColorPicker, PickerPart, StreamDeck, hsv_to_rgb};
use gpui::{
    Bounds, Context, DispatchPhase, Div, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, black, canvas, div, hsla, linear_color_stop, linear_gradient,
    prelude::*, px, rgb, transparent_black, white,
};

/// Tamaño del cuadro de saturación/brillo.
const SQUARE: (f32, f32) = (220., 140.);
/// Alto de la barra de tono.
const HUE_BAR_HEIGHT: f32 = 14.;
/// Diámetro del círculo que marca el color en el cuadro.
const MARKER: f32 = 12.;

impl StreamDeck {
    pub(super) fn render_color_popover(
        &self,
        picker: &ColorPicker,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let footer = div()
            .flex()
            .gap_2()
            .items_center()
            .child(
                div()
                    .flex_none()
                    .size(px(24.))
                    .rounded_md()
                    .bg(rgb(picker.rgb()))
                    .border_1()
                    .border_color(theme::key_border()),
            )
            .child(div().w(px(100.)).child(self.inputs.hex.clone()))
            .child(div().flex_1())
            .child(
                button("picker-done", "Listo", true)
                    .on_click(cx.listener(|this, _, _, cx| this.close_color_picker(cx))),
            );

        div()
            .id("color-picker")
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .rounded_lg()
            .bg(theme::panel())
            .border_1()
            .border_color(theme::panel_border())
            .shadow_lg()
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_color_picker(cx)))
            .child(render_square(picker, cx))
            .child(render_hue_bar(picker, cx))
            .child(footer)
    }
}

/// Cuadro: color puro del tono, degradado a blanco hacia la izquierda y a
/// negro hacia abajo.
fn render_square(picker: &ColorPicker, cx: &mut Context<StreamDeck>) -> Div {
    let (width, height) = SQUARE;
    let marker = div()
        .absolute()
        .left(px(picker.saturation * width - MARKER / 2.))
        .top(px((1. - picker.value) * height - MARKER / 2.))
        .size(px(MARKER))
        .rounded_full()
        .border_2()
        .border_color(white())
        .shadow_sm();

    div()
        .relative()
        .w(px(width))
        .h(px(height))
        .rounded_md()
        .bg(rgb(picker.hue_rgb()))
        .child(layer().bg(linear_gradient(
            90.,
            linear_color_stop(white(), 0.),
            linear_color_stop(hsla(0., 0., 1., 0.), 1.),
        )))
        .child(layer().bg(linear_gradient(
            180.,
            linear_color_stop(transparent_black(), 0.),
            linear_color_stop(black(), 1.),
        )))
        .child(marker)
        .child(drag_area(PickerPart::Square, cx))
}

/// Barra de tono: seis tramos (rojo → amarillo → … → rojo), porque cada
/// degradado de GPUI solo tiene dos colores.
fn render_hue_bar(picker: &ColorPicker, cx: &mut Context<StreamDeck>) -> Div {
    let width = SQUARE.0;
    let segments = (0..6).map(|i| {
        let from = hsv_to_rgb(i as f32 * 60., 1., 1.);
        let to = hsv_to_rgb((i + 1) as f32 * 60., 1., 1.);
        div()
            .flex_1()
            .h_full()
            .bg(linear_gradient(
                90.,
                linear_color_stop(rgb(from), 0.),
                linear_color_stop(rgb(to), 1.),
            ))
            .when(i == 0, |d| d.rounded_l_md())
            .when(i == 5, |d| d.rounded_r_md())
    });
    let marker = div()
        .absolute()
        .top(px(-2.))
        .left(px(picker.hue / 360. * width - 3.))
        .w(px(6.))
        .h(px(HUE_BAR_HEIGHT + 4.))
        .rounded_sm()
        .border_2()
        .border_color(white())
        .shadow_sm();

    div()
        .relative()
        .flex()
        .w(px(width))
        .h(px(HUE_BAR_HEIGHT))
        .children(segments)
        .child(marker)
        .child(drag_area(PickerPart::Hue, cx))
}

/// Capa que cubre todo su contenedor.
fn layer() -> Div {
    div().absolute().top_0().left_0().size_full().rounded_md()
}

/// Zona invisible que convierte los clics y arrastres del ratón en
/// posiciones de 0 a 1 dentro de `part`.
fn drag_area(part: PickerPart, cx: &mut Context<StreamDeck>) -> impl IntoElement {
    let deck = cx.entity().downgrade();
    canvas(
        |bounds, _, _| bounds,
        move |_, bounds: Bounds<Pixels>, window, _| {
            let relative = move |position: Point<Pixels>| {
                let offset = position - bounds.origin;
                (
                    f32::from(offset.x) / f32::from(bounds.size.width),
                    f32::from(offset.y) / f32::from(bounds.size.height),
                )
            };

            let press = deck.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble
                    && event.button == MouseButton::Left
                    && bounds.contains(&event.position)
                {
                    let (x, y) = relative(event.position);
                    let _ = press.update(cx, |this, cx| this.picker_press(part, x, y, cx));
                }
            });

            let drag = deck.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble && event.pressed_button == Some(MouseButton::Left)
                {
                    let (x, y) = relative(event.position);
                    let _ = drag.update(cx, |this, cx| this.picker_drag(part, x, y, cx));
                }
            });

            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                    let _ = deck.update(cx, |this, _| this.picker_release());
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}
