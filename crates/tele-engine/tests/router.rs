//! El router del motor, manejado offline con máquinas de prueba.

use rtrb::RingBuffer;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tele_core::{Machine, MidiMsg, ProcessContext};
use tele_engine::midi::OutEvent;
use tele_engine::{EngineCmd, EngineConfig, Layout, MachineSwap, Rt, Silent};

/// Manda una nota en el frame 100 del primer bloque.
struct Sender {
    sent: bool,
    /// Además manda una señal constante a la escucha previa.
    cue: bool,
}

impl Machine for Sender {
    fn name(&self) -> &str {
        "sender"
    }
    fn prepare(&mut self, _: f32, _: usize) {}
    fn process(&mut self, ctx: &mut ProcessContext) {
        ctx.out_l.fill(0.0);
        ctx.out_r.fill(0.0);
        if !std::mem::replace(&mut self.sent, true) {
            ctx.midi_out.push(100, MidiMsg::note_on(0, 64, 100));
        }
    }
    /// Su escucha previa: una señal constante.
    fn render_cue(&mut self, l: &mut [f32], r: &mut [f32]) {
        if self.cue {
            for x in l.iter_mut().chain(r.iter_mut()) {
                *x += 0.5;
            }
        }
    }
}

/// Anota lo que recibe: (bloque, frame, mensaje).
struct Recorder {
    block: usize,
    log: Log,
}

impl Machine for Recorder {
    fn name(&self) -> &str {
        "recorder"
    }
    fn prepare(&mut self, _: f32, _: usize) {}
    fn process(&mut self, ctx: &mut ProcessContext) {
        ctx.out_l.fill(0.25);
        ctx.out_r.fill(0.25);
        for e in ctx.midi_in {
            self.log.lock().unwrap().push((self.block, e.frame, e.msg));
        }
        self.block += 1;
    }
}

type Log = Arc<Mutex<Vec<(usize, u32, MidiMsg)>>>;

fn rt(ext_out: usize) -> (Rt, Log, rtrb::Consumer<OutEvent>) {
    rt_with(ext_out, false)
}

fn rt_with(ext_out: usize, cue: bool) -> (Rt, Log, rtrb::Consumer<OutEvent>) {
    let log = Arc::new(Mutex::new(Vec::new()));
    let (tx, rx) = RingBuffer::new(4096);
    let machines: Vec<Box<dyn Machine>> =
        vec![Box::new(Sender { sent: false, cue }), Box::new(Recorder { block: 0, log: Arc::clone(&log) })];
    let layout = Layout { machines: 2, ext_in: 0, ext_out, audio_in: 0 };
    let cfg = EngineConfig {
        tempo: 120.0,
        machines,
        midi_in: vec![],
        midi_out: Some(tx),
        midi_out_ports: ext_out,
        audio_inputs: vec![],
    };
    (Rt::new(cfg, layout, 48_000.0, None, 0), log, rx)
}

#[test]
fn machine_to_machine_midi_arrives_next_block_same_frame() {
    let (mut rt, log, _rx) = rt(0);
    rt.apply(EngineCmd::Route { src: 0, dst: 1, on: true });
    for _ in 0..3 {
        rt.process_block(256, Instant::now());
    }
    let log = log.lock().unwrap();
    assert_eq!(log.len(), 1, "{log:?}");
    assert_eq!((log[0].0, log[0].1, log[0].2.data[1]), (1, 100, 64));
}

#[test]
fn unrouted_midi_goes_nowhere() {
    let (mut rt, log, mut rx) = rt(1);
    for _ in 0..3 {
        rt.process_block(256, Instant::now());
    }
    assert!(log.lock().unwrap().is_empty());
    assert!(rx.pop().is_err());
}

#[test]
fn clock_sends_start_and_24_pulses_per_beat_to_external_port() {
    let (mut rt, _log, mut rx) = rt(1);
    let clock_src = 2; // 2 máquinas → el clock es la fuente 2
    rt.apply(EngineCmd::Route { src: clock_src, dst: 2, on: true }); // destino 2 = puerto externo 0
    rt.apply(EngineCmd::Play);
    // Una negra a 120 BPM = 24000 frames.
    let t0 = Instant::now();
    for _ in 0..(24_000 / 500) {
        rt.process_block(500, t0);
    }
    let mut events = Vec::new();
    while let Ok(e) = rx.pop() {
        events.push(e);
    }
    assert_eq!(events[0].msg, MidiMsg::realtime(0xFA), "primero el start");
    let pulses = events.iter().filter(|e| e.msg == MidiMsg::realtime(0xF8)).count();
    assert_eq!(pulses, 24, "24 pulsos por negra");
    assert!(events.iter().all(|e| e.port == 0));
}

