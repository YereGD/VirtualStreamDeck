//! Ejecución de las acciones de los botones.

use crate::config::{Action, MediaKey};
use anyhow::{Result, anyhow, bail};
use enigo::{Direction, Enigo, Key, Keyboard, Settings};
use std::process::Command;

pub fn run(action: &Action) -> Result<()> {
    match action {
        Action::None => Ok(()),
        Action::Command { program, args } => {
            Command::new(program).args(args).spawn()?;
            Ok(())
        }
        Action::Open { target } => {
            open::that_detached(target)?;
            Ok(())
        }
        Action::Media { key } => {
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
        Action::Shortcut { keys } => send_shortcut(keys),
        Action::Text { text } => {
            enigo()?.text(text)?;
            Ok(())
        }
        Action::Shell { command, powershell } => run_shell(command, *powershell),
    }
}

fn run_shell(command: &str, powershell: bool) -> Result<()> {
    let mut cmd = if powershell {
        let mut c = Command::new("powershell");
        c.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-Command", command]);
        c
    } else if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", command]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", command]);
        c
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.spawn()?;
    Ok(())
}

/// Divide una línea de argumentos por espacios respetando "comillas dobles".
/// No interpreta `\` como escape, para que funcionen rutas de Windows.
pub fn split_args(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut has = false;
    for ch in line.chars() {
        match ch {
            '"' => {
                quoted = !quoted;
                has = true;
            }
            c if c.is_whitespace() && !quoted => {
                if has {
                    out.push(std::mem::take(&mut cur));
                    has = false;
                }
            }
            c => {
                cur.push(c);
                has = true;
            }
        }
    }
    if has {
        out.push(cur);
    }
    out
}

/// Inverso de `split_args`.
pub fn join_args(args: &[String]) -> String {
    args.iter()
        .map(|a| if a.is_empty() || a.contains(char::is_whitespace) { format!("\"{a}\"") } else { a.clone() })
        .collect::<Vec<_>>()
        .join(" ")
}

fn enigo() -> Result<Enigo> {
    Enigo::new(&Settings::default()).map_err(|e| anyhow!("no se pudo simular teclado: {e}"))
}

/// Pulsa un atajo como "Ctrl+Shift+M": mantiene los modificadores,
/// pulsa la última tecla y suelta en orden inverso.
fn send_shortcut(spec: &str) -> Result<()> {
    let keys = spec
        .split('+')
        .map(|k| parse_key(k.trim()))
        .collect::<Result<Vec<_>>>()?;
    let Some((last, mods)) = keys.split_last() else { bail!("atajo vacío") };
    let mut e = enigo()?;
    for m in mods {
        e.key(*m, Direction::Press)?;
    }
    let res = e.key(*last, Direction::Click);
    for m in mods.iter().rev() {
        e.key(*m, Direction::Release)?;
    }
    res?;
    Ok(())
}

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
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        "insert" => Key::Insert,
        "up" | "arrowup" => Key::UpArrow,
        "down" | "arrowdown" => Key::DownArrow,
        "left" | "arrowleft" => Key::LeftArrow,
        "right" | "arrowright" => Key::RightArrow,
        "pause" => Key::Pause,
        "printscreen" => Key::PrintScr,
        "f1" => Key::F1, "f2" => Key::F2, "f3" => Key::F3, "f4" => Key::F4,
        "f5" => Key::F5, "f6" => Key::F6, "f7" => Key::F7, "f8" => Key::F8,
        "f9" => Key::F9, "f10" => Key::F10, "f11" => Key::F11, "f12" => Key::F12,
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
    fn args_roundtrip() {
        let a = split_args(r#"--x "C:\Program Files\a b" -v"#);
        assert_eq!(a, vec!["--x", r"C:\Program Files\a b", "-v"]);
        assert_eq!(split_args(&join_args(&a)), a);
    }

    #[test]
    fn shortcut_keys_parse() {
        for k in ["Ctrl", "Shift", "Alt", "Super", "F5", "M", "Up", "Space", "PageDown"] {
            parse_key(k).unwrap();
        }
    }
}
