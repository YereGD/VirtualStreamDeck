# Virtual StreamDeck

<img src="assets/icon.png" width="96" align="right" alt="icono">

StreamDeck virtual para Windows: asigna acciones a teclas (por defecto F1–F12) y lánzalas desde cualquier aplicación. Interfaz hecha con [GPUI](https://gpui.rs) en Rust.

![Ventana de Virtual StreamDeck con doce slots](assets/captura.png)

## Descarga
En [Releases](../../releases) está `VirtualStreamDeck.exe` listo para usar (Windows x64).

## Cómo funciona
- Una **tecla de activación** (por defecto `Ctrl+Shift+F12`) activa o desactiva la captura global.
- Con la captura activa, las teclas de los slots funcionan aunque la ventana no tenga el foco y **no llegan** a la app que estés usando. Al desactivarla vuelven a funcionar con normalidad.
- Si la ventana no está delante (en la bandeja, minimizada o detrás de un juego), al activar o desactivar la captura **suena un aviso**: dos notas que suben al activarla y bajan al desactivarla. Se quita en la bandeja con *Sonido al cambiar la captura*.
- **Clic** en un slot: ejecuta su acción. **Clic derecho**: lo edita. **Arrastrar**: lo cambia de sitio (soltado sobre otro slot ocupa su puesto; sobre *+ Añadir slot* pasa al final). Cada slot se lleva su tecla, así que las teclas siguen haciendo lo mismo.
- **Bandeja del sistema**: al cerrar la ventana la app sigue funcionando en la bandeja (junto al reloj). Clic en el icono para volver a abrirla; con clic derecho tienes *Mostrar*, *Captura activa*, *Sonido al cambiar la captura*, *Inicio oculto en la bandeja*, *Arrancar con Windows* y *Salir*.
- **Arrancar con Windows**: añade la app a las aplicaciones de arranque (aparece en el Administrador de tareas). Arranca el `.exe` desde donde lo marcaste, así que guárdalo en una carpeta fija. Junto con *Inicio oculto en la bandeja* arranca sin abrir la ventana.
- Se empieza con 12 slots ("Slot 1"…"Slot 12"); con **+ Añadir slot** puedes crear más y desde el editor eliminarlos.

## Editor de slots
- **Color** (muestras junto al título): fondo del slot. La primera es el color normal y la última, **+**, abre un selector para escoger cualquier color (cuadro de saturación/brillo, barra de tono y código `#rrggbb`). Se ve en el slot antes de guardar.
- **Nombre** (vacío = "Slot N").
- **Tecla**: *Grabar* y pulsa la tecla o combinación (`F5`, `Ctrl+Alt+1`, `º`…). *Quitar* lo deja solo para clic.
- **Acción**:
  - *Abrir*: URL, archivo, carpeta o protocolo (`spotify:`)
  - *Programa*: ejecutable + argumentos
  - *Comando / script*: cualquier comando de cmd o PowerShell
  - *Multimedia*: play/pausa, siguiente, anterior, stop, volumen, silenciar (controla Spotify aunque no tenga el foco)
  - *Atajo*: combinación de teclas (se puede grabar)
  - *Texto*: escribe un texto
  - *Audio*: reproduce un archivo de sonido dentro de la app, sin abrir ningún reproductor (mp3, wav, ogg, flac, m4a, mp4; de un vídeo suena solo el audio). *Elegir archivo…* abre el selector. Pulsar otra vez superpone el sonido; la opción *Parar todos los sonidos* los corta.
- *Probar* ejecuta sin guardar; *Guardar* escribe la configuración.
- Si la acción abre un programa, acceso directo, archivo o carpeta (*Programa* o *Abrir*), el slot muestra su icono.

La configuración se guarda en `%APPDATA%\virtual-streamdeck\config.toml`. Si la app se cierra inesperadamente, el error queda en `error.log` en esa misma carpeta.

## Compilar
Requisitos: Rust estable reciente (`rustup update stable`) y Build Tools de Visual Studio (C++ y Windows SDK).

```powershell
cargo run --release
```

## Estructura del código

```
src/
├── main.rs            Arranque: panic log, bandeja y ventana
├── window.rs          Abrir, reabrir y mostrar la ventana
├── config.rs          Modelo (Config, Button, Action) + leer/guardar/migrar TOML
├── actions/           Ejecutar acciones
│   ├── process.rs       abrir, programa, comando (cmd/PowerShell)
│   ├── keyboard.rs      teclas multimedia, atajos y texto (enigo)
│   └── audio.rs         reproducir archivos de sonido (rodio)
├── input/             Teclado
│   ├── hotkeys.rs       registrar teclas globales y leer sus pulsaciones
│   ├── f12_hook.rs      capturar F12 si Windows la reserva (depurador instalado)
│   └── keys.rs          pulsación → "Ctrl+F5", y º/ñ/ç según el teclado
├── tray.rs            Icono y menú de la bandeja del sistema
├── autostart.rs       Arrancar con Windows (registro Run del usuario)
├── icons.rs           Icono del programa o archivo que abre un slot
├── file_dialog.rs     Diálogo para elegir archivo, carpeta o programa
├── app/               Estado y lógica (sin dibujar)
│   ├── mod.rs           StreamDeck: captura, ejecutar slots, añadir/eliminar
│   ├── editor.rs        borrador del slot en edición, guardar y probar
│   ├── recording.rs     grabar una tecla pulsándola
│   └── color_picker.rs  selector de color (HSV) del editor
└── ui/                Dibujo de la vista
    ├── mod.rs           layout general
    ├── title_bar.rs     barra de título propia (Windows): arrastrar, _ □ ✕
    ├── header.rs        título, captura y tecla de activación
    ├── grid.rs          cuadrícula de slots (se adapta al tamaño)
    ├── editor_panel.rs  panel de edición
    ├── widgets.rs       botones y etiquetas reutilizables
    ├── theme.rs         colores
    └── text_input.rs    campo de texto
```

### Flujo
1. `main` crea la vista `StreamDeck` (`app`), que carga la config, registra las teclas globales (`input`) y crea la bandeja (`tray`).
2. Cada 15 ms `StreamDeck::poll` recoge las pulsaciones globales y los clics de la bandeja.
3. Una pulsación de un slot llama a `actions::run` con su `Action`.
4. Al editar, los cambios van a un borrador (`SlotDraft`); al guardar se copian a `Config`, se escribe el TOML y se vuelven a registrar las teclas.
5. `ui` solo lee el estado y llama a métodos de `StreamDeck` desde los clics.

Las dependencias van en un solo sentido: `ui → app → (actions, input, tray, config)`.

`build.rs` incrusta el icono en el `.exe`.