#[test]
fn the_status_counts_the_midi_that_comes_in_and_goes_out_but_not_the_clock() {
    // Un puerto de entrada y uno de salida; la nota del sender va al de salida.
    let (to_engine, from_port) = RingBuffer::new(64);
    let (tx, mut rx) = RingBuffer::new(4096);
    let machines: Vec<Box<dyn Machine>> = vec![Box::new(Sender { sent: false, cue: false })];
    let layout = Layout { machines: 1, ext_in: 1, ext_out: 1, audio_in: 0 };
    let cfg = EngineConfig { tempo: 120.0, machines, midi_in: vec![from_port], midi_out: Some(tx), midi_out_ports: 1, audio_inputs: vec![] };
    let mut rt = Rt::new(cfg, layout, 48_000.0, None, 0);
    let mut to_engine: rtrb::Producer<tele_engine::midi::PortMsg> = to_engine;
    assert_eq!((rt.status().midi_in(), rt.status().midi_out()), (0, 0));
    // Destinos: la máquina (0) y el puerto externo (1). Fuentes: la máquina (0), el clock (1) y el puerto (2).
    rt.apply(EngineCmd::Route { src: 0, dst: 1, on: true });
    rt.apply(EngineCmd::Route { src: layout.clock_src(), dst: 1, on: true });
    rt.apply(EngineCmd::Play);
    for _ in 0..8 {
        rt.process_block(500, Instant::now());
    }
    let sent: Vec<MidiMsg> = std::iter::from_fn(|| rx.pop().ok()).map(|e| e.msg).collect();
    assert!(sent.iter().filter(|m| **m == MidiMsg::realtime(0xF8)).count() >= 3, "el clock sale");
    assert_eq!(rt.status().midi_out(), 2, "el start y la nota; los pulsos del clock no cuentan");
    // Lo que entra por el puerto: una nota cuenta; el clock y el active sensing, no.
    for msg in [MidiMsg::realtime(0xF8), MidiMsg::note_on(0, 60, 100), MidiMsg::realtime(0xFE), MidiMsg::realtime(0xF8)] {
        to_engine.push(tele_engine::midi::PortMsg { port: 0, msg, at: Instant::now() }).unwrap();
    }
    rt.process_block(500, Instant::now());
    assert_eq!(rt.status().midi_in(), 1);
    // Sin nada nuevo, los contadores no se mueven.
    rt.process_block(500, Instant::now());
    assert_eq!((rt.status().midi_in(), rt.status().midi_out()), (1, 2));
}

#[test]
fn mixer_volume_mute_and_master_scale_the_output() {
    let (mut rt, _log, _rx) = rt(0);
    // Recorder emite 0.25 constante en el canal 1; master por defecto 0.8.
    for _ in 0..40 {
        rt.process_block(512, Instant::now());
    }
    assert!((rt.mix().0[511] - 0.25 * 0.8).abs() < 1e-3, "{}", rt.mix().0[511]);
    rt.apply(EngineCmd::Volume { channel: 1, value: 50 });
    rt.apply(EngineCmd::Master(100));
    for _ in 0..40 {
        rt.process_block(512, Instant::now());
    }
    assert!((rt.mix().0[511] - 0.125).abs() < 1e-3, "{}", rt.mix().0[511]);
    rt.apply(EngineCmd::Mute { channel: 1, on: true });
    for _ in 0..40 {
        rt.process_block(512, Instant::now());
    }
    assert!(rt.mix().0[511].abs() < 1e-3);
}

