//! Modelo de datos y persistencia.
//!
//! La configuración se guarda en TOML en la carpeta de configuración del
//! usuario (en Windows `%APPDATA%\virtual-streamdeck\config.toml`).
//! Este módulo no sabe nada de la interfaz ni del teclado: solo describe
//! qué hay configurado y cómo leerlo y guardarlo.

use anyhow::{Context as _, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Versión actual del formato del archivo (ver [`Config::migrate`]).
pub const CONFIG_VERSION: u32 = 2;

/// Número de slots con el que se empieza.
pub const DEFAULT_SLOTS: usize = 12;

/// Tecla de activación por defecto.
const DEFAULT_TOGGLE_HOTKEY: &str = "Ctrl+Shift+F12";

// ---------------------------------------------------------------------------
// Tipos
// ---------------------------------------------------------------------------

/// Configuración completa de la app.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Versión del formato, para migrar archivos antiguos.
    #[serde(default)]
    pub version: u32,
    /// Tecla que activa/desactiva la captura global (formato `global-hotkey`,
    /// p. ej. "Ctrl+Shift+F12" o "Backslash").
    pub toggle_hotkey: String,
    /// Si la captura arranca activa.
    #[serde(default)]
    pub start_active: bool,
    /// Si suena un aviso al activar o desactivar la captura cuando la ventana
    /// no está delante (en la bandeja, minimizada o detrás de otra app).
    #[serde(default = "default_true")]
    pub capture_sound: bool,
    /// Si la app arranca oculta en la bandeja del sistema.
    #[serde(default)]
    pub start_hidden: bool,
    /// Los slots, en el orden en que se muestran.
    pub buttons: Vec<Button>,
}

/// Un slot del StreamDeck.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Button {
    /// Nombre visible. Vacío = "Slot N".
    pub label: String,
    /// Tecla o combinación que lo dispara (p. ej. "F1", "Ctrl+Alt+1").
    /// Vacío = solo se activa con clic.
    #[serde(default)]
    pub hotkey: String,
    /// Color de fondo, "#rrggbb". Sin color = el del tema.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Qué hace al pulsarlo.
    #[serde(default)]
    pub action: Action,
}

/// Acción que ejecuta un slot.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    /// No hace nada.
    #[default]
    None,
    /// Abre una URL, archivo, carpeta o protocolo con la app por defecto.
    Open { target: String },
    /// Lanza un programa con argumentos.
    Command {
        program: String,
        #[serde(default)]
        args: Vec<String>,
    },
    /// Ejecuta un comando de consola (cmd o PowerShell en Windows, sh en el resto).
    Shell {
        command: String,
        #[serde(default)]
        powershell: bool,
    },
    /// Pulsa una tecla multimedia del sistema.
    Media { key: MediaKey },
    /// Pulsa un atajo de teclado, p. ej. "Ctrl+Shift+M".
    Shortcut { keys: String },
    /// Escribe un texto.
    Text { text: String },
    /// Reproduce un archivo de audio (o el audio de un vídeo).
    PlayAudio { source: String },
    /// Corta todos los sonidos que estén sonando.
    StopAudio,
}

/// Teclas multimedia disponibles.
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

// ---------------------------------------------------------------------------
// Button
// ---------------------------------------------------------------------------

impl Button {
    /// Slot sin nombre, sin tecla y sin acción.
    pub fn empty() -> Self {
        Self { label: String::new(), hotkey: String::new(), color: None, action: Action::None }
    }

    /// El color del slot como `0xrrggbb`, si tiene uno válido.
    pub fn color_rgb(&self) -> Option<u32> {
        parse_color(self.color.as_deref()?)
    }

    /// Nombre a mostrar del slot que ocupa la posición `index`.
    pub fn name(&self, index: usize) -> String {
        if self.label.trim().is_empty() {
            format!("Slot {}", index + 1)
        } else {
            self.label.clone()
        }
    }
}

/// "#rrggbb" (o "rrggbb") → `0xrrggbb`.
pub fn parse_color(text: &str) -> Option<u32> {
    let hex = text.trim().trim_start_matches('#');
    (hex.len() == 6).then(|| u32::from_str_radix(hex, 16).ok()).flatten()
}

