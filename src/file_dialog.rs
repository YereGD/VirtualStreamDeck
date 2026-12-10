//! Diálogo para elegir un archivo, carpeta o programa desde el editor.
//!
//! En Windows es el diálogo "Abrir" del sistema (`IFileOpenDialog`) con
//! filtros por tipo y **sin** cambiar los accesos directos por su destino (lo
//! que hace el diálogo de GPUI): así *Abrir* guarda el `.lnk` tal cual, con sus
//! argumentos, y en *Programa* se sustituye por el programa y los argumentos a
//! los que apunta (un `.lnk` no se puede lanzar como programa).
//! Fuera de Windows se usa el diálogo de GPUI, sin filtros.

use gpui::{App, Task};

/// Qué se quiere elegir.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PathKind {
    /// Cualquier archivo (acción Abrir).
    File,
    /// Una carpeta (acción Abrir).
    Folder,
    /// Un programa: .exe, .bat, .cmd o un acceso directo a uno.
    Program,
    /// Un archivo de sonido o vídeo (acción Audio).
    Audio,
}

/// Lo elegido. `args` solo viene de un acceso directo elegido como programa.
pub struct Picked {
    pub path: String,
    pub args: Option<String>,
}

/// Si la ruta es un acceso directo de Windows.
pub fn is_shortcut(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".lnk")
}

/// Abre el diálogo (empezando en la carpeta de `current`, si es una ruta que
/// existe) y devuelve lo elegido, o `None` si se cancela.
#[cfg(windows)]
pub fn pick(kind: PathKind, current: &str, cx: &App) -> Task<Option<Picked>> {
    let owner = imp::foreground_window();
    let start = imp::start_folder(current);
    cx.background_executor().spawn(async move {
        // Hilo propio: el diálogo necesita un apartamento COM de un solo hilo.
        std::thread::spawn(move || imp::pick(kind, start.as_deref(), owner)).join().ok().flatten()
    })
}

#[cfg(not(windows))]
pub fn pick(kind: PathKind, _current: &str, cx: &App) -> Task<Option<Picked>> {
    let paths = cx.prompt_for_paths(gpui::PathPromptOptions {
        files: kind != PathKind::Folder,
        directories: kind == PathKind::Folder,
        multiple: false,
        prompt: None,
    });
    cx.background_executor().spawn(async move {
        let path = paths.await.ok()?.ok()??.into_iter().next()?;
        Some(Picked { path: path.display().to_string(), args: None })
    })
}

