//! Mitad de UI de las máquinas y piezas compartidas de la TUI.

pub mod bpm;
pub mod fxdraw;
pub mod files;
pub mod i18n;
pub mod typed;
pub mod steps;

use ratatui::Frame;
use ratatui::crossterm::event::{KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use std::path::Path;

/// El modificador de los atajos de la ventana (copiar, pegar, guardar, salir):
/// Command en macOS, Ctrl en el resto.
pub const COMMAND: KeyModifiers = if cfg!(target_os = "macos") {
    KeyModifiers::SUPER
} else {
    KeyModifiers::CONTROL
};
/// Cómo se nombra ese modificador en las ayudas.
pub const COMMAND_LABEL: &str = if cfg!(target_os = "macos") {
    "cmd"
} else {
    "ctrl"
};

/// La tecla vino con el modificador de atajos de la plataforma.
pub fn command(mods: KeyModifiers) -> bool {
    mods.contains(COMMAND)
}

/// Lo que el host le cuenta a cada máquina para dibujarse.
#[derive(Clone, Copy, Debug)]
pub struct HostView {
    pub playing: bool,
    pub tempo: f64,
    pub beat: f64,
}

/// Lo que el host sabe del canal de una máquina, para dibujar su miniatura.
#[derive(Clone, Copy, Debug, Default)]
pub struct TileIo {
    /// El color de la máquina.
    pub color: u32,
    /// Nivel (0..1, ya en la escala del medidor) de lo que entra al canal y de lo que sale.
    pub level_in: f32,
    pub level_out: f32,
}

/// Cómo sigue un instrumento ajeno (un VST) la afinación del proyecto.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Follow {
    /// No la sigue: suena como lo afine el plugin.
    #[default]
    Off,
    /// Con el corrimiento que lleva cada nota, si el plugin lo entiende.
    Note,
    /// Con un pitch bend fijo: el plugin tiene que tener ese rango, en semitonos.
    Bend(u8),
}

/// Lo que una máquina le pide al host sobre de dónde recibe MIDI.
#[derive(Clone, Debug, PartialEq)]
pub enum MidiReq {
    /// Va a mostrar la lista de fuentes: que esté al día (puertos recién enchufados).
    Open,
    /// Empezar a recibir de esa fuente, o dejar de hacerlo.
    Toggle(String),
}

/// Colores que se le pueden poner a un pad (un pattern, un clip): el nombre
/// con el que se guardan y cómo se ven en la pantalla. El primero es «sin
/// color»: el de la máquina, que cambia con la paleta (acá va el de fábrica).
pub const PAD_COLORS: [(&str, u32); 12] = [
    ("", 0x78c8ff),
    ("red", 0xf0524f),
    ("yellow", 0xf5d33d),
    ("lime", 0x9be84a),
    ("green", 0x3fd06a),
    ("mint", 0x22a584),
    ("cyan", 0x3fc3f0),
    ("blue", 0x4f7df5),
    ("purple", 0x9a6cf5),
    ("magenta", 0xe85fe0),
    ("pink", 0xf5609b),
    ("white", 0xe8e8e8),
];

/// Cómo está la luz de un pad de una superficie de control.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PadLight {
    #[default]
    Off,
    /// A media luz: hay algo, y no es lo que suena.
    Dim,
    /// Encendido: lo elegido.
    On,
    /// Late: está sonando.
    Playing,
    /// Parpadea: espera su turno.
    Queued,
}

/// Un pad de la grilla de una superficie de control (un APC40, un Launchpad).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SurfacePad {
    /// Su color, entre [`PAD_COLORS`].
    pub color: u8,
    pub light: PadLight,
}

