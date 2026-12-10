//! Captura global de teclas con `global-hotkey`.
//!
//! Reglas:
//! - La tecla de activación está siempre registrada (salvo mientras se graba
//!   una tecla nueva en el editor, ver [`Hotkeys::suspend`]).
//! - Las teclas de los slots solo se registran con la captura activa, así que
//!   con ella desactivada llegan con normalidad a las demás aplicaciones.
//!
//! Todas las operaciones devuelven una lista de errores legibles en lugar de
//! fallar, para que la app siga funcionando aunque una tecla esté ocupada.

use anyhow::{Result, anyhow};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};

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
        let mut events = Vec::new();
        while let Ok(ev) = GlobalHotKeyEvent::receiver().try_recv() {
            if ev.state() != HotKeyState::Pressed || self.suspended {
                continue;
            }
            if self.toggle.is_some_and(|t| t.id() == ev.id()) {
                events.push(HotkeyEvent::Toggle);
            } else if self.active
                && let Some(i) =
                    self.slots.iter().position(|h| h.is_some_and(|h| h.id() == ev.id()))
            {
                events.push(HotkeyEvent::Slot(i));
            }
        }
        events
    }

    /// Desregistra todo y registra lo que corresponde al estado actual.
    fn sync(&mut self) -> Vec<String> {
        for hotkey in self.registered.drain(..) {
            let _ = self.manager.unregister(hotkey);
        }
        if self.suspended {
            return Vec::new();
        }

        let mut wanted: Vec<HotKey> = self.toggle.into_iter().collect();
        if self.active {
            wanted.extend(self.slots.iter().flatten().copied());
        }

        let mut errors = Vec::new();
        for hotkey in wanted {
            if self.registered.iter().any(|r| r.id() == hotkey.id()) {
                errors.push(format!("'{}' está repetida", hotkey.into_string()));
                continue;
            }
            match self.manager.register(hotkey) {
                Ok(()) => self.registered.push(hotkey),
                Err(e) => {
                    errors.push(format!("No se pudo registrar '{}': {e}", hotkey.into_string()))
                }
            }
        }
        errors
    }
}
