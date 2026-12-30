use crate::SilenceTracker;
use teleplug::{Descriptor, Link, ParamInfo, Plugin, Status, Transport, Unit};

/// Retardo máximo en segundos.
const MAX_DELAY: f32 = 4.0;

/// Cuánto dura el fundido del modo FADE, en segundos.
const FADE_SECS: f32 = 0.03;

/// Qué pasa con lo que ya suena cuando cambia el tiempo.
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// El retardo se desliza: el eco cambia de tono, como una cinta.
    Tape,
    /// Salta al tiempo nuevo ya mismo.
    Jump,
    /// Funde del tiempo viejo al nuevo, sin cambio de tono.
    Fade,
}

/// Lectura de un canal: el retardo actual y, en un fundido, el que viene.
#[derive(Clone, Copy)]
struct Tap {
    /// Retardo en samples.
    delay: f32,
    next: f32,
    /// Avance del fundido hacia `next` (0 = no hay).
    fade: f32,
}

impl Tap {
    fn at(delay: f32) -> Self {
        Self { delay, next: delay, fade: 0.0 }
    }

    /// Acerca la lectura a `target` según el modo. `step` es cuánto avanza un
    /// fundido por sample.
    #[inline]
    fn follow(&mut self, target: f32, mode: Mode, step: f32) {
        match mode {
            Mode::Tape => (self.delay, self.fade) = (self.delay + (target - self.delay) * 0.0005, 0.0),
            Mode::Jump => (self.delay, self.fade) = (target, 0.0),
            Mode::Fade => {
                if self.fade > 0.0 {
                    self.fade += step;
                    if self.fade >= 1.0 {
                        (self.delay, self.fade) = (self.next, 0.0);
                    }
                } else if (target - self.delay).abs() > 0.5 {
                    (self.next, self.fade) = (target, step);
                }
            }
        }
    }

    #[inline]
    fn read(&self, buf: &[f32], write: usize) -> f32 {
        let at = |delay: f32| {
            let n = buf.len();
            let pos = write as f32 + n as f32 - delay;
            let i = pos as usize;
            let (a, b) = (buf[i % n], buf[(i + 1) % n]);
            a + (b - a) * (pos - i as f32)
        };
        if self.fade > 0.0 { at(self.delay) * (1.0 - self.fade) + at(self.next) * self.fade } else { at(self.delay) }
    }
}

/// Delay estéreo sincronizado al tempo, con un tiempo por canal (o el mismo,
/// con SYNC), tres maneras de cambiarlo (cinta, salto, fundido), ping-pong y
/// saturación suave en la realimentación. El seco pasa siempre; MIX es el
/// nivel del eco (como un envío).
pub struct Delay {
    sample_rate: f32,
    buf: [Vec<f32>; 2],
    write: usize,
    taps: [Tap; 2],
    /// Tiempo de cada canal, en semicorcheas.
    steps: [f32; 2],
    /// Los dos canales usan el tiempo del izquierdo.
    sync: bool,
    mode: Mode,
    ping: bool,
    feedback: f32,
    mix: f32,
    /// MIX es lo que entra a la línea, no lo que sale de ella.
    send: bool,
    /// Cuánto del seco pasa: 1 normal, 0 sólo el eco.
    dry: f32,
    silence: SilenceTracker,
}

/// Tiempos musicales a los que se pega TIME, en semicorcheas, con su nombre
/// como fracción de redonda (los tresillos no caen en la grilla de la perilla).
const TIMES: [(f32, &str); 15] = [
    (0.25, "1/64"),
    (0.5, "1/32"),
    (2.0 / 3.0, "1/24"),
    (1.0, "1/16"),
    (4.0 / 3.0, "1/12"),
    (1.5, "3/32"),
    (2.0, "1/8"),
    (8.0 / 3.0, "1/6"),
    (3.0, "3/16"),
    (4.0, "1/4"),
    (16.0 / 3.0, "1/3"),
    (6.0, "3/8"),
    (8.0, "1/2"),
    (12.0, "3/4"),
    (16.0, "1/1"),
];