#[cfg(windows)]
mod imp {
    use super::{PathKind, Picked, is_shortcut};
    use std::path::{Path, PathBuf};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree, CoUninitialize, IPersistFile, STGM_READ,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FOS_FORCEFILESYSTEM, FOS_NODEREFERENCELINKS, FOS_PICKFOLDERS, FileOpenDialog,
        IFileOpenDialog, IShellItem, IShellLinkW, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
        ShellLink,
    };
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    use windows::core::{HSTRING, Interface, Result, w};

    /// La ventana en primer plano (la de la app, que acaba de recibir el clic):
    /// el diálogo se abre encima de ella y la bloquea mientras está abierto.
    pub fn foreground_window() -> isize {
        unsafe { GetForegroundWindow() }.0 as isize
    }

    /// Carpeta en la que empieza el diálogo: la de la ruta que ya hay escrita.
    pub fn start_folder(current: &str) -> Option<PathBuf> {
        let path = Path::new(current.trim().trim_matches('"'));
        if !path.is_absolute() {
            return None;
        }
        if path.is_dir() {
            return Some(path.to_path_buf());
        }
        path.parent().filter(|parent| parent.is_dir()).map(Path::to_path_buf)
    }

    pub fn pick(kind: PathKind, start: Option<&Path>, owner: isize) -> Option<Picked> {
        unsafe {
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let picked = show(kind, start, HWND(owner as _)).ok().flatten();
            if com.is_ok() {
                CoUninitialize();
            }
            picked
        }
    }

    unsafe fn show(kind: PathKind, start: Option<&Path>, owner: HWND) -> Result<Option<Picked>> {
        unsafe {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let all_files =
                COMDLG_FILTERSPEC { pszName: w!("Todos los archivos"), pszSpec: w!("*.*") };
            let mut options = dialog.GetOptions()? | FOS_FORCEFILESYSTEM;
            let (title, filters) = match kind {
                PathKind::File => {
                    options |= FOS_NODEREFERENCELINKS;
                    ("Elegir archivo", vec![])
                }
                PathKind::Folder => {
                    options |= FOS_PICKFOLDERS;
                    ("Elegir carpeta", vec![])
                }
                PathKind::Program => {
                    options |= FOS_NODEREFERENCELINKS;
                    let programs = COMDLG_FILTERSPEC {
                        pszName: w!("Programas y accesos directos"),
                        pszSpec: w!("*.exe;*.lnk;*.bat;*.cmd;*.com"),
                    };
                    ("Elegir programa", vec![programs, all_files])
                }
                PathKind::Audio => {
                    let audio = COMDLG_FILTERSPEC {
                        pszName: w!("Audio y vídeo"),
                        pszSpec: w!("*.mp3;*.wav;*.ogg;*.flac;*.m4a;*.mp4"),
                    };
                    ("Elegir sonido", vec![audio, all_files])
                }
            };
            dialog.SetOptions(options)?;
            dialog.SetTitle(&HSTRING::from(title))?;
            if !filters.is_empty() {
                dialog.SetFileTypes(&filters)?;
            }
            if let Some(folder) = start
                && let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(
                    &HSTRING::from(folder.as_os_str()),
                    None,
                )
            {
                let _ = dialog.SetFolder(&item);
            }

            let owner = (!owner.is_invalid()).then_some(owner);
            if dialog.Show(owner).is_err() {
                return Ok(None); // cancelado
            }
            let name = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = name.to_string();
            CoTaskMemFree(Some(name.0 as _));
            let Ok(path) = path else { return Ok(None) };

            if kind == PathKind::Program
                && is_shortcut(&path)
                && let Some(target) = resolve_shortcut(&path)
            {
                return Ok(Some(target));
            }
            Ok(Some(Picked { path, args: None }))
        }
    }

    /// Programa y argumentos a los que apunta un acceso directo. `None` si no
    /// apunta a un archivo (p. ej. accesos directos a apps de la Tienda).
    pub(super) fn resolve_shortcut(path: &str) -> Option<Picked> {
        unsafe {
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            link.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(path), STGM_READ).ok()?;
            let mut target = [0u16; 1024];
            link.GetPath(&mut target, std::ptr::null_mut(), 0).ok()?;
            let mut args = [0u16; 1024];
            link.GetArguments(&mut args).ok()?;
            let target = from_wide(&target);
            (!target.is_empty()).then(|| Picked { path: target, args: Some(from_wide(&args)) })
        }
    }

    fn from_wide(buffer: &[u16]) -> String {
        let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..len])
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows::Win32::UI::Shell::IShellLinkW;

        #[test]
        fn resolves_program_and_arguments_of_a_shortcut() {
            let dir = std::env::temp_dir().join("vsd-shortcut-test");
            std::fs::create_dir_all(&dir).unwrap();
            let lnk = dir.join("Bloc.lnk");
            let notepad = r"C:\Windows\System32\notepad.exe";
            unsafe {
                let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let link: IShellLinkW =
                    CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
                link.SetPath(&HSTRING::from(notepad)).unwrap();
                link.SetArguments(w!("/A \"mis notas.txt\"")).unwrap();
                let file: IPersistFile = link.cast().unwrap();
                file.Save(&HSTRING::from(lnk.as_os_str()), true).unwrap();

                let picked = resolve_shortcut(&lnk.to_string_lossy()).unwrap();
                assert!(picked.path.eq_ignore_ascii_case(notepad), "{}", picked.path);
                assert_eq!(picked.args.as_deref(), Some("/A \"mis notas.txt\""));
                assert!(resolve_shortcut(r"C:\no\existe.lnk").is_none());
                if com.is_ok() {
                    CoUninitialize();
                }
            }
            let _ = std::fs::remove_dir_all(dir);
        }

        #[test]
        fn starts_in_the_folder_of_the_current_path() {
            let windows = Some(PathBuf::from(r"C:\Windows"));
            assert_eq!(start_folder(r#""C:\Windows\notepad.exe""#), windows);
            assert_eq!(start_folder(r"C:\Windows"), windows);
            assert_eq!(start_folder("notepad"), None);
            assert_eq!(start_folder(""), None);
        }
    }
}