/// `0xrrggbb` → "#rrggbb".
pub fn format_color(rgb: u32) -> String {
    format!("#{:06x}", rgb & 0xff_ffff)
}

/// Dónde queda el slot que estaba en `index` tras [`Config::move_button`]`(from, to)`.
pub fn moved_index(index: usize, from: usize, to: usize) -> usize {
    if index == from {
        to
    } else if from < index && index <= to {
        index - 1
    } else if to <= index && index < from {
        index + 1
    } else {
        index
    }
}

// ---------------------------------------------------------------------------
// Config: valores por defecto, carga, migración y guardado
// ---------------------------------------------------------------------------

fn default_true() -> bool {
    true
}

impl Default for Config {
    /// 12 slots en F1..F12: los 6 primeros controlan la música, el 7 abre
    /// Spotify y el 8 la carpeta personal.
    fn default() -> Self {
        let mut buttons: Vec<Button> = (1..=DEFAULT_SLOTS)
            .map(|n| Button { hotkey: format!("F{n}"), ..Button::empty() })
            .collect();

        let media = [
            MediaKey::Previous,
            MediaKey::PlayPause,
            MediaKey::Next,
            MediaKey::Mute,
            MediaKey::VolumeDown,
            MediaKey::VolumeUp,
        ];
        for (button, key) in buttons.iter_mut().zip(media) {
            button.action = Action::Media { key };
        }
        buttons[6].action = Action::Open { target: "spotify:".into() };
        buttons[7].action = Action::Open {
            target: dirs::home_dir().map(|p| p.display().to_string()).unwrap_or_default(),
        };

        Self {
            version: CONFIG_VERSION,
            toggle_hotkey: DEFAULT_TOGGLE_HOTKEY.into(),
            start_active: false,
            capture_sound: true,
            start_hidden: false,
            buttons,
        }
    }
}

