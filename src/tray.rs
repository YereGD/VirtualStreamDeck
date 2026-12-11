//! Icono en la bandeja del sistema (Windows y macOS).
//!
//! Al cerrar la ventana la app sigue viva aquí. Menú: Mostrar, captura, sonido
//! de la captura, iniciar oculta, arrancar con Windows y Salir. Clic izquierdo
//! en el icono = mostrar.

/// Lo que el usuario pidió desde la bandeja.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    Show,
    ToggleCapture,
    ToggleCaptureSound,
    ToggleStartHidden,
    ToggleAutostart,
    Quit,
}

#[cfg(any(windows, target_os = "macos"))]
mod imp {
    use super::TrayCommand;
    use anyhow::Result;
    use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    pub struct Tray {
        icon: TrayIcon,
        show: MenuItem,
        capture: CheckMenuItem,
        capture_sound: CheckMenuItem,
        start_hidden: CheckMenuItem,
        autostart: CheckMenuItem,
        quit: MenuItem,
    }

    fn load_icon() -> Result<Icon> {
        // En Windows se usa el icono incrustado en el .exe (build.rs).
        #[cfg(windows)]
        if let Ok(icon) = Icon::from_resource(1, Some((32, 32))) {
            return Ok(icon);
        }
        // Alternativa: un cuadrado morado.
        let n = 32u32;
        let mut rgba = Vec::with_capacity((n * n * 4) as usize);
        for _ in 0..n * n {
            rgba.extend_from_slice(&[0x8b, 0x5c, 0xf6, 0xff]);
        }
        Ok(Icon::from_rgba(rgba, n, n)?)
    }

    impl Tray {
        /// Debe crearse en el hilo principal.
        pub fn new(
            capture_on: bool,
            capture_sound: bool,
            start_hidden: bool,
            autostart_on: bool,
        ) -> Result<Self> {
            let show = MenuItem::new("Mostrar", true, None);
            let capture = CheckMenuItem::new("Captura activa", true, capture_on, None);
            let capture_sound =
                CheckMenuItem::new("Sonido al cambiar la captura", true, capture_sound, None);
            let start_hidden =
                CheckMenuItem::new("Inicio oculto en la bandeja", true, start_hidden, None);
            // Solo Windows sabe arrancarla (ver `crate::autostart`).
            let autostart =
                CheckMenuItem::new("Arrancar con Windows", cfg!(windows), autostart_on, None);
            let quit = MenuItem::new("Salir", true, None);
            let menu = Menu::new();
            menu.append_items(&[
                &show,
                &PredefinedMenuItem::separator(),
                &capture,
                &capture_sound,
                &start_hidden,
                &autostart,
                &PredefinedMenuItem::separator(),
                &quit,
            ])?;
            let icon = TrayIconBuilder::new()
                .with_menu(Box::new(menu))
                .with_menu_on_left_click(false)
                .with_tooltip(tooltip(capture_on))
                .with_icon(load_icon()?)
                .build()?;
            Ok(Self { icon, show, capture, capture_sound, start_hidden, autostart, quit })
        }

        pub fn set_capture(&self, on: bool) {
            self.capture.set_checked(on);
            let _ = self.icon.set_tooltip(Some(tooltip(on)));
        }

        pub fn set_capture_sound(&self, on: bool) {
            self.capture_sound.set_checked(on);
        }

        pub fn set_start_hidden(&self, on: bool) {
            self.start_hidden.set_checked(on);
        }

        pub fn set_autostart(&self, on: bool) {
            self.autostart.set_checked(on);
        }

        pub fn drain(&self) -> Vec<TrayCommand> {
            let mut out = Vec::new();
            while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
                match ev {
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                    | TrayIconEvent::DoubleClick { button: MouseButton::Left, .. } => {
                        out.push(TrayCommand::Show)
                    }
                    _ => {}
                }
            }
            while let Ok(ev) = MenuEvent::receiver().try_recv() {
                let id = ev.id();
                if id == self.show.id() {
                    out.push(TrayCommand::Show);
                } else if id == self.capture.id() {
                    out.push(TrayCommand::ToggleCapture);
                } else if id == self.capture_sound.id() {
                    out.push(TrayCommand::ToggleCaptureSound);
                } else if id == self.start_hidden.id() {
                    out.push(TrayCommand::ToggleStartHidden);
                } else if id == self.autostart.id() {
                    out.push(TrayCommand::ToggleAutostart);
                } else if id == self.quit.id() {
                    out.push(TrayCommand::Quit);
                }
            }
            out
        }
    }

    fn tooltip(capture_on: bool) -> String {
        format!("Virtual StreamDeck — captura {}", if capture_on { "activa" } else { "inactiva" })
    }
}

/// En Linux no hay bandeja: la app se comporta como una ventana normal.
#[cfg(not(any(windows, target_os = "macos")))]
mod imp {
    use super::TrayCommand;
    use anyhow::{Result, bail};

    pub struct Tray;

    impl Tray {
        pub fn new(
            _capture_on: bool,
            _capture_sound: bool,
            _start_hidden: bool,
            _autostart_on: bool,
        ) -> Result<Self> {
            bail!("bandeja del sistema no soportada en esta plataforma")
        }
        pub fn set_capture(&self, _on: bool) {}
        pub fn set_capture_sound(&self, _on: bool) {}
        pub fn set_start_hidden(&self, _on: bool) {}
        pub fn set_autostart(&self, _on: bool) {}
        pub fn drain(&self) -> Vec<TrayCommand> {
            Vec::new()
        }
    }
}

pub use imp::Tray;
