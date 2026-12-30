//! Timestretch: versiones estiradas de los samples, hechas fuera del hilo de
//! audio y guardadas en un caché.
//!
//! El hilo de audio nunca estira: cuando una pista en modo TSTR dispara,
//! busca la versión que necesita (sample, razón de tempo, semitonos). Si
//! está, la toca; si no, toca el original a la velocidad que da la duración
//! correcta (suena como cinta) y la pide. La UI la hace en un hilo aparte y
//! se la manda: la próxima vez ya suena estirada.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use tele_dsp::Sample;
use timestretch::{Parameters, PitchRatio, SessionConfig, TempoRate};

/// Versiones que el hilo de audio puede tener a mano.
pub const STRETCH_SLOTS: usize = 32;

/// Qué versión: slot del pool, tempo × 1000 (1000 = sin cambio) y semitonos.
pub type Key = (usize, u32, i8);

/// Razón de tempo (velocidad sin cambiar el tono) para que un sample de
/// `sample_bpm` suene a `tempo`, por la velocidad pedida con RATE; y su
/// versión redondeada, que es la que se guarda.
pub fn ratio(tempo: f64, sample_bpm: f32, speed: f32) -> (f64, u32) {
    let r = tempo / (sample_bpm as f64).max(1.0) * (speed.abs() as f64);
    (r, (r * 1000.0).round() as u32)
}

/// Lo que el algoritmo acepta: tempo de 1/32 a 4, ±24 semitonos y tono/tempo
/// entre 0,25 y 32.
pub fn supported(key: Key) -> bool {
    let tempo = key.1 as f64 / 1000.0;
    let pitch = 2f64.powf(key.2 as f64 / 12.0);
    (0.032..=4.0).contains(&tempo) && (-24..=24).contains(&key.2) && (0.25..=32.0).contains(&(pitch / tempo))
}

/// Tempo que se le supone a un sample por su duración: el que lo hace durar
/// una cantidad de negras potencia de dos, entre 80 y 160 BPM.
pub fn guess_tempo(seconds: f32) -> f32 {
    if seconds.is_nan() || seconds <= 0.0 {
        return 120.0;
    }
    let mut bpm = 60.0 / seconds; // una negra
    while bpm < 80.0 {
        bpm *= 2.0;
    }
    while bpm >= 160.0 {
        bpm /= 2.0;
    }
    bpm
}

/// Estira el sample entero. `None` si el algoritmo no lo acepta.
pub fn render(sample: &Sample, key: Key) -> Option<Sample> {
    let rate = sample.sample_rate.round() as u32;
    // Lo que se lee del disco es demasiado largo para estirarlo entero.
    if !supported(key) || sample.len() < 64 || sample.disk.is_some() || !(32_000..=192_000).contains(&rate) {
        return None;
    }
    let input: Vec<f32> = sample.left.iter().zip(&sample.right).flat_map(|(l, r)| [*l, *r]).collect();
    let parameters = Parameters {
        tempo: TempoRate::new(key.1 as f64 / 1000.0).ok()?,
        pitch: PitchRatio::from_semitones(key.2 as f64).ok()?,
        ..Parameters::default()
    };
    let config = SessionConfig { source_sample_rate: rate, output_sample_rate: rate, channels: 2, parameters, ..SessionConfig::default() };
    let out = timestretch::render(&input, config).ok()?;
    let (left, right): (Vec<f32>, Vec<f32>) = out.samples.as_chunks::<2>().0.iter().map(|f| (f[0], f[1])).unzip();
    (left.len() >= 2).then(|| Sample { name: sample.name.clone(), sample_rate: sample.sample_rate, left, right, disk: None })
}

/// Versiones guardadas en disco por sample; las más viejas se borran.
const KEEP_ON_DISK: usize = 12;
const MAGIC: &[u8; 8] = b"TELETSTR";

/// Carpeta, al lado del audio y de su `.tele`, con las versiones estiradas.
pub fn cache_dir(audio: &Path) -> PathBuf {
    let mut name = crate::slices::sidecar_path(audio).into_os_string();
    name.push(".cache");
    PathBuf::from(name)
}

