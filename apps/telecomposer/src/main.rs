//! telecomposer — host de la suite telesintesis.
//!
//! Uso: `telecomposer [proyecto.teleproj] [sample.wav | carpeta ...]`
//! - Si el proyecto existe se carga; si no, arranca con el beat de demo y se
//!   guarda ahí con Ctrl-S (por defecto `telesintesis.teleproj`).
//! - Los WAV (o carpetas con WAV) se agregan al pool de teletrack.
//!
//! Opciones: `--tui` corre en la terminal en vez de abrir la ventana ·
//! `--snapshot archivo.png` dibuja un cuadro a un PNG y sale · `--machine N`
//! abre el detalle de la máquina N · `--size 1920x1080` tamaño del lienzo del
//! snapshot · `--film guion video.rgb audio.wav` filma un guion sin abrir
//! ventana ni interfaz de audio (ver `film.rs`) · `--channel N` abre el detalle del canal N · `--lang es` idioma de la interfaz (por defecto inglés).
//!
//! Vistas: F1 máquinas (otra vez F1 = siguiente máquina) · F2 mixer · F3 ruteo
//! MIDI (o ` para alternar). En ventana, shift-tab (o F3) abre la patchera:
//! los cables de audio y de MIDI.

mod apc;
mod open;
mod patch;
mod save;
mod channel;
mod config;
mod film;
mod fleet;
mod history;
mod loading;
mod home;
mod midimenu;
mod mix;
mod ports;
mod project;
mod recent;
mod setup;
mod tempo;
mod views;
mod vst;

use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::{DefaultTerminal, Frame, Terminal};
use setup::{Names, Setup};
use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
use tele_engine::midi::{self, PortMsg};
use tele_engine::{Engine, EngineCmd, EngineConfig};
use tele_ui::{HostView, MachineUi};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    /// Lienzo de máquinas + mixer (sólo en ventana).
    Home,
    /// Detalle de un canal del mixer (sólo en ventana).
    Channel(usize),
    Machine,
    Mixer,
    Routing,
    /// La patchera: cables de audio y MIDI (sólo en ventana).
    Patch,
}

pub struct App {
    engine: Engine,
    /// Mitades de UI de las máquinas del proyecto (hasta seis).
    machines: Vec<Box<dyn MachineUi>>,
    /// Cómo se llama cada una y en qué lugar del motor está (mismo orden).
    instances: Vec<fleet::Instance>,
    /// Máquina que se ve en F1 y recibe teclado y CCs.
    focus: usize,
    project: PathBuf,
    message: String,
    /// Los puertos MIDI abiertos y su lugar en el motor.
    ports: ports::Ports,
    /// Las rutas que el motor tiene prendidas.
    routes_sent: Box<midimenu::RouteMatrix>,
    /// Las pistas que cada máquina tiene apartadas en el motor.
    splits_sent: [u32; tele_engine::MACHINE_SLOTS],
    /// El lugar de la máquina de cada bus, como se le mandó al motor.
    buses_sent: [Option<u8>; tele_core::BUSES],
    /// Menú MIDI de una máquina, si está abierto.
    midi_menu: Option<midimenu::MidiMenu>,
    /// Los puertos MIDI de entrada conectados, como se vieron la última vez
    /// que una máquina abrió su lista de fuentes.
    midi_ports_seen: Vec<String>,
    plugins: Arc<teleplug::Registry>,
    /// Fallas ya informadas de cada plugin (para avisar sólo las nuevas).
    faults_seen: Vec<u32>,
    midi_rx: Receiver<PortMsg>,
    last_midi: Option<Instant>,
    /// Los indicadores MIDI IN y OUT de la barra de arriba.
    midi_leds: [home::Led; 2],
    /// El punto del botón EXT, que late con el clock que llega.
    midi_leds_clock: home::Led,
    /// Lo que muestra el medidor de CPU (0..1 del tiempo de cada bloque) y
    /// cuándo se movió por última vez.
    cpu: home::CpuMeter,
    setup: Setup,
    names: Names,
    view: View,
    mixer_sel: usize,
    route_cursor: (usize, usize),
    home: home::Home,
    detail: channel::Detail,
    patch: patch::Patch,
    /// Corre en ventana (hay pantalla principal) y no en la terminal.
    windowed: bool,
    /// Diálogo de guardar, si está abierto.
    save_dialog: Option<save::SaveDialog>,
    /// El proyecto ya tiene archivo (se abrió o se guardó): guardar no pregunta.
    saved: bool,
    /// Copiar los samples al guardar directo (lo último que se eligió).
    collect: bool,
    /// Diálogo de abrir proyecto, si está abierto.
    open_dialog: Option<open::OpenDialog>,
    /// Configuración general (interfaces de audio, escucha): no es del proyecto.
    config: config::Config,
    /// Hoja de configuración, si está abierta.
    config_sheet: Option<config::ConfigSheet>,
    /// La sesión de Ableton Link, desde que se la pidió por primera vez.
    link: Option<tele_link::Link>,
    /// Ventanita para escribir el tempo, si está abierta.
    tempo_dialog: Option<tempo::TempoDialog>,
    /// Hacia dónde se está empujando el transporte (-1, 0, 1).
    nudge: i8,
    /// Aviso que se muestra unos segundos sobre cualquier pantalla.
    toast: Option<(Instant, String)>,
    /// Abriendo un proyecto: en qué etapa va.
    loading: Option<loading::Loading>,
    /// Deshacer y rehacer.
    history: history::History,
    /// Los plugins VST: el catálogo, el escaneo y los que están cargados.
    vst: vst::VstHost,
    /// El APC40 mkII, si está enchufado.
    apc: apc::Apc,
}