#[test]
fn external_audio_input_is_mixed_on_its_own_channel() {
    // Interfaz de 4 entradas; la externa vuelve por las entradas 3-4.
    let (mut tx, rx) = RingBuffer::<f32>::new(48_000 * 4);
    let cfg = EngineConfig {
        tempo: 120.0,
        machines: vec![],
        midi_in: vec![],
        midi_out: None,
        midi_out_ports: 0,
        audio_inputs: vec![[2, 3]],
    };
    let layout = Layout { machines: 0, ext_in: 0, ext_out: 0, audio_in: 1 };
    let mut rt = Rt::new(cfg, layout, 48_000.0, Some(rx), 4);
    rt.apply(EngineCmd::Master(100));
    // Varios bloques: el volumen principal llega a su valor sin saltos.
    for _ in 0..40 {
        for _ in 0..512 {
            for x in [0.9, 0.9, 0.5, -0.5] {
                tx.push(x).unwrap();
            }
        }
        rt.process_block(512, Instant::now());
    }
    let (l, r) = rt.mix();
    assert!((l[511] - 0.5).abs() < 1e-4 && (r[511] + 0.5).abs() < 1e-4, "{} {}", l[511], r[511]);
    // Sin audio nuevo: silencio, no basura.
    rt.process_block(512, Instant::now());
    assert!(rt.mix().0[..512].iter().all(|x| *x == 0.0));
}

#[test]
fn inputs_the_interface_lacks_are_silent_and_a_lone_channel_feeds_both_sides() {
    // Interfaz de 3 entradas con tres pares pedidos: 1-2 entero, 3-4 con sólo
    // el izquierdo y 5-6 que no existe. Cada uno sale por un par físico propio.
    use tele_engine::mixer::Dest;
    let (mut tx, rx) = RingBuffer::<f32>::new(48_000 * 3);
    let cfg = EngineConfig { tempo: 120.0, machines: vec![], midi_in: vec![], midi_out: None, midi_out_ports: 0, audio_inputs: vec![[0, 1], [2, 3], [4, 5]] };
    let layout = Layout { machines: 0, ext_in: 0, ext_out: 0, audio_in: 3 };
    let mut rt = Rt::new(cfg, layout, 48_000.0, Some(rx), 3);
    for channel in 0..3 {
        rt.apply(EngineCmd::Output { channel, dest: Dest::Out(channel as u8 + 1) });
    }
    // La ganancia de entrada del canal 2 al doble (+6 dB).
    rt.apply(EngineCmd::Gain { channel: 1, db: 6.0206 });
    for _ in 0..40 {
        for _ in 0..512 {
            for x in [0.5, -0.5, 0.25] {
                tx.push(x).unwrap();
            }
        }
        rt.process_block(512, Instant::now());
    }
    let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
    assert!(near(rt.out(1).0[511], 0.5) && near(rt.out(1).1[511], -0.5));
    assert!(near(rt.out(2).0[511], 0.5) && near(rt.out(2).1[511], 0.5), "mono a los dos lados, con su ganancia");
    assert!(near(rt.channel_in_peak(1), 0.5) && near(rt.channel_in_peak(0), 0.5));
    assert!(rt.out(3).0[..512].iter().all(|x| *x == 0.0) && rt.channel_in_peak(2) == 0.0);
    // Al cambiar de interfaz no queda sonando lo último de la anterior.
    rt.set_audio(48_000.0, None, 0);
    rt.process_block(512, Instant::now());
    assert!(rt.out(1).0[..512].iter().all(|x| *x == 0.0));
}

#[test]
fn the_master_takes_gain_and_an_output_pair_through_engine_commands() {
    use tele_engine::mixer::{Dest, MASTER};
    let (mut rt, _log, _rx) = rt(0);
    rt.apply(EngineCmd::Master(100));
    // +6 dB a la entrada del principal, que sale por las salidas 3/4.
    rt.apply(EngineCmd::Gain { channel: MASTER, db: 6.0206 });
    rt.apply(EngineCmd::Output { channel: MASTER, dest: Dest::Out(1) });
    for _ in 0..40 {
        rt.process_block(512, Instant::now());
    }
    // El recorder (0,25 constante) llega al doble, y nada a las salidas 1/2.
    assert!((rt.out(1).0[511] - 0.5).abs() < 1e-3, "{}", rt.out(1).0[511]);
    assert!(rt.out(0).0[..512].iter().all(|x| *x == 0.0));
    assert!((rt.channel_in_peak(MASTER) - 0.5).abs() < 1e-3 && (rt.channel_peak(MASTER) - 0.5).abs() < 1e-3);
}