fn cache_file(audio: &Path, key: Key) -> PathBuf {
    cache_dir(audio).join(format!("{}_{}.tstr", key.1, key.2))
}

/// Lee una versión guardada, si es de este mismo audio (mismo largo y
/// frecuencia) y de esta razón y tono.
pub fn load_cached(audio: &Path, source: &Sample, key: Key) -> Option<Sample> {
    let bytes = std::fs::read(cache_file(audio, key)).ok()?;
    let word = |at: usize, n: usize| bytes.get(at..at + n);
    let u64_at = |at| word(at, 8).map(|b| u64::from_le_bytes(b.try_into().unwrap()));
    let u32_at = |at| word(at, 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let frames = u64_at(32)? as usize;
    let valid = word(0, 8)? == MAGIC
        && u64_at(8)? as usize == source.len()
        && u32_at(16)? == source.sample_rate.round() as u32
        && u32_at(20)? == key.1
        && u32_at(24)? as i32 == key.2 as i32
        && frames >= 2
        && bytes.len() == 40 + frames * 8;
    if !valid {
        return None;
    }
    let channel = |n: usize| -> Vec<f32> {
        bytes[40 + n * frames * 4..40 + (n + 1) * frames * 4].as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
    };
    Some(Sample { name: source.name.clone(), sample_rate: source.sample_rate, left: channel(0), right: channel(1), disk: None })
}

/// Guarda una versión al lado del audio y borra las más viejas.
pub fn save_cached(audio: &Path, source: &Sample, key: Key, out: &Sample) -> std::io::Result<()> {
    if crate::slices::DRY_RUN.load(std::sync::atomic::Ordering::Relaxed) {
        return Ok(());
    }
    let dir = cache_dir(audio);
    std::fs::create_dir_all(&dir)?;
    let mut bytes = Vec::with_capacity(40 + out.len() * 8);
    bytes.extend(MAGIC);
    bytes.extend((source.len() as u64).to_le_bytes());
    bytes.extend((source.sample_rate.round() as u32).to_le_bytes());
    bytes.extend(key.1.to_le_bytes());
    bytes.extend((key.2 as i32).to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    bytes.extend((out.len() as u64).to_le_bytes());
    for channel in [&out.left, &out.right] {
        bytes.extend(channel.iter().flat_map(|v| v.to_le_bytes()));
    }
    let file = cache_file(audio, key);
    let tmp = file.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, &file)?;
    // Quedan las más nuevas.
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(&dir)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "tstr"))
        .filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p)))
        .collect();
    files.sort();
    for (_, old) in files.iter().rev().skip(KEEP_ON_DISK) {
        let _ = std::fs::remove_file(old);
    }
    Ok(())
}

/// La versión guardada en disco, o una recién hecha (que queda guardada).
fn load_or_render(audio: Option<&Path>, sample: &Sample, key: Key) -> Option<Sample> {
    if let Some(found) = audio.and_then(|a| load_cached(a, sample, key)) {
        return Some(found);
    }
    let out = render(sample, key)?;
    if let Some(audio) = audio {
        // Si no se puede escribir (disco de sólo lectura), se sigue igual.
        let _ = save_cached(audio, sample, key, &out);
    }
    Some(out)
}

struct Job {
    key: Key,
    sample: Arc<Sample>,
    /// Archivo de audio del sample (los internos no tienen).
    audio: Option<PathBuf>,
}

pub(crate) struct Done {
    pub key: Key,
    /// Sample del que salió (para descartar el resultado si el slot cambió).
    pub source: Arc<Sample>,
    pub result: Option<Sample>,
}

struct Entry {
    key: Key,
    sample: Arc<Sample>,
    stamp: u64,
}

/// Caché de versiones estiradas, del lado de la UI.
#[derive(Default)]
pub(crate) struct Cache {
    entries: [Option<Entry>; STRETCH_SLOTS],
    pending: Vec<Key>,
    /// Las que el algoritmo no pudo hacer: no se vuelven a pedir.
    failed: Vec<Key>,
    worker: Option<(Sender<Job>, Receiver<Done>)>,
    clock: u64,
}

