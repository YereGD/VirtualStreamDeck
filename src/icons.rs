//! Iconos de los slots: el icono del programa o archivo que abre su acción.
//!
//! Solo las acciones *Programa* y *Abrir* (con una ruta que exista) tienen
//! icono. En Windows se pide al Shell (`IShellItemImageFactory`), el mismo
//! que usa el Explorador, así que vale para .exe, accesos directos,
//! documentos y carpetas. Fuera de Windows no hay iconos.
//!
//! [`load`] tarda (disco, Shell): se llama en segundo plano.

use crate::config::Action;
use gpui::RenderImage;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Tamaño en píxeles que se pide al sistema (se dibuja más pequeño; así se
/// ve nítido también con escalado de pantalla).
const ICON_PIXELS: u32 = 128;

/// Texto del que sale el icono de una acción (el programa o el destino).
/// Sirve de clave para la caché: es barato y no toca el disco.
pub fn key(action: &Action) -> Option<&str> {
    match action {
        Action::Command { program, .. } => Some(program),
        Action::Open { target } => Some(target),
        _ => None,
    }
    .map(|text| text.trim())
    .filter(|text| !text.is_empty())
}

/// Busca y carga el icono para una clave de [`key`]. `None` si no hay.
pub fn load(key: &str) -> Option<Arc<RenderImage>> {
    let path = resolve(key)?;
    imp::load(&path, ICON_PIXELS)
}

/// Ruta real del archivo: tal cual si existe o, si es un nombre suelto
/// (`notepad`), buscándolo en el PATH como haría Windows al lanzarlo.
fn resolve(text: &str) -> Option<PathBuf> {
    let text = text.trim().trim_matches('"');
    if text.is_empty() || text.contains("://") {
        return None;
    }
    let path = Path::new(text);
    if path.exists() {
        return Some(path.to_path_buf());
    }
    if path.components().count() != 1 {
        return None; // una ruta que no existe
    }
    let dirs = std::env::var_os("PATH")?;
    std::env::split_paths(&dirs)
        .flat_map(|dir| {
            ["", ".exe", ".com", ".bat", ".cmd"].map(|ext| dir.join(format!("{text}{ext}")))
        })
        .find(|candidate| candidate.is_file())
}

#[cfg(windows)]
mod imp {
    use gpui::RenderImage;
    use image::{Frame, RgbaImage};
    use std::ffi::c_void;
    use std::path::Path;
    use std::sync::Arc;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
        DeleteObject, GetDIBits, GetObjectW, HBITMAP, HGDIOBJ,
    };
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_ICONONLY,
    };
    use windows::core::HSTRING;

    pub fn load(path: &Path, pixels: u32) -> Option<Arc<RenderImage>> {
        // SAFETY: COM se inicia y se cierra en este mismo hilo.
        unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let image = shell_icon(path, pixels);
            if com.is_ok() {
                CoUninitialize();
            }
            image
        }
    }

    unsafe fn shell_icon(path: &Path, pixels: u32) -> Option<Arc<RenderImage>> {
        let path = HSTRING::from(path.as_os_str());
        // SAFETY: llamadas COM con un hilo ya iniciado; el bitmap se libera aquí.
        unsafe {
            let factory: IShellItemImageFactory = SHCreateItemFromParsingName(&path, None).ok()?;
            let size = SIZE { cx: pixels as i32, cy: pixels as i32 };
            let bitmap = factory.GetImage(size, SIIGBF_ICONONLY).ok()?;
            let image = read_bitmap(bitmap);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            image
        }
    }

    /// Copia los píxeles del bitmap (BGRA, que es lo que espera GPUI).
    unsafe fn read_bitmap(bitmap: HBITMAP) -> Option<Arc<RenderImage>> {
        // SAFETY: `info` describe exactamente el búfer `bgra`.
        unsafe {
            let mut header = BITMAP::default();
            let size = size_of::<BITMAP>() as i32;
            if GetObjectW(HGDIOBJ(bitmap.0), size, Some(&mut header as *mut _ as *mut c_void)) == 0
            {
                return None;
            }
            let (width, height) = (header.bmWidth, header.bmHeight.abs());
            if width <= 0 || height <= 0 {
                return None;
            }

            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height, // filas de arriba abajo
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bgra = vec![0u8; width as usize * height as usize * 4];
            let dc = CreateCompatibleDC(None);
            let lines = GetDIBits(
                dc,
                bitmap,
                0,
                height as u32,
                Some(bgra.as_mut_ptr().cast()),
                &mut info,
                DIB_RGB_COLORS,
            );
            let _ = DeleteDC(dc);
            if lines == 0 {
                return None;
            }

            fix_alpha(&mut bgra);
            let image = RgbaImage::from_raw(width as u32, height as u32, bgra)?;
            Some(Arc::new(RenderImage::new([Frame::new(image)])))
        }
    }

    /// El Shell devuelve el alfa premultiplicado (o sin alfa en iconos
    /// antiguos); GPUI lo espera sin premultiplicar.
    fn fix_alpha(bgra: &mut [u8]) {
        let (pixels, _) = bgra.as_chunks_mut::<4>();
        if pixels.iter().all(|px| px[3] == 0) {
            pixels.iter_mut().for_each(|px| px[3] = 255);
            return;
        }
        for px in pixels {
            let alpha = px[3] as u32;
            if alpha > 0 && alpha < 255 {
                for channel in &mut px[..3] {
                    *channel = (*channel as u32 * 255 / alpha).min(255) as u8;
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use gpui::RenderImage;
    use std::path::Path;
    use std::sync::Arc;

    pub fn load(_path: &Path, _pixels: u32) -> Option<Arc<RenderImage>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_only_for_program_and_open() {
        let program = Action::Command { program: " notepad ".into(), args: vec![] };
        assert_eq!(key(&program), Some("notepad"));
        assert_eq!(key(&Action::Open { target: "".into() }), None);
        assert_eq!(key(&Action::Text { text: "hola".into() }), None);
    }

    #[cfg(windows)]
    #[test]
    fn finds_programs_in_path_and_loads_their_icon() {
        assert!(resolve("notepad").is_some_and(|p| p.is_file()));
        assert!(resolve("https://example.com").is_none());
        assert!(resolve(r"C:\no\existe.exe").is_none());
        assert!(load("notepad").is_some());
        assert!(load(r"C:\Windows").is_some()); // carpeta
    }
}
