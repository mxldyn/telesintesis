//! El mixer: 16 canales fijos y el principal.
//!
//! Cada canal toma una fuente (una máquina o una entrada de audio externa),
//! más todo lo que otros canales le manden; pasa por su ganancia de entrada,
//! su cadena de efectos, su volumen y pan; y sale al principal, a otro canal
//! o a un par de salidas físicas. Tiene dos envíos (A y B), cada uno con su
//! destino y tomado antes (PRE) o después (POST) del fader. Un "retorno" es
//! simplemente un canal que recibe envíos.
//!
//! El principal es una tira más, sin fuente ni envíos: suma lo que los canales
//! le mandan y lo pasa por su propia ganancia de entrada, sus efectos y su
//! volumen antes de sacarlo por el par de salidas físicas que se le elija. En
//! los métodos que piden un canal, se lo nombra con [`MASTER`].
//!
//! Los canales se procesan en orden de dependencias, así que mandar de un
//! canal a otro no agrega latencia. Sólo si hay un ciclo (el delay manda a la
//! reverb y la reverb al delay) el tramo que cierra el ciclo llega con
//! `MAX_BLOCK` frames de retardo, exactos y sin cortes entre bloques.

use crate::MAX_BLOCK;
use teleplug::eq3::{self, Eq3};
use teleplug::{Instance, Transport};

pub const CHANNELS: usize = 16;
/// El principal, donde se pide un número de canal.
pub const MASTER: usize = CHANNELS;
/// Efectos en serie por canal.
pub const FX_SLOTS: usize = 4;
/// Pares de salidas físicas que se llegan a usar (32 canales): el 0 es el
/// principal.
pub const OUT_PAIRS: usize = 16;

pub type Stereo = [[f32; MAX_BLOCK]; 2];
const RING: usize = MAX_BLOCK * 2;
/// Suavizado de volumen, pan y envíos (por sample).
const SLEW: f32 = 0.002;
/// Diferencia bajo la cual una ganancia ya llegó a destino.
const SETTLED: f32 = 1e-5;

/// De dónde toma audio un canal (además de lo que le manden).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Source {
    #[default]
    None,
    Machine(u8),
    /// Par de entradas de audio externas.
    ExtIn(u8),
}

/// A dónde va la salida de un canal o un envío.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Dest {
    #[default]
    None,
    Master,
    Channel(u8),
    /// Par de salidas físicas (0 = salidas 1/2, 1 = salidas 3/4…), sin pasar
    /// por el principal. Como salida del principal, el par por el que sale.
    Out(u8),
}

struct Chan {
    source: Source,
    output: Dest,
    send_to: [Dest; 2],
    volume: f32,
    mute: bool,
    /// 0 = izquierda, 0.5 = centro, 1 = derecha.
    pan: f32,
    send: [f32; 2],
    /// Los envíos que salen antes del fader (PRE) en vez de después.
    send_pre: [bool; 2],
    /// Ganancia de entrada (lineal, 1 = no actúa) y por dónde va la suavizada.
    in_gain: f32,
    in_gain_now: f32,
    /// Ganancias suavizadas: izquierda, derecha.
    gain: [f32; 2],
    send_gain: [f32; 2],
    /// Pico de lo que sale (después del fader y el pan): izquierda, derecha.
    peak: [f32; 2],
    /// Pico de lo que entra a la cadena, después de la ganancia de entrada.
    in_peak: [f32; 2],
    /// Ecualizador de tres bandas (graves, medios, agudos).
    eq: Eq3,
    /// Dónde se cruzan sus bandas, en Hz: graves con medios, medios con agudos.
    eq_cross: (f32, f32),
    fx: [Option<Box<dyn Instance>>; FX_SLOTS],
    /// Los efectos avisaron que quedaron en silencio (sin entrada no hay que correrlos).
    fx_silent: bool,
    /// Otro canal escribió en su bus en este bloque.
    fed: bool,
    /// Frames pendientes en el anillo de realimentación.
    ring_left: usize,
}

impl Chan {
    fn new() -> Self {
        Self {
            source: Source::None,
            output: Dest::Master,
            send_to: [Dest::None; 2],
            volume: 1.0,
            mute: false,
            pan: 0.5,
            send: [0.0; 2],
            send_pre: [false; 2],
            in_gain: 1.0,
            in_gain_now: 1.0,
            gain: [1.0; 2],
            send_gain: [0.0; 2],
            peak: [0.0; 2],
            in_peak: [0.0; 2],
            eq: Eq3::default(),
            eq_cross: (eq3::LOW_HZ, eq3::HIGH_HZ),
            fx: [const { None }; FX_SLOTS],
            fx_silent: true,
            fed: false,
            ring_left: 0,
        }
    }

    /// Ganancia objetivo de cada lado: volumen, mute y balance.
    fn target(&self) -> [f32; 2] {
        let v = if self.mute { 0.0 } else { self.volume };
        [v * (2.0 - 2.0 * self.pan).min(1.0), v * (2.0 * self.pan).min(1.0)]
    }
}

