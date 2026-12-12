//! Interfaz: cómo se dibuja [`StreamDeck`].
//!
//! ```text
//! ┌──────────────────────── title_bar ───────────────── _ □ ✕ ───┐
//! ├─────────────────────────── header ───────────────────────────┤
//! │ 🍒 Virtual StreamDeck       [Captura activa] [Activar con: …] │
//! ├──────────────────── grid ──────────────────┬── editor_panel ──┤
//! │ [F1] [F2] [F3] [F4] [F5]                   │ Editar slot N    │
//! │ [F6] …                     [+ Añadir slot] │ …                │
//! ├────────────────────────── status ────────────────────────────┤
//! │ mensaje                         Clic: ejecutar · Clic derecho │
//! └──────────────────────────────────────────────────────────────┘
//! ```
//!
//! - [`title_bar`]: barra de título propia (solo Windows).
//! - [`header`], [`grid`] y [`editor_panel`]: cada zona de la ventana.
//! - [`color_picker`]: selector de color flotante del editor.
//! - [`widgets`]: piezas pequeñas reutilizables (botones, etiquetas).
//! - [`logo`]: el icono de la app (las cerezas) a tamaño de pantalla.
//! - [`theme`]: colores. [`text_input`]: campo de texto.

mod color_picker;
mod editor_panel;
mod grid;
mod header;
mod logo;
pub mod text_input;
pub mod theme;
pub mod title_bar;
mod widgets;

use crate::app::StreamDeck;
use gpui::{Context, IntoElement, ParentElement, Render, Styled, Window, div, prelude::*};
use title_bar::{CUSTOM_TITLE_BAR, TITLE_BAR_HEIGHT};

/// Ancho del panel de edición.
const EDITOR_WIDTH: f32 = 380.;
/// Con la ventana más estrecha que esto, el editor ocupa toda la vista.
const NARROW_WINDOW: f32 = 820.;
/// Alto que ocupan cabecera, barra de estado, márgenes y separaciones.
const CHROME_HEIGHT: f32 = 130.;
/// Margen horizontal total de la ventana (p_4 a cada lado).
const WINDOW_PADDING: f32 = 32.;
/// Separación entre la cuadrícula y el editor (gap_4).
const BODY_GAP: f32 = 16.;

impl Render for StreamDeck {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Un arrastre soltado fuera de las casillas termina sin avisar.
        if !cx.has_active_drag() {
            self.dragging = None;
        }
        let viewport = window.viewport_size();
        let width = f32::from(viewport.width);
        let narrow = width < NARROW_WINDOW;

        let editor_beside_grid = self.editor.is_some() && !narrow;
        let grid_width =
            width - WINDOW_PADDING - if editor_beside_grid { EDITOR_WIDTH + BODY_GAP } else { 0. };
        let title_bar_height = if CUSTOM_TITLE_BAR { TITLE_BAR_HEIGHT } else { 0. };
        let grid_height = f32::from(viewport.height) - CHROME_HEIGHT - title_bar_height;

        let mut body = div().flex().gap_4().flex_1().min_h_0();
        body = match &self.editor {
            // Ventana estrecha: el editor sustituye a la cuadrícula.
            Some(draft) if narrow => body.child(self.render_editor_panel(draft, true, cx)),
            Some(draft) => body
                .child(self.render_grid(grid_width, grid_height, cx))
                .child(self.render_editor_panel(draft, false, cx)),
            None => body.child(self.render_grid(grid_width, grid_height, cx)),
        };

        let content = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap_4()
            .p_4()
            .child(self.render_header(window, cx))
            .child(body)
            .child(self.render_status_bar());

        div()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::bg())
            .text_color(theme::text())
            .when(CUSTOM_TITLE_BAR, |root| root.child(self.render_title_bar(window)))
            .child(content)
    }
}

impl StreamDeck {
    fn render_status_bar(&self) -> impl IntoElement {
        div()
            .flex()
            .justify_between()
            .text_xs()
            .text_color(theme::muted())
            .child(self.status.clone())
            .child("Clic: ejecutar · Clic derecho: editar · Arrastrar: mover")
    }
}
