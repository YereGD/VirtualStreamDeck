//! Acción "Reproducir audio": suena dentro de la app, sin abrir reproductor.
//!
//! De momento solo archivos locales (mp3, wav, ogg, flac, m4a, mp4…; de un
//! vídeo solo suena el audio). Se leen del disco a medida que suenan.
//!
//! Cada reproducción se prepara en su propio hilo (abrir el archivo y detectar
//! el formato) y luego pasa al hilo de audio, que la mezcla con lo que ya esté
//! sonando (la salida sigue abierta un rato tras el último sonido, ver
//! [`KEEP_OPEN`]): pulsar varias veces superpone los sonidos. [`stop_all`] los corta
//! todos. Los errores que ocurren en segundo plano se recogen con
//! [`drain_errors`] para mostrarlos en la barra de estado.
//!
//! También suena aquí el aviso de activar/desactivar la captura
//! ([`play_capture_cue`]), que se genera sin archivos.

use anyhow::{Context as _, Result, anyhow, bail};
use rodio::buffer::SamplesBuffer;
use rodio::cpal::DeviceId;
use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};
use std::fs::File;
use std::io::BufReader;
use std::num::NonZero;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// Algo que sonar: un archivo ya abierto o un aviso generado.
type Sound = Box<dyn Source + Send>;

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

/// Suena el aviso de la captura: dos notas cortas que suben al activarla y
/// bajan al desactivarla. Se mezcla con lo que esté sonando.
pub fn play_capture_cue(active: bool) {
    let sound = SamplesBuffer::new(NonZero::<u16>::MIN, CUE_RATE, cue_samples(active));
    let generation = GENERATION.load(Ordering::SeqCst);
    let _ = engine().send(Message::Play { sound: Box::new(sound), generation });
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

/// Tras el último sonido la salida se deja abierta este rato. Abrirla para
/// cada sonido hace que algunos dispositivos (cascos inalámbricos, HDMI) se
/// coman el principio mientras despiertan, y un aviso corto entero. No se deja
/// abierta siempre porque una salida abierta impide que el PC se suspenda.
const KEEP_OPEN: Duration = Duration::from_secs(5 * 60);
/// Silencio antes del primer sonido tras abrir la salida, para que el
/// dispositivo despierte antes de que empiece.
const WAKE_UP: Duration = Duration::from_millis(300);

/// La salida abierta y el dispositivo al que va.
struct Output {
    sink: MixerDeviceSink,
    device: Option<DeviceId>,
}

/// Mantiene abierta la salida de audio y los sonidos que están sonando.
fn run(rx: Receiver<Message>) {
    let mut output: Option<Output> = None;
    let mut players: Vec<Player> = Vec::new();

    loop {
        let message = match rx.recv_timeout(KEEP_OPEN) {
            Ok(message) => message,
            Err(RecvTimeoutError::Timeout) => {
                // Un rato sin sonidos nuevos: se cierra si ya no suena nada.
                players.retain(|player| !player.empty());
                if players.is_empty() {
                    output = None;
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => break,
        };
        players.retain(|player| !player.empty());
        match message {
            Message::StopAll => players.clear(),
            Message::Play { sound, generation } => {
                if generation != GENERATION.load(Ordering::SeqCst) {
                    continue; // se pidió parar mientras se preparaba
                }
                // Si ha cambiado el dispositivo por defecto (p. ej. de cascos a
                // altavoces) y no suena nada, se pasa al nuevo.
                let default = default_device();
                if players.is_empty() && output.as_ref().is_some_and(|o| o.device != default) {
                    output = None;
                }
                let opened = output.is_none();
                if opened {
                    match DeviceSinkBuilder::open_default_sink() {
                        Ok(mut sink) => {
                            sink.log_on_drop(false);
                            output = Some(Output { sink, device: default });
                        }
                        Err(e) => {
                            report(format!("No hay salida de audio: {e}"));
                            continue;
                        }
                    }
                }
                if let Some(output) = &output {
                    let player = Player::connect_new(output.sink.mixer());
                    if opened {
                        player.append(sound.delay(WAKE_UP));
                    } else {
                        player.append(sound);
                    }
                    players.push(player);
                }
            }
        }
    }
}

/// El dispositivo de salida por defecto ahora mismo.
fn default_device() -> Option<DeviceId> {
    rodio::cpal::default_host().default_output_device()?.id().ok()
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
    let decoder = builder.build().map_err(|e| anyhow!("formato no compatible ({e})"))?;
    Ok(Box::new(decoder))
}

// ---------------------------------------------------------------------------
// Aviso de la captura
// ---------------------------------------------------------------------------

/// Muestras por segundo del aviso (el mezclador la adapta a la salida).
const CUE_RATE: NonZero<u32> = NonZero::new(48_000).unwrap();
/// Volumen máximo del aviso (1.0 = a tope): se oye sin tapar un juego.
const CUE_VOLUME: f32 = 0.3;
/// Las dos notas: Mi5 y La5 (una cuarta, suena a «sí» subiendo y a «no» bajando).
const CUE_LOW: f32 = 659.25;
const CUE_HIGH: f32 = 880.0;

/// El aviso entero, en mono: una nota corta y otra más larga.
fn cue_samples(active: bool) -> Vec<f32> {
    let (first, second) = if active { (CUE_LOW, CUE_HIGH) } else { (CUE_HIGH, CUE_LOW) };
    note(first, 90).chain(note(second, 160)).collect()
}

/// Una nota de `millis` ms: seno con un poco del segundo armónico (suena menos
/// a pitido), ataque de 5 ms, caída exponencial y un final suave para que no
/// chasquee.
fn note(freq: f32, millis: u32) -> impl Iterator<Item = f32> {
    let rate = CUE_RATE.get() as f32;
    let len = CUE_RATE.get() * millis / 1000;
    let attack = rate * 0.005;
    let release = rate * 0.015;
    (0..len).map(move |i| {
        let t = i as f32 / rate;
        let phase = std::f32::consts::TAU * freq * t;
        let wave = (phase.sin() + 0.3 * (2.0 * phase).sin()) / 1.3;
        let envelope = (i as f32 / attack).min(1.0)
            * ((len - i) as f32 / release).min(1.0)
            * (-t / 0.08).exp();
        CUE_VOLUME * wave * envelope
    })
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

    #[test]
    fn capture_cue_is_short_quiet_and_without_clicks() {
        for active in [true, false] {
            let samples = cue_samples(active);
            let seconds = samples.len() as f32 / CUE_RATE.get() as f32;
            assert!((0.2..0.3).contains(&seconds), "dura {seconds} s");
            assert!(samples.iter().all(|s| s.abs() <= CUE_VOLUME));
            // Empieza y acaba en silencio (sin chasquido).
            assert!(samples[0].abs() < 1e-3);
            assert!(samples.last().unwrap().abs() < 1e-2);
        }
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
