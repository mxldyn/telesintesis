//! Seguir un MIDI clock que llega de afuera (esclavo): start, stop,
//! continue, song position y los 24 pulsos por negra, convertidos en un
//! [`Transport`] por bloque. También el reloj propio de cada máquina.

use crate::TEMPO_RANGE;
use std::time::Instant;
use tele_core::{MidiMsg, Transport};

/// De dónde toma el tiempo una máquina.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ClockSource {
    /// El transporte del composer (lo de siempre).
    #[default]
    Host,
    /// Su propio tempo; arranca y para con el composer.
    Internal,
    /// El clock que entra por un puerto MIDI (lugar de entrada del motor).
    Port(u8),
}

/// Pulsos por negra del MIDI clock.
const PPQ: f64 = 24.0;
/// Pulsos más juntos o más separados que esto no se toman para el tempo
/// (más de 600 BPM o menos de 12).
const MIN_PERIOD: f64 = 60.0 / (600.0 * PPQ);
const MAX_PERIOD: f64 = 60.0 / (12.0 * PPQ);
/// Cuánto pesa cada pulso nuevo en el promedio del período.
const SMOOTH: f64 = 0.12;
/// Con un error mayor que esto (en negras) se salta a donde dice el clock en
/// vez de alcanzarlo de a poco.
const SNAP: f64 = 0.25;

/// Lo que se sabe del clock de un puerto.
#[derive(Clone, Copy, Debug)]
pub struct ClockFollower {
    /// Entre un start (o continue) y un stop.
    running: bool,
    /// Pulsos llegados desde el start: el próximo pulso cae en `ticks / 24`.
    ticks: i64,
    /// Cuándo llegó el último pulso.
    last: Option<Instant>,
    /// Segundos por pulso, promediados (0 = todavía no se sabe).
    period: f64,
    /// Dónde está el que sigue, en negras, al empezar el próximo bloque.
    beat: f64,
    /// Pulsos recibidos desde siempre (para mostrar que llega clock).
    seen: u64,
}

impl Default for ClockFollower {
    fn default() -> Self {
        Self { running: false, ticks: 0, last: None, period: 0.0, beat: 0.0, seen: 0 }
    }
}

impl ClockFollower {
    /// Un mensaje que llegó por el puerto a la hora `at`. Los que no son de
    /// tiempo no hacen nada.
    pub fn message(&mut self, msg: &MidiMsg, at: Instant) {
        match msg.data[0] {
            0xFA => {
                (self.running, self.ticks, self.beat) = (true, 0, 0.0);
            }
            0xFB => self.running = true,
            0xFC => self.running = false,
            // Song position: en semicorcheas (6 pulsos cada una). Sólo vale detenido.
            0xF2 if !self.running && msg.len == 3 => {
                let sixteenths = msg.data[1] as i64 | (msg.data[2] as i64) << 7;
                self.ticks = sixteenths * 6;
                self.beat = self.ticks as f64 / PPQ;
            }
            0xF8 => {
                if let Some(prev) = self.last {
                    let dt = at.saturating_duration_since(prev).as_secs_f64();
                    if (MIN_PERIOD..MAX_PERIOD).contains(&dt) {
                        self.period = if self.period == 0.0 { dt } else { self.period + SMOOTH * (dt - self.period) };
                    }
                }
                self.last = Some(at);
                self.seen += 1;
                if self.running {
                    self.ticks += 1;
                }
            }
            _ => {}
        }
    }

    /// Tempo que marca el clock (o `fallback` si todavía no se sabe).
    pub fn tempo(&self, fallback: f64) -> f64 {
        if self.period > 0.0 { (60.0 / (self.period * PPQ)).clamp(TEMPO_RANGE.0, TEMPO_RANGE.1) } else { fallback }
    }

    /// Pulsos recibidos desde siempre.
    pub fn seen(&self) -> u64 {
        self.seen
    }

    /// Suena: hubo start y ya llegó el primer pulso.
    pub fn playing(&self) -> bool {
        self.running && self.ticks > 0
    }

    /// El transporte para un bloque de `frames` que empieza `now`, y avanza.
    /// Nunca va para atrás salvo que el error sea grande (un salto del que
    /// manda): así un paso no se dispara dos veces.
    pub fn block(&mut self, frames: usize, sample_rate: f32, now: Instant, fallback_tempo: f64) -> Transport {
        let tempo = self.tempo(fallback_tempo);
        let mut t = Transport { sample_rate, tempo, playing: self.playing(), beat: self.beat, beats_per_frame: 0.0 };
        if !t.playing {
            return t;
        }
        let nominal = tempo / 60.0 / sample_rate as f64;
        // Dónde dice el clock que estamos: el último pulso más lo que pasó
        // desde él (sin pasarse del pulso que sigue).
        let since = self.last.map_or(0.0, |l| now.saturating_duration_since(l).as_secs_f64());
        let fraction = if self.period > 0.0 { (since / self.period).min(1.0) } else { 0.0 };
        let target = ((self.ticks - 1) as f64 + fraction) / PPQ;
        if (target - self.beat).abs() > SNAP {
            self.beat = target;
        }
        let frames_f = frames.max(1) as f64;
        let end = target + nominal * frames_f;
        t.beat = self.beat;
        t.beats_per_frame = ((end - self.beat) / frames_f).clamp(0.0, 2.0 * nominal);
        self.beat += t.beats_per_frame * frames_f;
        t
    }
}

