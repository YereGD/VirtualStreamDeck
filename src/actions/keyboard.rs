//! Acciones que simulan el teclado con `enigo`.

use crate::config::MediaKey;
use anyhow::{Result, anyhow, bail};
use enigo::{Direction, Enigo, Key, Keyboard, Settings};

/// Pulsa una tecla multimedia (la recibe el reproductor activo, p. ej. Spotify).
pub fn press_media_key(key: MediaKey) -> Result<()> {
    let key = match key {
        MediaKey::PlayPause => Key::MediaPlayPause,
        MediaKey::Next => Key::MediaNextTrack,
        MediaKey::Previous => Key::MediaPrevTrack,
        MediaKey::Stop => Key::MediaStop,
        MediaKey::VolumeUp => Key::VolumeUp,
        MediaKey::VolumeDown => Key::VolumeDown,
        MediaKey::Mute => Key::VolumeMute,
    };
    enigo()?.key(key, Direction::Click)?;
    Ok(())
}

/// Escribe un texto como si se tecleara.
pub fn type_text(text: &str) -> Result<()> {
    enigo()?.text(text)?;
    Ok(())
}

/// Pulsa un atajo como "Ctrl+Shift+M": mantiene los modificadores,
/// pulsa la última tecla y suelta los modificadores en orden inverso.
pub fn press_shortcut(spec: &str) -> Result<()> {
    let keys = spec.split('+').map(|k| parse_key(k.trim())).collect::<Result<Vec<_>>>()?;
    let Some((main_key, modifiers)) = keys.split_last() else { bail!("atajo vacío") };

    let mut enigo = enigo()?;
    for m in modifiers {
        enigo.key(*m, Direction::Press)?;
    }
    let result = enigo.key(*main_key, Direction::Click);
    // Los modificadores se sueltan siempre, aunque falle la tecla principal.
    for m in modifiers.iter().rev() {
        enigo.key(*m, Direction::Release)?;
    }
    result?;
    Ok(())
}

fn enigo() -> Result<Enigo> {
    Enigo::new(&Settings::default()).map_err(|e| anyhow!("no se pudo simular el teclado: {e}"))
}

/// Traduce el nombre de una tecla ("Ctrl", "F5", "M", "º"…) a `enigo`.
fn parse_key(name: &str) -> Result<Key> {
    let lower = name.to_lowercase();
    let key = match lower.as_str() {
        "ctrl" | "control" => Key::Control,
        "shift" => Key::Shift,
        "alt" => Key::Alt,
        "win" | "meta" | "super" | "cmd" => Key::Meta,
        "enter" | "return" => Key::Return,
        "tab" => Key::Tab,
        "space" => Key::Space,
        "esc" | "escape" => Key::Escape,
        "backspace" => Key::Backspace,
        "delete" | "supr" => Key::Delete,
        "insert" => Key::Insert,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        "up" | "arrowup" => Key::UpArrow,
        "down" | "arrowdown" => Key::DownArrow,
        "left" | "arrowleft" => Key::LeftArrow,
        "right" | "arrowright" => Key::RightArrow,
        "pause" => Key::Pause,
        "printscreen" => Key::PrintScr,
        "f1" => Key::F1,
        "f2" => Key::F2,
        "f3" => Key::F3,
        "f4" => Key::F4,
        "f5" => Key::F5,
        "f6" => Key::F6,
        "f7" => Key::F7,
        "f8" => Key::F8,
        "f9" => Key::F9,
        "f10" => Key::F10,
        "f11" => Key::F11,
        "f12" => Key::F12,
        // Cualquier otro carácter suelto se envía tal cual.
        _ => {
            let mut chars = lower.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Key::Unicode(c),
                _ => bail!("tecla desconocida: '{name}'"),
            }
        }
    };
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_keys_parse() {
        for k in ["Ctrl", "Shift", "Alt", "Super", "F5", "M", "Up", "Space", "PageDown", "º"] {
            parse_key(k).unwrap();
        }
    }
}
