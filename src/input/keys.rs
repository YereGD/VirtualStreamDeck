//! Conversión entre pulsaciones de GPUI y combinaciones de texto.
//!
//! Las combinaciones se guardan con los nombres de tecla de `global-hotkey`
//! ("Ctrl+Shift+F5", "Backslash"…), que se refieren a la posición física
//! de la tecla en un teclado estadounidense. Por eso un símbolo como `º`
//! (teclado español) se guarda como "Backslash" y se muestra como "º".

use gpui::Keystroke;

/// Teclas cuyo símbolo depende de la distribución del teclado:
/// (nombre en `global-hotkey`, carácter en un teclado US).
const LAYOUT_KEYS: [(&str, char); 12] = [
    ("Equal", '='),
    ("Comma", ','),
    ("Minus", '-'),
    ("Period", '.'),
    ("Semicolon", ';'),
    ("Slash", '/'),
    ("Backquote", '`'),
    ("BracketLeft", '['),
    ("Backslash", '\\'),
    ("BracketRight", ']'),
    ("Quote", '\''),
    ("IntlBackslash", '<'),
];

/// Convierte una pulsación en texto ("Ctrl+Shift+F5").
///
/// Devuelve `None` si solo se pulsó un modificador.
///
/// Con `physical = true` (teclas globales) los símbolos que dependen de la
/// distribución se traducen al nombre de su tecla física. Con `false` (atajos
/// que se envían con `enigo`) se deja el carácter tal cual.
pub fn keystroke_to_string(ks: &Keystroke, physical: bool) -> Option<String> {
    let main = main_key_name(&ks.key.to_lowercase(), physical)?;

    let m = &ks.modifiers;
    let modifiers =
        [(m.control, "Ctrl"), (m.alt, "Alt"), (m.shift, "Shift"), (m.platform, "Super")];
    let mut parts: Vec<&str> =
        modifiers.iter().filter(|(on, _)| *on).map(|(_, name)| *name).collect();
    parts.push(&main);
    Some(parts.join("+"))
}

/// ¿La pulsación tiene algún modificador?
pub fn has_modifiers(ks: &Keystroke) -> bool {
    let m = &ks.modifiers;
    m.control || m.alt || m.shift || m.platform
}

/// Texto para mostrar al usuario: "Backslash" → "º" en un teclado español.
pub fn display_name(spec: &str) -> String {
    spec.split('+')
        .map(|part| layout_char(part).unwrap_or_else(|| part.to_string()))
        .collect::<Vec<_>>()
        .join("+")
}

/// Nombre de la tecla principal (sin modificadores), o `None` si es un modificador.
fn main_key_name(key: &str, physical: bool) -> Option<String> {
    let named = match key {
        "" | "control" | "shift" | "alt" | "platform" | "function" | "cmd" | "super" | "win" => {
            return None;
        }
        "space" => "Space",
        "enter" => "Enter",
        "tab" => "Tab",
        "escape" => "Escape",
        "backspace" => "Backspace",
        "delete" => "Delete",
        "insert" => "Insert",
        "home" => "Home",
        "end" => "End",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        "up" => "Up",
        "down" => "Down",
        "left" => "Left",
        "right" => "Right",
        _ => "",
    };
    if !named.is_empty() {
        return Some(named.to_string());
    }

    let is_function_key = key.len() >= 2 && key.starts_with('f') && key[1..].parse::<u8>().is_ok();
    let is_ascii_alnum = key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric();
    let mut chars = key.chars();
    let single_char = match (chars.next(), chars.next()) {
        (Some(c), None) => Some(c),
        _ => None,
    };

    if is_function_key || is_ascii_alnum {
        Some(key.to_uppercase())
    } else if let (true, Some(c)) = (physical, single_char) {
        physical_key_name(c)
    } else {
        Some(key.to_string())
    }
}

// ---------------------------------------------------------------------------
// Traducción según la distribución del teclado
// ---------------------------------------------------------------------------

/// Nombre físico de la tecla que produce `ch` en la distribución actual.
#[cfg(windows)]
fn physical_key_name(ch: char) -> Option<String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::VkKeyScanW;

    let mut buf = [0u16; 2];
    let [unit] = ch.encode_utf16(&mut buf) else { return None };
    // Código de tecla virtual (VK) del carácter en la distribución actual.
    let result = unsafe { VkKeyScanW(*unit) };
    if result == -1 {
        return None;
    }
    let vk = (result as u16) & 0xff;

    if (0x30..=0x39).contains(&vk) || (0x41..=0x5A).contains(&vk) {
        return Some((vk as u8 as char).to_string()); // dígitos y letras
    }
    LAYOUT_KEYS.iter().find(|(name, _)| win::vk_for(name) == Some(vk)).map(|(n, _)| n.to_string())
}

/// Fuera de Windows se asume un teclado US.
#[cfg(not(windows))]
fn physical_key_name(ch: char) -> Option<String> {
    LAYOUT_KEYS.iter().find(|(_, us)| *us == ch).map(|(name, _)| name.to_string())
}

/// Carácter que produce la tecla física `name` en la distribución actual.
#[cfg(windows)]
fn layout_char(name: &str) -> Option<String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_CHAR, MapVirtualKeyW};

    let vk = win::vk_for(name)?;
    // El bit alto marca las teclas muertas (´, `): se ignora.
    let code = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_CHAR) } & 0x7fff_ffff;
    char::from_u32(code).filter(|c| !c.is_control()).map(|c| c.to_string())
}

#[cfg(not(windows))]
fn layout_char(_name: &str) -> Option<String> {
    None
}

#[cfg(windows)]
mod win {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

    /// Código VK que usa `global-hotkey` para cada nombre de [`super::LAYOUT_KEYS`].
    pub fn vk_for(name: &str) -> Option<u16> {
        Some(match name {
            "Equal" => VK_OEM_PLUS,
            "Comma" => VK_OEM_COMMA,
            "Minus" => VK_OEM_MINUS,
            "Period" => VK_OEM_PERIOD,
            "Semicolon" => VK_OEM_1,
            "Slash" => VK_OEM_2,
            "Backquote" => VK_OEM_3,
            "BracketLeft" => VK_OEM_4,
            "Backslash" => VK_OEM_5,
            "BracketRight" => VK_OEM_6,
            "Quote" => VK_OEM_7,
            "IntlBackslash" => VK_OEM_102,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::hotkeys::parse;

    #[test]
    fn recorded_combos_are_valid_hotkeys() {
        let ks = Keystroke::parse("ctrl-shift-f5").ok().unwrap();
        assert_eq!(keystroke_to_string(&ks, true).unwrap(), "Ctrl+Shift+F5");
        for spec in
            ["alt-a", "alt-1", "alt-space", "alt-pageup", "alt-left", "alt-f12", "alt-enter"]
        {
            let ks = Keystroke::parse(spec).ok().unwrap();
            parse(&keystroke_to_string(&ks, true).unwrap()).unwrap();
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn us_symbols_map_to_physical_names() {
        let ks = Keystroke::parse("ctrl-\\").ok().unwrap();
        assert_eq!(keystroke_to_string(&ks, true).unwrap(), "Ctrl+Backslash");
        assert_eq!(keystroke_to_string(&ks, false).unwrap(), "Ctrl+\\");
    }
}