fn main() -> Result<(), Box<dyn Error>> {
    // Abierto desde el Finder (la aplicación de macOS) la carpeta es la raíz
    // del disco: ahí no hay proyecto ni se puede guardar. Se arranca en la
    // carpeta personal.
    if std::env::current_dir().is_ok_and(|d| d == Path::new("/"))
        && let Some(home) = std::env::var_os("HOME")
    {
        let _ = std::env::set_current_dir(home);
    }
    // El proyecto de la carpeta, si hay (también con la extensión de antes).
    let mut project = PathBuf::from("telesintesis.teleproj");
    if !project.exists() && Path::new("telesintesis.toml").exists() {
        project = PathBuf::from("telesintesis.toml");
    }
    let mut samples = Vec::new();
    let (mut tui, mut snapshot, mut quit_after, mut start_machine) = (false, None, None, None::<usize>);
    let mut film: Option<film::Film> = None;
    let mut size = (tele_gfx::WIDTH, tele_gfx::HEIGHT);
    let mut start_channel = None::<usize>;
    let mut mouse_script = String::new();
    let mut key_script = String::new();
    let mut drops: Vec<PathBuf> = Vec::new();
    let mut args = std::env::args().skip(1);
    // El escaneo de VST se hace llamándose a sí mismo: un bundle por proceso.
    if std::env::args().nth(1).as_deref() == Some(tele_vst::scan::SCAN_FLAG) {
        tele_vst::scan::child_main(Path::new(&std::env::args().nth(2).unwrap_or_default()));
    }
    while let Some(arg) = args.next() {
        let path = PathBuf::from(&arg);
        if arg == "--tui" {
            tui = true;
        } else if arg == "--snapshot" {
            snapshot = Some(PathBuf::from(args.next().ok_or("--snapshot necesita un archivo .png")?));
            // Una captura no deja rastros al lado de los samples.
            teletrack::slices::DRY_RUN.store(true, std::sync::atomic::Ordering::Relaxed);
        } else if arg == "--film" {
            let mut next = || args.next().map(PathBuf::from).ok_or("--film necesita GUION VIDEO.rgb AUDIO.wav");
            film = Some(film::Film::read(&next()?, next()?, next()?)?);
            // Tampoco una filmación.
            teletrack::slices::DRY_RUN.store(true, std::sync::atomic::Ordering::Relaxed);
        } else if arg == "--quit-after" {
            let ms: u64 = args.next().and_then(|v| v.parse().ok()).ok_or("--quit-after necesita milisegundos")?;
            quit_after = Some(Instant::now() + Duration::from_millis(ms));
        } else if arg == "--machine" {
            start_machine = Some(args.next().and_then(|v| v.parse().ok()).ok_or("--machine necesita un número")?);
        } else if arg == "--keys" {
            key_script = args.next().ok_or("--keys necesita las teclas")?;
        } else if arg == "--drop" {
            drops.push(PathBuf::from(args.next().ok_or("--drop necesita un archivo")?));
        } else if arg == "--mouse" {
            mouse_script = args.next().ok_or("--mouse necesita los pasos")?;
        } else if arg == "--channel" {
            start_channel = Some(args.next().and_then(|v| v.parse::<usize>().ok()).ok_or("--channel necesita un número")?);
        } else if arg == "--size" {
            let v = args.next().unwrap_or_default();
            let parsed = v.split_once('x').and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)));
            size = parsed.ok_or("--size necesita ANCHOxALTO, por ejemplo 1920x1080")?;
        } else if arg == "--lang" {
            let code = args.next().unwrap_or_default();
            if !tele_ui::i18n::set_code(&code) {
                return Err(format!("idioma desconocido: {code} (hay: en, es)").into());
            }
        } else if project::is_project_name(&path) {
            project = path;
        } else {
            samples.push(path);
        }
    }

    let (plugins, plugin_errors) = load_plugins();
    let plugins = Arc::new(plugins);
    let fresh = !project.exists();
    // Un proyecto nuevo arranca con una sola máquina, vacía: una teletrack.
    let loaded = if fresh { None } else { Some(project::read(&project)?) };
    let ids: Vec<String> = loaded.as_ref().map_or_else(|| vec!["teletrack".to_string()], |l| l.ids.clone());
    let mut rts: Vec<Box<dyn tele_core::Machine>> = Vec::new();
    let mut machines: Vec<Box<dyn MachineUi>> = Vec::new();
    let mut instances = Vec::new();
    let mut samples_left = project::expand_samples(&samples)?;
    for (slot, id) in ids.iter().enumerate() {
        // Los archivos de la línea de comandos van a la primera teletrack.
        let mine = if fleet::kind_of(id) == "teletrack" { std::mem::take(&mut samples_left) } else { Vec::new() };
        let (rt, ui) = fleet::create(fleet::kind_of(id), &plugins, &mine)?;
        rts.push(rt);
        machines.push(ui);
        instances.push(fleet::Instance { id: id.clone(), slot });
    }
    // Los lugares que sobran, vacíos.
    while rts.len() < tele_engine::MACHINE_SLOTS {
        rts.push(Box::new(tele_engine::Silent));
    }
    let slots = fleet::slot_names(&instances);
    let names_ref: Vec<&str> = ids.iter().map(String::as_str).collect();
    let (ins, outs) = (midi::input_names(), midi::output_names());
    if let Some(l) = &loaded {
        l.fill(&mut machines)?;
        recent::note_project(&project);
    }
    let mut setup = loaded.and_then(|l| l.setup).unwrap_or_else(|| Setup::default_for(&names_ref, &ins, &outs));

    // Los puertos MIDI se abren después, cuando algo los usa (las externas
    // del proyecto, el clock de la configuración): cada uno en un lugar del motor.
    let (midi_tx, midi_rx) = mpsc::channel();
    let (midi_outputs, midi_out) = midi::open_outputs(&[]);
    // Pares de entradas de audio: los de las externas y, atrás, los de la
    // interfaz que se pueden elegir directo en un canal.
    let ext_pairs = setup.ext_audio().iter().filter_map(|e| e.audio_in).map(|[a, b]| [a.max(1) - 1, b.max(1) - 1]).collect::<Vec<_>>();
    let audio_inputs = ext_pairs.into_iter().chain((0..setup::IN_PAIRS).map(|k| [k * 2, k * 2 + 1])).collect();

    // Las interfaces de audio guardadas; la que no esté se reemplaza por la
    // salida del sistema (o por ninguna entrada).
    let config = config::Config::load();
    tele_gfx::palettes::wear(tele_gfx::palettes::named(&config.palette));
    let engine_config = EngineConfig {
        tempo: setup.tempo,
        machines: rts,
        midi_in: Vec::new(),
        midi_out: Some(midi_out),
        midi_out_ports: 0,
        audio_inputs,
    };
    let engine = if film.is_some() { Engine::start_offline(engine_config, film::DEVICE)? } else { Engine::start(engine_config, &config.audio.to_engine())? };
    for m in machines.iter_mut() {
        m.audio_ready(engine.sample_rate, tele_engine::MAX_BLOCK);
    }
    let slots_ref: Vec<&str> = slots.iter().map(String::as_str).collect();
    let names = Names::new(&slots_ref, &setup, &[], &[]);
    setup.normalize(&names.project_sources());
    debug_assert!(names.check(&engine.layout));

    let mut message = config::audio_note(&config.audio, &engine);
    if !plugin_errors.is_empty() {
        message = format!("plugins que no cargaron: {}", plugin_errors.join(" · "));
    }
    let machines_len = machines.len();
    let mut app = App {
        engine,
        machines,
        instances,
        focus: start_machine.unwrap_or(1).clamp(1, machines_len.max(1)) - 1,
        project,
        message,
        ports: ports::Ports::new(midi_outputs, midi_tx),
        routes_sent: Box::new([[false; tele_engine::MAX_NODES]; tele_engine::MAX_NODES]),
        splits_sent: [0; tele_engine::MACHINE_SLOTS],
        buses_sent: [None; tele_core::BUSES],
        midi_menu: None,
        midi_ports_seen: Vec::new(),
        faults_seen: vec![0; plugins.len()],
        plugins,
        midi_rx,
        last_midi: None,
        midi_leds: Default::default(),
        midi_leds_clock: Default::default(),
        cpu: Default::default(),
        setup,
        names,
        view: if tui || start_machine.is_some() { View::Machine } else { View::Home },
        mixer_sel: 0,
        route_cursor: (0, 0),
        home: home::Home::new(machines_len),
        detail: channel::Detail::default(),
        patch: patch::Patch::default(),
        windowed: !tui,
        save_dialog: None,
        saved: !fresh,
        collect: false,
        open_dialog: None,
        config,
        config_sheet: None,
        link: None,
        tempo_dialog: None,
        nudge: 0,
        toast: None,
        loading: None,
        history: history::History::new(),
        vst: vst::VstHost::load(),
        // Una captura no toca el aparato.
        apc: if snapshot.is_some() || film.is_some() { apc::Apc::default() } else { apc::Apc::connect() },
    };
    if !app.message.is_empty() {
        app.toast = Some((Instant::now(), app.message.clone()));
    }
    app.push_setup();
    if let Some(note) = app.sync_master() {
        app.toast = Some((Instant::now(), note));
    }
    if let Some(ch) = start_channel.filter(|_| !tui) {
        app.detail.open();
        // El 17 es el principal.
        app.view = View::Channel(ch.clamp(1, home::CHANNELS + 1) - 1);
    }

    if tui {
        let mut terminal = ratatui::init();
        let result = run(&mut terminal, &mut app);
        ratatui::restore();
        return result;
    }
    let mut screen = WindowScreen::new(app, quit_after)?;
    if let Some(film) = film {
        return film.shoot(&mut screen, size);
    }
    if let Some(path) = snapshot {
        let mut canvas = tele_gfx::Canvas::new(size.0, size.1);
        tele_gfx::Screen::frame(&mut screen, &mut canvas);
        // Archivos, teclas y ratón simulados para probar la interfaz sin ventana.
        for path in &drops {
            tele_gfx::Screen::drop_file(&mut screen, path);
        }
        let script_apc = |hex: &str| {
            let bytes: Vec<u8> = hex.split('.').filter_map(|b| u8::from_str_radix(b, 16).ok()).collect();
            midi::MidiMsg::new(&bytes).ok_or("apc:ESTADO.NÚMERO.VALOR, en hexadecimal")
        };
        let mut surface = false;
        for token in key_script.split_whitespace() {
            // `apc:90.3A.7F` es un mensaje del APC40 (en hexadecimal).
            if let Some(hex) = token.strip_prefix("apc:") {
                screen.app.apc_input(script_apc(hex)?);
                // Como con el aparato conectado: se le calculan las luces.
                let _ = screen.app.apc_lights();
                surface = true;
                tele_gfx::Screen::frame(&mut screen, &mut canvas);
                continue;
            }
            tele_gfx::Screen::key(&mut screen, script_key(token));
            tele_gfx::Screen::frame(&mut screen, &mut canvas);
        }
        for step in mouse_script.split_whitespace() {
            // Entre los clics también puede ir una tecla: `key:enter`.
            if let Some(hex) = step.strip_prefix("apc:") {
                screen.app.apc_input(script_apc(hex)?);
                // Como con el aparato conectado: se le calculan las luces.
                let _ = screen.app.apc_lights();
                surface = true;
                tele_gfx::Screen::frame(&mut screen, &mut canvas);
                continue;
            }
            if let Some(token) = step.strip_prefix("key:") {
                tele_gfx::Screen::key(&mut screen, script_key(token));
                tele_gfx::Screen::frame(&mut screen, &mut canvas);
                continue;
            }
            let (kind, at) = step.split_once(':').ok_or("--mouse: down:x,y cmd:x,y shift:x,y scmd:x,y move:x,y up:x,y wheel:x,y swheel:x,y wheeldn:x,y hwheel:x,y hwheelback:x,y swipe:x,y")?;
            let (x, y) = at.split_once(',').ok_or("--mouse: falta x,y")?;
            // Dos dedos hacia la izquierda, 300 píxeles.
            if kind == "swipe" {
                tele_gfx::Screen::swipe(&mut screen, x.parse()?, y.parse()?, -300.0);
                tele_gfx::Screen::frame(&mut screen, &mut canvas);
                continue;
            }
            let (command, shift) = (kind == "cmd" || kind == "scmd", kind == "shift" || kind == "swheel" || kind == "scmd");
            let kind = match kind {
                "down" | "cmd" | "shift" | "scmd" => tele_gfx::MouseKind::Down,
                "up" => tele_gfx::MouseKind::Up,
                "wheel" | "swheel" => tele_gfx::MouseKind::Wheel(1.0),
                "wheeldn" => tele_gfx::MouseKind::Wheel(-1.0),
                "hwheel" => tele_gfx::MouseKind::HWheel(1.0),
                "hwheelback" => tele_gfx::MouseKind::HWheel(-1.0),
                _ => tele_gfx::MouseKind::Move,
            };
            tele_gfx::Screen::mouse(&mut screen, tele_gfx::MouseEvent { x: x.parse()?, y: y.parse()?, kind, command, shift, alt: false });
            tele_gfx::Screen::frame(&mut screen, &mut canvas);
        }
        if surface {
            println!("{}", screen.app.apc_report());
        }
        return canvas.save_png(&path);
    }
    tele_gfx::run("telesintesis", screen)
}