impl Cache {
    pub fn has(&self, key: Key) -> bool {
        self.entries.iter().flatten().any(|e| e.key == key)
    }

    /// Cuántas se están haciendo.
    pub fn busy(&self) -> usize {
        self.pending.len()
    }

    /// Pide una versión (si no está, no falló y no hay demasiadas en curso).
    /// `true` si quedó encargada.
    pub fn request(&mut self, key: Key, sample: &Arc<Sample>, audio: Option<&Path>) -> bool {
        self.clock += 1;
        if let Some(e) = self.entries.iter_mut().flatten().find(|e| e.key == key) {
            e.stamp = self.clock;
            return false;
        }
        if self.pending.contains(&key) || self.failed.contains(&key) || self.pending.len() >= 3 {
            return false;
        }
        if !supported(key) {
            self.failed.push(key);
            return false;
        }
        let (tx, _) = self.worker.get_or_insert_with(|| {
            let (tx, jobs) = channel::<Job>();
            let (done, rx) = channel::<Done>();
            // El hilo termina solo cuando se suelta el caché.
            std::thread::spawn(move || {
                // Estirar un sample entero es pesado: que no le quite lugar al audio ni a la ventana.
                tele_core::thread::background();
                for job in jobs {
                    let result = load_or_render(job.audio.as_deref(), &job.sample, job.key);
                    if done.send(Done { key: job.key, source: job.sample, result }).is_err() {
                        break;
                    }
                }
            });
            (tx, rx)
        });
        if tx.send(Job { key, sample: Arc::clone(sample), audio: audio.map(Path::to_path_buf) }).is_ok() {
            self.pending.push(key);
            return true;
        }
        false
    }

    /// Versiones que terminaron de hacerse.
    pub fn finished(&mut self) -> Vec<Done> {
        let done: Vec<Done> = self.worker.as_ref().map_or_else(Vec::new, |(_, rx)| rx.try_iter().collect());
        for d in &done {
            self.pending.retain(|k| *k != d.key);
            if d.result.is_none() {
                self.failed.push(d.key);
            }
        }
        done
    }

    /// Guarda una versión: devuelve su lugar y la que había ahí, si pisó una
    /// (la menos usada).
    pub fn install(&mut self, key: Key, sample: Arc<Sample>) -> (usize, Option<Arc<Sample>>) {
        self.clock += 1;
        let index = self
            .entries
            .iter()
            .position(Option::is_none)
            .unwrap_or_else(|| (0..STRETCH_SLOTS).min_by_key(|&i| self.entries[i].as_ref().map_or(0, |e| e.stamp)).unwrap_or(0));
        let old = self.entries[index].replace(Entry { key, sample, stamp: self.clock });
        (index, old.map(|e| e.sample))
    }

