use std::borrow::Cow;
use std::path::Path;

/// Sample estéreo (mono se duplica en ambos canales). Los chicos se cargan
/// enteros en memoria (`left` y `right`); los grandes se leen del disco a
/// medida que suenan (`disk`), como las máquinas STATIC del Octatrack, y
/// entonces `left` y `right` quedan vacíos.
#[derive(Debug)]
pub struct Sample {
    pub name: String,
    pub sample_rate: f32,
    pub left: Vec<f32>,
    pub right: Vec<f32>,
    pub disk: Option<Disk>,
}

/// Cómo vienen las muestras en el archivo.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Encoding {
    IntBe,
    IntLe,
    FloatBe,
    FloatLe,
}

/// Dónde está el audio dentro de un archivo y cómo leerlo.
#[derive(Clone, Copy, Debug)]
struct Layout {
    at: usize,
    frames: usize,
    channels: usize,
    /// Bytes por muestra.
    width: usize,
    encoding: Encoding,
    rate: f64,
}

impl Layout {
    fn value(&self, b: &[u8]) -> f32 {
        match self.encoding {
            Encoding::FloatBe => f32::from_be_bytes([b[0], b[1], b[2], b[3]]),
            Encoding::FloatLe => f32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            // Entero con signo, del ancho que sea, llevado a 32 bits.
            int => {
                let raw = if int == Encoding::IntLe {
                    b.iter().rev().fold(0u32, |a, &x| a << 8 | x as u32)
                } else {
                    b.iter().fold(0u32, |a, &x| a << 8 | x as u32)
                };
                let shift = 32 - self.width as u32 * 8;
                ((raw << shift) as i32 >> shift) as f32 / (1u64 << (self.width * 8 - 1)) as f32
            }
        }
    }

    fn frame(&self, d: &[u8], i: usize) -> (f32, f32) {
        let w = self.width;
        let at = self.at + i * w * self.channels;
        let l = self.value(&d[at..at + w]);
        (l, if self.channels > 1 { self.value(&d[at + w..at + 2 * w]) } else { l })
    }
}

/// Un archivo de audio mapeado en memoria: el sistema trae del disco sólo
/// los pedazos que se tocan.
#[derive(Debug)]
pub struct Disk {
    map: memmap2::Mmap,
    layout: Layout,
}

fn bad(what: &str) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, what.to_string())
}

/// Lee la cabecera de un AIFF o AIFF-C sin comprimir.
fn aiff_layout(d: &[u8]) -> std::io::Result<Layout> {
    if d.len() < 12 || &d[..4] != b"FORM" || !matches!(&d[8..12], b"AIFF" | b"AIFC") {
        return Err(bad("AIFF: no es un archivo AIFF"));
    }
    let be = |b: &[u8]| b.iter().fold(0u32, |a, &x| a << 8 | x as u32);
    // (canales, cuadros, bits, frecuencia, compresión) y dónde está el audio.
    let (mut comm, mut data) = (None, None);
    let mut at = 12;
    while at + 8 <= d.len() {
        let size = be(&d[at + 4..at + 8]) as usize;
        let body = at + 8;
        let end = (body + size).min(d.len());
        match &d[at..at + 4] {
            b"COMM" if end - body >= 18 => {
                let c = &d[body..end];
                // La frecuencia viene como un float de 80 bits.
                let exp = ((c[8] as i32 & 0x7f) << 8 | c[9] as i32) - 16383 - 63;
                let rate = u64::from_be_bytes(c[10..18].try_into().unwrap()) as f64 * 2f64.powi(exp);
                let kind: [u8; 4] = if c.len() >= 22 { c[18..22].try_into().unwrap() } else { *b"NONE" };
                comm = Some((be(&c[0..2]) as usize, be(&c[2..6]) as usize, be(&c[6..8]) as usize, rate, kind));
            }
            // Ocho bytes de offset y tamaño de bloque, y después el audio.
            b"SSND" if end - body >= 8 => data = Some((body + 8 + be(&d[body..body + 4]) as usize, end)),
            _ => {}
        }
        at = body + size + (size & 1);
    }
    let (channels, frames, bits, rate, kind) = comm.ok_or_else(|| bad("AIFF: falta el bloque COMM"))?;
    let (from, to) = data.ok_or_else(|| bad("AIFF: falta el bloque SSND"))?;
    let encoding = match &kind {
        b"fl32" | b"FL32" => Encoding::FloatBe,
        b"sowt" => Encoding::IntLe,
        b"NONE" | b"twos" => Encoding::IntBe,
        other => return Err(bad(&format!("AIFF: compresión {} sin soporte", String::from_utf8_lossy(other)))),
    };
    if channels == 0 || !(1..=32).contains(&bits) || !rate.is_finite() || rate <= 0.0 || from > to {
        return Err(bad("AIFF: cabecera inválida"));
    }
    let width = bits.div_ceil(8);
    if matches!(encoding, Encoding::FloatBe) && width != 4 {
        return Err(bad("AIFF: cabecera inválida"));
    }
    Ok(Layout { at: from, frames: frames.min((to - from) / (width * channels)), channels, width, encoding, rate })
}