/// Una tecla de un guion: `C-` `M-` `S-` delante son ctrl, ⌘ y shift.
fn script_key(token: &str) -> KeyEvent {
    let (ctrl, token) = token.strip_prefix("C-").map_or((false, token), |n| (true, n));
    let (cmd, token) = token.strip_prefix("M-").map_or((false, token), |n| (true, n));
    let (shift, name) = token.strip_prefix("S-").map_or((false, token), |n| (true, n));
    let code = match name {
        "enter" => KeyCode::Enter,
        // Como lo manda la ventana: shift-tab es otra tecla.
        "tab" if shift => KeyCode::BackTab,
        "tab" => KeyCode::Tab,
        "esc" => KeyCode::Esc,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "pgup" => KeyCode::PageUp,
        "pgdn" => KeyCode::PageDown,
        "del" => KeyCode::Delete,
        "bksp" => KeyCode::Backspace,
        "space" => KeyCode::Char(' '),
        other => KeyCode::Char(other.chars().next().unwrap_or(' ')),
    };
    let mut mods = KeyModifiers::NONE;
    for (on, m) in [(cmd, tele_ui::COMMAND), (ctrl, KeyModifiers::CONTROL), (shift, KeyModifiers::SHIFT)] {
        if on {
            mods |= m;
        }
    }
    KeyEvent::new(code, mods)
}