#[test]
fn sends_returns_and_extra_outputs_work_through_engine_commands() {
    use tele_engine::mixer::{Dest, Source};
    let (mut rt, _log, _rx) = rt(0);
    rt.apply(EngineCmd::Master(100));
    // Recorder (máquina 1, 0.25 constante) entra por el canal 5, sale por las
    // salidas 3/4 y manda la mitad por el envío A al canal 16, que va al principal.
    rt.apply(EngineCmd::Input { channel: 1, source: Source::None });
    rt.apply(EngineCmd::Input { channel: 4, source: Source::Machine(1) });
    rt.apply(EngineCmd::Output { channel: 4, dest: Dest::Out(1) });
    rt.apply(EngineCmd::SendDest { channel: 4, send: 0, dest: Dest::Channel(15) });
    rt.apply(EngineCmd::Send { channel: 4, send: 0, value: 50 });
    for _ in 0..40 {
        rt.process_block(512, Instant::now());
    }
    assert!((rt.out(1).0[511] - 0.25).abs() < 1e-3, "salidas 3/4: {}", rt.out(1).0[511]);
    assert!((rt.mix().0[511] - 0.125).abs() < 1e-3, "retorno al principal: {}", rt.mix().0[511]);
    assert!((rt.channel_peak(15) - 0.125).abs() < 1e-3);
    assert_eq!(rt.channel_peak(1), 0.0, "el canal 2 quedó sin fuente");
}

#[test]
fn a_send_into_a_reverb_return_leaves_a_tail_after_the_source_stops() {
    use tele_engine::mixer::{Dest, Mixer, Source, Stereo};
    use tele_engine::MAX_BLOCK;
    let mut reg = teleplug::Registry::default();
    tele_fx::register(&mut reg);
    let mut reverb = reg.get(reg.find("tele.reverb").unwrap()).unwrap().instantiate(48_000.0, MAX_BLOCK).unwrap();
    reverb.set_param(2, 100.0); // mix
    reverb.set_param(3, 1.0); // sólo el efecto
    let mut m = Mixer::new();
    m.set_master(1.0);
    m.set_source(0, Source::Machine(0));
    m.set_output(0, Dest::None); // sólo se escucha el retorno
    m.set_send_dest(0, 0, Dest::Channel(15));
    m.set_send(0, 0, 1.0);
    m.set_fx(15, 0, Some(reverb));
    let t = teleplug::Transport { sample_rate: 48_000.0, tempo: 120.0, beat: 0.0, playing: true };
    let loud: Stereo = [[0.5; MAX_BLOCK]; 2];
    let quiet: Stereo = [[0.0; MAX_BLOCK]; 2];
    let energy = |m: &mut Mixer, src: &Stereo, blocks: usize| {
        let mut e = 0.0f32;
        for _ in 0..blocks {
            m.process(512, std::slice::from_ref(src), &[], &t);
            e += m.out(0).0[..512].iter().map(|x| x * x).sum::<f32>();
        }
        e
    };
    assert!(energy(&mut m, &loud, 40) > 0.01, "la reverb no suena");
    let tail = energy(&mut m, &quiet, 20);
    assert!(tail > 1e-4, "no hay cola: {tail}");
    // Mucho después, silencio total: el retorno deja de costar.
    energy(&mut m, &quiet, 2000);
    assert_eq!(energy(&mut m, &quiet, 4), 0.0);
}

#[test]
fn cue_goes_straight_to_its_output_pair() {
    let (mut rt, _log, _rx) = rt_with(0, true);
    // Con todos los canales en mute, lo único que suena es la escucha.
    for channel in 0..16 {
        rt.apply(EngineCmd::Mute { channel, on: true });
    }
    for _ in 0..40 {
        rt.process_block(256, Instant::now());
    }
    // Por defecto sale por el par principal, a nivel unidad.
    assert!(rt.out(0).0[..256].iter().all(|&x| (x - 0.5).abs() < 1e-6));
    assert!(rt.out(1).0[..256].iter().all(|&x| x == 0.0));
    // A otro par y a mitad de nivel: el principal queda limpio.
    rt.apply(EngineCmd::Cue { out: 1, level: 50 });
    rt.process_block(256, Instant::now());
    assert!(rt.out(0).0[..256].iter().all(|&x| x == 0.0));
    assert!(rt.out(1).1[..256].iter().all(|&x| (x - 0.25).abs() < 1e-6));
}