/// El reloj de una máquina que no sigue al composer tal cual.
#[derive(Clone, Copy, Debug, Default)]
pub struct MachineClock {
    pub source: ClockSource,
    /// Tempo propio, para [`ClockSource::Internal`].
    pub tempo: f64,
    /// Dónde va el reloj propio, en negras.
    beat: f64,
    playing: bool,
}

impl MachineClock {
    /// Cambia de fuente. Al soltarse del composer o de un puerto, el reloj
    /// propio sigue desde donde iba (`now` es el transporte que seguía).
    pub fn set(&mut self, source: ClockSource, tempo: f64, now: &Transport) {
        if source == ClockSource::Internal && self.source != ClockSource::Internal {
            (self.beat, self.playing) = (now.beat, now.playing);
        }
        self.source = source;
        self.tempo = tempo.clamp(TEMPO_RANGE.0, TEMPO_RANGE.1);
    }

    /// El transporte propio para un bloque: arranca (desde cero) y para con
    /// `host`, pero corre a su tempo (empujado esa fracción, como él).
    pub fn internal(&mut self, host: &Transport, frames: usize, nudge: f64) -> Transport {
        if host.playing && !self.playing {
            self.beat = host.beat;
        }
        self.playing = host.playing;
        let tempo = self.tempo * (1.0 + nudge);
        let bpf = if self.playing { tempo / 60.0 / host.sample_rate as f64 } else { 0.0 };
        let t = Transport { sample_rate: host.sample_rate, tempo, playing: self.playing, beat: self.beat, beats_per_frame: bpf };
        self.beat += bpf * frames as f64;
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const SR: f32 = 48_000.0;

    /// Manda el clock de `bpm` durante `beats` negras, en bloques de 480
    /// frames, y devuelve lo que vio el seguidor en cada bloque.
    fn follow(bpm: f64, beats: usize) -> Vec<Transport> {
        let mut f = ClockFollower::default();
        let t0 = Instant::now();
        let tick = Duration::from_secs_f64(60.0 / bpm / 24.0);
        let block = Duration::from_secs_f64(480.0 / SR as f64);
        f.message(&MidiMsg::realtime(0xFA), t0);
        let mut next_tick = 0u32;
        let mut out = Vec::new();
        let blocks = (beats as f64 * 60.0 / bpm / block.as_secs_f64()) as u32;
        for b in 0..blocks {
            let now = t0 + block * b;
            while t0 + tick * next_tick <= now {
                f.message(&MidiMsg::realtime(0xF8), t0 + tick * next_tick);
                next_tick += 1;
            }
            out.push(f.block(480, SR, now, 120.0));
        }
        out
    }

    #[test]
    fn it_finds_the_tempo_and_keeps_up_with_the_position() {
        let seen = follow(132.0, 8);
        let last = seen.last().unwrap();
        assert!((last.tempo - 132.0).abs() < 0.5, "{}", last.tempo);
        assert!(last.playing);
        // Ocho negras a 132: el último bloque empieza cerca de la negra 8.
        assert!((last.beat - 8.0).abs() < 0.1, "{}", last.beat);
        // Nunca para atrás.
        assert!(seen.windows(2).all(|w| w[1].beat >= w[0].beat));
    }

    #[test]
    fn start_waits_for_the_first_pulse_and_stop_stops() {
        let mut f = ClockFollower::default();
        let t0 = Instant::now();
        f.message(&MidiMsg::realtime(0xFA), t0);
        assert!(!f.block(480, SR, t0, 120.0).playing, "sin pulso todavía");
        f.message(&MidiMsg::realtime(0xF8), t0);
        let t = f.block(480, SR, t0, 120.0);
        assert!(t.playing && t.beat == 0.0, "el primer pulso es el principio");
        f.message(&MidiMsg::realtime(0xFC), t0);
        assert!(!f.block(480, SR, t0, 120.0).playing);
        // Continue sigue desde donde estaba.
        f.message(&MidiMsg::realtime(0xFB), t0);
        f.message(&MidiMsg::realtime(0xF8), t0);
        assert!(f.block(480, SR, t0, 120.0).playing);
    }

    #[test]
    fn song_position_moves_the_start_point() {
        let mut f = ClockFollower::default();
        let t0 = Instant::now();
        // Semicorchea 16 = negra 4.
        f.message(&MidiMsg::new(&[0xF2, 16, 0]).unwrap(), t0);
        f.message(&MidiMsg::realtime(0xFB), t0);
        f.message(&MidiMsg::realtime(0xF8), t0);
        assert_eq!(f.block(480, SR, t0, 120.0).beat, 4.0);
    }

    #[test]
    fn the_own_clock_runs_at_its_tempo_and_starts_with_the_host() {
        let host = |playing: bool, beat: f64| Transport { sample_rate: SR, tempo: 120.0, playing, beat, beats_per_frame: 0.0 };
        let mut c = MachineClock::default();
        c.set(ClockSource::Internal, 90.0, &host(false, 0.0));
        assert!(!c.internal(&host(false, 0.0), 480, 0.0).playing);
        // Un segundo a 90 BPM = 1,5 negras.
        let mut last = c.internal(&host(true, 0.0), 480, 0.0);
        for _ in 0..100 {
            last = c.internal(&host(true, 0.0), 480, 0.0);
        }
        assert!((last.beat - 1.5).abs() < 1e-6, "{}", last.beat);
        assert_eq!(last.tempo, 90.0);
        // Soltarse con la máquina sonando sigue desde donde iba.
        let mut d = MachineClock::default();
        d.set(ClockSource::Internal, 100.0, &host(true, 7.25));
        assert_eq!(d.internal(&host(true, 7.5), 480, 0.0).beat, 7.25);
    }
}