/// El host dentro de la ventana. La pantalla principal se dibuja con píxeles;
/// las vistas de detalle todavía son texto, que `Grid` pinta en el lienzo.
/// Una línea por segundo con cortes de audio: cuántos, la carga más alta del
/// hilo de audio y el tamaño del bloque. Sin cortes, nada (y la carga se
/// vuelve a medir desde cero).
fn audio_report(status: &tele_engine::Status, sample_rate: f32) -> Option<String> {
    let (xruns, load, block) = (status.take_xruns(), status.take_load(), status.block());
    (xruns > 0).then(|| {
        let ms = block as f64 * 1000.0 / sample_rate.max(1.0) as f64;
        let why = if load >= 0.8 { "el cálculo no llega a tiempo (subir el buffer o bajar la carga)" } else { "el cálculo llega a tiempo (probar un buffer más grande)" };
        format!("audio: {xruns} corte(s) en el último segundo · carga máx {:.0}% · buffer {block} cuadros ({ms:.1} ms) · {why}", load * 100.0)
    })
}

struct WindowScreen {
    app: App,
    terminal: Terminal<TestBackend>,
    cells: (u16, u16),
    grid: tele_gfx::Grid,
    /// El último cuadro fue de texto (si no, hay que repintar todas las celdas).
    text_shown: bool,
    started: Instant,
    quit_after: Option<Instant>,
    quit: bool,
    /// Tamaño del último cuadro, para ubicar los clics.
    size: (i32, i32),
    /// Cuándo se miraron por última vez los cortes de audio.
    audio_report: Instant,
}

impl WindowScreen {
    fn new(app: App, quit_after: Option<Instant>) -> Result<Self, Box<dyn Error>> {
        let cells = ((tele_gfx::WIDTH / tele_gfx::CELL_W) as u16, (tele_gfx::HEIGHT / tele_gfx::CELL_H) as u16);
        let terminal = Terminal::new(TestBackend::new(cells.0, cells.1))?;
        Ok(Self {
            app,
            terminal,
            cells,
            grid: tele_gfx::Grid::default(),
            text_shown: false,
            started: Instant::now(),
            quit_after,
            quit: false,
            size: (tele_gfx::WIDTH as i32, tele_gfx::HEIGHT as i32),
            audio_report: Instant::now(),
        })
    }
}