/// Lee la cabecera de un WAV con PCM de 16 a 32 bits o float de 32. `None`
/// si es de otro tipo (8 bits, comprimido): eso lo carga `hound`.
fn wav_layout(d: &[u8]) -> Option<Layout> {
    if d.len() < 12 || &d[..4] != b"RIFF" || &d[8..12] != b"WAVE" {
        return None;
    }
    let le = |b: &[u8]| b.iter().rev().fold(0u32, |a, &x| a << 8 | x as u32) as usize;
    let (mut fmt, mut data) = (None, None);
    let mut at = 12;
    while at + 8 <= d.len() && data.is_none() {
        let size = le(&d[at + 4..at + 8]);
        let body = at + 8;
        let end = body.saturating_add(size).min(d.len());
        match &d[at..at + 4] {
            b"fmt " if end - body >= 16 => {
                let c = &d[body..end];
                // WAVE_FORMAT_EXTENSIBLE: el tipo de verdad va más adelante.
                let tag = if le(&c[0..2]) == 0xFFFE && c.len() >= 26 { le(&c[24..26]) } else { le(&c[0..2]) };
                fmt = Some((tag, le(&c[2..4]), le(&c[4..8]), le(&c[12..14]), le(&c[14..16])));
            }
            // Un tamaño en cero o mentiroso (grabaciones cortadas): hasta el final.
            b"data" => data = Some((body, if size == 0 { d.len() } else { end })),
            _ => {}
        }
        at = body.saturating_add(size).saturating_add(size & 1);
    }
    let (tag, channels, rate, align, bits) = fmt?;
    let (from, to) = data?;
    if channels == 0 || rate == 0 || align % channels != 0 {
        return None;
    }
    let width = align / channels;
    let encoding = match (tag, width, bits) {
        (1, 2..=4, 9..=32) => Encoding::IntLe,
        (3, 4, 32) => Encoding::FloatLe,
        _ => return None,
    };
    Some(Layout { at: from, frames: (to - from) / align, channels, width, encoding, rate: rate as f64 })
}

