//! Paleta de colores (tema oscuro morado).

use gpui::{Rgba, rgb, rgba};

pub fn bg() -> Rgba {
    rgb(0x15101f)
}
pub fn panel() -> Rgba {
    rgb(0x211933)
}
pub fn panel_border() -> Rgba {
    rgb(0x362a52)
}

/// Botones del deck.
pub fn key_idle() -> Rgba {
    rgb(0x241c36)
}
pub fn key_armed() -> Rgba {
    rgb(0x2f2150)
}
pub fn key_border() -> Rgba {
    rgb(0x3d2f5e)
}
pub fn key_flash() -> Rgba {
    rgb(0xfacc15)
}
pub fn key_flash_text() -> Rgba {
    rgb(0x2e1065)
}

pub fn accent() -> Rgba {
    rgb(0x8b5cf6)
}
pub fn accent_strong() -> Rgba {
    rgb(0x7c3aed)
}
pub fn accent_soft() -> Rgba {
    rgb(0xc4b5fd)
}

pub fn chip() -> Rgba {
    rgb(0x2e2445)
}
pub fn chip_hover() -> Rgba {
    rgb(0x4c3a78)
}

pub fn text() -> Rgba {
    rgb(0xf5f3ff)
}
pub fn muted() -> Rgba {
    rgb(0xa497c2)
}

pub fn input_bg() -> Rgba {
    rgb(0x1a1428)
}
pub fn input_border() -> Rgba {
    rgb(0x3d2f5e)
}
pub fn selection() -> Rgba {
    rgba(0x8b5cf680)
}

pub fn capture_on() -> Rgba {
    rgb(0x7c3aed)
}
pub fn capture_off() -> Rgba {
    rgb(0x3a3150)
}

/// Barra de título propia (Windows).
pub fn title_bar() -> Rgba {
    rgb(0x100b19)
}
pub fn title_button_hover() -> Rgba {
    rgb(0x2e2445)
}
/// Rojo de Windows para el botón de cerrar.
pub fn close_hover() -> Rgba {
    rgb(0xc42b1c)
}