impl tele_gfx::Screen for WindowScreen {
    fn frame(&mut self, canvas: &mut tele_gfx::Canvas) -> tele_gfx::Flow {
        if self.quit || self.quit_after.is_some_and(|t| Instant::now() >= t) {
            return tele_gfx::Flow::Quit;
        }
        let host = self.app.host_view();
        self.app.advance_loading();
        self.app.history_tick();
        self.app.poll_midi();
        self.app.apc_tick();
        self.app.poll_faults();
        self.app.engine.collect_trash();
        self.app.vst_tick();
        let inputs = self.app.engine.in_channels;
        for m in self.app.machines.iter_mut() {
            m.input_channels(inputs);
            m.input_machines(&self.app.setup.buses);
        }
        self.app.push_buses();
        self.app.midi_sources_tick();
        self.app.audio_sources_tick();
        if self.app.loading.is_none() {
            self.app.patch_follow_interfaces();
        }
        let peak = self.app.engine.status().take_load_shown();
        self.app.cpu.feed(peak, Instant::now());
        if self.audio_report.elapsed() >= Duration::from_secs(1) {
            self.audio_report = Instant::now();
            if let Some(line) = audio_report(self.app.engine.status(), self.app.engine.sample_rate) {
                eprintln!("{line}");
            }
        }
        let native = match self.app.view {
            View::Home => {
                self.app.draw_home(canvas, &host);
                true
            }
            View::Channel(ch) => {
                self.app.draw_channel(canvas, &host, ch);
                true
            }
            View::Patch => {
                self.app.draw_patch(canvas, &host);
                true
            }
            View::Machine => {
                let focus = self.app.focus;
                // La barra del host arriba; el resto es de la máquina, con su reloj.
                let own = self.app.machine_view(focus);
                let drawn = self.app.machines.get_mut(focus).is_some_and(|m| m.draw(canvas, 25, &own));
                if drawn {
                    self.app.draw_header(canvas, &host);
                }
                drawn
            }
            _ => false,
        };
        self.size = (canvas.w as i32, canvas.h as i32);
        if native {
            self.text_shown = false;
            self.app.draw_header_buttons(canvas);
            self.app.draw_overlays(canvas);
            return tele_gfx::Flow::Continue;
        }
        let cells = ((canvas.w / tele_gfx::CELL_W) as u16, (canvas.h / tele_gfx::CELL_H) as u16);
        if cells != self.cells {
            let Ok(terminal) = Terminal::new(TestBackend::new(cells.0, cells.1));
            self.terminal = terminal;
            self.cells = cells;
        }
        if !self.text_shown {
            self.grid.reset();
            self.text_shown = true;
        }
        let app = &mut self.app;
        if self.terminal.draw(|f| draw(f, app, &host)).is_err() {
            return tele_gfx::Flow::Quit;
        }
        let blink = self.started.elapsed().as_millis() / 400 % 2 == 1;
        if self.app.save_dialog.is_some() || self.app.open_dialog.is_some() || self.app.tempo_dialog.is_some() || self.app.config_sheet.is_some() || self.app.toast.is_some() || self.app.loading.is_some() || self.app.midi_menu.is_some() {
            // Lo que se dibuja encima obliga a repintar el texto de abajo.
            self.grid.reset();
        }
        self.grid.draw(self.terminal.backend().buffer(), canvas, blink);
        self.app.draw_overlays(canvas);
        tele_gfx::Flow::Continue
    }

    fn key(&mut self, key: KeyEvent) {
        // Mientras se abre un proyecto no se toca nada.
        if self.app.loading.is_some() {
            return;
        }
        // Una tecla nueva cierra la acción anterior; repetir una tecla sigue en la misma.
        self.app.history_input(key.kind == KeyEventKind::Press);
        let host = self.app.host_view();
        self.quit |= self.app.on_key(key, &host);
    }

    fn mouse(&mut self, event: tele_gfx::MouseEvent) {
        if self.app.loading.is_some() {
            return;
        }
        // Un clic (al apretar o soltar) cierra la acción anterior; mover y la rueda siguen en la misma.
        self.app.history_input(matches!(event.kind, tele_gfx::MouseKind::Down | tele_gfx::MouseKind::Up));
        if self.app.tempo_dialog.is_some() {
            return self.app.tempo_mouse(event, self.size.0);
        }
        if self.app.config_sheet.is_some() {
            return self.app.config_mouse(event, self.size.0);
        }
        if self.app.open_dialog.is_some() {
            return self.app.open_mouse(event, self.size);
        }
        if self.app.save_dialog.is_some() {
            let tempo = self.app.host_view().tempo;
            return self.app.save_mouse(event, self.size, tempo);
        }
        if self.app.midi_menu.is_some() {
            // Un clic en el botón MIDI con el menú abierto lo cierra (y no lo vuelve a abrir).
            let on_chip = self.app.machines.get(self.app.focus).and_then(|m| m.midi_chip()).is_some_and(|r| r.contains(event.x, event.y));
            if on_chip && event.kind == tele_gfx::MouseKind::Down {
                self.app.midi_menu = None;
                return;
            }
            return self.app.midi_menu_mouse(event, self.size.0);
        }
        // El botón MIDI de la máquina abre el menú del host.
        if self.app.view == View::Machine && event.kind == tele_gfx::MouseKind::Down {
            let focus = self.app.focus;
            if self.app.machines.get(focus).and_then(|m| m.midi_chip()).is_some_and(|r| r.contains(event.x, event.y)) {
                return self.app.toggle_midi_menu(focus);
            }
        }
        let native = matches!(self.app.view, View::Home | View::Channel(_) | View::Machine | View::Patch);
        let tempo = self.app.host_view().tempo;
        if native && event.y < 24 && self.app.header_mouse(event, self.size.0, tempo) {
            return;
        }
        match self.app.view {
            View::Home => self.app.home_mouse(event),
            View::Channel(ch) => self.app.channel_mouse(event, ch),
            View::Patch => self.app.patch_mouse(event),
            View::Machine => {
                let focus = self.app.focus;
                if let Some(m) = self.app.machines.get_mut(focus) {
                    m.mouse(event);
                }
            }
            _ => {}
        }
    }

