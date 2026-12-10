//! Virtual StreamDeck: slots con acciones que se disparan con teclas globales.
//!
//! Organización del código:
//!
//! | Módulo      | Qué contiene                                              |
//! |-------------|-----------------------------------------------------------|
//! | [`config`]  | Modelo de datos (slots, acciones) y archivo de config     |
//! | [`actions`] | Ejecutar acciones: abrir, programas, teclas multimedia…   |
//! | [`input`]   | Teclas globales y conversión de pulsaciones a texto       |
//! | [`tray`]    | Icono y menú de la bandeja del sistema                    |
//! | [`autostart`] | Arrancar con Windows (registro `Run`)                   |
//! | [`file_dialog`] | Diálogo para elegir archivo, carpeta o programa      |
//! | [`icons`]   | Icono del programa o archivo que abre un slot             |
//! | [`app`]     | Estado y lógica de la app (la vista `StreamDeck`)         |
//! | [`ui`]      | Cómo se dibuja la vista: cabecera, cuadrícula, editor     |
//! | [`window`]  | Abrir, reabrir y mostrar la ventana                       |

// En release no se abre la consola en Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod actions;
mod app;
mod autostart;
mod config;
mod file_dialog;
mod icons;
mod input;
mod tray;
mod ui;
mod window;

use config::Config;
use gpui::{App, QuitMode};
use gpui_platform::application;

fn main() {
    install_panic_log();
    application().run(|cx: &mut App| {
        ui::text_input::bind_keys(cx);

        let deck = window::init(cx);
        let (has_tray, start_hidden) = {
            let deck = deck.read(cx);
            (deck.tray.is_some(), deck.config.start_hidden)
        };

        if has_tray {
            // Con bandeja, cerrar la ventana solo la oculta; se sale desde el menú.
            cx.set_quit_mode(QuitMode::Explicit);
        }
        if !(has_tray && start_hidden) {
            window::show(cx);
        }
    });
}

/// Guarda cualquier panic en `error.log`, junto a la config
/// (en release no hay consola donde verlo).
fn install_panic_log() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let path = Config::path().with_file_name("error.log");
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let backtrace = std::backtrace::Backtrace::force_capture();
        let _ = std::fs::write(&path, format!("{info}\n\n{backtrace}"));
        default_hook(info);
    }));
}
