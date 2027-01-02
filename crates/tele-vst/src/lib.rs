//! tele-vst — aloja plugins VST 2 y VST 3 dentro de telesintesis.
//!
//! Tres cosas: [`scan`] (qué plugins hay en unas carpetas), [`Plugin`] (uno
//! cargado: sus parámetros, su estado, su ventana) y la [`teleplug::Instance`]
//! que lo hace sonar en el hilo de audio, para que una cadena de efectos lo
//! trate como a cualquier otro.
//!
//! El [`Plugin`] vive en el hilo de la interfaz; sus instancias, en el de
//! audio. Comparten el plugin, que se cierra cuando se suelta el último de
//! los dos (siempre fuera del hilo de audio: el host tira las instancias
//! viejas del lado de la interfaz).
//!
//! Por ahora sólo en macOS: en el resto, cargar un plugin devuelve un error.

pub mod base64;
#[cfg(target_os = "macos")]
mod bundle;
#[cfg(target_os = "macos")]
mod editor;
pub mod scan;
pub mod shared;
#[cfg(target_os = "macos")]
mod vst2;
#[cfg(target_os = "macos")]
mod vst3host;

pub use scan::{Format, PluginInfo};

/// Un parámetro de un plugin, como lo ve el host: los valores van de 0 a 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub name: String,
    /// Se puede mover desde afuera (no es de sólo lectura ni está oculto).
    pub usable: bool,
}

/// Una instancia que además recibe MIDI: la de un instrumento. Lo que se le
/// manda con `midi` suena en el próximo `process`, en el cuadro `frame` de
/// ese bloque.
pub trait Synth: teleplug::Instance {
    fn midi(&mut self, frame: u32, bytes: [u8; 3]);
    /// Cuántos centésimos de semitono se corre cada nota que empiece de acá
    /// en más. Lo cumple el plugin, si entiende la afinación por nota.
    fn detune(&mut self, cents: f32);
}

/// El primer número de un texto ("-3.5 dB" → -3.5; coma o punto decimal).
fn number(text: &str) -> Option<f64> {
    let clean: String = text.trim().replace('−', "-").replace(',', ".");
    let start = clean.find(|c: char| c.is_ascii_digit() || c == '-' || c == '.')?;
    let rest = &clean[start..];
    let end = rest.char_indices().find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || (c == '-' && i == 0))).map_or(rest.len(), |(i, _)| i);
    rest[..end].parse().ok()
}

/// El valor (0..1) cuyo texto, leído con `probe`, queda más cerca de `want`.
/// Supone que el número crece o decrece a lo largo del recorrido.
fn search_number(want: f64, probe: &mut impl FnMut(f32) -> String) -> Option<f32> {
    let (low, high) = (number(&probe(0.0))?, number(&probe(1.0))?);
    if low == high {
        return None;
    }
    let rising = high > low;
    let (mut a, mut b) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (a + b) / 2.0;
        let got = number(&probe(mid))?;
        if (got < want) == rising { a = mid } else { b = mid }
    }
    let far = |v: f32, probe: &mut dyn FnMut(f32) -> String| number(&probe(v)).map_or(f64::MAX, |n| (n - want).abs());
    Some(if far(a, probe) <= far(b, probe) { a } else { b })
}

/// Lo que cada formato sabe hacer con un plugin cargado.
pub(crate) trait Backend {
    fn params(&self) -> &[Param];
    fn get(&self, index: usize) -> f32;
    fn set(&mut self, index: usize, value: f32);
    fn text(&self, index: usize) -> String;
    /// El valor (0..1) que corresponde a un texto, si el plugin lo entiende.
    fn parse(&self, _index: usize, _text: &str) -> Option<f32> {
        None
    }
    fn state(&self) -> Vec<u8>;
    fn set_state(&mut self, state: &[u8]) -> Result<(), String>;
    fn take_edits(&mut self) -> Vec<(usize, f32)>;
    fn has_editor(&self) -> bool;
    fn open_editor(&mut self, title: &str) -> Result<(), String>;
    fn close_editor(&mut self);
    fn editor_open(&self) -> bool;
    fn idle(&mut self);
    fn instance(&self) -> Box<dyn teleplug::Instance>;
    fn synth(&self) -> Box<dyn Synth>;
    fn reconfigure(&mut self, sample_rate: f32, max_block: usize);
}

/// Un plugin cargado, del lado de la interfaz. No es `Send`: todo lo suyo
/// se llama desde el hilo principal.
pub struct Plugin {
    pub info: PluginInfo,
    backend: Box<dyn Backend>,
    rate: f32,
}