    fn scroll(&mut self, x: i32, y: i32, px: f32) -> bool {
        let a = &self.app;
        let busy = a.loading.is_some() || a.tempo_dialog.is_some() || a.config_sheet.is_some() || a.open_dialog.is_some() || a.save_dialog.is_some() || a.midi_menu.is_some();
        if busy || y < 24 {
            return false;
        }
        match self.app.view {
            View::Home => self.app.home_scroll(x, y, px),
            View::Machine => {
                let focus = self.app.focus;
                self.app.machines.get_mut(focus).is_some_and(|m| m.scroll(x, y, px))
            }
            _ => false,
        }
    }

    fn swipe(&mut self, x: i32, y: i32, px: f32) -> bool {
        let a = &self.app;
        let busy = a.loading.is_some() || a.tempo_dialog.is_some() || a.config_sheet.is_some() || a.open_dialog.is_some() || a.save_dialog.is_some() || a.midi_menu.is_some();
        !busy && self.app.view == View::Home && self.app.home_swipe(x, y, px)
    }

    fn drop_file(&mut self, path: &std::path::Path) {
        if self.app.loading.is_some() {
            return;
        }
        if self.app.view == View::Machine {
            let focus = self.app.focus;
            if let Some(m) = self.app.machines.get_mut(focus) {
                m.drop_file(path);
            }
        }
    }
}

impl App {
    /// Manda al motor lo del setup: abre los puertos de sus externas, y
    /// pasa rutas, relojes de las máquinas y mixer.
    fn push_setup(&mut self) {
        self.refresh_names();
        self.sync_routes();
        self.sync_clocks();
        self.push_mixer();
        self.push_tuning();
    }

    /// CC de los controladores (los puertos de las externas del proyecto) →
    /// máquina con foco.
    fn poll_midi(&mut self) {
        while let Ok(m) = self.midi_rx.try_recv() {
            self.last_midi = Some(Instant::now());
            let port = self.ports.ins.get(m.port);
            let controller = self.setup.external.iter().any(|e| e.midi_in.is_some() && e.midi_in.as_ref() == port);
            if m.msg.kind() == 0xB0 && controller {
                let [_, cc, value] = m.msg.data;
                self.history_input(false);
                if let Some(machine) = self.machines.get_mut(self.focus) {
                    machine.midi_cc(m.msg.channel().unwrap_or(0), cc, value);
                }
            }
        }
    }

    /// Avisa si alguna instancia de plugin quedó en bypass desde la última vez.
    fn poll_faults(&mut self) {
        for (i, f) in self.plugins.iter().enumerate() {
            let n = f.fault_count();
            if n > self.faults_seen[i] {
                self.faults_seen[i] = n;
                self.message = format!("⚠ {} falló (trap o se pasó de tiempo): quedó en bypass", f.descriptor.id);
            }
        }
    }

    fn host_view(&self) -> HostView {
        let status = self.engine.status();
        HostView { playing: status.playing(), tempo: status.tempo(), beat: status.beat() }
    }

    /// Lo que ve la máquina número `i` con su reloj (que puede no ser el del composer).
    fn machine_view(&self, i: usize) -> HostView {
        let Some(slot) = self.instances.get(i).map(|m| m.slot) else { return self.host_view() };
        let (playing, tempo, beat) = self.engine.status().machine(slot);
        HostView { playing, tempo, beat }
    }

