//! La ventana principal.
//!
//! La vista [`StreamDeck`] se crea una sola vez y se guarda en un global, así
//! sobrevive aunque se cierre la ventana (la app sigue en la bandeja) y se
//! puede volver a mostrar en una ventana nueva.

use crate::app::StreamDeck;
use gpui::{
    App, Bounds, Entity, Global, Pixels, Size, WindowBounds, WindowOptions, prelude::*, px, size,
};

/// Tamaño inicial: el mínimo en el que cabe el panel de edición completo (su
/// caso más largo) más cabecera y barra de estado, sin scroll. Ajustado a mano.
const DEFAULT_SIZE: (f32, f32) = (1200., 680.);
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
            ..Default::default()
        },
        move |_, _| deck,
    )
    .detach_and_log_err(cx);
    cx.activate(true);
}

/// [`DEFAULT_SIZE`], reducido si la pantalla es más pequeña.
fn initial_size(cx: &App) -> Size<Pixels> {
    let (mut width, mut height) = DEFAULT_SIZE;
    if let Some(display) = cx.primary_display() {
        let screen = display.bounds().size;
        width = width.min(f32::from(screen.width) * MAX_SCREEN_FRACTION);
        height = height.min(f32::from(screen.height) * MAX_SCREEN_FRACTION);
    }
    size(px(width.max(MIN_SIZE.0)), px(height.max(MIN_SIZE.1)))
}