impl Plugin {
    /// Carga el plugin y lo deja listo para procesar bloques de hasta
    /// `max_block` cuadros a `sample_rate`.
    pub fn load(info: &PluginInfo, sample_rate: f32, max_block: usize) -> Result<Self, String> {
        #[cfg(target_os = "macos")]
        {
            let backend: Box<dyn Backend> = match info.format {
                Format::Vst2 => Box::new(vst2::load(info, sample_rate, max_block)?),
                Format::Vst3 => Box::new(vst3host::load(info, sample_rate, max_block)?),
            };
            Ok(Self { info: info.clone(), backend, rate: sample_rate })
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (info, sample_rate, max_block);
            Err("VST: todavía sólo en macOS".into())
        }
    }

    pub fn params(&self) -> &[Param] {
        self.backend.params()
    }

    /// Valor (0..1) del parámetro número `index`.
    pub fn get(&self, index: usize) -> f32 {
        self.backend.get(index)
    }

    /// Mueve un parámetro desde el host: lo ven el sonido y la ventana.
    pub fn set(&mut self, index: usize, value: f32) {
        self.backend.set(index, value.clamp(0.0, 1.0));
    }

    /// El valor actual del parámetro, como lo escribe el plugin ("-3.0 dB").
    pub fn text(&self, index: usize) -> String {
        self.backend.text(index)
    }

    /// Pone el parámetro en lo que se escribió ("440", "-3.5 dB", "saw"):
    /// busca el valor cuyo texto más se le parece (un número, por el más
    /// cercano; una palabra, por la primera posición que empieza así) y, si
    /// no lo encuentra, le pregunta al plugin. `false` si no se encontró nada (y
    /// el parámetro queda como estaba).
    pub fn set_text(&mut self, index: usize, typed: &str) -> bool {
        let typed = typed.trim();
        if typed.is_empty() || index >= self.backend.params().len() {
            return false;
        }
        let before = self.get(index);
        // Para leer el texto de un valor hay que poner el parámetro ahí:
        // preguntarlo sin moverlo no es de fiar (hay plugins que contestan
        // siempre con el valor de ahora).
        let backend = &mut self.backend;
        let mut probe = |v: f32| {
            backend.set(index, v);
            backend.text(index)
        };
        // Es un número si empieza como uno ("poly2" es una palabra).
        let want = number(typed).filter(|_| typed.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '−' | '.')));
        let word = typed.to_lowercase();
        let mut found = want.and_then(|want| search_number(want, &mut probe));
        if found.is_none() {
            found = (0..=127).map(|k| k as f32 / 127.0).find(|&v| probe(v).trim().to_lowercase().starts_with(&word));
        }
        // Si no, lo que entienda el plugin: vale sólo si después dice eso
        // mismo (hay plugins que a cualquier texto contestan con un borde).
        if found.is_none()
            && let Some(v) = backend.parse(index, typed)
        {
            backend.set(index, v);
            let says = backend.text(index).trim().to_lowercase();
            let same = match (want, number(&says)) {
                (Some(want), Some(got)) => (got - want).abs() <= want.abs() * 0.01 + 0.01,
                _ => says.starts_with(&word),
            };
            found = same.then_some(v);
        }
        self.set(index, found.unwrap_or(before));
        found.is_some()
    }

    /// Todo el estado del plugin, para guardarlo.
    pub fn state(&self) -> Vec<u8> {
        self.backend.state()
    }

    pub fn set_state(&mut self, state: &[u8]) -> Result<(), String> {
        self.backend.set_state(state)
    }

    /// Los parámetros que se tocaron en la ventana del plugin desde la
    /// última vez que se preguntó: (número, valor).
    pub fn take_edits(&mut self) -> Vec<(usize, f32)> {
        self.backend.take_edits()
    }

    pub fn has_editor(&self) -> bool {
        self.backend.has_editor()
    }

    /// Abre la ventana del plugin (o la trae al frente si ya está).
    pub fn open_editor(&mut self) -> Result<(), String> {
        let title = self.info.name.clone();
        self.backend.open_editor(&title)
    }

    pub fn close_editor(&mut self) {
        self.backend.close_editor();
    }

    pub fn editor_open(&self) -> bool {
        self.backend.editor_open()
    }

    /// Una vez por cuadro de la interfaz: atiende la ventana.
    pub fn idle(&mut self) {
        self.backend.idle();
    }

    /// Una instancia para el hilo de audio. Todas las de un plugin son el
    /// mismo plugin: sirve pedir otra para moverlo de lugar en una cadena.
    pub fn instance(&self) -> Box<dyn teleplug::Instance> {
        self.backend.instance()
    }

    /// Como `instance`, para un instrumento: recibe MIDI.
    pub fn synth(&self) -> Box<dyn Synth> {
        self.backend.synth()
    }

    /// Cambió la frecuencia de muestreo del motor. Sólo con el plugin fuera
    /// del hilo de audio.
    pub fn reconfigure(&mut self, sample_rate: f32, max_block: usize) {
        if sample_rate != self.rate {
            self.rate = sample_rate;
            self.backend.reconfigure(sample_rate, max_block);
        }
    }
}