    /// Una tecla. Devuelve `true` si hay que salir.
    fn on_key(&mut self, key: KeyEvent, host: &HostView) -> bool {
        // Bloq Mayús prende o apaga el modo teclado: en todas las máquinas y
        // desde cualquier pantalla, así todas siguen a la luz de la tecla.
        if key.code == KeyCode::CapsLock {
            for m in self.machines.iter_mut() {
                m.tile_key(key);
            }
            return false;
        }
        // Soltar una tecla sólo le importa a la pantalla principal (la terminal
        // ni siquiera avisa).
        if key.kind == KeyEventKind::Release {
            match self.view {
                View::Home => self.home_key(key),
                View::Channel(ch) => self.channel_key(key, ch),
                // La máquina corta las notas que toca con el teclado.
                View::Machine => {
                    let focus = self.focus;
                    if let Some(m) = self.machines.get_mut(focus) {
                        m.key(key);
                    }
                }
                _ => {}
            }
            return false;
        }
        let app = self;
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        // En la ventana los atajos van con el modificador de la plataforma
        // (Command en macOS, Ctrl en el resto) y Ctrl-C deja de cerrar el
        // programa: copiar y pegar son de la máquina. En la terminal Ctrl-C
        // sigue saliendo.
        let cmd = app.windowed && tele_ui::command(key.modifiers);
        let modded = ctrl || cmd || key.modifiers.contains(KeyModifiers::SUPER);
        let quit = match key.code {
            KeyCode::Char('q' | 'Q') => ctrl || cmd,
            KeyCode::Char('c') => ctrl && !app.windowed,
            _ => false,
        };
        if quit {
            return true;
        }
        // ⌘; abre la configuración desde cualquier lado: cierra lo que esté
        // abierto encima (diálogos, menús, una cifra a medio escribir).
        // También ⌘, (la de las preferencias en macOS): en los teclados
        // donde ; es Shift+, el sistema puede entregar la coma con ⌘ apretado.
        if (ctrl || cmd) && matches!(key.code, KeyCode::Char(';' | ',')) {
            if app.config_sheet.is_none() {
                app.open_config_from_anywhere();
            }
            return false;
        }
        if app.tempo_dialog.is_some() {
            if !modded {
                app.tempo_key(key);
            }
            return false;
        }
        if app.config_sheet.is_some() {
            if !modded {
                app.config_key(key);
            }
            return false;
        }
        if app.midi_menu.is_some() {
            if !modded {
                app.midi_menu_key(key);
            }
            return false;
        }
        if app.open_dialog.is_some() {
            if !modded {
                app.open_key(key);
            }
            return false;
        }
        if app.save_dialog.is_some() {
            // El atajo de guardar, con el diálogo abierto, confirma.
            if (ctrl || cmd) && matches!(key.code, KeyCode::Char('s' | 'S')) {
                app.confirm_save(host.tempo);
            } else if !modded {
                app.save_key(key, host.tempo);
            }
            return false;
        }
        // Escribiendo el valor de una perilla del canal: todas las teclas son suyas.
        if !modded && let View::Channel(ch) = app.view
            && app.detail.editing()
        {
            app.channel_key(key, ch);
            return false;
        }
        // La máquina está escribiendo o en una lista propia: se queda con
        // todas las teclas menos las de control.
        if !modded && app.view == View::Machine && !matches!(key.code, KeyCode::F(_)) && app.machines.get(app.focus).is_some_and(|m| m.captures_keys()) {
            let focus = app.focus;
            if let Some(m) = app.machines.get_mut(focus) {
                m.key(key);
            }
            return false;
        }
        // Lo mismo en la pantalla principal, si la miniatura elegida escribe.
        if !modded && app.view == View::Home && !matches!(key.code, KeyCode::F(_)) && app.home_captures_keys() {
            app.home_key(key);
            return false;
        }
        match key.code {
            // Guardar; con shift, guardar como.
            KeyCode::Char('s' | 'S') if (ctrl || cmd) && app.windowed && key.modifiers.contains(KeyModifiers::SHIFT) => app.open_save(),
            KeyCode::Char('s' | 'S') if (ctrl || cmd) && app.windowed => app.save_or_ask(host.tempo),
            KeyCode::Char('s') if ctrl => app.save(host.tempo),
            KeyCode::Char('o' | 'O') if (ctrl || cmd) && app.windowed => app.open_open(),
            // Deshacer y rehacer: ⌘Z, y ⌘⌥Z (o ⌘⇧Z, ⌘Y) para rehacer.
            KeyCode::Char('z' | 'Z') if cmd && (key.modifiers.contains(KeyModifiers::ALT) || key.modifiers.contains(KeyModifiers::SHIFT)) => app.redo(),
            KeyCode::Char('y' | 'Y') if cmd => app.redo(),
            KeyCode::Char('z' | 'Z') if cmd => app.undo(),
            // Duplicar la máquina elegida en el lienzo.
            KeyCode::Char('d' | 'D') if cmd && app.view == View::Home => app.duplicate_focused(),
            // Copiar, pegar y demás atajos con modificador: a la máquina.
            _ if modded => {
                if cmd && app.view == View::Machine {
                    let focus = app.focus;
                    if let Some(m) = app.machines.get_mut(focus) {
                        m.key(key);
                    }
                }
            }
            // Shift-tab, desde el composer: la patchera (y de vuelta).
            KeyCode::BackTab if app.windowed && matches!(app.view, View::Home | View::Patch) => app.toggle_patch(),
            KeyCode::F(3) if app.windowed => app.view = View::Patch,
            KeyCode::F(2) if app.windowed => app.view = View::Home,
            KeyCode::F(1) => {
                // La siguiente con pantalla propia; sin ninguna no hay qué
                // ver: se queda donde estaba.
                let to = if app.view == View::Machine { app.detail_from(app.focus, 1) } else { app.detail_at(app.focus) };
                if let Some(i) = to {
                    (app.focus, app.view) = (i, View::Machine);
                }
            }
            KeyCode::F(2) => app.view = View::Mixer,
            KeyCode::F(3) => app.view = View::Routing,
            KeyCode::Char('`') => {
                app.view = match app.view {
                    View::Home | View::Channel(_) => View::Machine,
                    View::Machine if app.windowed => View::Patch,
                    View::Routing | View::Patch if app.windowed => View::Home,
                    View::Patch => View::Machine,
                    View::Machine => View::Mixer,
                    View::Mixer => View::Routing,
                    View::Routing => View::Machine,
                };
                // Las máquinas sin pantalla propia se saltean; sin ninguna
                // que abrir, esa vista también.
                if app.view == View::Machine {
                    match app.detail_at(app.focus) {
                        Some(i) => app.focus = i,
                        None => app.view = if app.windowed { View::Patch } else { View::Mixer },
                    }
                }
            }
            // | pasa a la máquina siguiente: en la vista de máquina la abre, en
            // la pantalla principal lleva el foco a su miniatura.
            KeyCode::Char('|') if !app.machines.is_empty() => {
                match app.view {
                    View::Home => app.home_next_machine(),
                    View::Machine => app.focus = app.detail_from(app.focus, 1).unwrap_or(app.focus),
                    _ => {}
                }
            }
            // Transporte: global en todas las vistas.
            KeyCode::Char(' ') => app.toggle_play(),
            KeyCode::Char('-') => app.engine.send(EngineCmd::SetTempo(host.tempo - 1.0)),
            KeyCode::Char('=') => app.engine.send(EngineCmd::SetTempo(host.tempo + 1.0)),
            KeyCode::Char('_') => app.engine.send(EngineCmd::SetTempo(host.tempo - 10.0)),
            KeyCode::Char('+') => app.engine.send(EngineCmd::SetTempo(host.tempo + 10.0)),
            _ => {
                // En ventana, esc vuelve a la pantalla principal (si la máquina
                // no lo usó para salir de algo suyo).
                let back = app.windowed && key.code == KeyCode::Esc;
                match app.view {
                    View::Home => app.home_key(key),
                    View::Channel(ch) => app.channel_key(key, ch),
                    View::Machine => {
                        app.message.clear();
                        let focus = app.focus;
                        if !app.machines.get_mut(focus).is_some_and(|m| m.key(key)) && back {
                            app.view = View::Home;
                        }
                    }
                    View::Mixer | View::Routing | View::Patch if back => app.view = View::Home,
                    View::Patch => app.patch_key(key),
                    View::Mixer => {
                        app.message.clear();
                        app.mixer_key(key)
                    }
                    View::Routing => {
                        app.message.clear();
                        app.routing_key(key)
                    }
                }
            }
        }
        false
    }