impl Config {
    /// Ruta del archivo de configuración.
    pub fn path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("virtual-streamdeck")
            .join("config.toml")
    }

    /// Carga la configuración. Si no existe, crea y guarda la de por defecto.
    pub fn load_or_create() -> Result<Self> {
        let path = Self::path();
        if !path.exists() {
            let config = Self::default();
            config.save()?;
            return Ok(config);
        }

        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("no se pudo leer {}", path.display()))?;
        let mut config: Config = toml::from_str(&text)
            .with_context(|| format!("config inválida en {}", path.display()))?;

        if config.migrate(&text) {
            config.save()?;
        }
        Ok(config)
    }

    /// Guarda la configuración en disco.
    pub fn save(&self) -> Result<()> {
        let path = Self::path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(&path, toml::to_string_pretty(self)?)?;
        Ok(())
    }

    /// Las teclas de todos los slots, en orden.
    pub fn slot_hotkeys(&self) -> Vec<String> {
        self.buttons.iter().map(|b| b.hotkey.clone()).collect()
    }

    /// Mueve el slot `from` a la posición `to`; los de en medio se corren un
    /// puesto. Se lleva su tecla, así que cada tecla sigue haciendo lo mismo.
    /// Devuelve si se movió algo.
    pub fn move_button(&mut self, from: usize, to: usize) -> bool {
        let count = self.buttons.len();
        if from == to || from >= count || to >= count {
            return false;
        }
        let button = self.buttons.remove(from);
        self.buttons.insert(to, button);
        true
    }

    /// Adapta archivos de versiones anteriores. `raw` es el texto original,
    /// necesario para saber qué campos faltaban. Devuelve si hubo cambios.
    fn migrate(&mut self, raw: &str) -> bool {
        let mut changed = false;

        if self.buttons.is_empty() {
            self.buttons.resize_with(DEFAULT_SLOTS, Button::empty);
            changed = true;
        }

        // v0: los botones no tenían `hotkey`; eran siempre F1..F12.
        let has_slot_hotkeys = raw.lines().any(|l| l.trim_start().starts_with("hotkey"));
        if !has_slot_hotkeys {
            for (i, button) in self.buttons.iter_mut().enumerate().take(12) {
                button.hotkey = format!("F{}", i + 1);
            }
            changed = true;
        }

        // v1 → v2: los slots se llaman "Slot N" por defecto, y se recuperan
        // las teclas F1..F12 que una versión anterior dejó vacías.
        if self.version < 2 {
            for button in &mut self.buttons {
                button.label.clear();
            }
            for i in 0..self.buttons.len().min(12) {
                let key = format!("F{}", i + 1);
                let in_use = self.buttons.iter().any(|b| b.hotkey.eq_ignore_ascii_case(&key));
                if self.buttons[i].hotkey.is_empty() && !in_use {
                    self.buttons[i].hotkey = key;
                }
            }
            self.version = CONFIG_VERSION;
            changed = true;
        }

        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_v1_config() {
        let raw = r#"
            toggle_hotkey = "Ctrl+Shift+F12"
            [[buttons]]
            label = "Anterior"
            [buttons.action]
            type = "media"
            key = "previous"
        "#;
        let mut config: Config = toml::from_str(raw).unwrap();
        assert!(config.migrate(raw));
        assert_eq!(config.version, CONFIG_VERSION);
        assert_eq!(config.buttons[0].hotkey, "F1");
        assert_eq!(config.buttons[0].name(0), "Slot 1");
        // Las configs de antes del aviso de la captura lo traen activado.
        assert!(config.capture_sound);
    }

    #[test]
    fn slot_colors() {
        assert_eq!(parse_color("#2563EB"), Some(0x2563eb));
        assert_eq!(parse_color("2563eb"), Some(0x2563eb));
        assert_eq!(parse_color("#fff"), None);
        assert_eq!(parse_color("#zzzzzz"), None);
        assert_eq!(format_color(0x0891b2), "#0891b2");

        let mut config = Config::default();
        config.buttons[0].color = Some("#dc2626".into());
        let text = toml::to_string_pretty(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(back.buttons[0].color_rgb(), Some(0xdc2626));
        assert_eq!(back.buttons[1].color, None);
    }

    #[test]
    fn audio_actions_roundtrip() {
        let mut config = Config::default();
        config.buttons[0].action = Action::PlayAudio { source: r"C:\sonidos\a.mp3".into() };
        config.buttons[1].action = Action::StopAudio;
        let text = toml::to_string_pretty(&config).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert!(
            matches!(&back.buttons[0].action, Action::PlayAudio { source } if source.ends_with("a.mp3"))
        );
        assert!(matches!(back.buttons[1].action, Action::StopAudio));
    }

    #[test]
    fn default_config_roundtrips() {
        let config = Config::default();
        let text = toml::to_string_pretty(&config).unwrap();
        let mut back: Config = toml::from_str(&text).unwrap();
        assert!(!back.migrate(&text));
        assert_eq!(back.buttons.len(), DEFAULT_SLOTS);
    }

    #[test]
    fn moving_a_slot_keeps_its_key_and_shifts_the_rest() {
        let keys = |config: &Config| config.slot_hotkeys().join(" ");
        let mut config = Config::default();
        config.buttons.truncate(5);

        assert!(config.move_button(1, 3));
        assert_eq!(keys(&config), "F1 F3 F4 F2 F5");
        assert!(config.move_button(4, 0));
        assert_eq!(keys(&config), "F5 F1 F3 F4 F2");
        assert!(!config.move_button(2, 2));
        assert!(!config.move_button(0, 5));
        assert_eq!(keys(&config), "F5 F1 F3 F4 F2");
    }

    #[test]
    fn moved_index_follows_every_slot() {
        for from in 0..5 {
            for to in 0..5 {
                let mut config = Config::default();
                config.buttons.truncate(5);
                let before = config.slot_hotkeys();
                config.move_button(from, to);
                let after = config.slot_hotkeys();
                for (index, key) in before.iter().enumerate() {
                    assert_eq!(&after[moved_index(index, from, to)], key, "{from}→{to}, {index}");
                }
            }
        }
    }
}