/// Mitad de UI de una máquina: dueña del modelo editable, manda los cambios a
/// su mitad de tiempo real por un canal privado.
pub trait MachineUi {
    fn name(&self) -> &str;
    /// Cómo se llama esta máquina en particular, si no es por su tipo (el
    /// instrumento de una máquina VST): va en la cabecera de su miniatura.
    fn title(&self) -> Option<String> {
        None
    }
    fn render(&mut self, frame: &mut Frame, area: Rect, host: &HostView);
    /// Pantalla gráfica: dibuja de `top` hacia abajo (arriba va la barra del
    /// host). `false` = la máquina no tiene; el host muestra la de texto.
    fn draw(&mut self, _canvas: &mut tele_gfx::Canvas, _top: i32, _host: &HostView) -> bool {
        false
    }
    fn mouse(&mut self, _event: tele_gfx::MouseEvent) {}
    /// Un trackpad desplazó `px` píxeles (positivo = hacia arriba) sobre la
    /// ventana de la máquina. `true` = lo usó (una perilla lo sigue píxel a
    /// píxel, como al arrastrarla) y no llega además como rueda.
    fn scroll(&mut self, _x: i32, _y: i32, _px: f32) -> bool {
        false
    }
    /// Dónde dibujó su botón MIDI en la última pantalla, si tiene. El host se
    /// queda con los clics ahí y abre debajo su menú de puertos y clock.
    fn midi_chip(&self) -> Option<tele_gfx::widgets::Rect> {
        None
    }
    /// Dibuja el cuerpo de su miniatura en el lienzo del host (`body` es lo que
    /// queda del cuadro bajo su cabecera). `false` = no tiene: el host pone
    /// una descripción y el nivel.
    fn draw_tile(&mut self, _canvas: &mut tele_gfx::Canvas, _body: tele_gfx::widgets::Rect, _host: &HostView, _io: &TileIo) -> bool {
        false
    }
    /// Un evento del ratón sobre el cuerpo de la miniatura. `true` = lo usó;
    /// si agarró el botón, recibe también los movimientos y la suelta hasta
    /// que la suelten. `false` = el host abre la máquina.
    fn tile_mouse(&mut self, _body: tele_gfx::widgets::Rect, _event: tele_gfx::MouseEvent) -> bool {
        false
    }
    /// Un trackpad desplazó `px` píxeles (positivo = hacia arriba) sobre el
    /// cuerpo de la miniatura. `true` = lo usó (una perilla lo sigue píxel a
    /// píxel, como al arrastrarla).
    fn tile_scroll(&mut self, _body: tele_gfx::widgets::Rect, _x: i32, _y: i32, _px: f32) -> bool {
        false
    }
    /// Si un clic ahí, en una parte del cuerpo de la miniatura que no usó,
    /// abre la máquina. Donde no, sólo sirve para agarrarla y moverla.
    fn tile_opens(&self, _body: tele_gfx::widgets::Rect, _x: i32, _y: i32) -> bool {
        true
    }
    /// Tiene pantalla propia. Si no (todo está en su miniatura), el host no
    /// la abre ni pasa por ella al recorrer las máquinas.
    fn has_detail(&self) -> bool {
        true
    }
    /// Una tecla (también al soltarla) con su miniatura elegida en el lienzo
    /// del host: lo que tiene sentido sin abrir la máquina, como tocarla.
    /// `true` = la usó; si no, el host la usa para lo suyo.
    fn tile_key(&mut self, _key: KeyEvent) -> bool {
        false
    }
    /// La miniatura está escribiendo algo (un nombre, un valor): con ella
    /// elegida, el host le deja todas las teclas a `tile_key`.
    fn tile_captures_keys(&self) -> bool {
        false
    }
    /// Soltaron un archivo sobre la ventana con esta máquina a la vista.
    fn drop_file(&mut self, _path: &Path) {}
    /// La máquina está en algo que necesita todas las teclas (escribir un
    /// nombre, una lista con escucha): el host no usa sus atajos globales.
    fn captures_keys(&self) -> bool {
        false
    }
    /// Copia a `samples/` dentro de la carpeta del proyecto los archivos que
    /// la máquina usa y están fuera de esa carpeta, y pasa a usar las copias.
    /// Devuelve cuántos copió.
    fn collect_samples(&mut self, _project_dir: &Path) -> Result<usize, String> {
        Ok(0)
    }
    /// Devuelve `true` si la máquina consumió la tecla.
    fn key(&mut self, key: KeyEvent) -> bool;
    /// Ayuda de teclas (una o dos líneas).
    fn help(&self) -> Vec<String>;
    /// El host conectó una salida MIDI de la máquina a un puerto: que mande
    /// otra vez lo que el aparato tiene que saber (bancos, programas).
    /// Si la máquina manda MIDI y se lo puede callar entero: `Some(true)` =
    /// está callado. `None` = no tiene (el host no le pone el cuadradito).
    fn midi_muted(&self) -> Option<bool> {
        None
    }
    /// Calla o deja salir todo el MIDI de la máquina.
    fn set_midi_muted(&mut self, _muted: bool) {}
    fn midi_connected(&mut self) {}
    /// La máquina muestra y elige ella de dónde recibe MIDI: el host le pasa
    /// en cada cuadro las fuentes que hay (`midi_sources`) y atiende lo que
    /// pida (`midi_request`).
    fn wants_midi_sources(&self) -> bool {
        false
    }
    /// Las fuentes de MIDI que hay (otras máquinas y puertos de entrada) y
    /// si esta máquina recibe de cada una.
    fn midi_sources(&mut self, _sources: &[(String, bool)]) {}
    fn midi_request(&mut self) -> Option<MidiReq> {
        None
    }
    /// Lo que la máquina muestra en la grilla de pads de una superficie de
    /// control de `cols` × `rows`: fila por fila desde arriba. Vacío = no usa
    /// la grilla.
    fn surface_pads(&self, _cols: usize, _rows: usize) -> Vec<SurfacePad> {
        Vec::new()
    }
    /// Apretaron el pad de esa columna y fila (desde arriba) de la grilla.
    fn surface_pad(&mut self, _col: usize, _row: usize, _cols: usize, _rows: usize) {}
    /// Las flechas de la superficie: corren lo que muestra la grilla.
    fn surface_scroll(&mut self, _dx: i32, _dy: i32, _cols: usize, _rows: usize) {}
    /// Con el detalle de la máquina abierto, la grilla es la secuencia de la
    /// pista elegida (ver [`steps`]). Vacío = no tiene: sigue mostrando
    /// [`surface_pads`](Self::surface_pads).
    fn surface_steps(&self, _cols: usize, _rows: usize) -> Vec<SurfacePad> {
        Vec::new()
    }
    /// Apretaron un pad con la secuencia en la grilla.
    fn surface_steps_pad(&mut self, _col: usize, _row: usize, _cols: usize, _rows: usize) {}
    /// Las flechas, con la secuencia en la grilla.
    fn surface_steps_scroll(&mut self, _dx: i32, _dy: i32, _cols: usize, _rows: usize) {}
    /// El botón que cambia lo que hace la grilla con el detalle abierto
    /// (teletrack: la secuencia o los slices). Sin otro modo, nada.
    fn surface_next_mode(&mut self) {}
    /// Si la grilla está en ese otro modo.
    fn surface_mode_on(&self) -> bool {
        false
    }
    /// El botón que hace de la grilla, con el detalle abierto, los mutes de
    /// las pistas; otra vez, vuelve a lo que era. Sin pistas, nada.
    fn surface_next_mutes(&mut self) {}
    /// Si la grilla son los mutes.
    fn surface_mutes_on(&self) -> bool {
        false
    }
    /// Cómo sigue la afinación del proyecto, si es cosa de elegir (las
    /// máquinas propias la siguen siempre).
    fn follow(&self) -> Option<Follow> {
        None
    }
    fn set_follow(&mut self, _follow: Follow) {}
    /// El botón de la superficie que lleva a la vista de conjunto de la
    /// máquina (teletrack: PATTERNS), o vuelve de ella. `false` = no tiene.
    fn surface_overview(&mut self) -> bool {
        false
    }
    /// Si esa vista es la que se ve.
    fn surface_overview_on(&self) -> bool {
        false
    }
    /// Se llegó a esa vista desde la superficie: la grilla se corre a lo que
    /// suena (su fila queda primera).
    fn surface_locate(&mut self, _cols: usize, _rows: usize) {}
    /// Los botones «anterior» y «siguiente» de la superficie, con la máquina
    /// abierta: pasa a lo que haya al lado (teletrack: la pista anterior o la
    /// siguiente). `false` = no tiene: el host pasa a otra máquina.
    fn surface_step(&mut self, _by: i32) -> bool {
        false
    }
    /// La fila de `n` botones de disparo de la superficie (teletrack: los
    /// slices del sample de la pista elegida): uno por botón. `Off` = ahí no
    /// hay nada. Vacío = no la usa.
    fn surface_triggers(&self, _n: usize) -> Vec<PadLight> {
        Vec::new()
    }
    /// Apretaron el botón de disparo `i` de los `n`.
    fn surface_trigger(&mut self, _i: usize, _n: usize) {}
    /// El lado del crossfader que está apretado (`true` = B): mientras, los
    /// botones de disparo eligen su scene. `None` = ninguno, o no tiene.
    fn surface_side(&self) -> Option<bool> {
        None
    }
    /// El botón A|B de la superficie: aprieta A, después B, y después ninguno.
    fn surface_next_side(&mut self) {}
    /// Detener lo que se disparó.
    fn surface_stop(&mut self) {}
    /// Dónde está (0..127) el control `k` de los que la máquina saca a una
    /// superficie (sus perillas asignables). `None` = no tiene nada ahí.
    fn surface_knob(&self, _k: usize) -> Option<u8> {
        None
    }
    fn set_surface_knob(&mut self, _k: usize, _position: u8) {}
    /// El nivel (0..127) de cada pista, para las perillas de canal de la
    /// superficie con el detalle abierto. Vacío = no tiene: siguen siendo del
    /// mixer.
    fn surface_levels(&self) -> Vec<u8> {
        Vec::new()
    }
    fn set_surface_level(&mut self, _track: usize, _level: u8) {}
    /// Esas perillas pasaron a las `n` pistas desde `first`: lo dice abajo.
    fn surface_levels_at(&mut self, _first: usize, _n: usize) {}
    /// Si tiene un crossfader para ese deslizador.
    fn surface_has_fader(&self) -> bool {
        false
    }
    /// El deslizador A-B de la superficie (0..127). `false` = no lo usa.
    fn surface_fader(&mut self, _position: u8) -> bool {
        false
    }
    /// Control Change de un controlador MIDI externo (canal 0..15).
    fn midi_cc(&mut self, _channel: u8, _cc: u8, _value: u8) {}
    /// El audio arrancó: frecuencia de muestreo y bloque máximo. Recién acá
    /// se pueden crear recursos que dependen de ellos (instancias de plugins).
    fn audio_ready(&mut self, _sample_rate: f32, _max_block: usize) {}

