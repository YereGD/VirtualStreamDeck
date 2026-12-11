//! La ventana principal.
//!
//! La vista [`StreamDeck`] se crea una sola vez y se guarda en un global, así
//! sobrevive aunque se cierre la ventana (la app sigue en la bandeja) y se
//! puede volver a mostrar en una ventana nueva.

use crate::app::StreamDeck;
use crate::ui::title_bar::{CUSTOM_TITLE_BAR, TITLE_BAR_HEIGHT};
use gpui::{
    App, Bounds, Entity, Global, Pixels, Size, TitlebarOptions, WindowBounds, WindowOptions,
    prelude::*, px, size,
};

/// Tamaño inicial: el mínimo en el que cabe el panel de edición completo (su
/// caso más largo: la acción Audio) más cabecera y barra de estado, sin scroll.
/// Ajustado a mano; con 1200 de ancho la cuadrícula pasaba a 4 columnas.
/// No incluye la barra de título, que se suma aparte.
const DEFAULT_SIZE: (f32, f32) = (1260., 740.);
/// Fracción máxima de la pantalla que ocupa la ventana al abrirse.
const MAX_SCREEN_FRACTION: f32 = 0.9;
const MIN_SIZE: (f32, f32) = (480., 400.);

/// La vista de la app, compartida entre aperturas de la ventana.
struct Deck(Entity<StreamDeck>);
impl Global for Deck {}

/// Crea la vista. Debe llamarse una vez al arrancar.
pub fn init(cx: &mut App) -> Entity<StreamDeck> {
    let deck = cx.new(StreamDeck::new);
    cx.set_global(Deck(deck.clone()));
    deck
}

/// Muestra la ventana: la trae al frente si existe o la vuelve a abrir.
pub fn show(cx: &mut App) {
    if let Some(window) = cx.windows().first().copied() {
        let _ = window.update(cx, |_, window, _| window.activate_window());
        cx.activate(true);
        return;
    }

    let deck = cx.global::<Deck>().0.clone();
    let bounds = Bounds::centered(None, initial_size(cx), cx);
    cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(MIN_SIZE.0), px(MIN_SIZE.1))),
            titlebar: Some(TitlebarOptions {
                title: Some("Virtual StreamDeck".into()),
                // Oculta la barra del sistema: se dibuja la de `ui::title_bar`.
                appears_transparent: CUSTOM_TITLE_BAR,
                traffic_light_position: None,
            }),
            ..Default::default()
        },
        move |_, _| deck,
    )
    .detach_and_log_err(cx);
    cx.activate(true);
}

/// Si la ventana está abierta y es la activa (la que recibe el teclado).
/// Falso si está en la bandeja, minimizada o detrás de otra app.
pub fn is_in_front(cx: &mut App) -> bool {
    cx.windows()
        .into_iter()
        .any(|window| window.update(cx, |_, window, _| window.is_window_active()).unwrap_or(false))
}

/// [`DEFAULT_SIZE`], reducido si la pantalla es más pequeña.
fn initial_size(cx: &App) -> Size<Pixels> {
    let (mut width, mut height) = DEFAULT_SIZE;
    // El tamaño de la ventana es el del área interior: si la barra de título
    // la dibuja la app, ocupa parte de ese espacio.
    if CUSTOM_TITLE_BAR {
        height += TITLE_BAR_HEIGHT;
    }
    if let Some(display) = cx.primary_display() {
        let screen = display.bounds().size;
        width = width.min(f32::from(screen.width) * MAX_SCREEN_FRACTION);
        height = height.min(f32::from(screen.height) * MAX_SCREEN_FRACTION);
    }
    size(px(width.max(MIN_SIZE.0)), px(height.max(MIN_SIZE.1)))
}
