//! Captura global de teclas con `global-hotkey`.
//!
//! - El atajo de activación está siempre registrado (salvo mientras se graba
//!   una tecla en el editor).
//! - Las teclas de los slots solo se registran mientras la captura está activa,
//!   así que cuando está desactivada llegan normalmente a otras apps.

use anyhow::{Result, anyhow};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};

/// Evento ya interpretado para la app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyEvent {
    Toggle,
    /// Índice del slot (0..12).
    Button(usize),
}

pub struct Hotkeys {
    manager: GlobalHotKeyManager,
    toggle: Option<HotKey>,
    slots: Vec<Option<HotKey>>,
    registered: Vec<HotKey>,
    active: bool,
    suspended: bool,
}

pub fn parse(spec: &str) -> Result<HotKey> {
    spec.parse::<HotKey>()
        .map_err(|e| anyhow!("combinación no válida '{spec}': {e}"))
}

impl Hotkeys {
    /// Debe crearse en el hilo principal (requisito de macOS y Windows).
    pub fn new() -> Result<Self> {
        Ok(Self {
            manager: GlobalHotKeyManager::new()?,
            toggle: None,
            slots: Vec::new(),
            registered: Vec::new(),
            active: false,
            suspended: false,
        })
    }

    /// Aplica una nueva configuración de teclas. Devuelve los errores
    /// (teclas inválidas, repetidas u ocupadas por otra app).
    pub fn configure(&mut self, toggle: &str, slots: &[String]) -> Vec<String> {
        let mut errors = Vec::new();
        self.toggle = match parse(toggle) {
            Ok(h) => Some(h),
            Err(e) => {
                errors.push(format!("Activación: {e}"));
                None
            }
        };
        self.slots = slots
            .iter()
            .enumerate()
            .map(|(i, s)| {
                if s.trim().is_empty() {
                    return None;
                }
                parse(s)
                    .map_err(|e| errors.push(format!("Slot {}: {e}", i + 1)))
                    .ok()
            })
            .collect();
        errors.extend(self.sync());
        errors
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn set_active(&mut self, active: bool) -> Vec<String> {
        self.active = active;
        self.sync()
    }

    /// Libera todas las teclas temporalmente (para grabar una nueva).
    pub fn suspend(&mut self) {
        self.suspended = true;
        self.sync();
    }

    pub fn resume(&mut self) -> Vec<String> {
        self.suspended = false;
        self.sync()
    }

    /// Desregistra todo y registra lo que toca según el estado.
    fn sync(&mut self) -> Vec<String> {
        for h in self.registered.drain(..) {
            let _ = self.manager.unregister(h);
        }
        if self.suspended {
            return Vec::new();
        }
        let mut wanted: Vec<HotKey> = self.toggle.into_iter().collect();
        if self.active {
            wanted.extend(self.slots.iter().flatten().copied());
        }
        let mut errors = Vec::new();
        for h in wanted {
            if self.registered.iter().any(|r| r.id() == h.id()) {
                errors.push(format!("'{}' está repetida", h.into_string()));
                continue;
            }
            match self.manager.register(h) {
                Ok(()) => self.registered.push(h),
                Err(e) => errors.push(format!("No se pudo registrar '{}': {e}", h.into_string())),
            }
        }
        errors
    }

    /// Recoge los eventos pendientes (solo pulsaciones, no liberaciones).
    pub fn drain(&self) -> Vec<KeyEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = GlobalHotKeyEvent::receiver().try_recv() {
            if ev.state() != HotKeyState::Pressed || self.suspended {
                continue;
            }
            if self.toggle.is_some_and(|t| t.id() == ev.id()) {
                out.push(KeyEvent::Toggle);
            } else if self.active {
                if let Some(i) = self.slots.iter().position(|h| h.is_some_and(|h| h.id() == ev.id())) {
                    out.push(KeyEvent::Button(i));
                }
            }
        }
        out
    }
}

