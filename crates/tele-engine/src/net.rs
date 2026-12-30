//! MIDI por la red local: un puerto más de las listas ([`PORT`]), que une a
//! todas las computadoras con telesintesis que lo tengan abierto. Lo que sale
//! por él le llega a las demás por el suyo, y al revés. Se encuentran solas
//! (Bonjour) por cualquier red que las una: el wifi, un cable de red o un
//! cable Thunderbolt entre las dos.
//!
//! Nada sale a la red hasta que algo abre el puerto. Cada par de máquinas se
//! habla por una conexión TCP (llega todo y en orden: una nota no se queda
//! sonando por un paquete perdido), abierta por la de identificador menor.

use crate::midi::PortMsg;
use mdns_sd::{RecvTimeoutError, ServiceDaemon, ServiceEvent, ServiceInfo};
use rtrb::{Consumer, Producer, RingBuffer};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tele_core::MidiMsg;

/// El nombre del puerto en las listas de entradas y de salidas.
pub const PORT: &str = "telesintesis net";

const SERVICE: &str = "_tsmidi._tcp.local.";
/// Lo primero que se dicen las dos puntas, seguido del identificador de cada una.
const HELLO: &[u8; 8] = b"TSMIDI1\n";
const ID_LEN: usize = 16;

/// Un lugar de entrada del motor que escucha la red.
struct Sink {
    slot: usize,
    tx: Producer<PortMsg>,
    ui: Sender<PortMsg>,
}

struct Hub {
    id: String,
    /// Las conexiones abiertas, por el identificador de la otra punta.
    peers: Mutex<HashMap<String, TcpStream>>,
    sinks: Mutex<Vec<Sink>>,
    /// Hacia el hilo que escribe en la red.
    out: Mutex<Sender<MidiMsg>>,
    connected: AtomicUsize,
}

static HUB: OnceLock<Option<Arc<Hub>>> = OnceLock::new();

/// La red, arrancándola la primera vez que se la pide. `None` si no se pudo
/// (sin red, o no dejan escuchar).
fn hub() -> Option<Arc<Hub>> {
    HUB.get_or_init(|| start().ok()).clone()
}

/// Cuántas computadoras hay conectadas por el puerto de red (0 si nadie lo abrió).
pub fn peers() -> usize {
    HUB.get().and_then(Option::as_ref).map_or(0, |h| h.connected.load(Ordering::Relaxed))
}

/// Pone a escuchar la red al lugar de entrada `slot`: lo que llegue va a
/// `ui` y a la cola que se devuelve (para el motor).
pub fn open_input(slot: usize, ui: Sender<PortMsg>) -> Option<Consumer<PortMsg>> {
    let hub = hub()?;
    let (tx, rx) = RingBuffer::<PortMsg>::new(1024);
    hub.sinks.lock().ok()?.push(Sink { slot, tx, ui });
    Some(rx)
}

/// Por dónde mandar a la red (a todas las conectadas).
pub fn open_output() -> Option<Sender<MidiMsg>> {
    Some(hub()?.out.lock().ok()?.clone())
}

fn new_id() -> String {
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    format!("{:016x}", nanos ^ (std::process::id() as u64).rotate_left(40))
}

fn start() -> std::io::Result<Arc<Hub>> {
    let listener = TcpListener::bind(("0.0.0.0", 0))?;
    let port = listener.local_addr()?.port();
    let (out, outgoing) = mpsc::channel();
    let hub = Arc::new(Hub { id: new_id(), peers: Mutex::default(), sinks: Mutex::default(), out: Mutex::new(out), connected: AtomicUsize::new(0) });
    let spawn = |name: &str, f: Box<dyn FnOnce() + Send>| std::thread::Builder::new().name(name.into()).spawn(f).map(drop);
    let h = Arc::clone(&hub);
    spawn("net-midi-accept", Box::new(move || accept_loop(&h, listener)))?;
    let h = Arc::clone(&hub);
    spawn("net-midi-out", Box::new(move || write_loop(&h, outgoing)))?;
    let h = Arc::clone(&hub);
    spawn("net-midi-find", Box::new(move || find_loop(&h, port)))?;
    Ok(hub)
}

/// Las que llaman: se presentan y, si son de las nuestras, se las escucha.
fn accept_loop(hub: &Arc<Hub>, listener: TcpListener) {
    for stream in listener.incoming().flatten() {
        let hub = Arc::clone(hub);
        let _ = std::thread::Builder::new().name("net-midi-in".into()).spawn(move || serve(&hub, stream));
    }
}

