//! Teclado: captura global y conversión de teclas.
//!
//! - [`hotkeys`]: registra las teclas globales y entrega sus pulsaciones.
//! - [`f12_hook`]: captura F12 cuando Windows no deja registrarla.
//! - [`keys`]: convierte pulsaciones de GPUI a texto ("Ctrl+F5") y traduce
//!   las teclas que dependen de la distribución del teclado (º, ñ, ç…).

mod f12_hook;
pub mod hotkeys;
pub mod keys;

pub use hotkeys::{HotkeyEvent, Hotkeys};
