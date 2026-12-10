//! Acciones que lanzan procesos: abrir, programa y comando de consola.

use anyhow::Result;
use std::process::Command;

/// Abre una URL, archivo, carpeta o protocolo con la app por defecto.
pub fn open(target: &str) -> Result<()> {
    open::that_detached(target)?;
    Ok(())
}

/// Lanza un programa con sus argumentos.
pub fn spawn_program(program: &str, args: &[String]) -> Result<()> {
    Command::new(program).args(args).spawn()?;
    Ok(())
}

/// Ejecuta un comando de consola sin mostrar ventana.
pub fn spawn_shell(command: &str, powershell: bool) -> Result<()> {
    let mut cmd = shell_command(command, powershell);
    hide_console_window(&mut cmd);
    cmd.spawn()?;
    Ok(())
}

fn shell_command(command: &str, powershell: bool) -> Command {
    let (program, args): (&str, &[&str]) = if powershell {
        (
            "powershell",
            &["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-Command"],
        )
    } else if cfg!(windows) {
        ("cmd", &["/C"])
    } else {
        ("sh", &["-c"])
    };
    let mut cmd = Command::new(program);
    cmd.args(args).arg(command);
    cmd
}

#[cfg(windows)]
fn hide_console_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console_window(_cmd: &mut Command) {}

/// Divide una línea de argumentos por espacios respetando "comillas dobles".
/// No interpreta `\` como escape, para que funcionen las rutas de Windows.
pub fn split_args(line: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut has_arg = false; // distingue "" (argumento vacío) de nada

    for ch in line.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                has_arg = true;
            }
            c if c.is_whitespace() && !in_quotes => {
                if has_arg {
                    args.push(std::mem::take(&mut current));
                    has_arg = false;
                }
            }
            c => {
                current.push(c);
                has_arg = true;
            }
        }
    }
    if has_arg {
        args.push(current);
    }
    args
}

/// Inverso de [`split_args`]: entrecomilla los argumentos con espacios.
pub fn join_args(args: &[String]) -> String {
    args.iter()
        .map(|a| {
            if a.is_empty() || a.contains(char::is_whitespace) {
                format!("\"{a}\"")
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_roundtrip() {
        let args = split_args(r#"--x "C:\Program Files\a b" -v"#);
        assert_eq!(args, vec!["--x", r"C:\Program Files\a b", "-v"]);
        assert_eq!(split_args(&join_args(&args)), args);
    }
}