/// El saludo de las dos puntas. Devuelve el identificador de la otra.
fn greet(stream: &mut TcpStream, id: &str) -> Option<String> {
    stream.set_nodelay(true).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    stream.write_all(HELLO).ok()?;
    stream.write_all(id.as_bytes()).ok()?;
    let mut hello = [0; HELLO.len() + ID_LEN];
    stream.read_exact(&mut hello).ok()?;
    stream.set_read_timeout(None).ok()?;
    let (magic, theirs) = hello.split_at(HELLO.len());
    let theirs = std::str::from_utf8(theirs).ok()?;
    (magic == HELLO && theirs != id).then(|| theirs.to_string())
}

/// Una conexión, de principio a fin: saludo, y leer lo que mande hasta que se corte.
fn serve(hub: &Hub, mut stream: TcpStream) {
    let Some(peer) = greet(&mut stream, &hub.id) else { return };
    let Ok(writer) = stream.try_clone() else { return };
    {
        let Ok(mut peers) = hub.peers.lock() else { return };
        // Si las dos se llamaron a la vez, queda la primera.
        if peers.contains_key(&peer) {
            return;
        }
        peers.insert(peer.clone(), writer);
        hub.connected.store(peers.len(), Ordering::Relaxed);
    }
    let mut frame = [0u8; 4];
    while read_frame(&mut stream, &mut frame).is_some() {
        let Some(msg) = MidiMsg::new(&frame[1..1 + frame[0] as usize]) else { continue };
        let at = Instant::now();
        let Ok(mut sinks) = hub.sinks.lock() else { break };
        for sink in sinks.iter_mut() {
            let m = PortMsg { port: sink.slot, msg, at };
            let _ = sink.tx.push(m);
            // El clock no le sirve a la UI y llega sin parar.
            if !matches!(msg.data[0], 0xF8 | 0xFE) {
                let _ = sink.ui.send(m);
            }
        }
    }
    if let Ok(mut peers) = hub.peers.lock() {
        peers.remove(&peer);
        hub.connected.store(peers.len(), Ordering::Relaxed);
    }
}

/// Un mensaje: un byte con su largo (1 a 3) y sus bytes.
fn read_frame(stream: &mut TcpStream, frame: &mut [u8; 4]) -> Option<()> {
    stream.read_exact(&mut frame[..1]).ok()?;
    let len = frame[0] as usize;
    if !(1..=3).contains(&len) {
        return None;
    }
    stream.read_exact(&mut frame[1..1 + len]).ok()
}

fn frame_of(msg: &MidiMsg) -> ([u8; 4], usize) {
    let bytes = msg.bytes();
    let mut frame = [bytes.len() as u8, 0, 0, 0];
    frame[1..1 + bytes.len()].copy_from_slice(bytes);
    (frame, 1 + bytes.len())
}

/// Lo que sale va a todas las conectadas. A la que no se le puede escribir
/// se la corta: el que la lee la saca de la lista.
fn write_loop(hub: &Hub, outgoing: Receiver<MidiMsg>) {
    for msg in outgoing {
        let (frame, len) = frame_of(&msg);
        let Ok(mut peers) = hub.peers.lock() else { return };
        for stream in peers.values_mut() {
            if stream.write_all(&frame[..len]).is_err() {
                let _ = stream.shutdown(std::net::Shutdown::Both);
            }
        }
    }
}