    /// Cuántos canales de entrada tiene la interfaz de audio abierta (0 =
    /// ninguna). El host lo avisa en cada cuadro.
    fn input_channels(&mut self, _channels: usize) {}
    /// De qué máquina es cada bus ([`tele_core::BUSES`]; los que no se usan,
    /// vacíos o de menos). El host lo avisa en cada cuadro.
    fn input_machines(&mut self, _names: &[String]) {}
    /// Las entradas que se mezclan en cada pista de audio, en la part de
    /// ahora: (izquierda, derecha), desde 1; 0 = ninguna. Desde
    /// [`tele_core::BUS_CHANNEL`] son de otra máquina; las demás, de la
    /// interfaz. Es lo que la patchera muestra como cables. Vacío = la
    /// máquina no tiene.
    fn audio_ins(&self) -> Vec<(u8, u8)> {
        Vec::new()
    }
    fn set_audio_in(&mut self, _track: usize, _left: u8, _right: u8) {}
    /// Para qué parte de la máquina valen esas entradas (teletrack: «PART 2»).
    fn audio_ins_of(&self) -> String {
        String::new()
    }
    /// La máquina muestra y elige en su ventana qué le entra por
    /// [`audio_ins`](Self::audio_ins): el host le pasa en cada cuadro lo que
    /// se puede conectar y atiende lo que pida.
    fn wants_audio_sources(&self) -> bool {
        false
    }
    /// Lo que se puede conectar (otras máquinas y pares de la interfaz) y si
    /// está conectado.
    fn audio_sources(&mut self, _sources: Vec<(String, bool)>) {}
    /// Lo que eligió de esa lista; vacío = desconectar.
    fn audio_request(&mut self) -> Option<String> {
        None
    }
    /// Una foto barata del estado que se deshace (compartiendo lo que no
    /// cambió), para la historia de deshacer del host. `None` = esta máquina
    /// no se deshace.
    fn undo_snapshot(&self) -> Option<Box<dyn std::any::Any>> {
        None
    }
    /// El estado de ahora ya no es el de la foto.
    fn undo_changed(&self, _snapshot: &dyn std::any::Any) -> bool {
        false
    }
    /// Bytes que la foto retiene por sí sola (lo que el estado de ahora ya no comparte).
    fn undo_cost(&self, _snapshot: &dyn std::any::Any) -> usize {
        0
    }
    /// Vuelve al estado de la foto y avisa de eso al hilo de audio.
    fn undo_restore(&mut self, _snapshot: Box<dyn std::any::Any>) {}
    /// Serializa el estado; las rutas se guardan relativas a `base_dir`.
    fn save(&self, base_dir: &Path) -> toml::Table;
    fn load(&mut self, table: &toml::Table, base_dir: &Path) -> Result<(), String>;
}