/// Guarda audio intercalado (`channels` muestras por cuadro) como WAV de 32
/// bits flotantes.
pub fn write_wav(path: &Path, sample_rate: f32, channels: usize, data: &[f32]) -> std::io::Result<()> {
    let spec = hound::WavSpec { channels: channels.max(1) as u16, sample_rate: sample_rate.round() as u32, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    let other = |e: hound::Error| match e {
        hound::Error::IoError(e) => e,
        e => std::io::Error::other(e.to_string()),
    };
    let mut w = hound::WavWriter::create(path, spec).map_err(other)?;
    for &x in data {
        w.write_sample(x).map_err(other)?;
    }
    w.finalize().map_err(other)
}

impl Sample {
    /// Muestras (por canal) a partir de las cuales un archivo no se carga
    /// entero: se lee del disco mientras suena. Unos tres minutos.
    pub const DISK_FRAMES: usize = 8_000_000;

    pub fn len(&self) -> usize {
        self.disk.as_ref().map_or(self.left.len(), |d| d.layout.frames)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn from_mono(name: impl Into<String>, sample_rate: f32, data: Vec<f32>) -> Self {
        Self { name: name.into(), sample_rate, right: data.clone(), left: data, disk: None }
    }

    /// Un cuadro (izquierda, derecha). `i` tiene que estar dentro del sample.
    #[inline]
    pub fn frame(&self, i: usize) -> (f32, f32) {
        match &self.disk {
            None => (self.left[i], self.right[i]),
            Some(d) => d.layout.frame(&d.map, i),
        }
    }

    /// El canal izquierdo entero. De un sample que está en disco es una
    /// copia que se arma leyéndolo todo: sólo para análisis, no para sonar.
    pub fn left_all(&self) -> Cow<'_, [f32]> {
        match &self.disk {
            None => Cow::Borrowed(&self.left),
            Some(_) => Cow::Owned((0..self.len()).map(|i| self.frame(i).0).collect()),
        }
    }

    /// Mínimo y máximo de cada una de `width` columnas del tramo `[a, b)`,
    /// para dibujar la onda. Mira hasta 256 muestras por columna.
    pub fn peaks(&self, a: usize, b: usize, width: usize) -> Vec<(f32, f32)> {
        let b = b.min(self.len());
        let a = a.min(b);
        let n = b - a;
        (0..width)
            .map(|i| {
                let (from, to) = (i * n / width.max(1), ((i + 1) * n / width.max(1)).max(i * n / width.max(1) + 1).min(n));
                if from >= n {
                    return (0.0, 0.0);
                }
                let stride = ((to - from) / 256).max(1);
                (a + from..a + to).step_by(stride).fold((0.0f32, 0.0f32), |(lo, hi), k| {
                    let x = self.frame(k).0;
                    (lo.min(x), hi.max(x))
                })
            })
            .map(|(lo, hi)| (lo.clamp(-1.0, 1.0), hi.clamp(-1.0, 1.0)))
            .collect()
    }

    /// Extensiones de los archivos de audio que se saben cargar.
    pub const EXTENSIONS: [&str; 4] = ["wav", "aif", "aiff", "aifc"];

    /// El archivo tiene una extensión de audio conocida.
    pub fn is_audio(path: &Path) -> bool {
        path.extension().is_some_and(|e| Self::EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
    }

    /// Carga un archivo de audio: WAV o AIFF, según lo que diga su cabecera.
    /// Los largos (más de `DISK_FRAMES`) no se cargan: quedan mapeados y se
    /// leen del disco a medida que suenan.
    pub fn load(path: &Path) -> std::io::Result<Self> {
        // Si alguien lo dejó leído de antemano (ver `preload`), se entrega ese.
        let ready = {
            let mut cache = PRELOADED.lock().unwrap_or_else(|e| e.into_inner());
            cache.iter().position(|(p, _)| p == path).map(|i| cache.swap_remove(i).1)
        };
        match ready {
            Some(sample) => Ok(sample),
            None => Self::load_with(path, Self::DISK_FRAMES),
        }
    }

    /// Lee el archivo y lo deja guardado: el próximo `load` de esa ruta lo
    /// devuelve sin leer nada. Sirve para leer en otro hilo mientras la
    /// interfaz muestra el avance.
    pub fn preload(path: &Path) -> std::io::Result<()> {
        let sample = Self::load_with(path, Self::DISK_FRAMES)?;
        PRELOADED.lock().unwrap_or_else(|e| e.into_inner()).push((path.to_path_buf(), sample));
        Ok(())
    }

    /// Tira lo que se leyó de antemano y nadie pidió.
    pub fn clear_preloaded() {
        PRELOADED.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    /// Carga un AIFF o AIFF-C sin comprimir, entero en memoria: PCM de 8 a
    /// 32 bits (también `sowt`, con los bytes al revés) o float de 32 bits.
    pub fn load_aiff(path: &Path) -> std::io::Result<Self> {
        Self::load_with(path, usize::MAX)
    }

    /// Como `load`, con el largo a partir del cual el sample queda en disco.
    pub fn load_with(path: &Path, disk_frames: usize) -> std::io::Result<Self> {
        let file = std::fs::File::open(path)?;
        if file.metadata()?.len() < 12 {
            return Err(bad("el archivo no tiene audio"));
        }
        // Sólo se lee. Si otro programa cambia el archivo mientras está
        // abierto, lo que suena cambia con él; nunca se lee fuera del mapa.
        let map = unsafe { memmap2::Mmap::map(&file)? };
        let layout = if &map[..4] == b"FORM" {
            aiff_layout(&map)?
        } else {
            match wav_layout(&map) {
                Some(l) => l,
                None => {
                    drop(map);
                    return Self::load_wav(path).map_err(|e| match e {
                        hound::Error::IoError(e) => e,
                        e => std::io::Error::other(e.to_string()),
                    });
                }
            }
        };
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let sample_rate = layout.rate as f32;
        if layout.frames > disk_frames {
            return Ok(Self { name, sample_rate, left: Vec::new(), right: Vec::new(), disk: Some(Disk { map, layout }) });
        }
        let (left, right) = (0..layout.frames).map(|i| layout.frame(&map, i)).unzip();
        Ok(Self { name, sample_rate, left, right, disk: None })
    }

    /// Carga un WAV (PCM 8/16/24/32 bits o float de 32 bits).
    pub fn load_wav(path: &Path) -> Result<Self, hound::Error> {
        let mut reader = hound::WavReader::open(path)?;
        let spec = reader.spec();
        let channels = spec.channels.max(1) as usize;
        let interleaved: Vec<f32> = match spec.sample_format {
            hound::SampleFormat::Float => reader.samples::<f32>().collect::<Result<_, _>>()?,
            hound::SampleFormat::Int => {
                let scale = 1.0 / (1u64 << (spec.bits_per_sample - 1)) as f32;
                reader
                    .samples::<i32>()
                    .map(|s| s.map(|v| v as f32 * scale))
                    .collect::<Result<_, _>>()?
            }
        };
        let frames = interleaved.len() / channels;
        let mut left = Vec::with_capacity(frames);
        let mut right = Vec::with_capacity(frames);
        for f in interleaved.chunks_exact(channels) {
            left.push(f[0]);
            right.push(if channels > 1 { f[1] } else { f[0] });
        }
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(Self { name, sample_rate: spec.sample_rate as f32, left, right, disk: None })
    }
}

/// Samples leídos de antemano, por ruta.
static PRELOADED: std::sync::Mutex<Vec<(std::path::PathBuf, Sample)>> = std::sync::Mutex::new(Vec::new());

/// Samples sintetizados para que el M0 suene sin archivos.
pub mod builtin {
    use super::Sample;
    use std::f32::consts::TAU;

    const SR: f32 = 48_000.0;

    /// Nombres disponibles para `builtin:<nombre>` en los proyectos.
    pub const NAMES: [&str; 3] = ["kick", "snare", "hat"];

    pub fn by_name(name: &str) -> Option<Sample> {
        match name {
            "kick" => Some(kick()),
            "snare" => Some(snare()),
            "hat" => Some(hat()),
            _ => None,
        }
    }

    /// Ruido determinista (LCG) en [-1, 1].
    fn noise(seed: &mut u32) -> f32 {
        *seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (*seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }

    pub fn kick() -> Sample {
        let n = (SR * 0.45) as usize;
        let mut phase = 0.0f32;
        let data = (0..n)
            .map(|i| {
                let t = i as f32 / SR;
                let freq = 45.0 + 110.0 * (-t * 30.0).exp();
                phase += TAU * freq / SR;
                phase.sin() * (-t * 7.0).exp() * 0.9
            })
            .collect();
        Sample::from_mono("kick", SR, data)
    }

    pub fn snare() -> Sample {
        let n = (SR * 0.25) as usize;
        let mut seed = 1;
        let data = (0..n)
            .map(|i| {
                let t = i as f32 / SR;
                let tone = (TAU * 185.0 * t).sin() * (-t * 25.0).exp();
                let body = noise(&mut seed) * (-t * 14.0).exp();
                (tone * 0.5 + body * 0.5) * 0.8
            })
            .collect();
        Sample::from_mono("snare", SR, data)
    }

    pub fn hat() -> Sample {
        let n = (SR * 0.08) as usize;
        let mut seed = 7;
        let mut prev = 0.0;
        let data = (0..n)
            .map(|i| {
                let t = i as f32 / SR;
                let x = noise(&mut seed);
                let hp = x - prev; // pasa-altos de primer orden, crudo pero suficiente
                prev = x;
                hp * (-t * 60.0).exp() * 0.35
            })
            .collect();
        Sample::from_mono("hat", SR, data)
    }
}

#[cfg(test)]
mod aiff_tests {
    use super::Sample;

    /// Un AIFF mínimo: cabecera, COMM (con o sin tipo de compresión) y SSND.
    fn aiff(kind: Option<&[u8; 4]>, channels: u16, bits: u16, frames: u32, audio: &[u8]) -> Vec<u8> {
        let mut comm = Vec::new();
        comm.extend(channels.to_be_bytes());
        comm.extend(frames.to_be_bytes());
        comm.extend(bits.to_be_bytes());
        // 44100 Hz como float de 80 bits.
        comm.extend([0x40, 0x0E, 0xAC, 0x44, 0, 0, 0, 0, 0, 0]);
        if let Some(k) = kind {
            comm.extend(k);
            comm.extend([0, 0]);
        }
        let mut body = Vec::from(if kind.is_some() { *b"AIFC" } else { *b"AIFF" });
        // Un bloque que no interesa, de largo impar, antes de los que sí.
        body.extend(b"NAME");
        body.extend(3u32.to_be_bytes());
        body.extend(b"abc\0");
        body.extend(b"COMM");
        body.extend((comm.len() as u32).to_be_bytes());
        body.extend(&comm);
        body.extend(b"SSND");
        body.extend((audio.len() as u32 + 8).to_be_bytes());
        body.extend([0; 8]);
        body.extend(audio);
        let mut out = Vec::from(*b"FORM");
        out.extend((body.len() as u32).to_be_bytes());
        out.extend(body);
        out
    }

    fn load(name: &str, bytes: &[u8]) -> std::io::Result<Sample> {
        let path = std::env::temp_dir().join(format!("tele-dsp-{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let s = Sample::load(&path);
        std::fs::remove_file(&path).unwrap();
        s
    }

    #[test]
    fn aiff_files_load_like_wav_ones() {
        // 16 bits estéreo: +0,5 y -0,5; después el máximo negativo y cero.
        let s = load("a.aif", &aiff(None, 2, 16, 2, &[0x40, 0, 0xC0, 0, 0x80, 0, 0, 0])).unwrap();
        assert_eq!((s.sample_rate, s.len()), (44_100.0, 2));
        assert_eq!((s.left.clone(), s.right.clone()), (vec![0.5, -1.0], vec![-0.5, 0.0]));
        // 24 bits mono: los dos canales iguales.
        let s = load("b.aiff", &aiff(None, 1, 24, 2, &[0x20, 0, 0, 0xE0, 0, 0])).unwrap();
        assert_eq!((s.left.clone(), s.right.clone()), (vec![0.25, -0.25], vec![0.25, -0.25]));
        // AIFF-C: con los bytes al revés (sowt) y en float.
        let s = load("c.aifc", &aiff(Some(b"sowt"), 1, 16, 1, &[0, 0x40])).unwrap();
        assert_eq!(s.left, vec![0.5]);
        let s = load("d.aifc", &aiff(Some(b"fl32"), 1, 32, 1, &0.75f32.to_be_bytes())).unwrap();
        assert_eq!(s.left, vec![0.75]);
        // Lo comprimido se rechaza diciendo por qué, y un archivo cortado no pasa de su audio.
        let err = load("e.aifc", &aiff(Some(b"ima4"), 1, 16, 1, &[0, 0])).unwrap_err();
        assert!(err.to_string().contains("ima4"), "{err}");
        let s = load("f.aif", &aiff(None, 2, 16, 100, &[0x40, 0, 0x40, 0])).unwrap();
        assert_eq!(s.len(), 1);
        // Un archivo largo no se carga: se lee del disco, y da lo mismo.
        let audio: Vec<u8> = (0..1000i16).flat_map(|i| [(i * 30).to_be_bytes(), (-i * 30).to_be_bytes()]).flatten().collect();
        let bytes = aiff(None, 2, 16, 1000, &audio);
        let path = std::env::temp_dir().join(format!("tele-dsp-{}-disk.aif", std::process::id()));
        std::fs::write(&path, &bytes).unwrap();
        let (mem, disk) = (Sample::load_with(&path, usize::MAX).unwrap(), Sample::load_with(&path, 100).unwrap());
        std::fs::remove_file(&path).unwrap();
        assert!(mem.disk.is_none() && disk.disk.is_some() && disk.left.is_empty());
        assert_eq!((mem.len(), disk.len()), (1000, 1000));
        assert!((0..1000).all(|i| mem.frame(i) == disk.frame(i)));
        assert_eq!(disk.frame(999), (999.0 * 30.0 / 32768.0, -999.0 * 30.0 / 32768.0));
        assert_eq!(disk.left_all()[..], mem.left[..]);
        assert_eq!(disk.peaks(0, 1000, 7), mem.peaks(0, 1000, 7));
        assert!(Sample::is_audio("x/Break.AIF".as_ref()) && Sample::is_audio("a.wav".as_ref()) && !Sample::is_audio("a.ot".as_ref()));
    }
}

#[cfg(test)]
mod wav_tests {
    use super::Sample;

    #[test]
    fn a_wav_read_from_disk_sounds_like_the_one_in_memory() {
        let dir = std::env::temp_dir();
        for (bits, float) in [(16, false), (24, false), (32, true)] {
            let path = dir.join(format!("tele-dsp-{}-{bits}.wav", std::process::id()));
            let spec = hound::WavSpec {
                channels: 2,
                sample_rate: 44_100,
                bits_per_sample: bits,
                sample_format: if float { hound::SampleFormat::Float } else { hound::SampleFormat::Int },
            };
            let mut w = hound::WavWriter::create(&path, spec).unwrap();
            for i in 0..500i32 {
                if float {
                    w.write_sample(i as f32 / 500.0).unwrap();
                    w.write_sample(-i as f32 / 500.0).unwrap();
                } else {
                    w.write_sample(i * 60 - 100).unwrap();
                    w.write_sample(-i * 60).unwrap();
                }
            }
            w.finalize().unwrap();
            let (hound, mem, disk) = (Sample::load_wav(&path).unwrap(), Sample::load(&path).unwrap(), Sample::load_with(&path, 10).unwrap());
            std::fs::remove_file(&path).unwrap();
            assert!(mem.disk.is_none() && disk.disk.is_some());
            assert_eq!((hound.len(), mem.len(), disk.len(), disk.sample_rate), (500, 500, 500, 44_100.0));
            assert!((0..500).all(|i| hound.frame(i) == mem.frame(i) && mem.frame(i) == disk.frame(i)), "{bits} bits");
        }
    }
}