#[test]
fn the_metronome_clicks_on_the_cue_output_or_wherever_the_main_goes() {
    use tele_engine::mixer::{Dest, MASTER};
    let (mut rt, _log, _rx) = rt(0);
    for channel in 0..16 {
        rt.apply(EngineCmd::Mute { channel, on: true });
    }
    let peak = |rt: &Rt, pair: usize| rt.out(pair).0[..256].iter().chain(&rt.out(pair).1[..256]).fold(0.0f32, |a, b| a.max(b.abs()));
    // Un bloque que tiene una negra (a 120 BPM y 48 kHz, una cada 24 000
    // cuadros) y después los que faltan para llegar justo antes de la que sigue.
    let beat = |rt: &mut Rt| {
        rt.process_block(256, Instant::now());
        let heard = [0, 1].map(|pair| peak(rt, pair));
        for _ in 0..(24_000 / 256 - 1) {
            rt.process_block(256, Instant::now());
        }
        rt.process_block(24_000 % 256, Instant::now());
        heard
    };
    // (Los mutes bajan de a poco: unos bloques hasta que todo calla.)
    for _ in 0..40 {
        rt.process_block(256, Instant::now());
    }
    // Apagado no suena, aunque el transporte ande.
    rt.apply(EngineCmd::Cue { out: 1, level: 50 });
    rt.apply(EngineCmd::Play);
    assert_eq!(beat(&mut rt), [0.0, 0.0]);
    // Por la escucha: en su par y con su nivel. El principal queda limpio.
    rt.apply(EngineCmd::Metronome { on: true, cue: true, level: 100 });
    rt.apply(EngineCmd::Play);
    let [main, cue] = beat(&mut rt);
    assert!(main == 0.0 && (0.25..0.31).contains(&cue), "el primer tiempo, acentuado: {main} {cue}");
    let [main, cue] = beat(&mut rt);
    assert!(main == 0.0 && (0.10..0.16).contains(&cue), "el segundo: {main} {cue}");
    // Por el principal: en su par, sin el nivel de la escucha y con el suyo.
    rt.apply(EngineCmd::Metronome { on: true, cue: false, level: 50 });
    let [main, cue] = beat(&mut rt);
    assert!((0.10..0.16).contains(&main) && cue == 0.0, "{main} {cue}");
    // Si el principal sale por otro par, el clic va con él.
    rt.apply(EngineCmd::Output { channel: MASTER, dest: Dest::Out(1) });
    let [first, second] = beat(&mut rt);
    assert!(first == 0.0 && (0.10..0.16).contains(&second), "{first} {second}");
    // Detenido, silencio.
    rt.apply(EngineCmd::Stop);
    assert_eq!(beat(&mut rt), [0.0, 0.0]);
}

#[test]
fn a_machine_slot_can_be_emptied_and_filled_while_running() {
    let (mut rt, log, _rx) = rt(0);
    rt.apply(EngineCmd::Route { src: 0, dst: 1, on: true });
    // Con el lugar de la que manda vacío, la otra no recibe nada.
    rt.swap_machine(MachineSwap { slot: 0, machine: Box::new(Silent) });
    for _ in 0..3 {
        rt.process_block(256, Instant::now());
    }
    assert!(log.lock().unwrap().is_empty());
    // Con otra en su lugar vuelve a llegar, por la misma ruta.
    rt.swap_machine(MachineSwap { slot: 0, machine: Box::new(Sender { sent: false, cue: false }) });
    for _ in 0..3 {
        rt.process_block(256, Instant::now());
    }
    assert_eq!(log.lock().unwrap().len(), 1);
    // Un lugar que no existe no rompe nada.
    rt.swap_machine(MachineSwap { slot: 9, machine: Box::new(Silent) });
}

/// Anota el transporte que recibe en cada bloque: (suena, tempo, negra).
struct TempoSpy {
    seen: Arc<Mutex<Vec<(bool, f64, f64)>>>,
}

impl Machine for TempoSpy {
    fn name(&self) -> &str {
        "spy"
    }
    fn prepare(&mut self, _: f32, _: usize) {}
    fn process(&mut self, ctx: &mut ProcessContext) {
        ctx.out_l.fill(0.0);
        ctx.out_r.fill(0.0);
        let t = ctx.transport;
        self.seen.lock().unwrap().push((t.playing, t.tempo, t.beat));
    }
}

