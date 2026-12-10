//! Arrancar con Windows.
//!
//! Se usa la clave del usuario `HKCU\...\CurrentVersion\Run`, la misma que lee
//! "Aplicaciones de arranque" del Administrador de tareas. No se guarda nada en
//! la config: el registro es la única fuente de verdad, así la casilla refleja
//! también lo que el usuario cambie desde Windows.
//!
//! Si el usuario la desactiva desde el Administrador de tareas, Windows lo anota
//! aparte (`StartupApproved\Run`) sin borrar la entrada; se tiene en cuenta al
//! leer y se limpia al activar o desactivar desde la app.

/// Nombre de la entrada (es el que se ve en "Aplicaciones de arranque").
#[cfg_attr(not(windows), allow(dead_code))]
const VALUE_NAME: &str = "Virtual StreamDeck";

/// Comando que se guarda en el registro: la ruta del .exe entre comillas.
#[cfg_attr(not(windows), allow(dead_code))]
fn command_for(exe: &std::path::Path) -> String {
    format!("\"{}\"", exe.display())
}

/// ¿El comando guardado arranca este mismo .exe? (Windows no distingue mayúsculas.)
#[cfg_attr(not(windows), allow(dead_code))]
fn points_to(command: &str, exe: &std::path::Path) -> bool {
    command.trim().eq_ignore_ascii_case(&command_for(exe))
}

#[cfg(windows)]
mod imp {
    use super::{VALUE_NAME, command_for, points_to};
    use anyhow::{Context, Result, bail};
    use std::ffi::c_void;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW,
        RegGetValueW, RegSetKeyValueW,
    };

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const APPROVED_KEY: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    /// Lee un valor del registro de HKCU. `None` si no existe.
    fn read(key: &str, flags: u32) -> Option<Vec<u8>> {
        let (key, name) = (wide(key), wide(VALUE_NAME));
        let mut size = 0u32;
        // SAFETY: cadenas terminadas en 0; primero se pide solo el tamaño.
        let err = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                flags,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut size,
            )
        };
        if err != ERROR_SUCCESS {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        // SAFETY: `data` tiene `size` bytes.
        let err = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                flags,
                std::ptr::null_mut(),
                data.as_mut_ptr() as *mut c_void,
                &mut size,
            )
        };
        (err == ERROR_SUCCESS).then(|| {
            data.truncate(size as usize);
            data
        })
    }

    fn delete(key: &str) -> Result<()> {
        let (key, name) = (wide(key), wide(VALUE_NAME));
        // SAFETY: cadenas terminadas en 0.
        let err = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
        // Si no existía, ya está como se quería.
        if err == ERROR_FILE_NOT_FOUND { Ok(()) } else { check(err) }
    }

    fn check(err: WIN32_ERROR) -> Result<()> {
        if err == ERROR_SUCCESS {
            Ok(())
        } else {
            bail!("{}", std::io::Error::from_raw_os_error(err as i32))
        }
    }

    /// Comando guardado en `Run`, si hay.
    fn run_command() -> Option<String> {
        let bytes = read(RUN_KEY, RRF_RT_REG_SZ)?;
        let units: Vec<u16> =
            bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        let text = String::from_utf16_lossy(&units);
        Some(text.trim_end_matches('\0').to_string())
    }

    /// ¿Desactivada desde el Administrador de tareas? (primer byte impar = desactivada)
    fn disabled_by_windows() -> bool {
        read(APPROVED_KEY, RRF_RT_REG_BINARY)
            .and_then(|data| data.first().copied())
            .is_some_and(|flag| flag & 1 == 1)
    }

    /// ¿Esta copia de la app arranca con Windows?
    pub fn is_enabled() -> bool {
        let Ok(exe) = std::env::current_exe() else { return false };
        run_command().is_some_and(|cmd| points_to(&cmd, &exe)) && !disabled_by_windows()
    }

    pub fn set_enabled(on: bool) -> Result<()> {
        // La marca de "desactivada" del Administrador de tareas sobra en ambos casos.
        delete(APPROVED_KEY).context("no se pudo limpiar StartupApproved")?;
        if !on {
            return delete(RUN_KEY).context("no se pudo quitar del inicio");
        }
        let exe = std::env::current_exe().context("no se encontró la ruta del programa")?;
        let (key, name, value) = (wide(RUN_KEY), wide(VALUE_NAME), wide(&command_for(&exe)));
        // SAFETY: cadenas terminadas en 0; el tamaño incluye el 0 final, en bytes.
        let err = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                value.as_ptr() as *const c_void,
                (value.len() * 2) as u32,
            )
        };
        check(err).context("no se pudo añadir al inicio")
    }
}

#[cfg(not(windows))]
mod imp {
    use anyhow::{Result, bail};

    pub fn is_enabled() -> bool {
        false
    }

    pub fn set_enabled(_on: bool) -> Result<()> {
        bail!("arrancar con el sistema solo está disponible en Windows")
    }
}

pub use imp::{is_enabled, set_enabled};

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn command_matches_same_exe_ignoring_case() {
        let exe = Path::new(r"C:\Apps\virtual-streamdeck.exe");
        let cmd = command_for(exe);
        assert_eq!(cmd, r#""C:\Apps\virtual-streamdeck.exe""#);
        assert!(points_to(&cmd, exe));
        assert!(points_to(r#""c:\apps\VIRTUAL-STREAMDECK.EXE" "#, exe));
        assert!(!points_to(r#""D:\otra\virtual-streamdeck.exe""#, exe));
    }
}