/// Se anuncia y busca a las demás. A las que se ven y no están conectadas
/// las llama la de identificador menor, y lo vuelve a intentar si se corta.
fn find_loop(hub: &Arc<Hub>, port: u16) {
    let Ok(daemon) = ServiceDaemon::new() else { return };
    let host = format!("ts-{}.local.", hub.id);
    let Ok(info) = ServiceInfo::new(SERVICE, &hub.id, &host, "", port, None) else { return };
    if daemon.register(info.enable_addr_auto()).is_err() {
        return;
    }
    let Ok(found) = daemon.browse(SERVICE) else { return };
    let mut seen: HashMap<String, Vec<SocketAddr>> = HashMap::new();
    loop {
        match found.recv_timeout(Duration::from_secs(2)) {
            Ok(ServiceEvent::ServiceResolved(service)) => {
                let id = service.get_fullname().split('.').next().unwrap_or_default().to_string();
                // Primero las IPv4: las IPv6 de enlace local necesitan saber por qué interfaz.
                let mut addrs: Vec<IpAddr> = service.get_addresses().iter().map(|a| a.to_ip_addr()).collect();
                addrs.sort_by_key(|a| a.is_ipv6());
                if id.len() == ID_LEN && id != hub.id {
                    seen.insert(id, addrs.into_iter().map(|a| SocketAddr::new(a, service.get_port())).collect());
                }
            }
            Ok(ServiceEvent::ServiceRemoved(_, fullname)) => {
                seen.remove(fullname.split('.').next().unwrap_or_default());
            }
            Ok(_) => {}
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        for (id, addrs) in &seen {
            if hub.id < *id && !hub.peers.lock().is_ok_and(|p| p.contains_key(id)) {
                call(hub, addrs);
            }
        }
    }
}

fn call(hub: &Arc<Hub>, addrs: &[SocketAddr]) {
    let Some(stream) = addrs.iter().find_map(|a| TcpStream::connect_timeout(a, Duration::from_millis(500)).ok()) else { return };
    let hub = Arc::clone(hub);
    let _ = std::thread::Builder::new().name("net-midi-in".into()).spawn(move || serve(&hub, stream));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_travels_as_its_length_and_its_bytes() {
        let note = MidiMsg::new(&[0x90, 60, 100]).unwrap();
        assert_eq!(frame_of(&note), ([3, 0x90, 60, 100], 4));
        let clock = MidiMsg::realtime(0xF8);
        assert_eq!(frame_of(&clock), ([1, 0xF8, 0, 0], 2));
    }

    /// Dos puntas en esta máquina (sin anunciarse en la red): se saludan,
    /// lo que manda una le llega a los lugares de entrada de la otra, y al
    /// cortarse deja de contar como conectada.
    #[test]
    fn two_ends_greet_and_what_one_sends_reaches_the_inputs_of_the_other() {
        let end = |id: &str| {
            let (out, outgoing) = mpsc::channel();
            let hub = Arc::new(Hub { id: id.into(), peers: Mutex::default(), sinks: Mutex::default(), out: Mutex::new(out), connected: AtomicUsize::new(0) });
            let h = Arc::clone(&hub);
            std::thread::spawn(move || write_loop(&h, outgoing));
            hub
        };
        let (a, b) = (end("aaaaaaaaaaaaaaaa"), end("bbbbbbbbbbbbbbbb"));
        let (ui, ui_rx) = mpsc::channel();
        let (tx, mut rx) = RingBuffer::<PortMsg>::new(16);
        b.sinks.lock().unwrap().push(Sink { slot: 5, tx, ui });
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let hb = Arc::clone(&b);
        std::thread::spawn(move || accept_loop(&hb, listener));
        call(&a, &[addr]);
        let wait = |ok: &dyn Fn() -> bool| {
            let t0 = Instant::now();
            while !ok() && t0.elapsed() < Duration::from_secs(3) {
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(ok());
        };
        wait(&|| a.connected.load(Ordering::Relaxed) == 1 && b.connected.load(Ordering::Relaxed) == 1);
        let out = a.out.lock().unwrap().clone();
        for bytes in [&[0x90, 60, 100][..], &[0xF8], &[0xC3, 7]] {
            out.send(MidiMsg::new(bytes).unwrap()).unwrap();
        }
        wait(&|| rx.slots() == 3);
        let got: Vec<PortMsg> = std::iter::from_fn(|| rx.pop().ok()).collect();
        assert!(got.iter().all(|m| m.port == 5));
        assert_eq!(got.iter().map(|m| m.msg.bytes().to_vec()).collect::<Vec<_>>(), [vec![0x90, 60, 100], vec![0xF8], vec![0xC3, 7]]);
        // A la UI, todo menos el clock.
        assert_eq!(ui_rx.try_iter().map(|m| m.msg.data[0]).collect::<Vec<_>>(), [0x90, 0xC3]);
        // No se llama a sí misma ni dos veces a la misma.
        call(&a, &[addr]);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!((a.connected.load(Ordering::Relaxed), b.connected.load(Ordering::Relaxed)), (1, 1));
        // Se corta: las dos lo notan.
        for s in a.peers.lock().unwrap().values() {
            s.shutdown(std::net::Shutdown::Both).unwrap();
        }
        wait(&|| a.connected.load(Ordering::Relaxed) == 0 && b.connected.load(Ordering::Relaxed) == 0);
    }
}
