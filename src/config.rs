//! Configuración del StreamDeck: se guarda en TOML en el directorio de
//! configuración del usuario (p. ej. ~/.config/virtual-streamdeck/config.toml).

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Acción que ejecuta un botón.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    /// No hace nada (botón libre).
    None,
    /// Lanza un programa con argumentos.
    Command { program: String, #[serde(default)] args: Vec<String> },
    /// Abre una URL, archivo o carpeta con la aplicación por defecto.
    Open { target: String },
    /// Tecla multimedia del sistema (funciona con Spotify, YouTube, etc.).
    Media { key: MediaKey },
    /// Atajo de teclado, p. ej. "Ctrl+Shift+M" o "Alt+F4".
    Shortcut { keys: String },
    /// Escribe un texto.
    Text { text: String },
    /// Cualquier comando de consola (cmd o PowerShell en Windows, sh en Linux/macOS).
    Shell {
        command: String,
        #[serde(default)]
        powershell: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKey {
    PlayPause,
    Next,
    Previous,
    Stop,
    VolumeUp,
    VolumeDown,
    Mute,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Button {
    /// Nombre visible. Vacío = "Slot N".
    pub label: String,
    /// Tecla o combinación que dispara el botón (p. ej. "F1", "Ctrl+Alt+1").
    /// Vacío = el botón solo se activa con clic.
    #[serde(default)]
    pub hotkey: String,
    #[serde(default = "default_action")]
    pub action: Action,
}

fn default_action() -> Action {
    Action::None
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Versión del formato, para migrar configs antiguas.
    #[serde(default)]
    pub version: u32,
    /// Atajo que activa/desactiva la captura (formato de global-hotkey,
    /// p. ej. "Ctrl+Shift+F12", "ScrollLock", "Pause").
    pub toggle_hotkey: String,
    /// Si la captura arranca activa.
    #[serde(default)]
    pub start_active: bool,
    /// Si la app arranca oculta en la bandeja del sistema.
    #[serde(default)]
    pub start_hidden: bool,
    /// Slots (12 por defecto).
    pub buttons: Vec<Button>,
}

impl Default for Config {
    fn default() -> Self {
        let mut buttons: Vec<Button> = (1..=DEFAULT_SLOTS)
            .map(|n| Button { hotkey: format!("F{n}"), ..Button::empty() })
            .collect();
        let media = [
            ("Anterior", MediaKey::Previous),
            ("Play / Pausa", MediaKey::PlayPause),
            ("Siguiente", MediaKey::Next),
            ("Silenciar", MediaKey::Mute),
            ("Volumen -", MediaKey::VolumeDown),
            ("Volumen +", MediaKey::VolumeUp),
        ];
        for (i, (_, key)) in media.into_iter().enumerate() {
            buttons[i].action = Action::Media { key };
        }
        buttons[6].action = Action::Open { target: "spotify:".into() };
        buttons[7].action = Action::Open {
            target: dirs::home_dir().map(|p| p.display().to_string()).unwrap_or_default(),
        };
        Self { version: CONFIG_VERSION, toggle_hotkey: "Ctrl+Shift+F12".into(), start_active: false, start_hidden: false, buttons }
    }
}

pub const CONFIG_VERSION: u32 = 2;
/// Slots con los que se empieza.
pub const DEFAULT_SLOTS: usize = 12;

impl Button {
    pub fn empty() -> Self {
        Self { label: String::new(), hotkey: String::new(), action: Action::None }
    }

    /// Nombre a mostrar.
    pub fn name(&self, index: usize) -> String {
        if self.label.trim().is_empty() { format!("Slot {}", index + 1) } else { self.label.clone() }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("virtual-streamdeck")
            .join("config.toml")
    }

    /// Carga la configuración; si no existe, crea una por defecto.
    pub fn load_or_create() -> Result<Self> {
        let path = Self::path();
        if !path.exists() {
            let cfg = Self::default();
            cfg.save()?;
            return Ok(cfg);
        }
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("no se pudo leer {}", path.display()))?;
        let mut cfg: Config = toml::from_str(&text)
            .with_context(|| format!("config inválida en {}", path.display()))?;
        if cfg.buttons.is_empty() {
            cfg.buttons.resize_with(DEFAULT_SLOTS, Button::empty);
        }
        // Configs antiguas no tenían `hotkey`: se asume F1..F12.
        if !text.lines().any(|l| l.trim_start().starts_with("hotkey")) {
            for (i, b) in cfg.buttons.iter_mut().enumerate().take(12) {
                b.hotkey = format!("F{}", i + 1);
            }
        }
        // v2: los slots se llaman "Slot N" por defecto.
        if cfg.version < 2 {
            for b in &mut cfg.buttons {
                b.label.clear();
            }
            // Una versión anterior perdía las teclas F1..F12: se recuperan
            // las que estén libres.
            for i in 0..cfg.buttons.len().min(12) {
                let key = format!("F{}", i + 1);
                let used = cfg.buttons.iter().any(|b| b.hotkey.eq_ignore_ascii_case(&key));
                if cfg.buttons[i].hotkey.is_empty() && !used {
                    cfg.buttons[i].hotkey = key;
                }
            }
            cfg.version = CONFIG_VERSION;
            cfg.save()?;
        }
        Ok(cfg)
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&path, toml::to_string_pretty(self)?)?;
        Ok(())
    }
}
