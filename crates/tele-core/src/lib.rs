//! Tipos compartidos por el host y las máquinas: transporte, MIDI, contexto de
//! proceso y el trait `Machine` (la mitad de tiempo real de cada máquina).
//!
//! Regla de oro: todo lo que se llama desde `Machine::process` corre en el
//! callback de audio — sin allocations, sin locks, sin I/O.

mod midi;
pub mod thread;

pub use midi::{MidiBuffer, MidiEvent, MidiMsg};

/// A cuántos Hz suena el la de referencia (la nota MIDI 69) si nadie dice otra
/// cosa, y entre cuánto y cuánto se puede poner.
pub const A4: f64 = 440.0;
pub const A4_RANGE: (f64, f64) = (400.0, 480.0);

/// Estado del transporte para un bloque de audio.
#[derive(Clone, Copy, Debug)]
pub struct Transport {
    pub sample_rate: f32,
    pub tempo: f64,
    pub playing: bool,
    /// Posición en negras al primer frame del bloque.
    pub beat: f64,
    /// Negras que avanza cada frame (0 si está detenido).
    pub beats_per_frame: f64,
}

impl Transport {
    /// Posición en negras del frame `i` del bloque.
    #[inline]
    pub fn beat_at(&self, i: usize) -> f64 {
        self.beat + self.beats_per_frame * i as f64
    }

    /// Paso absoluto del secuenciador en el frame `i` (`steps_per_beat` = 4
    /// para semicorcheas). El épsilon evita que el error acumulado del float
    /// dispare un paso un frame tarde.
    #[inline]
    pub fn step_at(&self, i: usize, steps_per_beat: f64) -> i64 {
        const STEP_EPSILON: f64 = 1e-7;
        (self.beat_at(i) * steps_per_beat + STEP_EPSILON).floor() as i64
    }
}

/// Cuántas máquinas le pueden entrar a otra a la vez, cada una por un bus
/// estéreo.
pub const BUSES: usize = 16;
/// El primer canal (desde 0) de los buses: van detrás de todos los que puede
/// tener una interfaz, dos por bus.
pub const BUS_CHANNEL: usize = 64;

/// El audio que le entra a una máquina en el bloque: todos los canales de la
/// interfaz, intercalados (`channels` muestras por frame), y lo que suena en
/// otras máquinas, por los buses.
#[derive(Clone, Copy, Debug)]
pub struct AudioIn<'a> {
    pub data: &'a [f32],
    pub channels: usize,
    /// Izquierda y derecha de cada bus; los que no traen nada, vacíos.
    pub buses: &'a [[&'a [f32]; 2]],
}

impl AudioIn<'_> {
    /// Sin interfaz de entrada.
    pub const NONE: AudioIn<'static> = AudioIn { data: &[], channels: 0, buses: &[] };

    /// Si el canal `channel` (desde 0) está: uno de la interfaz, o de un bus.
    #[inline]
    pub fn has(&self, channel: usize) -> bool {
        channel < self.channels || (BUS_CHANNEL..BUS_CHANNEL + 2 * self.buses.len()).contains(&channel)
    }

    /// La muestra del canal `channel` (desde 0) en el frame `frame`; 0 si no está.
    #[inline]
    pub fn sample(&self, channel: usize, frame: usize) -> f32 {
        if channel >= self.channels {
            let Some(k) = channel.checked_sub(BUS_CHANNEL) else { return 0.0 };
            return self.buses.get(k / 2).and_then(|b| b[k % 2].get(frame)).copied().unwrap_or(0.0);
        }
        self.data.get(frame * self.channels + channel).copied().unwrap_or(0.0)
    }
}

/// Lo que recibe una máquina en cada bloque.
pub struct ProcessContext<'a> {
    pub transport: &'a Transport,
    /// Salida estéreo principal. La máquina la sobrescribe (no suma).
    pub out_l: &'a mut [f32],
    pub out_r: &'a mut [f32],
    /// MIDI entrante, ordenado por frame.
    pub midi_in: &'a [MidiEvent],
    /// MIDI saliente; el host lo rutea.
    pub midi_out: &'a mut MidiBuffer,
    /// Las entradas de la interfaz de audio, para la máquina que las use.
    pub audio_in: AudioIn<'a>,
}

impl ProcessContext<'_> {
    pub fn frames(&self) -> usize {
        self.out_l.len()
    }
}

/// Mitad de tiempo real de una máquina. La mitad de UI vive en `tele-ui` y se
/// comunica con esta por un canal privado creado al instanciar la máquina.
pub trait Machine: Send {
    fn name(&self) -> &str;
    /// Se llama antes del primer `process`, fuera del hilo de audio.
    fn prepare(&mut self, sample_rate: f32, max_block: usize);
    /// Si le puede entrar el audio de otras máquinas: se procesa después que
    /// las que no, para oírlas en el mismo bloque.
    fn listens(&self) -> bool {
        false
    }
    fn process(&mut self, ctx: &mut ProcessContext);
    /// La afinación del proyecto: a cuántos Hz va el la de referencia. La
    /// siguen las que sintetizan a partir de notas. Se llama en el hilo de
    /// audio, entre dos `process`; sin este aviso, [`A4`].
    fn tuning(&mut self, _a4: f32) {}
    /// Suma en `l`/`r` lo que la máquina manda a la salida de escucha (CUE)
    /// en este bloque. Se llama después de `process`, en el hilo de audio.
    fn render_cue(&mut self, _l: &mut [f32], _r: &mut [f32]) {}
    /// La máquina suena en vivo, por una interfaz: cada bloque tiene que
    /// estar a tiempo, así que lo que pueda esperar un bloque, que espere.
    /// Sin este aviso (tests, renders) hace todo en el momento.
    fn realtime(&mut self, _on: bool) {}
    /// Qué salidas propias (bit `k` = la salida `k`: en teletrack, la pista
    /// `k`) se sacan aparte: dejan de sumarse a la salida principal y se
    /// piden con [`Machine::render_output`]. Se llama en el hilo de audio.
    fn split(&mut self, _mask: u32) {}
    /// Escribe en `l`/`r` lo que dio la salida apartada `out` en el último
    /// `process`. Se llama después de `process`, en el hilo de audio.
    fn render_output(&mut self, _out: usize, l: &mut [f32], r: &mut [f32]) {
        l.fill(0.0);
        r.fill(0.0);
    }
}