/// El diálogo del sistema para elegir una carpeta. `None` = se canceló.
pub fn choose_folder(start: Option<&std::path::Path>) -> Option<std::path::PathBuf> {
    #[cfg(target_os = "macos")]
    {
        editor::choose_folder(start)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = start;
        None
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::path::Path;

    /// Carga un plugin de verdad, si está instalado, y lo hace sonar. Se
    /// corre a mano (`cargo test -p tele-vst -- --ignored`): depende de lo
    /// que haya en la máquina.
    fn round_trip(bundle: &str) {
        let path = Path::new(bundle);
        if !path.exists() {
            eprintln!("no está {bundle}: no se prueba");
            return;
        }
        let found = scan::scan_file(path).expect("escanea");
        let info = found.iter().find(|p| !p.instrument).expect("trae un efecto");
        let mut plugin = Plugin::load(info, 48_000.0, 256).expect("carga");
        assert!(!plugin.params().is_empty() && plugin.has_editor());
        // Suena: con una señal a la entrada, sale algo finito y no todo cero.
        let mut instance = plugin.instance();
        let t = teleplug::Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };
        let mut energy = 0.0;
        for block in 0..40 {
            // Un bloque más largo que el máximo también se procesa entero.
            let n = if block == 0 { 700 } else { 256 };
            let mut l: Vec<f32> = (0..n).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
            let mut r = l.clone();
            instance.process(&mut l, &mut r, &t);
            assert!(l.iter().chain(&r).all(|s| s.is_finite()));
            energy += l.iter().map(|s| s * s).sum::<f32>();
        }
        assert!(energy > 0.0, "{bundle}: no sale nada");
        // El estado vuelve: se mueve un parámetro y al restaurar queda como antes.
        let k = (0..plugin.params().len()).find(|&i| plugin.params()[i].usable).unwrap();
        let (before, state) = (plugin.get(k), plugin.state());
        plugin.set(k, if before > 0.5 { 0.1 } else { 0.9 });
        instance.process(&mut [0.0; 64], &mut [0.0; 64], &t);
        assert!((plugin.get(k) - before).abs() > 0.2);
        plugin.set_state(&state).expect("restaura");
        assert!((plugin.get(k) - before).abs() < 1e-3);
        assert!(plugin.set_state(b"basura").is_err());
        // La instancia puede sobrevivir al plugin: se cierra con el último.
        drop(plugin);
        instance.process(&mut [0.0; 64], &mut [0.0; 64], &t);
    }

    #[test]
    #[ignore = "necesita ValhallaRoom (VST 2) instalado"]
    fn a_real_vst2_loads_sounds_and_restores_its_state() {
        round_trip("/Library/Audio/Plug-Ins/VST/ValhallaRoom_x64.vst");
    }

    #[test]
    #[ignore = "necesita FabFilter Pro-Q 3 (VST 3) instalado"]
    fn a_real_vst3_loads_sounds_and_restores_its_state() {
        round_trip("/Library/Audio/Plug-Ins/VST3/FabFilter Pro-Q 3.vst3");
    }
}

#[cfg(all(test, target_os = "macos"))]
mod synth_tests {
    use super::*;
    use std::path::Path;

