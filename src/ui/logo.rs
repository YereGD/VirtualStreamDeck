//! Icono de la app (las cerezas) dentro de la ventana.
//!
//! GPUI pinta una imagen con sus píxeles tal cual y, al reducirla mucho, los
//! bordes salen dentados. Por eso se reduce aquí, con buen filtro, al tamaño
//! exacto en pantalla (según el escalado) y se guarda para los siguientes
//! fotogramas.

use gpui::{Img, RenderImage, Window, img, prelude::*, px};
use image::imageops::{self, FilterType};
use image::{Frame, ImageFormat, RgbaImage};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

/// El mismo dibujo que el icono del .exe (assets/icon.png, 512 px).
const PNG: &[u8] = include_bytes!("../../assets/icon.png");

thread_local! {
    /// Imagen ya reducida por tamaño en píxeles de pantalla.
    static CACHE: RefCell<HashMap<u32, Option<Arc<RenderImage>>>> = RefCell::default();
}

/// Las cerezas a `size` píxeles lógicos. `None` si no se pudo cargar el PNG.
pub fn logo(size: f32, window: &Window) -> Option<Img> {
    let pixels = (size * window.scale_factor()).round().max(1.) as u32;
    let image = CACHE
        .with_borrow_mut(|cache| cache.entry(pixels).or_insert_with(|| scaled(pixels)).clone())?;
    Some(img(image).size(px(size)).flex_none())
}

/// Reduce el PNG a `pixels` × `pixels` (BGRA sin premultiplicar, lo que usa GPUI).
fn scaled(pixels: u32) -> Option<Arc<RenderImage>> {
    let mut source =
        image::load_from_memory_with_format(PNG, ImageFormat::Png).ok()?.into_rgba32f();
    // Premultiplicar antes de filtrar: si no, el color de los píxeles
    // transparentes (negro) oscurece el borde.
    for pixel in source.pixels_mut() {
        let alpha = pixel[3];
        for channel in &mut pixel.0[..3] {
            *channel *= alpha;
        }
    }
    let small = imageops::resize(&source, pixels, pixels, FilterType::Lanczos3);
    let to_u8 = |value: f32| (value.clamp(0., 1.) * 255.).round() as u8;
    let bgra = small
        .pixels()
        .flat_map(|pixel| {
            let [r, g, b, a] = pixel.0;
            let a = a.clamp(0., 1.);
            let straight = |c: f32| if a > 0. { c / a } else { 0. };
            [to_u8(straight(b)), to_u8(straight(g)), to_u8(straight(r)), to_u8(a)]
        })
        .collect();
    let buffer = RgbaImage::from_raw(pixels, pixels, bgra)?;
    Some(Arc::new(RenderImage::new([Frame::new(buffer)])))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduce_el_icono() {
        let image = scaled(20).expect("el PNG del icono se carga");
        let size = image.size(0);
        assert_eq!((size.width.0, size.height.0), (20, 20));
    }
}
