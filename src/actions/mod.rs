//! Ejecución de las acciones de los slots.
//!
//! - [`process`]: abrir archivos/URLs y lanzar programas o comandos.
//! - [`keyboard`]: simular teclas (multimedia, atajos y texto).

mod keyboard;
mod process;

pub use process::{join_args, split_args};

use crate::config::Action;
use anyhow::Result;

/// Ejecuta una acción. No bloquea: los procesos se lanzan en segundo plano.
pub fn run(action: &Action) -> Result<()> {
    match action {
        Action::None => Ok(()),
        Action::Open { target } => process::open(target),
        Action::Command { program, args } => process::spawn_program(program, args),
        Action::Shell { command, powershell } => process::spawn_shell(command, *powershell),
        Action::Media { key } => keyboard::press_media_key(*key),
        Action::Shortcut { keys } => keyboard::press_shortcut(keys),
        Action::Text { text } => keyboard::type_text(text),
    }
}
