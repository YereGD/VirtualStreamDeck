//! Acción "Reproducir audio": suena dentro de la app, sin abrir reproductor.
//!
//! De momento solo archivos locales (mp3, wav, ogg, flac, m4a, mp4…; de un
//! vídeo solo suena el audio). Se leen del disco a medida que suenan.
//!
//! Cada reproducción se prepara en su propio hilo (abrir el archivo y detectar
//! el formato) y luego pasa al hilo de audio, que la mezcla con lo que ya esté
//! sonando: pulsar varias veces superpone los sonidos. [`stop_all`] los corta
//! todos. Los errores que ocurren en segundo plano se recogen con
//! [`drain_errors`] para mostrarlos en la barra de estado.

use anyhow::{Context as _, Result, anyhow, bail};
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};

type Sound = Decoder<BufReader<File>>;

enum Message {
    Play { sound: Sound, generation: u64 },
    StopAll,
}

/// Canal hacia el hilo de audio (se crea con el primer sonido).
static ENGINE: OnceLock<Sender<Message>> = OnceLock::new();
/// Se incrementa al parar todo: lo que aún se estaba preparando ya no suena.
static GENERATION: AtomicU64 = AtomicU64::new(0);
/// Errores ocurridos en segundo plano, pendientes de mostrar.
static ERRORS: Mutex<Vec<String>> = Mutex::new(Vec::new());

// ---------------------------------------------------------------------------
// API pública
// ---------------------------------------------------------------------------

/// Empieza a reproducir el archivo `source`. Vuelve enseguida: lo que falle
/// al prepararlo se informa después con [`drain_errors`].
pub fn play(source: &str) -> Result<()> {
    let source = clean_source(source);
    if source.is_empty() {
        bail!("falta el archivo");
    }
    if is_url(&source) {
        bail!("de momento solo se pueden reproducir archivos, no URLs");
    }
    if !Path::new(&source).is_file() {
        bail!("no existe el archivo {source}");
    }

    let generation = GENERATION.load(Ordering::SeqCst);
    let engine = engine().clone();
    std::thread::Builder::new()
        .name("audio-load".into())
        .spawn(move || match open(&source) {
            Ok(sound) => {
                let _ = engine.send(Message::Play { sound, generation });
            }
            Err(e) => report(format!("Audio ({}): {e:#}", file_name(&source))),
        })
        .context("no se pudo preparar el audio")?;
    Ok(())
}

/// Corta todos los sonidos, también los que aún se están preparando.
pub fn stop_all() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    if let Some(engine) = ENGINE.get() {
        let _ = engine.send(Message::StopAll);
    }
}

/// Errores de reproducción ocurridos desde la última llamada.
pub fn drain_errors() -> Vec<String> {
    ERRORS.lock().map(|mut errors| std::mem::take(&mut *errors)).unwrap_or_default()
}

// ---------------------------------------------------------------------------
// Hilo de audio
// ---------------------------------------------------------------------------

fn engine() -> &'static Sender<Message> {
    ENGINE.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        if let Err(e) = std::thread::Builder::new().name("audio".into()).spawn(move || run(rx)) {
            report(format!("No se pudo iniciar el audio: {e}"));
        }
        tx
    })
}

/// Mantiene abierta la salida de audio y los sonidos que están sonando.
fn run(rx: Receiver<Message>) {
    let mut device: Option<MixerDeviceSink> = None;
    let mut players: Vec<Player> = Vec::new();

    for message in rx {
        players.retain(|player| !player.empty());
        match message {
            Message::StopAll => players.clear(),
            Message::Play { sound, generation } => {
                if generation != GENERATION.load(Ordering::SeqCst) {
                    continue; // se pidió parar mientras se preparaba
                }
                // Sin nada sonando se vuelve a abrir la salida, por si ha
                // cambiado el dispositivo por defecto (p. ej. auriculares).
                if players.is_empty() {
                    device = None;
                }
                if device.is_none() {
                    match DeviceSinkBuilder::open_default_sink() {
                        Ok(mut sink) => {
                            sink.log_on_drop(false);
                            device = Some(sink);
                        }
                        Err(e) => {
                            report(format!("No hay salida de audio: {e}"));
                            continue;
                        }
                    }
                }
                if let Some(device) = &device {
                    let player = Player::connect_new(device.mixer());
                    player.append(sound);
                    players.push(player);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Abrir el archivo
// ---------------------------------------------------------------------------

/// Abre el archivo y detecta su formato (la extensión ayuda a detectarlo).
fn open(path: &str) -> Result<Sound> {
    let file = File::open(path).with_context(|| format!("no se pudo abrir {path}"))?;
    let len = file.metadata().map(|m| m.len()).context("no se pudo leer el archivo")?;
    let mut builder = Decoder::builder().with_data(BufReader::new(file)).with_byte_len(len);
    if let Some(ext) = Path::new(path).extension().and_then(|e| e.to_str()) {
        builder = builder.with_hint(ext);
    }
    builder.build().map_err(|e| anyhow!("formato no compatible ({e})"))
}

// ---------------------------------------------------------------------------
// Utilidades
// ---------------------------------------------------------------------------

fn report(message: String) {
    if let Ok(mut errors) = ERRORS.lock() {
        errors.push(message);
    }
}

/// Quita espacios y las comillas de "Copiar como ruta" del Explorador.
fn clean_source(source: &str) -> String {
    source.trim().trim_matches('"').trim().to_string()
}

fn is_url(source: &str) -> bool {
    source.contains("://")
}

/// Nombre del archivo, para los mensajes.
fn file_name(path: &str) -> &str {
    Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_and_rejects_urls() {
        assert_eq!(clean_source(r#"  "C:\sonidos\a b.mp3" "#), r"C:\sonidos\a b.mp3");
        assert!(play("https://youtu.be/abc").is_err());
        assert!(play(r"C:\no\existe.mp3").is_err());
        assert!(play("  ").is_err());
    }

    /// Un sonido que trae Windows.
    #[cfg(windows)]
    const WINDOWS_SOUND: &str = r"C:\Windows\Media\tada.wav";

    #[cfg(windows)]
    #[test]
    fn opens_local_file() {
        assert!(open(WINDOWS_SOUND).is_ok());
    }

    /// Suena de verdad: `cargo test -- --ignored` (necesita altavoces).
    #[cfg(windows)]
    #[test]
    #[ignore]
    fn plays_overlapping_and_stops() {
        play(WINDOWS_SOUND).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        play(WINDOWS_SOUND).unwrap(); // se superpone
        std::thread::sleep(std::time::Duration::from_millis(600));
        stop_all();
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert_eq!(drain_errors(), Vec::<String>::new());
    }
}