impl Plugin for Delay {
    fn descriptor() -> Descriptor {
        Descriptor {
            graph: None,
            links: vec![Link { toggle: "sync".into(), params: vec!["time".into(), "timer".into()] }],
            id: "tele.delay".into(),
            name: "Delay".into(),
            version: "1.0.0".into(),
            author: "telesintesis".into(),
            description: "Delay estéreo sincronizado al tempo".into(),
            params: vec![
                ParamInfo::linear("time", "TM L", "Tiempo del canal izquierdo", 0.125, 16.0, 3.0).unit(Unit::Steps).snaps(&TIMES),
                ParamInfo::linear("timer", "TM R", "Tiempo del canal derecho", 0.125, 16.0, 3.0).unit(Unit::Steps).snaps(&TIMES),
                ParamInfo::toggle("sync", "SYNC", "Un solo tiempo para los dos canales", true),
                ParamInfo::linear("fb", "FB", "Realimentación", 0.0, 98.0, 38.0).unit(Unit::Percent),
                ParamInfo::linear("mix", "MIX", "Nivel del eco", 0.0, 100.0, 0.0).unit(Unit::Percent),
                ParamInfo::toggle("send", "SEND", "MIX como envío (el SEND del delay del Octatrack): dice cuánto entra al delay y, al cerrarlo, los ecos siguen sonando", false),
                ParamInfo::choice("mode", "MODE", "Al cambiar el tiempo: cinta (cambia el tono), salto o fundido", &["TAPE", "JUMP", "FADE"], 0),
                ParamInfo::toggle("ping", "PING", "Ping-pong: el eco rebota de un canal al otro", false),
                ParamInfo::toggle("wet", "WET", "Sólo el eco, sin el seco (para canales de retorno)", false),
            ],
        }
    }

