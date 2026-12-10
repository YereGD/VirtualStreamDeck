//! Captura global de teclas con `global-hotkey`.
//!
//! Reglas:
//! - La tecla de activación está siempre registrada (salvo mientras se graba
//!   una tecla nueva en el editor, ver [`Hotkeys::suspend`]).
//! - Las teclas de los slots solo se registran con la captura activa, así que
//!   con ella desactivada llegan con normalidad a las demás aplicaciones.
//!
//! - F12 sola no se puede registrar si Windows la reserva para el depurador:
//!   entonces se captura con [`F12Hook`].
//!
//! Todas las operaciones devuelven una lista de errores legibles en lugar de
//! fallar, para que la app siga funcionando aunque una tecla esté ocupada.

use super::f12_hook::F12Hook;
use anyhow::{Result, anyhow};
use global_hotkey::hotkey::{Code, HotKey};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};

/// Pulsación global ya interpretada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyEvent {
    /// Se pulsó la tecla de activación.
    Toggle,
    /// Se pulsó la tecla del slot con este índice.
    Slot(usize),
}

pub struct Hotkeys {
    manager: GlobalHotKeyManager,
    /// Tecla de activación configurada.
    toggle: Option<HotKey>,
    /// Tecla de cada slot (`None` = sin tecla o inválida).
    slots: Vec<Option<HotKey>>,
    /// Lo que está registrado ahora mismo en el sistema.
    registered: Vec<HotKey>,
    /// F12 sola, capturada con el gancho porque no se pudo registrar.
    hooked: Option<HotKey>,
    f12_hook: Option<F12Hook>,
    /// Captura activa: las teclas de los slots están registradas.
    active: bool,
    /// Grabando una tecla: no hay nada registrado.
    suspended: bool,
}

/// Interpreta una combinación de texto ("Ctrl+Shift+F12").
pub fn parse(spec: &str) -> Result<HotKey> {
    spec.parse::<HotKey>().map_err(|e| anyhow!("combinación no válida '{spec}': {e}"))
}

impl Hotkeys {
    /// Debe crearse en el hilo principal (requisito de Windows y macOS).
    pub fn new() -> Result<Self> {
        Ok(Self {
            manager: GlobalHotKeyManager::new()?,
            toggle: None,
            slots: Vec::new(),
            registered: Vec::new(),
            hooked: None,
            f12_hook: None,
            active: false,
            suspended: false,
        })
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Cambia las teclas configuradas y las vuelve a registrar.
    pub fn configure(&mut self, toggle: &str, slots: &[String]) -> Vec<String> {
        let mut errors = Vec::new();

        self.toggle = parse(toggle).map_err(|e| errors.push(format!("Activación: {e}"))).ok();
        self.slots = slots
            .iter()
            .enumerate()
            .map(|(i, spec)| {
                if spec.trim().is_empty() {
                    return None;
                }
                parse(spec).map_err(|e| errors.push(format!("Slot {}: {e}", i + 1))).ok()
            })
            .collect();

        errors.extend(self.sync());
        errors
    }

    /// Activa o desactiva la captura de las teclas de los slots.
    pub fn set_active(&mut self, active: bool) -> Vec<String> {
        self.active = active;
        self.sync()
    }

    /// Libera todas las teclas temporalmente (para grabar una nueva).
    pub fn suspend(&mut self) {
        self.suspended = true;
        self.sync();
    }

    /// Deshace [`Hotkeys::suspend`].
    pub fn resume(&mut self) -> Vec<String> {
        self.suspended = false;
        self.sync()
    }

    /// Recoge las pulsaciones pendientes (ignora las liberaciones).
    pub fn drain(&self) -> Vec<HotkeyEvent> {
        let mut ids = Vec::new();
        while let Ok(ev) = GlobalHotKeyEvent::receiver().try_recv() {
            if ev.state() == HotKeyState::Pressed {
                ids.push(ev.id());
            }
        }
        if let (Some(hook), Some(f12)) = (&self.f12_hook, self.hooked) {
            ids.extend(std::iter::repeat_n(f12.id(), hook.take_presses()));
        }
        if self.suspended {
            return Vec::new();
        }
        ids.into_iter().filter_map(|id| self.event_for(id)).collect()
    }

    /// Qué significa la pulsación de la tecla con este id.
    fn event_for(&self, id: u32) -> Option<HotkeyEvent> {
        if self.toggle.is_some_and(|t| t.id() == id) {
            return Some(HotkeyEvent::Toggle);
        }
        if !self.active {
            return None;
        }
        let slot = self.slots.iter().position(|h| h.is_some_and(|h| h.id() == id))?;
        Some(HotkeyEvent::Slot(slot))
    }

    /// Desregistra todo y registra lo que corresponde al estado actual.
    fn sync(&mut self) -> Vec<String> {
        for hotkey in self.registered.drain(..) {
            let _ = self.manager.unregister(hotkey);
        }
        // El gancho sigue instalado hasta saber si aún hace falta.
        self.hooked = None;
        if self.suspended {
            self.f12_hook = None;
            return Vec::new();
        }

        let mut wanted: Vec<HotKey> = self.toggle.into_iter().collect();
        if self.active {
            wanted.extend(self.slots.iter().flatten().copied());
        }

        let mut errors = Vec::new();
        for hotkey in wanted {
            if self.registered.iter().chain(&self.hooked).any(|r| r.id() == hotkey.id()) {
                errors.push(format!("'{}' está repetida", hotkey.into_string()));
                continue;
            }
            match self.manager.register(hotkey) {
                Ok(()) => self.registered.push(hotkey),
                Err(_) if is_bare_f12(hotkey) && self.ensure_f12_hook() => {
                    self.hooked = Some(hotkey);
                }
                Err(e) => {
                    errors.push(format!("No se pudo registrar '{}': {e}", hotkey.into_string()))
                }
            }
        }
        if self.hooked.is_none() {
            self.f12_hook = None;
        }
        errors
    }

    /// Instala el gancho de F12 si no lo está. `false` si no se puede.
    fn ensure_f12_hook(&mut self) -> bool {
        if self.f12_hook.is_none() {
            self.f12_hook = F12Hook::start();
        }
        self.f12_hook.is_some()
    }
}

/// F12 sin modificadores: la que Windows reserva para el depurador.
fn is_bare_f12(hotkey: HotKey) -> bool {
    hotkey.id() == HotKey::new(None, Code::F12).id()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_f12_uses_the_hook() {
        assert!(is_bare_f12(parse("F12").unwrap()));
        assert!(!is_bare_f12(parse("Ctrl+F12").unwrap()));
        assert!(!is_bare_f12(parse("F11").unwrap()));
    }
}
