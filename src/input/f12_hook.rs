//! Respaldo para la tecla F12.
//!
//! Con un depurador instalado (p. ej. el de Visual Studio, `vsjitdebugger`)
//! Windows reserva F12 sola para "parar en el depurador" y `RegisterHotKey`
//! falla con "already registered", sea cual sea la app. En ese caso
//! [`Hotkeys`](super::Hotkeys) usa este gancho de teclado de bajo nivel
//! (`WH_KEYBOARD_LL`, lo mismo que AutoHotkey): ve F12 antes que las demás
//! aplicaciones y se la "come", igual que una tecla registrada.
//!
//! Solo está instalado mientras hace falta (captura activa y algún slot con
//! F12): al soltar el [`F12Hook`] se quita.

/// Gancho de teclado que cuenta las pulsaciones de F12 sin modificadores.
pub struct F12Hook {
    #[cfg(windows)]
    inner: imp::Hook,
}

impl F12Hook {
    /// Instala el gancho. `None` si no se puede (o fuera de Windows).
    pub fn start() -> Option<Self> {
        #[cfg(windows)]
        return imp::Hook::start().map(|inner| Self { inner });
        #[cfg(not(windows))]
        None
    }

    /// Pulsaciones de F12 desde la última llamada.
    pub fn take_presses(&self) -> usize {
        #[cfg(windows)]
        return self.inner.take_presses();
        #[cfg(not(windows))]
        0
    }
}

#[cfg(windows)]
mod imp {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::thread::JoinHandle;
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_F12, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetMessageW, HC_ACTION, KBDLLHOOKSTRUCT, MSG, PM_NOREMOVE, PeekMessageW,
        PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN,
        WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_USER,
    };

    /// Pulsaciones pendientes de recoger. El procedimiento del gancho es una
    /// función suelta (sin estado), por eso son estáticos: solo hay un gancho.
    static PRESSES: AtomicUsize = AtomicUsize::new(0);
    /// F12 está pulsada y nos la hemos comido (para ignorar la repetición y
    /// comernos también la liberación).
    static DOWN: AtomicBool = AtomicBool::new(false);

    pub struct Hook {
        thread_id: u32,
        thread: Option<JoinHandle<()>>,
    }

    impl Hook {
        pub fn start() -> Option<Self> {
            let (sender, receiver) = std::sync::mpsc::channel();
            let thread = std::thread::Builder::new()
                .name("f12-hook".into())
                .spawn(move || unsafe { run(sender) })
                .ok()?;
            let Some(thread_id) = receiver.recv().ok().flatten() else {
                let _ = thread.join();
                return None;
            };
            Some(Self { thread_id, thread: Some(thread) })
        }

        pub fn take_presses(&self) -> usize {
            PRESSES.swap(0, Ordering::AcqRel)
        }
    }

    impl Drop for Hook {
        fn drop(&mut self) {
            unsafe {
                let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
            }
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
            PRESSES.store(0, Ordering::Release);
            DOWN.store(false, Ordering::Release);
        }
    }

    /// Hilo del gancho: lo instala, avisa con su id y atiende mensajes (el
    /// gancho se llama desde este bucle) hasta recibir `WM_QUIT`.
    unsafe fn run(ready: std::sync::mpsc::Sender<Option<u32>>) {
        unsafe {
            // Crea la cola de mensajes antes de dar el id: si no, el WM_QUIT
            // de `Drop` podría perderse.
            let mut msg = MSG::default();
            let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);

            let module = GetModuleHandleW(None).ok().map(Into::into);
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0);
            let Ok(hook) = hook else {
                let _ = ready.send(None);
                return;
            };
            let _ = ready.send(Some(GetCurrentThreadId()));
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {}
            let _ = UnhookWindowsHookEx(hook);
        }
    }

    unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        unsafe {
            if code == HC_ACTION as i32 {
                let info = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
                if info.vkCode == u32::from(VK_F12.0) {
                    match wparam.0 as u32 {
                        WM_KEYDOWN | WM_SYSKEYDOWN if DOWN.load(Ordering::Acquire) => {
                            return LRESULT(1); // repetición de la tecla mantenida
                        }
                        WM_KEYDOWN | WM_SYSKEYDOWN if !modifiers_down() => {
                            DOWN.store(true, Ordering::Release);
                            PRESSES.fetch_add(1, Ordering::AcqRel);
                            return LRESULT(1);
                        }
                        WM_KEYUP | WM_SYSKEYUP if DOWN.swap(false, Ordering::AcqRel) => {
                            return LRESULT(1);
                        }
                        _ => {}
                    }
                }
            }
            CallNextHookEx(None, code, wparam, lparam)
        }
    }

    /// Ctrl, Alt, Mayús o Windows pulsadas: entonces no es "F12 sola" (esas
    /// combinaciones sí se pueden registrar con normalidad).
    fn modifiers_down() -> bool {
        let down = |key: VIRTUAL_KEY| unsafe { GetAsyncKeyState(i32::from(key.0)) } < 0;
        [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN].into_iter().any(down)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows::Win32::UI::Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput,
        };

        /// Pulsa F12 de verdad (el gancho se la come): `cargo test -- --ignored`.
        #[test]
        #[ignore]
        fn counts_f12_and_swallows_it() {
            let hook = Hook::start().expect("no se pudo instalar el gancho");
            let key = |flags| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT { wVk: VK_F12, dwFlags: flags, ..Default::default() },
                },
            };
            let presses = [key(Default::default()), key(KEYEVENTF_KEYUP)];
            for _ in 0..2 {
                unsafe { SendInput(&presses, size_of::<INPUT>() as i32) };
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            assert_eq!(hook.take_presses(), 2);
            assert_eq!(hook.take_presses(), 0);
            drop(hook);
            assert!(!DOWN.load(Ordering::Acquire));
        }
    }
}
