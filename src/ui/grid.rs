//! Cuadrícula de slots y casilla "+ Añadir slot".

use super::theme;
use crate::app::StreamDeck;
use crate::config::Button;
use crate::input::keys;
use gpui::{Context, Div, IntoElement, MouseButton, Stateful, div, prelude::*, px};

/// Separación entre casillas (gap_3).
const TILE_GAP: f32 = 12.;
/// Alto mínimo de una casilla; por debajo aparece scroll.
const MIN_TILE_HEIGHT: f32 = 80.;
/// Ancho mínimo de una casilla.
const MIN_TILE_WIDTH: f32 = 110.;
/// Máxima proporción ancho/alto de una casilla.
const MAX_ASPECT: f32 = 1.6;

impl StreamDeck {
    pub(super) fn render_grid(
        &self,
        width: f32,
        height: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        // +1 por la casilla de añadir.
        let (columns, tile_height) = fit_grid(self.config.buttons.len() + 1, width, height);

        let tiles = self
            .config
            .buttons
            .iter()
            .enumerate()
            .map(|(index, button)| self.render_tile(index, button, tile_height, cx));

        let grid = div()
            .w_full()
            .grid()
            .grid_cols(columns)
            .gap_3()
            .children(tiles)
            .child(render_add_tile(tile_height, cx));

        div().id("grid-area").flex_1().min_w_0().h_full().overflow_y_scroll().child(grid)
    }

    /// Una casilla: tecla arriba, nombre abajo.
    /// Clic izquierdo: ejecutar. Clic derecho: editar.
    fn render_tile(
        &self,
        index: usize,
        button: &Button,
        height: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let flashing = self.flash.is_some_and(|(i, _)| i == index);
        let editing = self.editor.as_ref().is_some_and(|d| d.index == index);

        let background = if flashing {
            theme::key_flash()
        } else if self.is_capture_active() {
            theme::key_armed()
        } else {
            theme::key_idle()
        };
        let key_text = if button.hotkey.is_empty() {
            "—".to_string()
        } else {
            keys::display_name(&button.hotkey)
        };

        div()
            .id(("btn", index))
            .h(px(height))
            .flex()
            .flex_col()
            .justify_center()
            .items_center()
            .gap_1()
            .p_1()
            .rounded_xl()
            .border_2()
            .border_color(if editing { theme::accent() } else { theme::key_border() })
            .bg(background)
            .shadow_md()
            .when(flashing, |d| d.text_color(theme::key_flash_text()))
            .cursor_pointer()
            .hover(|s| s.border_color(theme::accent_soft()))
            .child(
                div()
                    .text_color(if flashing {
                        theme::key_flash_text()
                    } else {
                        theme::accent_soft()
                    })
                    .child(key_text),
            )
            .child(div().w_full().px_2().text_center().truncate().child(button.name(index)))
            .on_click(cx.listener(move |this, _, _, cx| this.run_slot(index, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, window, cx| this.open_editor(index, window, cx)),
            )
    }
}

fn render_add_tile(height: f32, cx: &mut Context<StreamDeck>) -> impl IntoElement {
    div()
        .id("add-slot")
        .h(px(height))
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
        .on_click(cx.listener(|this, _, window, cx| this.add_slot(window, cx)))
}

/// Elige columnas y alto de casilla para que `count` casillas llenen un área
/// de `width` × `height`: prueba de 2 a 8 columnas y se queda con la que da
/// casillas más grandes sin que queden demasiado apaisadas.
fn fit_grid(count: usize, width: f32, height: f32) -> (u16, f32) {
    let mut best = (2u16, MIN_TILE_HEIGHT, f32::MIN); // (columnas, alto, puntuación)
    for columns in 2..=8usize {
        let rows = count.div_ceil(columns);
        let tile_w = (width - TILE_GAP * (columns - 1) as f32) / columns as f32;
        let tile_h = ((height - TILE_GAP * (rows - 1) as f32) / rows as f32).max(MIN_TILE_HEIGHT);
        if tile_w < MIN_TILE_WIDTH {
            break;
        }
        let score = tile_w.min(tile_h * MAX_ASPECT);
        if score > best.2 {
            best = (columns as u16, tile_h, score);
        }
    }
    (best.0, best.1)
}

#[cfg(test)]
mod tests {
    use super::fit_grid;

    #[test]
    fn default_window_uses_five_columns_without_scroll() {
        // Ventana de 1200×700 con 12 slots + añadir.
        assert_eq!(fit_grid(13, 1168., 570.).0, 5);
    }

    #[test]
    fn never_below_minimum_height() {
        assert!(fit_grid(100, 800., 300.).1 >= 80.);
    }
}
