//! Paleta de colores (tema oscuro rojo cereza, a juego con el icono).

use gpui::{Rgba, rgb, rgba};

pub fn bg() -> Rgba {
    rgb(0x1f1013)
}
pub fn panel() -> Rgba {
    rgb(0x33191e)
}
pub fn panel_border() -> Rgba {
    rgb(0x522a32)
}

/// Colores que se pueden elegir para un slot (todos con texto blanco legible).
pub const SLOT_COLORS: [(u32, &str); 9] = [
    (0x7c3aed, "morado"),
    (0x2563eb, "azul"),
    (0x0891b2, "cian"),
    (0x16a34a, "verde"),
    (0xb45309, "ambar"),
    (0xea580c, "naranja"),
    (0xdc2626, "rojo"),
    (0xdb2777, "rosa"),
    (0x4b5563, "gris"),
];

/// Fondo de un slot con color propio: más apagado sin la captura activa,
/// igual que los slots normales.
pub fn key_custom(color: u32, armed: bool) -> Rgba {
    let mut background = rgb(color);
    if !armed {
        background.a = 0.55;
    }
    background
}

/// Botones del deck.
pub fn key_idle() -> Rgba {
    rgb(0x361c21)
}
pub fn key_armed() -> Rgba {
    rgb(0x50212a)
}
pub fn key_border() -> Rgba {
    rgb(0x5e2f38)
}
pub fn key_flash() -> Rgba {
    rgb(0xfacc15)
}
pub fn key_flash_text() -> Rgba {
    rgb(0x4c0519)
}

pub fn accent() -> Rgba {
    rgb(0xf43f5e)
}
pub fn accent_strong() -> Rgba {
    rgb(0xe11d48)
}
pub fn accent_soft() -> Rgba {
    rgb(0xfda4af)
}

pub fn chip() -> Rgba {
    rgb(0x45242a)
}
pub fn chip_hover() -> Rgba {
    rgb(0x783a47)
}

pub fn text() -> Rgba {
    rgb(0xfff1f2)
}
pub fn muted() -> Rgba {
    rgb(0xc297a0)
}

pub fn input_bg() -> Rgba {
    rgb(0x281418)
}
pub fn input_border() -> Rgba {
    rgb(0x5e2f38)
}
pub fn selection() -> Rgba {
    rgba(0xf43f5e80)
}

pub fn capture_on() -> Rgba {
    rgb(0xe11d48)
}
pub fn capture_off() -> Rgba {
    rgb(0x503138)
}

/// Barra de título propia (Windows).
pub fn title_bar() -> Rgba {
    rgb(0x190b0d)
}
pub fn title_button_hover() -> Rgba {
    rgb(0x45242a)
}
/// Rojo de Windows para el botón de cerrar.
pub fn close_hover() -> Rgba {
    rgb(0xc42b1c)
}
