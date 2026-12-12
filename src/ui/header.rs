//! Cabecera: título, estado de la captura y tecla de activación.
//!
//! Con barra de título propia (Windows) el nombre de la app ya está arriba,
//! así que aquí solo quedan los controles.

use super::logo::logo;
use super::title_bar::{CUSTOM_TITLE_BAR, dim_when_inactive};
use super::{theme, widgets::button};
use crate::app::{Recording, StreamDeck};
use crate::input::keys;
use gpui::{Context, FontWeight, IntoElement, Window, div, prelude::*};

impl StreamDeck {
    pub(super) fn render_header(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let active = self.is_capture_active();

        let title = div()
            .flex()
            .items_center()
            .gap_2()
            .children(logo(28., window).map(|logo| dim_when_inactive(logo, active)))
            .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child("Virtual StreamDeck"));

        let capture_toggle = div()
            .id("toggle")
            .px_3()
            .py_1()
            .rounded_md()
            .cursor_pointer()
            .bg(if active { theme::capture_on() } else { theme::capture_off() })
            .hover(move |s| s.bg(if active { theme::accent() } else { theme::chip_hover() }))
            .child(if active { "● Captura activa" } else { "○ Captura inactiva" })
            .on_click(cx.listener(|this, _, _, cx| this.toggle_capture(cx)));

        let toggle_key_label = if self.recording == Some(Recording::ToggleKey) {
            "Pulsa una tecla…".to_string()
        } else {
            format!("Activar con: {}", keys::display_name(&self.config.toggle_hotkey))
        };
        let record_toggle_key =
            button("rec-toggle", &toggle_key_label, false).on_click(cx.listener(
                |this, _, window, cx| this.start_recording(Recording::ToggleKey, window, cx),
            ));

        let controls =
            div().flex().gap_2().items_center().child(capture_toggle).child(record_toggle_key);

        div()
            .flex()
            .flex_wrap()
            .gap_2()
            .justify_between()
            .items_center()
            .when(!CUSTOM_TITLE_BAR, |header| header.child(title))
            .child(controls)
    }
}
