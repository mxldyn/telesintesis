//! Entrada y salida MIDI del sistema (midir / CoreMIDI).
//!
//! - Entradas: cada puerto abierto manda sus mensajes a la UI (controladores) y
//!   al motor (notas para las máquinas, clock) por colas separadas.
//! - Salidas: el hilo de audio nunca llama a midir. Encola eventos con su hora
//!   de salida y un hilo dedicado los envía a tiempo.
//!
//! Los puertos se pueden abrir con el programa andando: cada uno ocupa un
//! lugar fijo del motor (entrada o salida) hasta el final de la sesión.

use crate::net;
use midir::{MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const CLIENT: &str = "telesintesis";

pub use tele_core::MidiMsg;

/// Mensaje recibido por un puerto de entrada.
#[derive(Clone, Copy, Debug)]
pub struct PortMsg {
    /// Lugar de entrada del motor por el que llegó.
    pub port: usize,
    pub msg: MidiMsg,
    /// Cuándo llegó (para medir el tempo de un clock externo).
    pub at: Instant,
}

fn is_own(name: &str) -> bool {
    name.to_lowercase().contains(CLIENT)
}

pub fn input_names() -> Vec<String> {
    let Ok(midi) = MidiInput::new(CLIENT) else { return with_net(vec![]) };
    with_net(midi.ports().iter().filter_map(|p| midi.port_name(p).ok()).filter(|n| !is_own(n)).collect())
}

/// Los puertos del sistema y, al final, el de la red local ([`net::PORT`]).
fn with_net(mut names: Vec<String>) -> Vec<String> {
    names.push(net::PORT.to_string());
    names
}

pub fn output_names() -> Vec<String> {
    let Ok(midi) = MidiOutput::new(CLIENT) else { return with_net(vec![]) };
    with_net(midi.ports().iter().filter_map(|p| midi.port_name(p).ok()).filter(|n| !is_own(n)).collect())
}

/// Puertos de entrada abiertos. Al soltarlo se cierran.
#[derive(Default)]
pub struct MidiInputs {
    conns: Vec<MidiInputConnection<()>>,
    pub names: Vec<String>,
}

impl MidiInputs {
    /// Abre el puerto `name` para el lugar `slot`: sus mensajes van a `ui` y
    /// a la cola que se devuelve (para el motor). `None` si no está o no abre.
    pub fn open(&mut self, slot: usize, name: &str, ui: Sender<PortMsg>) -> Option<Consumer<PortMsg>> {
        if name == net::PORT {
            let rx = net::open_input(slot, ui)?;
            self.names.push(name.to_string());
            return Some(rx);
        }
        let midi = MidiInput::new(CLIENT).ok()?;
        let port = midi.ports().into_iter().find(|p| midi.port_name(p).ok().as_deref() == Some(name))?;
        let (mut tx, rx) = RingBuffer::<PortMsg>::new(1024);
        let conn = midi
            .connect(
                &port,
                "in",
                move |_stamp, bytes, _| {
                    if let Some(msg) = MidiMsg::new(bytes) {
                        let m = PortMsg { port: slot, msg, at: Instant::now() };
                        let _ = tx.push(m);
                        // El clock no le sirve a la UI y llega sin parar.
                        if !matches!(msg.data[0], 0xF8 | 0xFE) {
                            let _ = ui.send(m);
                        }
                    }
                },
                (),
            )
            .ok()?;
        self.conns.push(conn);
        self.names.push(name.to_string());
        Some(rx)
    }
}

/// Abre los puertos de entrada nombrados. Devuelve una cola por nombre pedido
/// (alineada con `names`, aunque el puerto no abra: así los índices del router
/// no se corren) y en `MidiInputs::names` sólo los que abrieron.
pub fn open_inputs(names: &[String], ui: Sender<PortMsg>) -> (MidiInputs, Vec<Consumer<PortMsg>>) {
    let mut inputs = MidiInputs::default();
    let consumers = names
        .iter()
        .enumerate()
        .map(|(slot, name)| inputs.open(slot, name, ui.clone()).unwrap_or_else(|| RingBuffer::<PortMsg>::new(1).1))
        .collect();
    (inputs, consumers)
}

/// Evento que el motor quiere enviar por un puerto de salida.
#[derive(Clone, Copy, Debug)]
pub struct OutEvent {
    pub port: usize,
    pub msg: MidiMsg,
    pub due: Instant,
}

/// Puertos de salida abiertos y el hilo que los alimenta.
pub struct MidiOutputs {
    pub names: Vec<String>,
    /// Conexiones nuevas para el hilo de envío, con su lugar.
    add: Sender<(usize, Out)>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for MidiOutputs {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Por dónde sale un lugar de salida: un puerto del sistema o la red local.
enum Out {
    Port(MidiOutputConnection),
    Net(Sender<MidiMsg>),
}

fn connect_output(name: &str) -> Option<Out> {
    if name == net::PORT {
        return net::open_output().map(Out::Net);
    }
    let midi = MidiOutput::new(CLIENT).ok()?;
    let port = midi.ports().into_iter().find(|p| midi.port_name(p).ok().as_deref() == Some(name))?;
    midi.connect(&port, "out").ok().map(Out::Port)
}

impl MidiOutputs {
    /// Abre el puerto `name` en el lugar de salida `slot`. `false` si no está
    /// o no abre.
    pub fn open(&mut self, slot: usize, name: &str) -> bool {
        let Some(conn) = connect_output(name) else { return false };
        if self.add.send((slot, conn)).is_err() {
            return false;
        }
        self.names.push(name.to_string());
        true
    }
}

/// Abre los puertos de salida nombrados (cada uno en su lugar, por orden) y
/// arranca el hilo de envío. Devuelve la cola donde el motor encola eventos.
pub fn open_outputs(names: &[String]) -> (MidiOutputs, Producer<OutEvent>) {
    let (tx, rx) = RingBuffer::<OutEvent>::new(4096);
    let (add, added) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let stop_thread = Arc::clone(&stop);
    let thread = std::thread::Builder::new()
        .name("midi-out".into())
        .spawn(move || {
            // El MIDI sale a horario aunque la ventana esté ocupada: tiempo
            // real, como el audio (se despierta cada 250 µs y trabaja poco).
            tele_core::thread::realtime(1_000, 100);
            send_loop(rx, added, &stop_thread)
        })
        .ok();
    let mut outputs = MidiOutputs { names: Vec::new(), add, stop, thread };
    for (slot, name) in names.iter().enumerate() {
        outputs.open(slot, name);
    }
    (outputs, tx)
}

fn send_loop(mut rx: Consumer<OutEvent>, added: Receiver<(usize, Out)>, stop: &AtomicBool) {
    let mut conns: Vec<Option<Out>> = Vec::new();
    let mut pending: Vec<OutEvent> = Vec::with_capacity(256);
    while !stop.load(Ordering::Relaxed) {
        while let Ok((slot, conn)) = added.try_recv() {
            if conns.len() <= slot {
                conns.resize_with(slot + 1, || None);
            }
            conns[slot] = Some(conn);
        }
        while let Ok(e) = rx.pop() {
            pending.push(e);
        }
        let now = Instant::now();
        // Orden estable por hora: dos eventos del mismo instante salen en el orden encolado.
        pending.sort_by_key(|e| e.due);
        let ready = pending.iter().take_while(|e| e.due <= now).count();
        for e in pending.drain(..ready) {
            match conns.get_mut(e.port) {
                Some(Some(Out::Port(c))) => drop(c.send(e.msg.bytes())),
                // La red tiene su hilo: acá no se espera a nadie.
                Some(Some(Out::Net(tx))) => drop(tx.send(e.msg)),
                _ => {}
            }
        }
        std::thread::sleep(Duration::from_micros(250));
    }
}

/// Un controlador con luces (una superficie de control) que se busca por su
/// nombre y se atiende aparte del motor: lo que manda llega a la ventana, y
/// la ventana le manda sus luces. Un hilo lo busca cada tanto, lo conecta
/// cuando aparece y lo vuelve a buscar si lo desenchufan.
pub struct Controller {
    /// Lo que manda el aparato (sin sysex).
    pub rx: Receiver<MidiMsg>,
    tx: Sender<Vec<u8>>,
    epoch: Arc<std::sync::atomic::AtomicU32>,
}

impl Controller {
    /// Busca un puerto de entrada y uno de salida cuyo nombre contenga
    /// `name`. Al conectarlo le manda `hello`; al terminar, `bye`.
    pub fn open(name: &'static str, hello: Vec<u8>, bye: Vec<u8>) -> Self {
        let (to_ui, rx) = mpsc::channel();
        let (tx, from_ui) = mpsc::channel::<Vec<u8>>();
        let epoch = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let shared = Arc::clone(&epoch);
        let _ = std::thread::Builder::new().name("midi-surface".into()).spawn(move || controller_loop(name, &hello, &bye, &to_ui, &from_ui, &shared));
        Self { rx, tx, epoch }
    }

    /// 0 mientras no está conectado; cambia cada vez que se conecta (hay que
    /// mandarle todas las luces de nuevo).
    pub fn epoch(&self) -> u32 {
        self.epoch.load(Ordering::Relaxed)
    }

    pub fn send(&self, bytes: &[u8]) {
        let _ = self.tx.send(bytes.to_vec());
    }
}

fn controller_connect(name: &str, to_ui: &Sender<MidiMsg>) -> Option<(MidiInputConnection<()>, MidiOutputConnection)> {
    let input = MidiInput::new(CLIENT).ok()?;
    let port = input.ports().into_iter().find(|p| input.port_name(p).is_ok_and(|n| n.contains(name)))?;
    let output = MidiOutput::new(CLIENT).ok()?;
    let out_port = output.ports().into_iter().find(|p| output.port_name(p).is_ok_and(|n| n.contains(name)))?;
    let ui = to_ui.clone();
    let conn = input
        .connect(
            &port,
            "surface-in",
            move |_stamp, bytes, _| {
                if let Some(msg) = MidiMsg::new(bytes) {
                    let _ = ui.send(msg);
                }
            },
            (),
        )
        .ok()?;
    Some((conn, output.connect(&out_port, "surface-out").ok()?))
}

fn controller_loop(name: &str, hello: &[u8], bye: &[u8], to_ui: &Sender<MidiMsg>, from_ui: &Receiver<Vec<u8>>, epoch: &std::sync::atomic::AtomicU32) {
    const LOOK: Duration = Duration::from_secs(3);
    let mut conn: Option<(MidiInputConnection<()>, MidiOutputConnection)> = None;
    let mut looked = Instant::now() - LOOK;
    let mut times = 0u32;
    loop {
        if looked.elapsed() >= LOOK {
            looked = Instant::now();
            if conn.is_none() {
                conn = controller_connect(name, to_ui);
                if let Some((_, out)) = conn.as_mut() {
                    let _ = out.send(hello);
                    times += 1;
                    epoch.store(times, Ordering::Relaxed);
                }
            } else if !output_names().iter().any(|n| n.contains(name)) {
                // Lo desenchufaron.
                conn = None;
                epoch.store(0, Ordering::Relaxed);
            }
        }
        match from_ui.recv_timeout(Duration::from_millis(100)) {
            Ok(bytes) => {
                if let Some((_, out)) = conn.as_mut() {
                    let _ = out.send(&bytes);
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    if let Some((_, out)) = conn.as_mut() {
        let _ = out.send(bye);
        // Que alcance a salir antes de cerrar el puerto.
        std::thread::sleep(Duration::from_millis(50));
    }
}
