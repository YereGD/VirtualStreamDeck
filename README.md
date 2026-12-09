# Virtual StreamDeck

<img src="assets/icon.png" width="96" align="right" alt="icono">

StreamDeck virtual para Windows: asigna acciones a teclas (por defecto F1–F12) y lánzalas desde cualquier aplicación. Interfaz hecha con [GPUI](https://gpui.rs) en Rust.

## Descarga
En [Releases](../../releases) está `VirtualStreamDeck.exe` listo para usar (Windows x64).

## Cómo funciona
- Una **tecla de activación** (por defecto `Ctrl+Shift+F12`) activa o desactiva la captura global.
- Con la captura activa, las teclas de los slots funcionan aunque la ventana no tenga el foco y **no llegan** a la app que estés usando. Al desactivarla vuelven a funcionar con normalidad.
- **Clic** en un slot: ejecuta su acción. **Clic derecho**: lo edita.
- **Bandeja del sistema**: al cerrar la ventana la app sigue funcionando en la bandeja (junto al reloj). Clic en el icono para volver a abrirla; con clic derecho tienes *Mostrar*, *Captura activa*, *Iniciar oculta en la bandeja* y *Salir*.
- Se empieza con 12 slots ("Slot 1"…"Slot 12"); con **+ Añadir slot** puedes crear más y desde el editor eliminarlos.

## Editor de slots
- **Nombre** (vacío = "Slot N").
- **Tecla**: *Grabar* y pulsa la tecla o combinación (`F5`, `Ctrl+Alt+1`, `º`…). *Quitar* lo deja solo para clic.
- **Acción**:
  - *Abrir*: URL, archivo, carpeta o protocolo (`spotify:`)
  - *Programa*: ejecutable + argumentos
  - *Comando / script*: cualquier comando de cmd o PowerShell
  - *Multimedia*: play/pausa, siguiente, anterior, stop, volumen, silenciar (controla Spotify aunque no tenga el foco)
  - *Atajo*: combinación de teclas (se puede grabar)
  - *Texto*: escribe un texto
- *Probar* ejecuta sin guardar; *Guardar* escribe la configuración.

La configuración se guarda en `%APPDATA%\virtual-streamdeck\config.toml`. Si la app se cierra inesperadamente, el error queda en `error.log` en esa misma carpeta.

## Compilar
Requisitos: Rust estable reciente (`rustup update stable`) y Build Tools de Visual Studio (C++ y Windows SDK).

```powershell
cargo run --release
```

## Estructura
- `src/main.rs`: vista GPUI, editor y bucle de eventos.
- `src/hotkeys.rs`: teclas globales (`global-hotkey`), grabación y traducción de teclas según la distribución.
- `src/actions.rs`: ejecución de acciones (`enigo`, `open`, procesos).
- `src/config.rs`: configuración TOML y migraciones.
- `src/text_input.rs`: campo de texto (adaptado del ejemplo de GPUI).
- `src/theme.rs`: colores.
- `build.rs`: incrusta el icono en el `.exe`.