/// Ganancia de una banda del ecualizador para su perilla (0..127): en el
/// medio (64) no actúa, al mínimo la banda desaparece y al máximo sube 6 dB,
/// como en un mixer de DJ.
pub fn eq_gain(value: u8) -> f32 {
    match value.min(127) {
        64 => 1.0,
        v if v < 64 => eq3::gain(v as f32 / 128.0),
        v => eq3::gain(0.5 + (v - 64) as f32 / 126.0),
    }
}

/// Los Hz de un cruce del ecualizador para su perilla (0..127): en el medio
/// (64) está en `center` y de punta a punta va de un tercio a tres veces eso.
pub fn eq_cross_hz(value: u8, center: f32) -> f32 {
    center * 3.2f32.powf((value.min(127) as f32 - 64.0) / 64.0)
}

/// El pico de `buf`, si supera a `so_far`.
#[inline]
fn peak_of(buf: &[f32], so_far: f32) -> f32 {
    buf.iter().fold(so_far, |p, x| p.max(x.abs()))
}

/// Multiplica `buf` por una ganancia que se acerca a `target`.
#[inline]
fn apply_gain(buf: &mut [f32], gain: &mut f32, target: f32) {
    if (*gain - target).abs() < SETTLED {
        *gain = target;
        if target != 1.0 {
            for x in buf.iter_mut() {
                *x *= target;
            }
        }
    } else {
        for x in buf.iter_mut() {
            *gain += (target - *gain) * SLEW;
            *x *= *gain;
        }
    }
}

/// Suma `src · ganancia` en `dst`, con la ganancia acercándose a `target`.
#[inline]
fn add_scaled(dst: &mut [f32], src: &[f32], gain: &mut f32, target: f32) {
    if (*gain - target).abs() < SETTLED {
        *gain = target;
        for (d, s) in dst.iter_mut().zip(src) {
            *d += s * target;
        }
    } else {
        for (d, s) in dst.iter_mut().zip(src) {
            *gain += (target - *gain) * SLEW;
            *d += s * *gain;
        }
    }
}

/// Suma el par `wl`/`wr` en `dl`/`dr` con una ganancia que va de `start`
/// hacia `level`. Devuelve dónde quedó la ganancia.
fn mix_into(dl: &mut [f32], dr: &mut [f32], wl: &[f32], wr: &[f32], start: f32, level: f32) -> f32 {
    let mut gain = start;
    add_scaled(dl, wl, &mut gain, level);
    let end = gain;
    gain = start;
    add_scaled(dr, wr, &mut gain, level);
    end
}

pub struct Mixer {
    /// Los canales y, al final, el principal.
    ch: [Chan; CHANNELS + 1],
    /// Orden de proceso y posición de cada canal en él.
    order: [u8; CHANNELS],
    rank: [u8; CHANNELS],
    /// Lo que cada canal recibe de otros en este bloque.
    bus: Box<[Stereo; CHANNELS]>,
    /// Lo que llega por un ciclo: se lee `MAX_BLOCK` frames después.
    ring: Box<[[[f32; RING]; 2]; CHANNELS]>,
    ring_pos: usize,
    work: Box<Stereo>,
    /// Lo que los canales mandan al principal en este bloque.
    main: Box<Stereo>,
    outs: Box<[Stereo; OUT_PAIRS]>,
}

impl Default for Mixer {
    fn default() -> Self {
        Self::new()
    }
}

impl Mixer {
    /// Reserva todo acá (fuera del hilo de audio). Arranca con los canales sin
    /// fuente, saliendo al principal y con los envíos sin destino.
    pub fn new() -> Self {
        let mut ch: [Chan; CHANNELS + 1] = std::array::from_fn(|_| Chan::new());
        (ch[MASTER].volume, ch[MASTER].gain) = (0.8, [0.8; 2]);
        Self {
            ch,
            order: std::array::from_fn(|i| i as u8),
            rank: std::array::from_fn(|i| i as u8),
            bus: Box::new([[[0.0; MAX_BLOCK]; 2]; CHANNELS]),
            ring: Box::new([[[0.0; RING]; 2]; CHANNELS]),
            ring_pos: 0,
            work: Box::new([[0.0; MAX_BLOCK]; 2]),
            main: Box::new([[0.0; MAX_BLOCK]; 2]),
            outs: Box::new([[[0.0; MAX_BLOCK]; 2]; OUT_PAIRS]),
        }
    }

    pub fn set_source(&mut self, ch: usize, source: Source) {
        if let Some(c) = self.ch.get_mut(ch) {
            c.source = source;
        }
    }

    /// A dónde sale un canal. Para el principal ([`MASTER`]), el par de
    /// salidas físicas: `Dest::Out(k)`; cualquier otra cosa es el primero.
    pub fn set_output(&mut self, ch: usize, dest: Dest) {
        if let Some(c) = self.ch.get_mut(ch) {
            c.output = dest;
            self.reorder();
        }
    }

    pub fn set_send_dest(&mut self, ch: usize, send: usize, dest: Dest) {
        if let Some(c) = self.ch.get_mut(ch) {
            c.send_to[send & 1] = dest;
            self.reorder();
        }
    }

    /// Volumen lineal (1 = unidad).
    pub fn set_volume(&mut self, ch: usize, volume: f32) {
        if let Some(c) = self.ch.get_mut(ch) {
            c.volume = volume.max(0.0);
        }
    }

    pub fn set_mute(&mut self, ch: usize, on: bool) {
        if let Some(c) = self.ch.get_mut(ch) {
            c.mute = on;
        }
    }