    /// Saca las versiones de un slot del pool (o todas): devuelve sus lugares
    /// y samples.
    pub fn drop_slot(&mut self, slot: Option<usize>) -> Vec<(usize, Arc<Sample>)> {
        self.failed.retain(|k| slot.is_some_and(|s| k.0 != s));
        let mut out = Vec::new();
        for (i, e) in self.entries.iter_mut().enumerate() {
            if e.as_ref().is_some_and(|e| slot.is_none_or(|s| e.key.0 == s)) {
                out.extend(e.take().map(|e| (i, e.sample)));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Golpes cada medio segundo sobre un tono, 2 s a 44,1 kHz.
    fn beat() -> Sample {
        let sr = 44_100usize;
        let data: Vec<f32> = (0..sr * 2)
            .map(|i| {
                let t = (i % (sr / 2)) as f32 / sr as f32;
                (-t * 40.0).exp() * if i % 5 < 2 { 0.8 } else { -0.8 } + 0.1 * (i as f32 * 0.05).sin()
            })
            .collect();
        Sample { name: "beat".into(), sample_rate: sr as f32, left: data.clone(), right: data, disk: None }
    }

    #[test]
    fn the_guessed_tempo_makes_the_sample_a_whole_number_of_beats() {
        assert_eq!(guess_tempo(2.0), 120.0); // 4 negras
        assert_eq!(guess_tempo(4.0), 120.0);
        assert!((guess_tempo(1.714) - 140.0).abs() < 0.1); // un compás a 140
        assert_eq!(guess_tempo(0.0), 120.0);
        assert!((80.0..160.0).contains(&guess_tempo(0.013)));
    }

    #[test]
    fn stretching_changes_the_length_and_keeps_the_hits_in_place() {
        let s = beat();
        // 120 → 96 BPM: tempo 0,8, un 25 % más largo.
        let out = render(&s, (0, 800, 0)).unwrap();
        let want = s.len() as f64 / 0.8;
        assert!((out.len() as f64 - want).abs() < want * 0.01, "{} vs {want}", out.len());
        // El segundo golpe (0,5 s) queda en 0,625 s, con pocos ms de error.
        let (from, to) = (20_000, 35_000);
        let peak = (from..to).max_by(|&a, &b| out.left[a].abs().total_cmp(&out.left[b].abs())).unwrap();
        assert!((peak as f64 - 22_050.0 / 0.8).abs() < 441.0, "{peak}");
        // Fuera de lo que el algoritmo acepta no hay versión.
        assert!(render(&s, (0, 5000, 0)).is_none());
        assert!(render(&s, (0, 1000, 30)).is_none());
        assert!(!supported((0, 4000, -24)));
    }

    #[test]
    fn stretched_versions_are_kept_next_to_the_audio() {
        let dir = std::env::temp_dir().join(format!("tele-stretch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let audio = dir.join("loop.wav");
        let s = beat();
        let key = (3, 800, 0);
        assert!(load_cached(&audio, &s, key).is_none());
        let made = load_or_render(Some(&audio), &s, key).unwrap();
        assert!(dir.join("loop.wav.tele.cache/800_0.tstr").is_file());
        // La segunda vez sale del disco, idéntica; el slot del pool no importa.
        let back = load_cached(&audio, &s, (9, 800, 0)).unwrap();
        assert!(back.left == made.left && back.right == made.right);
        // Otro audio con el mismo nombre (otro largo) no la usa.
        let mut other = beat();
        other.left.truncate(1000);
        other.right.truncate(1000);
        assert!(load_cached(&audio, &other, key).is_none());
        assert!(load_cached(&audio, &s, (3, 801, 0)).is_none());
        // Sólo quedan las más nuevas.
        for ratio in 0..KEEP_ON_DISK as u32 + 3 {
            save_cached(&audio, &s, (0, 900 + ratio, 0), &other).unwrap();
        }
        assert_eq!(std::fs::read_dir(cache_dir(&audio)).unwrap().count(), KEEP_ON_DISK);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_cache_renders_in_the_background_and_evicts_the_least_used() {
        let s = Arc::new(beat());
        let mut cache = Cache::default();
        assert!(cache.request((0, 800, 0), &s, None));
        assert!(!cache.request((0, 800, 0), &s, None), "ya está encargada");
        let done = loop {
            let d = cache.finished();
            if !d.is_empty() {
                break d;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!((done[0].key, cache.busy()), ((0, 800, 0), 0));
        let (index, old) = cache.install(done[0].key, Arc::new(done.into_iter().next().unwrap().result.unwrap()));
        assert!(old.is_none() && cache.has((0, 800, 0)));
        // Lleno, pisa la que hace más que nadie pide.
        for i in 1..STRETCH_SLOTS {
            cache.install((i, 900, 0), Arc::clone(&s));
        }
        cache.request((0, 800, 0), &s, None);
        let (evicted, old) = cache.install((40, 900, 0), Arc::clone(&s));
        assert!(old.is_some() && evicted != index && cache.has((0, 800, 0)));
        // Lo que el algoritmo no acepta no se encarga.
        assert!(!cache.request((0, 9000, 0), &s, None));
        assert_eq!(cache.drop_slot(Some(0)).len(), 1);
        assert_eq!(cache.drop_slot(None).len(), STRETCH_SLOTS - 1);
    }
}