    fn save(&mut self, tempo: f64) {
        self.setup.tempo = tempo;
        let file = self.project.clone();
        self.message = match self.save_to(&file, false, tempo) {
            Ok(m) => m,
            Err(e) => format!("{}: {e}", tele_ui::i18n::t("save.error")),
        };
    }
}

/// Plugins disponibles: los de fábrica (nativos) y los `.wasm` del usuario.
/// Devuelve también los que no cargaron, para avisar.
fn load_plugins() -> (teleplug::Registry, Vec<String>) {
    let mut reg = teleplug::Registry::default();
    tele_fx::register(&mut reg);
    let mut errors = Vec::new();
    if let Some(dir) = teleplug_wasm::user_dir() {
        for (path, e) in teleplug_wasm::load_dir(&dir, &mut reg) {
            let name = path.file_name().map_or_else(|| path.display().to_string(), |n| n.to_string_lossy().into_owned());
            errors.push(format!("{name}: {e}"));
        }
    }
    (reg, errors)
}

fn run(terminal: &mut DefaultTerminal, app: &mut App) -> Result<(), Box<dyn Error>> {
    loop {
        let host = app.host_view();
        terminal.draw(|f| draw(f, app, &host))?;
        app.poll_midi();
        app.poll_faults();

        if !event::poll(Duration::from_millis(16))? {
            continue;
        }
        let Event::Key(key) = event::read()? else { continue };
        if app.on_key(key, &host) {
            return Ok(());
        }
    }
}

/// Medidor de pico: `cells` celdas, rojo si clipea.
pub fn meter(peak: f64, cells: usize) -> Span<'static> {
    let n = ((peak * cells as f64).ceil() as usize).min(cells);
    let color = if peak >= 1.0 { Color::Red } else { Color::Green };
    Span::styled(format!("[{}{}]", "█".repeat(n), " ".repeat(cells - n)), Style::new().fg(color))
}

fn draw(frame: &mut Frame, app: &mut App, host: &HostView) {
    let help = match app.view {
        View::Machine | View::Home | View::Channel(_) | View::Patch => app.machines.get(app.focus).map(|m| m.help()).unwrap_or_default(),
        View::Mixer => vec!["←→ canal · ↑↓ PgUp/PgDn volumen · s solo · m mute".into()],
        View::Routing => vec!["flechas mover · enter conectar/desconectar · clock = MIDI clock (24 ppq, start/stop)".into()],
    };
    let [header, tabs, body, footer] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(help.len() as u16 + 1),
    ])
    .areas(frame.area());

    let engine = &app.engine;
    let bar = (host.beat / 4.0).floor() as i64 + 1;
    let beat = (host.beat % 4.0).floor() as i64 + 1;
    let state = if host.playing {
        Span::styled(" ▶ PLAY ", Style::new().black().on_green())
    } else {
        Span::styled(" ■ STOP ", Style::new().black().on_dark_gray())
    };
    let midi_style = match app.last_midi {
        Some(t) if t.elapsed() < Duration::from_millis(150) => Style::new().fg(Color::Yellow).bold(),
        _ => Style::new().dark_gray(),
    };
    let line = Line::from(vec![
        Span::styled(" TELESINTESIS ", Style::new().fg(Color::Black).bg(Color::Magenta).bold()),
        Span::raw(" telecomposer  "),
        state,
        Span::raw(format!("  {:.1} BPM  ", host.tempo)),
        Span::raw(if host.playing { format!("{bar}.{beat}") } else { String::new() }),
        Span::raw("  "),
        meter(engine.status().peak(), 8),
        Span::styled(
            format!("  MIDI in {} out {}", app.ports.ins.len(), app.ports.outs.len()),
            midi_style,
        ),
        Span::raw(format!("   {} · {:.0} Hz", engine.device_name, engine.sample_rate)).dark_gray(),
    ]);
    frame.render_widget(Paragraph::new(line), header);

    let tab = |on: bool, label: String| {
        if on { Span::styled(label, Style::new().black().on_white()) } else { Span::raw(label).dark_gray() }
    };
    let mut tabs_spans = vec![Span::raw(" F1").dark_gray()];
    for (i, m) in app.instances.iter().enumerate() {
        tabs_spans.push(Span::raw(" "));
        tabs_spans.push(tab(app.view == View::Machine && i == app.focus, format!(" {} ", m.id)));
    }
    tabs_spans.extend([
        Span::raw("   "),
        tab(app.view == View::Mixer, " F2 mixer ".into()),
        Span::raw(" "),
        tab(app.view == View::Routing, " F3 ruteo ".into()),
    ]);
    let tabs_line = Line::from(tabs_spans);
    frame.render_widget(Paragraph::new(tabs_line), tabs);

    match app.view {
        View::Machine | View::Home | View::Channel(_) | View::Patch => {
            let focus = app.focus;
            if let Some(m) = app.machines.get_mut(focus) {
                m.render(frame, body, host)
            }
        }
        View::Mixer => app.draw_mixer(frame, body),
        View::Routing => app.draw_routing(frame, body),
    }

    let mut lines: Vec<Line> = help.into_iter().map(|h| Line::from(format!(" {h}")).dark_gray()).collect();
    let tail = if app.message.is_empty() {
        format!(" espacio play/stop · - = _ + tempo · ctrl-s guardar ({}) · ctrl-q salir", app.project.display())
    } else {
        format!(" {}", app.message)
    };
    lines.push(Line::from(tail).dark_gray());
    frame.render_widget(Paragraph::new(lines), footer);
}