type Seen = Arc<Mutex<Vec<(bool, f64, f64)>>>;

/// Un motor con dos espías y un puerto de entrada.
fn spies() -> (Rt, [Seen; 2], rtrb::Producer<tele_engine::midi::PortMsg>) {
    let seen: [Seen; 2] = Default::default();
    let machines: Vec<Box<dyn Machine>> = seen.iter().map(|s| Box::new(TempoSpy { seen: Arc::clone(s) }) as Box<dyn Machine>).collect();
    let (to_engine, from_port) = RingBuffer::new(1024);
    let layout = Layout { machines: 2, ext_in: 1, ext_out: 0, audio_in: 0 };
    let cfg = EngineConfig { tempo: 120.0, machines, midi_in: vec![from_port], midi_out: None, midi_out_ports: 0, audio_inputs: vec![] };
    (Rt::new(cfg, layout, 48_000.0, None, 0), seen, to_engine)
}

/// Manda por el puerto un start y `ticks` pulsos de un clock de `bpm`.
fn send_clock(port: &mut rtrb::Producer<tele_engine::midi::PortMsg>, bpm: f64, ticks: u32) {
    let t0 = Instant::now();
    let tick = std::time::Duration::from_secs_f64(60.0 / bpm / 24.0);
    port.push(tele_engine::midi::PortMsg { port: 0, msg: MidiMsg::realtime(0xFA), at: t0 }).unwrap();
    for k in 0..ticks {
        port.push(tele_engine::midi::PortMsg { port: 0, msg: MidiMsg::realtime(0xF8), at: t0 + tick * k }).unwrap();
    }
}

#[test]
fn the_transport_follows_the_clock_of_a_port_and_ignores_play_and_tempo_meanwhile() {
    let (mut rt, seen, mut port) = spies();
    rt.apply(EngineCmd::Sync(Some(0)));
    rt.process_block(256, Instant::now());
    assert!(!seen[0].lock().unwrap()[0].0, "sin clock, detenido");
    rt.apply(EngineCmd::Play);
    rt.apply(EngineCmd::SetTempo(90.0));
    rt.process_block(256, Instant::now());
    assert!(!seen[0].lock().unwrap()[1].0, "play no hace nada siguiendo");
    send_clock(&mut port, 140.0, 48);
    rt.process_block(256, Instant::now());
    let (playing, tempo, _) = *seen[0].lock().unwrap().last().unwrap();
    assert!(playing && (tempo - 140.0).abs() < 0.01, "{playing} {tempo}");
    // Suelto, el transporte vuelve a responder.
    rt.apply(EngineCmd::Sync(None));
    rt.apply(EngineCmd::Stop);
    rt.process_block(256, Instant::now());
    assert!(!seen[0].lock().unwrap().last().unwrap().0);
}

#[test]
fn each_machine_takes_its_time_from_the_composer_its_own_tempo_or_a_port() {
    let (mut rt, seen, mut port) = spies();
    rt.apply(EngineCmd::MachineClock { slot: 0, source: tele_engine::clock::ClockSource::Internal, tempo: 90.0 });
    rt.apply(EngineCmd::Play);
    // Un segundo: el composer (120) avanza 2 negras y la máquina a 90, 1,5.
    for _ in 0..(48_000 / 500) {
        rt.process_block(500, Instant::now());
    }
    rt.process_block(500, Instant::now());
    let own = *seen[0].lock().unwrap().last().unwrap();
    let host = *seen[1].lock().unwrap().last().unwrap();
    assert_eq!((own.1, host.1), (90.0, 120.0));
    assert!((own.2 - 1.5).abs() < 1e-6 && (host.2 - 2.0).abs() < 1e-6, "{own:?} {host:?}");
    // La otra sigue al clock del puerto, aunque el composer esté sonando a 120.
    rt.apply(EngineCmd::MachineClock { slot: 1, source: tele_engine::clock::ClockSource::Port(0), tempo: 120.0 });
    rt.process_block(500, Instant::now());
    assert!(!seen[1].lock().unwrap().last().unwrap().0, "el puerto no manda clock todavía");
    send_clock(&mut port, 100.0, 24);
    rt.process_block(500, Instant::now());
    let (playing, tempo, _) = *seen[1].lock().unwrap().last().unwrap();
    assert!(playing && (tempo - 100.0).abs() < 0.01, "{playing} {tempo}");
}