    /// Ganancia lineal de una banda del ecualizador del canal (0 = graves,
    /// 1 = medios, 2 = agudos; 1.0 = no actúa).
    pub fn set_eq(&mut self, ch: usize, band: usize, gain: f32) {
        if let Some(c) = self.ch.get_mut(ch)
            && band < 3
        {
            c.eq.target[band] = gain.max(0.0);
        }
    }

    /// Dónde se cruzan las bandas del ecualizador del canal, en Hz.
    pub fn set_eq_cross(&mut self, ch: usize, low_hz: f32, high_hz: f32) {
        if let Some(c) = self.ch.get_mut(ch) {
            c.eq_cross = (low_hz.clamp(20.0, 2000.0), high_hz.clamp(500.0, 16_000.0));
        }
    }

    pub fn set_pan(&mut self, ch: usize, pan: f32) {
        if let Some(c) = self.ch.get_mut(ch) {
            c.pan = pan.clamp(0.0, 1.0);
        }
    }

    /// Nivel lineal de un envío (0 = nada, 1 = unidad).
    pub fn set_send(&mut self, ch: usize, send: usize, level: f32) {
        if let Some(c) = self.ch.get_mut(ch) {
            c.send[send & 1] = level.max(0.0);
        }
    }

    /// El envío sale antes del fader (PRE: no lo mueven el volumen ni el pan,
    /// pero sí lo calla el mute) o después (POST).
    pub fn set_send_pre(&mut self, ch: usize, send: usize, pre: bool) {
        if let Some(c) = self.ch.get_mut(ch) {
            c.send_pre[send & 1] = pre;
        }
    }

    /// Ganancia de entrada lineal (1 = no actúa): escala todo lo que entra al
    /// canal, antes de los efectos.
    pub fn set_gain(&mut self, ch: usize, gain: f32) {
        if let Some(c) = self.ch.get_mut(ch) {
            c.in_gain = gain.max(0.0);
        }
    }

    /// Volumen lineal del principal (1 = unidad).
    pub fn set_master(&mut self, level: f32) {
        self.ch[MASTER].volume = level.max(0.0);
    }

    /// Pone (o saca) un efecto y devuelve el que estaba, para liberarlo fuera
    /// del hilo de audio.
    pub fn set_fx(&mut self, ch: usize, slot: usize, fx: Option<Box<dyn Instance>>) -> Option<Box<dyn Instance>> {
        let c = self.ch.get_mut(ch)?;
        let old = std::mem::replace(c.fx.get_mut(slot)?, fx);
        c.fx_silent = false;
        old
    }

    pub fn set_fx_param(&mut self, ch: usize, slot: usize, param: usize, value: f32) {
        if let Some(Some(fx)) = self.ch.get_mut(ch).and_then(|c| c.fx.get_mut(slot)) {
            fx.set_param(param, value);
        }
    }

    /// Pico de un canal (después del fader) desde el último [`Mixer::clear_peaks`].
    pub fn peak(&self, ch: usize) -> f32 {
        let [l, r] = self.peaks(ch);
        l.max(r)
    }

    /// El mismo pico, de cada lado (izquierda, derecha): es lo que muestra
    /// un medidor estéreo, y donde se ve el pan.
    pub fn peaks(&self, ch: usize) -> [f32; 2] {
        self.ch.get(ch).map_or([0.0; 2], |c| c.peak)
    }

    /// Pico de lo que entra a la cadena de un canal (después de su ganancia
    /// de entrada) desde el último [`Mixer::clear_peaks`].
    pub fn in_peak(&self, ch: usize) -> f32 {
        let [l, r] = self.in_peaks(ch);
        l.max(r)
    }

    /// El pico de entrada de cada lado (izquierda, derecha).
    pub fn in_peaks(&self, ch: usize) -> [f32; 2] {
        self.ch.get(ch).map_or([0.0; 2], |c| c.in_peak)
    }

    pub fn clear_peaks(&mut self) {
        for c in self.ch.iter_mut() {
            c.peak = [0.0; 2];
            c.in_peak = [0.0; 2];
        }
    }

    /// Salida de un par físico (0 = principal) del último bloque.
    pub fn out(&self, pair: usize) -> (&[f32], &[f32]) {
        let o = &self.outs[pair.min(OUT_PAIRS - 1)];
        (&o[0], &o[1])
    }

    /// Par físico por el que sale el principal.
    pub fn master_out(&self) -> usize {
        match self.ch[MASTER].output {
            Dest::Out(pair) => pair as usize,
            _ => 0,
        }
    }

    /// Suma una señal directo a un par físico, después del master (la
    /// escucha previa no pasa por los canales).
    pub fn add_to_out(&mut self, pair: usize, l: &[f32], r: &[f32], gain: f32) {
        let [ol, or] = &mut self.outs[pair.min(OUT_PAIRS - 1)];
        for (o, x) in ol.iter_mut().zip(l) {
            *o += x * gain;
        }
        for (o, x) in or.iter_mut().zip(r) {
            *o += x * gain;
        }
    }