    /// Un instrumento de verdad, si está instalado: callado sin notas, suena
    /// con una y se apaga al soltarla.
    fn plays(bundle: &str) {
        let path = Path::new(bundle);
        if !path.exists() {
            eprintln!("no está {bundle}: no se prueba");
            return;
        }
        let found = scan::scan_file(path).expect("escanea");
        let info = found.iter().find(|p| p.instrument).expect("trae un instrumento");
        let plugin = Plugin::load(info, 48_000.0, 256).expect("carga");
        let mut synth = plugin.synth();
        let t = teleplug::Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };
        let energy = |synth: &mut Box<dyn Synth>, blocks: usize| {
            let mut sum = 0.0;
            for _ in 0..blocks {
                let (mut l, mut r) = ([0.0f32; 256], [0.0f32; 256]);
                synth.process(&mut l, &mut r, &t);
                assert!(l.iter().chain(&r).all(|s| s.is_finite()));
                sum += l.iter().chain(&r).map(|s| s * s).sum::<f32>();
            }
            sum
        };
        let quiet = energy(&mut synth, 20);
        synth.midi(10, [0x90, 60, 100]);
        let loud = energy(&mut synth, 40);
        assert!(loud > quiet * 10.0 + 1e-4, "{bundle}: la nota no suena ({quiet} → {loud})");
        synth.midi(0, [0x80, 60, 0]);
        energy(&mut synth, 600);
        let after = energy(&mut synth, 20);
        assert!(after < loud / 20.0, "{bundle}: no se apaga ({loud} → {after})");
    }

    /// Con qué frecuencia suena la nota 69 en un plugin, corrida `cents` y con
    /// ese pitch bend: la que mejor se repite (autocorrelación), cerca de 440.
    fn pitch(bundle: &str, cents: f32, bend: i32) -> Option<f32> {
        let found = scan::scan_file(Path::new(bundle)).ok()?;
        let plugin = Plugin::load(found.iter().find(|p| p.instrument)?, 48_000.0, 256).ok()?;
        let mut synth = plugin.synth();
        let t = teleplug::Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };
        let mut out = Vec::new();
        synth.detune(cents);
        synth.midi(0, [0xE0, (bend & 127) as u8, (bend >> 7) as u8]);
        for block in 0..200 {
            if block == 4 {
                synth.midi(0, [0x90, 69, 100]);
            }
            let (mut l, mut r) = ([0.0f32; 256], [0.0f32; 256]);
            synth.process(&mut l, &mut r, &t);
            out.extend_from_slice(&l);
        }
        let x = &out[16_000..40_000];
        // Ocho períodos de una vez, para ver diferencias de pocos centésimos.
        let score = |lag: usize| x[lag..].iter().zip(x).map(|(a, b)| a * b).sum::<f32>();
        let best = (780..970).max_by(|&a, &b| score(a).total_cmp(&score(b)))?;
        (score(0) > 1e-3).then(|| 8.0 * 48_000.0 / best as f32)
    }

    #[test]
    #[ignore = "necesita los instrumentos de TELE_VSTI (rutas separadas por :)"]
    fn what_real_instruments_do_with_the_tuning() {
        for bundle in std::env::var("TELE_VSTI").unwrap_or_default().split(':').filter(|b| !b.is_empty()) {
            // 432 Hz por nota, y con un pitch bend de ±2 semitonos.
            let hz = [pitch(bundle, 0.0, 8192), pitch(bundle, -31.8, 8192), pitch(bundle, 0.0, 8192 - 1301)];
            eprintln!("{bundle}: 440 → {:?} · por nota → {:?} · bend → {:?}", hz[0], hz[1], hz[2]);
        }
    }

    #[test]
    #[ignore = "necesita Diva (VST 3) instalado"]
    fn a_real_vst3_instrument_plays_a_note() {
        plays("/Library/Audio/Plug-Ins/VST3/Diva.vst3");
    }

    #[test]
    #[ignore = "necesita Diva (VST 2) instalado"]
    fn a_real_vst2_instrument_plays_a_note() {
        plays("/Library/Audio/Plug-Ins/VST/u-he/Diva.vst");
    }
}

#[cfg(test)]
mod text_tests {
    use super::*;

    #[test]
    fn a_typed_number_finds_the_closest_value_whichever_way_the_parameter_grows() {
        assert_eq!((number("-3.5 dB"), number("  12,25"), number("cutoff 440 Hz"), number("saw")), (Some(-3.5), Some(12.25), Some(440.0), None));
        // 20 a 20000 Hz, exponencial.
        let mut hz = |v: f32| format!("{:.1} Hz", 20.0 * 1000f64.powf(v as f64));
        let v = search_number(440.0, &mut hz).unwrap();
        assert!((20.0 * 1000f64.powf(v as f64) - 440.0).abs() < 0.1);
        // Al revés (de 0 a -60 dB), y lo que se va de rango queda en el borde.
        let mut db = |v: f32| format!("{:.1}", -60.0 * v as f64);
        assert!((search_number(-15.0, &mut db).unwrap() - 0.25).abs() < 0.001);
        assert!(search_number(-90.0, &mut db).unwrap() > 0.999);
        // Sin números no hay nada que buscar.
        assert_eq!(search_number(1.0, &mut |_| "on".to_string()), None);
    }
}
