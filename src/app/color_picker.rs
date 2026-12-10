//! Selector de color propio (muestra «+» del editor).
//!
//! Se trabaja en HSV: el cuadro elige saturación (x) y brillo (y), la barra
//! el tono. Cada cambio se copia al color del borrador, así el slot se ve
//! con el color nuevo mientras se arrastra. El campo `#rrggbb`
//! ([`EditorInputs::hex`](super::EditorInputs)) va en los dos sentidos.

use super::StreamDeck;
use crate::config::{format_color, parse_color};
use gpui::Context;

/// Color con el que se abre si el slot no tenía ninguno (el morado del tema).
const DEFAULT_COLOR: u32 = 0x7c3aed;

/// Zona del selector que se está arrastrando.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerPart {
    /// Cuadro de saturación (horizontal) y brillo (vertical).
    Square,
    /// Barra de tono.
    Hue,
}

/// Estado del selector abierto. Se guarda en HSV para no perder el tono
/// cuando el color se queda en gris (saturación 0) o negro (brillo 0).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ColorPicker {
    /// Tono, 0–360.
    pub hue: f32,
    /// Saturación, 0–1.
    pub saturation: f32,
    /// Brillo, 0–1.
    pub value: f32,
    /// Qué se está arrastrando, si algo.
    pub dragging: Option<PickerPart>,
}

impl ColorPicker {
    fn from_rgb(color: u32) -> Self {
        let (hue, saturation, value) = rgb_to_hsv(color);
        Self { hue, saturation, value, dragging: None }
    }

    pub fn rgb(&self) -> u32 {
        hsv_to_rgb(self.hue, self.saturation, self.value)
    }

    /// Color puro del tono actual (fondo del cuadro).
    pub fn hue_rgb(&self) -> u32 {
        hsv_to_rgb(self.hue, 1., 1.)
    }

    /// Aplica una posición dentro de `part` (`x`, `y` de 0 a 1).
    fn set(&mut self, part: PickerPart, x: f32, y: f32) {
        let (x, y) = (x.clamp(0., 1.), y.clamp(0., 1.));
        match part {
            PickerPart::Square => {
                self.saturation = x;
                self.value = 1. - y;
            }
            PickerPart::Hue => self.hue = x * 360.,
        }
    }
}

impl StreamDeck {
    /// Abre el selector con el color del borrador. El slot no cambia hasta
    /// que se toque el selector.
    pub fn open_color_picker(&mut self, cx: &mut Context<Self>) {
        let Some(draft) = self.editor.as_ref() else { return };
        let picker = ColorPicker::from_rgb(draft.color.unwrap_or(DEFAULT_COLOR));
        self.color_picker = Some(picker);
        let text = format_color(picker.rgb());
        self.inputs.hex.update(cx, |input, cx| input.set_text(&text, cx));
        cx.notify();
    }

    pub fn close_color_picker(&mut self, cx: &mut Context<Self>) {
        if self.color_picker.take().is_some() {
            cx.notify();
        }
    }

    /// Botón del ratón pulsado sobre `part`, en la posición relativa `x`, `y`.
    pub fn picker_press(&mut self, part: PickerPart, x: f32, y: f32, cx: &mut Context<Self>) {
        let Some(picker) = self.color_picker.as_mut() else { return };
        picker.dragging = Some(part);
        picker.set(part, x, y);
        self.apply_picker_color(cx);
    }

    /// Ratón movido con el botón pulsado: sigue arrastrando lo que se empezó.
    pub fn picker_drag(&mut self, part: PickerPart, x: f32, y: f32, cx: &mut Context<Self>) {
        let Some(picker) = self.color_picker.as_mut() else { return };
        if picker.dragging != Some(part) {
            return;
        }
        picker.set(part, x, y);
        self.apply_picker_color(cx);
    }

    pub fn picker_release(&mut self) {
        if let Some(picker) = self.color_picker.as_mut() {
            picker.dragging = None;
        }
    }

    /// Se escribió en el campo `#rrggbb`: si es un color válido y distinto, se usa.
    pub(super) fn hex_edited(&mut self, cx: &mut Context<Self>) {
        let Some(picker) = self.color_picker.as_mut() else { return };
        let Some(color) = parse_color(&self.inputs.hex.read(cx).text()) else { return };
        if color == picker.rgb() {
            return; // lo acaba de escribir el propio selector
        }
        *picker = ColorPicker::from_rgb(color);
        if let Some(draft) = self.editor.as_mut() {
            draft.color = Some(color);
        }
        cx.notify();
    }

    /// Copia el color del selector al borrador y al campo `#rrggbb`.
    fn apply_picker_color(&mut self, cx: &mut Context<Self>) {
        let Some(color) = self.color_picker.as_ref().map(ColorPicker::rgb) else { return };
        if let Some(draft) = self.editor.as_mut() {
            draft.color = Some(color);
        }
        let text = format_color(color);
        if self.inputs.hex.read(cx).text() != text {
            self.inputs.hex.update(cx, |input, cx| input.set_text(&text, cx));
        }
        cx.notify();
    }
}

/// `0xrrggbb` → (tono 0–360, saturación 0–1, brillo 0–1).
pub fn rgb_to_hsv(color: u32) -> (f32, f32, f32) {
    let channel = |shift: u32| ((color >> shift) & 0xff) as f32 / 255.;
    let (r, g, b) = (channel(16), channel(8), channel(0));
    let max = r.max(g).max(b);
    let delta = max - r.min(g).min(b);

    let hue = if delta == 0. {
        0.
    } else if max == r {
        60. * ((g - b) / delta).rem_euclid(6.)
    } else if max == g {
        60. * ((b - r) / delta + 2.)
    } else {
        60. * ((r - g) / delta + 4.)
    };
    let saturation = if max == 0. { 0. } else { delta / max };
    (hue, saturation, max)
}

/// (tono 0–360, saturación 0–1, brillo 0–1) → `0xrrggbb`.
pub fn hsv_to_rgb(hue: f32, saturation: f32, value: f32) -> u32 {
    let chroma = value * saturation;
    let sector = (hue.rem_euclid(360.)) / 60.;
    let x = chroma * (1. - (sector.rem_euclid(2.) - 1.).abs());
    let (r, g, b) = match sector as u32 {
        0 => (chroma, x, 0.),
        1 => (x, chroma, 0.),
        2 => (0., chroma, x),
        3 => (0., x, chroma),
        4 => (x, 0., chroma),
        _ => (chroma, 0., x),
    };
    let m = value - chroma;
    let byte = |c: f32| (((c + m) * 255.).round().clamp(0., 255.)) as u32;
    (byte(r) << 16) | (byte(g) << 8) | byte(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hsv_roundtrip() {
        for color in [0x7c3aed, 0x2563eb, 0x16a34a, 0xff0000, 0x000000, 0xffffff, 0x4b5563] {
            let (h, s, v) = rgb_to_hsv(color);
            assert_eq!(hsv_to_rgb(h, s, v), color, "{color:06x}");
        }
        assert_eq!(hsv_to_rgb(120., 1., 1.), 0x00ff00);
        assert_eq!(hsv_to_rgb(360., 1., 1.), 0xff0000);
    }

    #[test]
    fn picker_keeps_hue_on_grays() {
        let mut picker = ColorPicker::from_rgb(0x2563eb);
        let hue = picker.hue;
        picker.set(PickerPart::Square, 0., 0.5); // saturación 0: gris
        assert_eq!(picker.hue, hue);
        picker.set(PickerPart::Square, 1.5, -1.); // se recorta a 0–1
        assert_eq!((picker.saturation, picker.value), (1., 1.));
    }
}