    /// Canales a los que `ch` manda audio (salida y envíos).
    fn targets(&self, ch: usize) -> impl Iterator<Item = usize> {
        let c = &self.ch[ch];
        [c.output, c.send_to[0], c.send_to[1]].into_iter().filter_map(move |d| match d {
            Dest::Channel(j) if (j as usize) < CHANNELS && j as usize != ch => Some(j as usize),
            _ => None,
        })
    }

    /// Recalcula el orden: cada canal después de los que le mandan. Los que
    /// forman un ciclo quedan al final, por número.
    fn reorder(&mut self) {
        let mut indeg = [0u8; CHANNELS];
        for i in 0..CHANNELS {
            for j in self.targets(i) {
                indeg[j] += 1;
            }
        }
        let mut done = [false; CHANNELS];
        let mut n = 0;
        while n < CHANNELS {
            let next = (0..CHANNELS).find(|&i| !done[i] && indeg[i] == 0).or_else(|| (0..CHANNELS).find(|&i| !done[i]));
            let Some(i) = next else { break };
            done[i] = true;
            self.order[n] = i as u8;
            self.rank[i] = n as u8;
            n += 1;
            for j in self.targets(i) {
                indeg[j] = indeg[j].saturating_sub(1);
            }
        }
    }

    /// Procesa un bloque de `frames` (≤ `MAX_BLOCK`). `machines` y `ext` son
    /// las salidas de las máquinas y las entradas externas de este bloque.
    pub fn process(&mut self, frames: usize, machines: &[Stereo], ext: &[Stereo], transport: &Transport) {
        let n = frames.min(MAX_BLOCK);
        for o in self.outs.iter_mut() {
            o[0][..n].fill(0.0);
            o[1][..n].fill(0.0);
        }
        self.main[0][..n].fill(0.0);
        self.main[1][..n].fill(0.0);
        let Self { ch, order, rank, bus, ring, ring_pos, work, main, outs } = self;
        let [wl, wr] = &mut **work;
        let (wl, wr) = (&mut wl[..n], &mut wr[..n]);

        for &i in order.iter() {
            let i = i as usize;
            let source = match ch[i].source {
                Source::Machine(m) => machines.get(m as usize),
                Source::ExtIn(e) => ext.get(e as usize),
                Source::None => None,
            };
            let (fed, ringing) = (ch[i].fed, ch[i].ring_left > 0);
            let has_fx = ch[i].fx.iter().any(Option::is_some);
            // Sin nada que entre y sin cola de efectos: el canal no cuesta nada.
            if source.is_none() && !fed && !ringing && (!has_fx || ch[i].fx_silent) {
                ch[i].gain = ch[i].target();
                ch[i].in_gain_now = ch[i].in_gain;
                ch[i].eq.settle();
                continue;
            }

            // Entrada: la fuente más lo que mandaron otros canales.
            match source {
                Some(s) => {
                    wl.copy_from_slice(&s[0][..n]);
                    wr.copy_from_slice(&s[1][..n]);
                }
                None => {
                    wl.fill(0.0);
                    wr.fill(0.0);
                }
            }
            if fed {
                let [bl, br] = &mut bus[i];
                for (w, b) in [(&mut *wl, bl), (&mut *wr, br)] {
                    for (x, y) in w.iter_mut().zip(b[..n].iter_mut()) {
                        *x += std::mem::take(y);
                    }
                }
                ch[i].fed = false;
            }
            if ringing {
                let [bl, br] = &mut ring[i];
                for (w, b) in [(&mut *wl, bl), (&mut *wr, br)] {
                    for (f, x) in w.iter_mut().enumerate() {
                        *x += std::mem::take(&mut b[(*ring_pos + f) % RING]);
                    }
                }
                ch[i].ring_left = ch[i].ring_left.saturating_sub(n);
            }

            // Ganancia de entrada: lo que entra a la cadena, y su medidor.
            let (start, target) = (ch[i].in_gain_now, ch[i].in_gain);
            apply_gain(wl, &mut ch[i].in_gain_now, target);
            let end = std::mem::replace(&mut ch[i].in_gain_now, start);
            apply_gain(wr, &mut ch[i].in_gain_now, target);
            ch[i].in_gain_now = end;
            ch[i].in_peak = [peak_of(wl, ch[i].in_peak[0]), peak_of(wr, ch[i].in_peak[1])];

            // Efectos, en serie.
            if has_fx {
                let mut silent = source.is_none() && !fed && !ringing;
                for fx in ch[i].fx.iter_mut().flatten() {
                    silent &= fx.process(wl, wr, transport).silent;
                }
                ch[i].fx_silent = silent;
            }

            // Ecualizador: después de los efectos y antes de los envíos y el
            // fader. Con todo en el medio no se corre.
            let (low_hz, high_hz) = ch[i].eq_cross;
            ch[i].eq.process(wl, wr, transport.sample_rate, low_hz, high_hz);

            // Dos pasadas: antes del fader salen los envíos PRE; después, la
            // salida y los envíos POST.
            let (output, send_to, send, pre, mute) = (ch[i].output, ch[i].send_to, ch[i].send, ch[i].send_pre, ch[i].mute);
            for after_fader in [false, true] {
                if after_fader {
                    // Fader y pan.
                    let target = ch[i].target();
                    apply_gain(wl, &mut ch[i].gain[0], target[0]);
                    apply_gain(wr, &mut ch[i].gain[1], target[1]);
                    ch[i].peak = [peak_of(wl, ch[i].peak[0]), peak_of(wr, ch[i].peak[1])];
                }
                let (wl, wr) = (&*wl, &*wr);
                for (dest, level, send_index) in [(output, 1.0, None), (send_to[0], send[0], Some(0)), (send_to[1], send[1], Some(1))] {
                    let is_pre = send_index.is_some_and(|k: usize| pre[k]);
                    if is_pre == after_fader {
                        continue;
                    }
                    // Al envío PRE no lo toca el fader, pero el mute lo calla.
                    let level = if is_pre && mute { 0.0 } else { level };
                    let start = send_index.map_or(1.0, |k: usize| ch[i].send_gain[k]);
                    // Un envío en cero y ya quieto no se suma.
                    if send_index.is_some() && level == 0.0 && start < SETTLED {
                        continue;
                    }
                    let end = match dest {
                        Dest::Master => {
                            ch[MASTER].fed = true;
                            let [l, r] = &mut **main;
                            mix_into(&mut l[..n], &mut r[..n], wl, wr, start, level)
                        }
                        Dest::Out(k) if (k as usize) < OUT_PAIRS => {
                            let [l, r] = &mut outs[k as usize];
                            mix_into(&mut l[..n], &mut r[..n], wl, wr, start, level)
                        }
                        Dest::Channel(j) if (j as usize) < CHANNELS && j as usize != i => {
                            let j = j as usize;
                            if rank[j] > rank[i] {
                                // Todavía no se procesó: le llega en este mismo bloque.
                                ch[j].fed = true;
                                let [l, r] = &mut bus[j];
                                mix_into(&mut l[..n], &mut r[..n], wl, wr, start, level)
                            } else {
                                // Cierra un ciclo: llega MAX_BLOCK frames después.
                                ch[j].ring_left = MAX_BLOCK + n;
                                let at = (*ring_pos + MAX_BLOCK) % RING;
                                let [l, r] = &mut ring[j];
                                if at + n <= RING {
                                    mix_into(&mut l[at..at + n], &mut r[at..at + n], wl, wr, start, level)
                                } else {
                                    // Cruza el final del anillo: en dos tramos.
                                    let first = RING - at;
                                    let mid = mix_into(&mut l[at..], &mut r[at..], &wl[..first], &wr[..first], start, level);
                                    mix_into(&mut l[..n - first], &mut r[..n - first], &wl[first..], &wr[first..], mid, level)
                                }
                            }
                        }
                        // Sin destino: la ganancia salta al valor pedido.
                        _ => level,
                    };
                    if let Some(k) = send_index {
                        ch[i].send_gain[k] = end;
                    }
                }
            }
        }
        *ring_pos = (*ring_pos + n) % RING;

        // El principal: lo que le mandaron los canales pasa por su ganancia
        // de entrada, sus efectos y su volumen, y se suma a su par de salidas.
        let m = &mut ch[MASTER];
        let has_fx = m.fx.iter().any(Option::is_some);
        let fed = std::mem::take(&mut m.fed);
        if !fed && (!has_fx || m.fx_silent) {
            (m.gain, m.in_gain_now) = (m.target(), m.in_gain);
            return;
        }
        let [ml, mr] = &mut **main;
        let (ml, mr) = (&mut ml[..n], &mut mr[..n]);
        let (start, target) = (m.in_gain_now, m.in_gain);
        apply_gain(ml, &mut m.in_gain_now, target);
        let end = std::mem::replace(&mut m.in_gain_now, start);
        apply_gain(mr, &mut m.in_gain_now, target);
        m.in_gain_now = end;
        m.in_peak = [peak_of(ml, m.in_peak[0]), peak_of(mr, m.in_peak[1])];
        if has_fx {
            let mut silent = !fed;
            for fx in m.fx.iter_mut().flatten() {
                silent &= fx.process(ml, mr, transport).silent;
            }
            m.fx_silent = silent;
        }
        let target = m.target();
        apply_gain(ml, &mut m.gain[0], target[0]);
        apply_gain(mr, &mut m.gain[1], target[1]);
        m.peak = [peak_of(ml, m.peak[0]), peak_of(mr, m.peak[1])];
        let pair = match m.output {
            Dest::Out(k) => (k as usize).min(OUT_PAIRS - 1),
            _ => 0,
        };
        let [ol, or] = &mut outs[pair];
        for (o, x) in ol[..n].iter_mut().zip(ml.iter()).chain(or[..n].iter_mut().zip(mr.iter())) {
            *o += x;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use teleplug::Status;

    const T: Transport = Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: false };

    fn dc(level: f32) -> Stereo {
        [[level; MAX_BLOCK]; 2]
    }

    /// Mixer con el principal en unidad y ya asentado.
    fn mixer() -> Mixer {
        let mut m = Mixer::new();
        m.set_master(1.0);
        m.ch[MASTER].gain = [1.0; 2];
        m
    }

    fn run(m: &mut Mixer, machines: &[Stereo], blocks: usize) {
        for _ in 0..blocks {
            m.process(256, machines, &[], &T);
        }
    }

    /// Multiplica por una constante y cuenta cuántas veces corrió.
    struct Gain(f32, std::sync::Arc<std::sync::atomic::AtomicU32>);
    impl Instance for Gain {
        fn set_param(&mut self, _: usize, v: f32) {
            self.0 = v;
        }
        fn process(&mut self, l: &mut [f32], r: &mut [f32], _: &Transport) -> Status {
            self.1.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            for x in l.iter_mut().chain(r.iter_mut()) {
                *x *= self.0;
            }
            Status { silent: true }
        }
        fn reset(&mut self) {}
    }

    #[test]
    fn a_channel_with_a_source_reaches_the_master() {
        let mut m = mixer();
        m.set_source(0, Source::Machine(0));
        run(&mut m, &[dc(0.5)], 1);
        assert_eq!(m.out(0).0[0], 0.5);
        assert_eq!(m.out(0).1[255], 0.5);
        assert_eq!(m.peak(0), 0.5);
    }

    #[test]
    fn the_meter_reads_each_side_and_follows_the_pan() {
        // Más señal a la izquierda que a la derecha.
        let source: Stereo = [[0.5; MAX_BLOCK], [0.25; MAX_BLOCK]];
        let mut m = mixer();
        m.set_source(0, Source::Machine(0));
        run(&mut m, &[source], 1);
        assert_eq!((m.in_peaks(0), m.peaks(0), m.peaks(MASTER)), ([0.5, 0.25], [0.5, 0.25], [0.5, 0.25]));
        // El de un solo número sigue siendo el del lado más alto.
        assert_eq!((m.in_peak(0), m.peak(0)), (0.5, 0.5));

        // Pan a la izquierda: la derecha se apaga en la salida del canal y en
        // el principal; lo que entra al canal no cambia.
        let after = |m: &mut Mixer, pan: f32| {
            m.set_pan(0, pan);
            run(m, &[source], 40); // el pan llega de a poco
            m.clear_peaks();
            run(m, &[source], 1);
            (m.in_peaks(0), m.peaks(0), m.peaks(MASTER))
        };
        let (input, out, main) = after(&mut m, 0.0);
        assert_eq!(input, [0.5, 0.25]);
        assert!((out[0] - 0.5).abs() < 1e-3 && out[1] < 1e-3, "{out:?}");
        assert!((main[0] - 0.5).abs() < 1e-3 && main[1] < 1e-3, "{main:?}");
        // Y a la derecha, la izquierda.
        let (_, out, main) = after(&mut m, 1.0);
        assert!(out[0] < 1e-3 && (out[1] - 0.25).abs() < 1e-3, "{out:?}");
        assert!(main[0] < 1e-3 && (main[1] - 0.25).abs() < 1e-3, "{main:?}");
    }

    #[test]
    fn a_send_feeds_a_return_in_the_same_block() {
        // Canal 1 manda la mitad al canal 16; el 16 no tiene fuente (es un retorno).
        let mut m = mixer();
        m.set_source(0, Source::Machine(0));
        m.set_output(0, Dest::None);
        m.set_send_dest(0, 0, Dest::Channel(15));
        m.set_send(0, 0, 0.5);
        m.ch[0].send_gain[0] = 0.5;
        run(&mut m, &[dc(1.0)], 1);
        assert_eq!(m.out(0).0[0], 0.5, "sin latencia: llega en el primer frame");
        assert_eq!(m.peak(15), 0.5);
    }

    #[test]
    fn processing_order_follows_the_routing_even_backwards() {
        // El canal 9 sale al canal 3, que sale al principal: 9 se procesa antes.
        let mut m = mixer();
        m.set_source(8, Source::Machine(0));
        m.set_output(8, Dest::Channel(2));
        assert!(m.rank[8] < m.rank[2]);
        run(&mut m, &[dc(0.25)], 1);
        assert_eq!(m.out(0).0[0], 0.25);
    }

    /// Energía de un tono de `hz` después de pasar por el canal 0.
    fn tone_through(m: &mut Mixer, hz: f32) -> f32 {
        let mut energy = 0.0;
        for block in 0..40 {
            let mut src = [[0.0; MAX_BLOCK]; 2];
            for (f, x) in src[0].iter_mut().enumerate() {
                *x = (std::f32::consts::TAU * hz * (block * MAX_BLOCK + f) as f32 / 48_000.0).sin();
            }
            src[1] = src[0];
            m.process(MAX_BLOCK, &[src], &[], &T);
            if block >= 20 {
                energy += m.main[0][..MAX_BLOCK].iter().map(|x| x * x).sum::<f32>();
            }
        }
        energy
    }

    #[test]
    fn the_channel_eq_kills_one_band_and_leaves_the_others() {
        let fresh = || {
            let mut m = Mixer::new();
            m.set_source(0, Source::Machine(0));
            m.set_volume(MASTER, 1.0);
            m
        };
        let flat: Vec<f32> = [60.0, 800.0, 9000.0].iter().map(|hz| tone_through(&mut fresh(), *hz)).collect();
        // Graves al mínimo: el bajo desaparece, medios y agudos casi no cambian.
        let mut m = fresh();
        m.set_eq(0, 0, eq_gain(0));
        assert!(tone_through(&mut m, 60.0) < flat[0] * 0.001);
        let mut m = fresh();
        m.set_eq(0, 0, eq_gain(0));
        assert!(tone_through(&mut m, 9000.0) > flat[2] * 0.9);
        // Agudos al mínimo: al revés.
        let mut m = fresh();
        m.set_eq(0, 2, eq_gain(0));
        assert!(tone_through(&mut m, 9000.0) < flat[2] * 0.001);
        let mut m = fresh();
        m.set_eq(0, 2, eq_gain(0));
        assert!(tone_through(&mut m, 60.0) > flat[0] * 0.9);
        // Con una banda apenas movida, las otras frecuencias salen parejas (los cruces suman plano).
        for (k, hz) in [60.0, 250.0, 800.0, 2500.0, 9000.0].into_iter().enumerate() {
            let (mut m, mut plain) = (fresh(), fresh());
            m.set_eq(0, if k < 3 { 2 } else { 0 }, 0.999);
            let (got, want) = (tone_through(&mut m, hz), tone_through(&mut plain, hz));
            assert!((got / want - 1.0).abs() < 0.02, "{hz} Hz: {}", got / want);
        }
        // En el medio no actúa; arriba del todo, +6 dB.
        assert_eq!(eq_gain(64), 1.0);
        assert!((eq_gain(127) - 1.995).abs() < 0.01 && eq_gain(0) == 0.0);
    }

    #[test]
    fn sends_are_post_fader_and_follow_mute() {
        let mut m = mixer();
        m.set_source(0, Source::Machine(0));
        m.set_send_dest(0, 1, Dest::Out(1));
        m.set_send(0, 1, 1.0);
        m.set_volume(0, 0.5);
        run(&mut m, &[dc(1.0)], 60);
        assert!((m.out(1).0[255] - 0.5).abs() < 1e-3, "{}", m.out(1).0[255]);
        m.set_mute(0, true);
        run(&mut m, &[dc(1.0)], 60);
        assert!(m.out(1).0[255].abs() < 1e-3);
    }

    #[test]
    fn a_pre_send_ignores_the_fader_but_not_the_mute() {
        // Envío A PRE y envío B POST, los dos a unidad, con el fader a la mitad.
        let mut m = mixer();
        m.set_source(0, Source::Machine(0));
        m.set_send_dest(0, 0, Dest::Out(1));
        m.set_send_dest(0, 1, Dest::Out(2));
        m.set_send(0, 0, 1.0);
        m.set_send(0, 1, 1.0);
        m.set_send_pre(0, 0, true);
        m.set_volume(0, 0.5);
        m.set_pan(0, 0.0);
        run(&mut m, &[dc(1.0)], 60);
        // El PRE sale entero y sin pan; el POST, con el volumen y todo a la izquierda.
        assert!((m.out(1).0[255] - 1.0).abs() < 1e-3 && (m.out(1).1[255] - 1.0).abs() < 1e-3);
        assert!((m.out(2).0[255] - 0.5).abs() < 1e-3 && m.out(2).1[255].abs() < 1e-3);
        assert!((m.out(0).0[255] - 0.5).abs() < 1e-3, "la salida sigue siendo después del fader");
        // Con el fader abajo del todo el PRE sigue saliendo: para eso está.
        m.set_volume(0, 0.0);
        run(&mut m, &[dc(1.0)], 60);
        assert!((m.out(1).0[255] - 1.0).abs() < 1e-3 && m.out(2).0[255].abs() < 1e-3 && m.out(0).0[255].abs() < 1e-3);
        m.set_mute(0, true);
        run(&mut m, &[dc(1.0)], 60);
        assert!(m.out(1).0[255].abs() < 1e-3 && m.out(2).0[255].abs() < 1e-3);
    }

    #[test]
    fn the_input_gain_scales_what_enters_the_chain_and_its_meter() {
        let runs = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let mut m = mixer();
        m.set_source(0, Source::Machine(0));
        m.set_volume(0, 0.5);
        run(&mut m, &[dc(0.25)], 60);
        m.clear_peaks();
        run(&mut m, &[dc(0.25)], 1);
        // Sin tocarla no actúa: entra lo que hay; el medidor de salida ve el fader.
        assert_eq!(m.in_peak(0), 0.25);
        assert!((m.peak(0) - 0.125).abs() < 1e-3);
        // Al doble: el efecto (que divide por dos) recibe la señal ya subida.
        m.set_gain(0, 2.0);
        m.set_fx(0, 0, Some(Box::new(Gain(0.5, runs))));
        run(&mut m, &[dc(0.25)], 60);
        m.clear_peaks();
        run(&mut m, &[dc(0.25)], 1);
        assert!((m.in_peak(0) - 0.5).abs() < 1e-3, "{}", m.in_peak(0));
        assert!((m.out(0).0[255] - 0.125).abs() < 1e-3, "{}", m.out(0).0[255]);
        // También escala lo que mandan otros canales (un retorno sin fuente).
        m.set_source(1, Source::Machine(0));
        m.set_output(1, Dest::Channel(8));
        m.set_gain(8, 0.5);
        run(&mut m, &[dc(0.25)], 60);
        m.clear_peaks();
        run(&mut m, &[dc(0.25)], 1);
        assert!((m.in_peak(8) - 0.125).abs() < 1e-3, "{}", m.in_peak(8));
    }

    #[test]
    fn the_master_is_a_strip_with_gain_effects_volume_and_its_own_output_pair() {
        let runs = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let mut m = mixer();
        m.set_source(0, Source::Machine(0));
        // El canal 2 va directo a las salidas 3/4: no pasa por el principal.
        m.set_source(1, Source::Machine(0));
        m.set_output(1, Dest::Out(1));
        // Principal: +6 dB de entrada, un efecto que divide por cuatro y el volumen a la mitad.
        m.set_gain(MASTER, 2.0);
        assert!(m.set_fx(MASTER, 0, Some(Box::new(Gain(0.25, runs.clone())))).is_none());
        m.set_master(0.5);
        run(&mut m, &[dc(0.5)], 60);
        m.clear_peaks();
        run(&mut m, &[dc(0.5)], 1);
        assert!((m.in_peak(MASTER) - 1.0).abs() < 1e-3, "entra con su ganancia: {}", m.in_peak(MASTER));
        assert!((m.peak(MASTER) - 0.125).abs() < 1e-3, "sale después del efecto y el volumen: {}", m.peak(MASTER));
        assert!((m.out(0).0[255] - 0.125).abs() < 1e-3 && (m.out(1).0[255] - 0.5).abs() < 1e-3);
        // Por las salidas 3/4: se suma a lo que va directo ahí y las 1/2 quedan en silencio.
        m.set_output(MASTER, Dest::Out(1));
        run(&mut m, &[dc(0.5)], 1);
        assert!(m.out(0).0[255].abs() < 1e-6 && (m.out(1).0[255] - 0.625).abs() < 1e-3, "{}", m.out(1).0[255]);
        // Sin nada que le llegue y con el efecto callado, no corre.
        m.set_output(0, Dest::None);
        run(&mut m, &[dc(0.5)], 2);
        let before = runs.load(std::sync::atomic::Ordering::Relaxed);
        run(&mut m, &[dc(0.5)], 3);
        assert_eq!(runs.load(std::sync::atomic::Ordering::Relaxed), before);
        assert!((m.out(1).0[255] - 0.5).abs() < 1e-3, "lo directo sigue saliendo");
    }

    #[test]
    fn a_feedback_loop_is_delayed_by_one_max_block_without_gaps() {
        // 1 → 2 → 1 con ganancia 0.5 en la vuelta. Un impulso en el frame 0
        // reaparece cada MAX_BLOCK frames, a la mitad, aunque los bloques
        // sean de tamaños distintos.
        let mut m = mixer();
        m.set_source(0, Source::Machine(0));
        m.set_output(0, Dest::Channel(1));
        m.set_output(1, Dest::Master);
        m.set_send_dest(1, 0, Dest::Channel(0));
        m.set_send(1, 0, 0.5);
        m.ch[1].send_gain[0] = 0.5;
        let mut impulse = dc(0.0);
        impulse[0][0] = 1.0;
        let mut out = Vec::new();
        for (k, frames) in [100usize, 512, 37, 512, 300, 512, 512].into_iter().enumerate() {
            m.process(frames, &[if k == 0 { impulse } else { dc(0.0) }], &[], &T);
            out.extend_from_slice(&m.out(0).0[..frames]);
        }
        let hits: Vec<(usize, f32)> = out.iter().enumerate().filter(|(_, x)| **x != 0.0).map(|(i, x)| (i, *x)).collect();
        assert_eq!(hits, [(0, 1.0), (MAX_BLOCK, 0.5), (MAX_BLOCK * 2, 0.25), (MAX_BLOCK * 3, 0.125), (MAX_BLOCK * 4, 0.0625)]);
    }

    #[test]
    fn effects_run_in_series_and_idle_channels_cost_nothing() {
        let runs = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let mut m = mixer();
        m.set_source(0, Source::Machine(0));
        assert!(m.set_fx(0, 0, Some(Box::new(Gain(0.5, runs.clone())))).is_none());
        assert!(m.set_fx(0, 2, Some(Box::new(Gain(0.5, runs.clone())))).is_none());
        // Un canal sin fuente con un efecto que ya está en silencio no corre.
        m.set_fx(7, 0, Some(Box::new(Gain(1.0, runs.clone()))));
        run(&mut m, &[dc(1.0)], 1);
        assert_eq!(m.out(0).0[0], 0.25);
        run(&mut m, &[dc(1.0)], 10);
        // 11 bloques × 2 efectos del canal 1, más el primer bloque del canal 8.
        assert_eq!(runs.load(std::sync::atomic::Ordering::Relaxed), 23);
        m.set_fx_param(0, 0, 0, 1.0);
        assert!(m.set_fx(0, 2, None).is_some(), "devuelve el efecto viejo para liberarlo");
        run(&mut m, &[dc(1.0)], 1);
        assert_eq!(m.out(0).0[0], 1.0);
    }

    #[test]
    fn pan_and_extra_outputs() {
        let mut m = mixer();
        m.set_source(0, Source::Machine(0));
        m.set_output(0, Dest::Out(1));
        m.set_pan(0, 0.0);
        run(&mut m, &[dc(1.0)], 60);
        let (l, r) = m.out(1);
        assert!((l[255] - 1.0).abs() < 1e-3 && r[255].abs() < 1e-3);
        assert_eq!(m.out(0).0[255], 0.0, "no pasa por el principal");
    }
}
