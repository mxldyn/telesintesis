//! Ableton Link: la sesión de tempo que comparten por la red local los
//! programas que lo tienen (otra computadora con telesintesis, Live…). Acá
//! está lo que habla con la librería; cómo se sigue la sesión es del motor
//! ([`tele_engine::session`]).

use rusty_link::{AblLink, HostTimeFilter, SessionState};
use std::sync::Arc;
use tele_engine::session::{Session, Timeline, Want};

/// De a cuántas negras se alinean los que están en la sesión: un compás de
/// cuatro. El que arranca espera al compás de los demás.
pub const QUANTUM: f64 = 4.0;

/// La conexión con la sesión. Apagada no se anuncia ni escucha en la red.
pub struct Link {
    link: Arc<AblLink>,
}

impl Link {
    /// Sin prender todavía, con `tempo` para proponer si no hay nadie más.
    pub fn new(tempo: f64) -> Self {
        let link = AblLink::new(tempo);
        // Play y stop también se comparten.
        link.enable_start_stop_sync(true);
        Self { link: Arc::new(link) }
    }

    pub fn enable(&self, on: bool) {
        if self.link.is_enabled() != on {
            self.link.enable(on);
        }
    }

    pub fn enabled(&self) -> bool {
        self.link.is_enabled()
    }

    /// Cuántos más hay en la sesión.
    pub fn peers(&self) -> u64 {
        self.link.num_peers()
    }

    /// Lo que el motor sigue desde el hilo de audio.
    pub fn session(&self) -> Box<dyn Session> {
        Box::new(LinkSession { link: Arc::clone(&self.link), state: SessionState::new(), filter: HostTimeFilter::new(), samples: 0, playing: false })
    }
}

struct LinkSession {
    link: Arc<AblLink>,
    state: SessionState,
    /// A qué hora del sistema corresponde cada cuadro, sin el temblor de la
    /// hora a la que llega cada callback.
    filter: HostTimeFilter,
    samples: u64,
    /// Si la sesión sonaba en el callback anterior.
    playing: bool,
}

impl Session for LinkSession {
    fn begin(&mut self, frames: usize, _sample_rate: f32, delay: f64, want: Want) -> Timeline {
        let host = self.filter.sample_time_to_host_time(self.link.clock_micros().max(0), self.samples);
        self.samples += frames as u64;
        // La hora a la que suena el primer cuadro de este callback.
        let at = host + (delay * 1e6) as i64;
        self.link.capture_audio_session_state(&mut self.state);
        let mut changed = false;
        if let Some(tempo) = want.tempo {
            self.state.set_tempo(tempo, at);
            changed = true;
        }
        match want.play {
            // Play de acá: desde la negra cero, en el compás de los demás
            // (enseguida si no hay nadie).
            Some(true) => {
                self.state.set_is_playing_and_request_beat_at_time(true, at, 0.0, QUANTUM);
                (self.playing, changed) = (true, true);
            }
            Some(false) => {
                self.state.set_is_playing(false, at);
                changed = true;
            }
            None => {}
        }
        let playing = self.state.is_playing();
        if playing && !self.playing {
            // Arrancó otro: la negra cero, donde él arranca.
            self.state.request_beat_at_start_playing_time(0.0, QUANTUM);
            changed = true;
        }
        self.playing = playing;
        if changed {
            self.link.commit_audio_session_state(&self.state);
        }
        Timeline { tempo: self.state.tempo(), playing, beat: self.state.beat_at_time(at, QUANTUM), peers: self.link.num_peers() }
    }

    fn reset(&mut self) {
        self.filter.reset();
        self.samples = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sin prender (nada sale a la red): play arranca enseguida si no hay
    /// nadie más, la negra avanza al tempo de la sesión y stop la para.
    #[test]
    fn alone_it_starts_at_once_and_runs_at_its_tempo() {
        let link = Link::new(120.0);
        assert!(!link.enabled() && link.peers() == 0);
        let mut s = link.session();
        let (sr, frames) = (48_000.0, 480);
        let idle = s.begin(frames, sr, 0.0, Want::default());
        assert!(!idle.playing && idle.tempo == 120.0);
        let start = s.begin(frames, sr, 0.0, Want { play: Some(true), tempo: Some(90.0) });
        assert!(start.playing && start.tempo == 90.0 && start.beat.abs() < 1e-3, "{start:?}");
        std::thread::sleep(std::time::Duration::from_millis(200));
        let later = s.begin(frames, sr, 0.0, Want::default());
        // 200 ms a 90 BPM son 0,3 negras (con el margen del sleep).
        assert!(later.playing && later.beat > 0.25 && later.beat < 0.6, "{later:?}");
        let stop = s.begin(frames, sr, 0.0, Want { play: Some(false), tempo: None });
        assert!(!stop.playing);
    }
}