    fn new(sample_rate: f32, _max_block: usize) -> Self {
        let n = (sample_rate * MAX_DELAY) as usize + 2;
        Self {
            sample_rate,
            buf: [vec![0.0; n], vec![0.0; n]],
            write: 0,
            taps: [Tap::at(sample_rate * 0.375); 2],
            steps: [3.0; 2],
            sync: true,
            mode: Mode::Tape,
            ping: false,
            feedback: 0.38,
            mix: 0.0,
            send: false,
            dry: 1.0,
            silence: SilenceTracker::default(),
        }
    }

    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            0 => self.steps[0] = value,
            1 => self.steps[1] = value,
            2 => self.sync = value >= 0.5,
            3 => self.feedback = value / 100.0,
            4 => self.mix = value / 100.0,
            5 => self.send = value >= 0.5,
            6 => self.mode = [Mode::Tape, Mode::Jump, Mode::Fade][(value.round() as usize).min(2)],
            7 => self.ping = value >= 0.5,
            8 => self.dry = if value >= 0.5 { 0.0 } else { 1.0 },
            _ => {}
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32], t: &Transport) -> Status {
        let input_quiet = SilenceTracker::quiet(left, right);
        let n = self.buf[0].len();
        let target = [0, 1].map(|c| {
            let steps = self.steps[if self.sync { 0 } else { c }];
            (t.steps_to_secs(steps) * self.sample_rate).clamp(1.0, (n - 2) as f32)
        });
        let step = 1.0 / (FADE_SECS * self.sample_rate);
        // Con SEND, MIX es cuánto entra a la línea, y los ecos salen enteros.
        let (feed, wet) = if self.send { (self.mix, 1.0) } else { (1.0, self.mix) };
        for (xl, xr) in left.iter_mut().zip(right.iter_mut()) {
            let out = [0, 1].map(|c| {
                self.taps[c].follow(target[c], self.mode, step);
                self.taps[c].read(&self.buf[c], self.write)
            });
            // Ping-pong: la entrada va a la línea izquierda y cada línea
            // alimenta a la otra, así el eco alterna de lado.
            let (wl, wr) = if self.ping {
                ((*xl + *xr) * 0.5 * feed + out[1] * self.feedback, out[0] * self.feedback)
            } else {
                (*xl * feed + out[0] * self.feedback, *xr * feed + out[1] * self.feedback)
            };
            self.buf[0][self.write] = wl.tanh();
            self.buf[1][self.write] = wr.tanh();
            self.write = (self.write + 1) % n;
            *xl = *xl * self.dry + out[0] * wet;
            *xr = *xr * self.dry + out[1] * wet;
        }
        // Silencio garantizado tras un buffer entero sin señal.
        Status { silent: self.silence.update(input_quiet, left, right, n) }
    }

    fn reset(&mut self) {
        for b in self.buf.iter_mut() {
            b.fill(0.0);
        }
        self.silence.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: Transport = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };

    /// Un delay con eco al 100 %, sin realimentación, ya parado en sus tiempos
    /// (una semicorchea = 6000 samples a 120 BPM).
    fn delay(set: &[(usize, f32)]) -> Delay {
        let mut d = Delay::new(48_000.0, 512);
        for &(i, v) in [(3, 0.0), (4, 100.0)].iter().chain(set) {
            d.set_param(i, v);
        }
        for c in 0..2 {
            d.taps[c] = Tap::at(6000.0 * d.steps[if d.sync { 0 } else { c }]);
        }
        d
    }

    fn run(d: &mut Delay, l: &mut [f32], r: &mut [f32]) {
        for (cl, cr) in l.chunks_mut(512).zip(r.chunks_mut(512)) {
            d.process(cl, cr, &T);
        }
    }

    /// Un impulso en los dos canales.
    fn click(n: usize) -> (Vec<f32>, Vec<f32>) {
        let mut x = vec![0.0; n];
        x[0] = 1.0;
        (x.clone(), x)
    }

    fn first_echo(x: &[f32]) -> Option<usize> {
        x[1..].iter().position(|v| v.abs() > 0.1).map(|p| p + 1)
    }

    #[test]
    fn echoes_after_the_synced_time() {
        let mut d = delay(&[(0, 1.0)]);
        let (mut l, mut r) = click(48_000);
        run(&mut d, &mut l, &mut r);
        assert_eq!((first_echo(&l), first_echo(&r)), (Some(6000), Some(6000)));
    }

    #[test]
    fn each_channel_has_its_time_unless_they_are_synced() {
        // Con SYNC, el derecho usa el tiempo del izquierdo.
        let mut d = delay(&[(0, 1.0), (1, 2.0)]);
        let (mut l, mut r) = click(48_000);
        run(&mut d, &mut l, &mut r);
        assert_eq!((first_echo(&l), first_echo(&r)), (Some(6000), Some(6000)));
        let mut d = delay(&[(0, 1.0), (1, 2.0), (2, 0.0)]);
        let (mut l, mut r) = click(48_000);
        run(&mut d, &mut l, &mut r);
        assert_eq!((first_echo(&l), first_echo(&r)), (Some(6000), Some(12_000)));
    }

    #[test]
    fn ping_pong_bounces_the_echo_from_side_to_side() {
        let mut d = delay(&[(0, 1.0), (3, 50.0), (7, 1.0)]);
        let (mut l, mut r) = click(48_000);
        run(&mut d, &mut l, &mut r);
        // Primero a la izquierda, después a la derecha, y vuelve.
        assert!(l[6000] > 0.5 && r[6000].abs() < 1e-6, "{} {}", l[6000], r[6000]);
        assert!(r[12_000] > 0.2 && l[12_000].abs() < 1e-6, "{} {}", l[12_000], r[12_000]);
        assert!(l[18_000] > 0.1 && r[18_000].abs() < 1e-6, "{} {}", l[18_000], r[18_000]);
    }

    /// Un tono que entra al delay y al que se le cambia el tiempo a mitad de
    /// camino: devuelve el tiempo de lectura medio segundo después y cuánto
    /// se apartó la frecuencia del eco durante el cambio.
    fn change_time(mode: f32) -> (f32, f32) {
        let mut d = delay(&[(0, 4.0), (6, mode)]);
        let n = 48_000;
        let tone = |i: usize| (i as f32 * 2.0 * std::f32::consts::PI * 480.0 / 48_000.0).sin() * 0.5;
        let (mut l, mut r): (Vec<f32>, Vec<f32>) = ((0..n).map(tone).collect(), (0..n).map(tone).collect());
        d.set_param(8, 1.0);
        run(&mut d, &mut l, &mut r);
        d.set_param(0, 2.0);
        let (mut l, mut r): (Vec<f32>, Vec<f32>) = ((n..n + 24_000).map(tone).collect(), (n..n + 24_000).map(tone).collect());
        run(&mut d, &mut l, &mut r);
        // Cruces por cero en el primer cuarto de segundo: 480 Hz dan 240.
        let crossings = l[..12_000].windows(2).filter(|w| (w[0] < 0.0) != (w[1] < 0.0)).count() as f32;
        (d.taps[0].delay, (crossings - 240.0).abs())
    }

    #[test]
    fn the_mode_says_how_the_time_changes() {
        let (tape, jump, fade) = (change_time(0.0), change_time(1.0), change_time(2.0));
        // Salto y fundido ya están en el tiempo nuevo; la cinta va llegando.
        assert_eq!((jump.0, fade.0), (12_000.0, 12_000.0));
        assert!(tape.0 > 12_000.0 && tape.0 < 12_100.0, "{}", tape.0);
        // La cinta cambia el tono mientras se desliza; el fundido no.
        assert!(tape.1 > 20.0 && fade.1 <= 3.0, "cinta {} fundido {}", tape.1, fade.1);
    }
}