/// Convierte una pulsación de GPUI en el formato de texto que entiende
/// `global-hotkey` (y nuestro parser de atajos), p. ej. "Ctrl+Shift+F5".
/// Devuelve `None` si solo se pulsó un modificador.
///
/// Con `physical = true` (teclas globales) los símbolos que dependen de la
/// distribución del teclado (º, ñ, ç, ¡, ´…) se traducen a la tecla física
/// que entiende `global-hotkey`. Con `false` (atajos que se envían con enigo)
/// se deja el carácter tal cual.
pub fn keystroke_to_string(ks: &gpui::Keystroke, physical: bool) -> Option<String> {
    let key = ks.key.to_lowercase();
    let main = match key.as_str() {
        "" | "control" | "shift" | "alt" | "platform" | "function" | "cmd" | "super" | "win" => {
            return None;
        }
        k if k.len() >= 2 && k.starts_with('f') && k[1..].parse::<u8>().is_ok() => k.to_uppercase(),
        "space" => "Space".into(),
        "enter" => "Enter".into(),
        "tab" => "Tab".into(),
        "escape" => "Escape".into(),
        "backspace" => "Backspace".into(),
        "delete" => "Delete".into(),
        "insert" => "Insert".into(),
        "home" => "Home".into(),
        "end" => "End".into(),
        "pageup" => "PageUp".into(),
        "pagedown" => "PageDown".into(),
        "up" => "Up".into(),
        "down" => "Down".into(),
        "left" => "Left".into(),
        "right" => "Right".into(),
        k if k.len() == 1 && k.as_bytes()[0].is_ascii_alphanumeric() => k.to_uppercase(),
        k if physical && k.chars().count() == 1 => physical_key_name(k.chars().next()?)?,
        k if k.chars().count() == 1 => k.to_string(),
        k => k.to_string(),
    };
    let m = &ks.modifiers;
    let mut parts = Vec::new();
    if m.control {
        parts.push("Ctrl");
    }
    if m.alt {
        parts.push("Alt");
    }
    if m.shift {
        parts.push("Shift");
    }
    if m.platform {
        parts.push("Super");
    }
    let mut s = parts.join("+");
    if !s.is_empty() {
        s.push('+');
    }
    s.push_str(&main);
    Some(s)
}

/// Traduce un símbolo a la tecla física (nombre de `global-hotkey`).
#[cfg(windows)]
fn physical_key_name(ch: char) -> Option<String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    let mut buf = [0u16; 2];
    let units = ch.encode_utf16(&mut buf);
    if units.len() != 1 {
        return None;
    }
    // Código de tecla virtual para ese carácter en la distribución actual.
    let res = unsafe { VkKeyScanW(units[0]) };
    if res == -1 {
        return None;
    }
    let vk = (res as u16) & 0xff;
    // Inverso de la tabla que usa global-hotkey en Windows.
    let name = match vk {
        v if v == VK_OEM_PLUS => "Equal",
        v if v == VK_OEM_COMMA => "Comma",
        v if v == VK_OEM_MINUS => "Minus",
        v if v == VK_OEM_PERIOD => "Period",
        v if v == VK_OEM_1 => "Semicolon",
        v if v == VK_OEM_2 => "Slash",
        v if v == VK_OEM_3 => "Backquote",
        v if v == VK_OEM_4 => "BracketLeft",
        v if v == VK_OEM_5 => "Backslash",
        v if v == VK_OEM_6 => "BracketRight",
        v if v == VK_OEM_7 => "Quote",
        v if v == VK_OEM_102 => "IntlBackslash",
        v if (0x30..=0x39).contains(&v) || (0x41..=0x5A).contains(&v) => {
            return Some((v as u8 as char).to_string());
        }
        _ => return None,
    };
    Some(name.to_string())
}

/// En otros sistemas se asume la posición del teclado US.
#[cfg(not(windows))]
fn physical_key_name(ch: char) -> Option<String> {
    let name = match ch {
        '`' => "Backquote",
        '-' => "Minus",
        '=' => "Equal",
        '[' => "BracketLeft",
        ']' => "BracketRight",
        '\\' => "Backslash",
        ';' => "Semicolon",
        '\'' => "Quote",
        ',' => "Comma",
        '.' => "Period",
        '/' => "Slash",
        _ => return None,
    };
    Some(name.to_string())
}

/// Nombre legible de una tecla guardada (p. ej. "Backslash" → "º" en un
/// teclado español), para mostrarlo en la interfaz.
pub fn display_name(spec: &str) -> String {
    spec.split('+')
        .map(|part| physical_to_char(part).unwrap_or_else(|| part.to_string()))
        .collect::<Vec<_>>()
        .join("+")
}

#[cfg(windows)]
fn physical_to_char(part: &str) -> Option<String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    let vk = match part {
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
    };
    // MAPVK_VK_TO_CHAR = 2; el bit alto marca teclas muertas (´, `).
    let c = unsafe { MapVirtualKeyW(vk as u32, 2) } & 0x7fff_ffff;
    char::from_u32(c).filter(|c| !c.is_control()).map(|c| c.to_string())
}

#[cfg(not(windows))]
fn physical_to_char(_part: &str) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorded_combos_are_valid_hotkeys() {
        let ks = gpui::Keystroke::parse("ctrl-shift-f5").ok().unwrap();
        assert_eq!(keystroke_to_string(&ks, true).unwrap(), "Ctrl+Shift+F5");
        for spec in ["alt-a", "alt-1", "alt-space", "alt-pageup", "alt-left", "alt-f12", "alt-enter"] {
            let ks = gpui::Keystroke::parse(spec).ok().unwrap();
            parse(&keystroke_to_string(&ks, true).unwrap()).unwrap();
        }
    }
}
