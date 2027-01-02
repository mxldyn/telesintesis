//! Pantalla gráfica de teletrack: las 16 pistas como fichas, la onda de la
//! pista elegida con sus slices, una fila de perillas por página y el
//! secuenciador (STEP: un carril y el detalle del paso; ROLL: slices o notas
//! contra el tiempo; ALL: las 16 pistas). Los patterns y el navegador de
//! samples son vistas aparte (`patterns.rs`, `browser.rs`).

mod tile;
pub use tile::TILE_SIZE;

/// Dónde cae la pantalla de la miniatura dentro de su cuerpo.
pub(crate) fn tile_screen(body: Rect) -> Rect {
    tile::tile_layout(body).screen
}

use crate::Cmd;
use crate::file::pattern_label;
use crate::patterns::{CFG_ROWS, CFG_ROW_H, CFG_W, Cfg, NAME_MAX};
use crate::model::*;
use crate::slices;
use crate::ui::{Target, TeletrackUi, note_name, track_label};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tele_gfx::widgets::{Rect, col, focus_frame, text as text_raw, text_big, text_c as text_c_raw, text_r as text_r_raw, text_w};
use tele_gfx::skin::{self, hue, tok};
use tele_gfx::{Canvas, MouseEvent, MouseKind};
use tele_ui::HostView;
use tele_ui::bpm::{BpmField, Key, Spot};
use tele_ui::fxdraw::fx_icon;
use tele_ui::i18n::t;
use tele_ui::typed::{Field, closest_value};

/// Picos de la onda de la miniatura, con la clave de lo que son (sample, ancho, desde, hasta).
type TileWave = ((usize, i32, usize, usize), Vec<(f32, f32)>);

/// Las leyendas van en minúscula : el texto de esta
/// ventana pasa por acá. Lo que escribió quien la usa (el nombre de un
/// sample o de un pattern) se dibuja con las variantes `_raw`.
fn text(c: &mut Canvas, x: i32, y: i32, s: &str, color: u32) {
    text_raw(c, x, y, &s.to_lowercase(), color);
}
fn text_c(c: &mut Canvas, cx: i32, y: i32, s: &str, color: u32) {
    text_c_raw(c, cx, y, &s.to_lowercase(), color);
}
fn text_r(c: &mut Canvas, xr: i32, y: i32, s: &str, color: u32) {
    text_r_raw(c, xr, y, &s.to_lowercase(), color);
}

/// Cuántos valores, como mucho, tiene un parámetro para dibujarse con muescas.
const DETENTS: usize = 24;

/// La perilla de un parámetro: un dial continuo con su arco o, si va de a
/// pocos pasos (hasta [`DETENTS`] valores), una con muescas, una por valor.
#[allow(clippy::too_many_arguments)]
pub(crate) fn param_knob(c: &mut Canvas, cx: i32, cy: i32, r: i32, p: Param, value: u8, ring: u32, pointer: u32) {
    let info = p.info();
    let (at, steps) = (value.saturating_sub(info.min) as usize, (info.max - info.min) as usize + 1);
    if p.fx_slot().is_none() && steps <= DETENTS {
        skin::knob_steps(c, cx, cy, r, at, steps, ring, pointer);
    } else {
        skin::knob(c, cx, cy, r, at as f32 / (steps - 1).max(1) as f32, ring, pointer);
    }
}

/// Una tecla del piano, lisa. La apretada se acorta: deja ver el lecho al pie.
fn piano_key(c: &mut Canvas, k: Rect, black: bool, face: u32, held: bool) {
    // Un píxel de lecho separa cada blanca de la siguiente.
    let w = if black { k.w } else { k.w - 1 };
    let h = k.h - if held { 3 } else { 0 };
    if black {
        // El contorno la despega de las blancas.
        c.rect(k.x - 1, k.y, w + 2, k.h + 1, tok::groove());
    }
    c.rect(k.x, k.y, w, h, face);
}

/// Las teclas del teclado que hacen de las dieciséis de la miniatura: de
/// `a` a `k` las ocho primeras y de `z` a `,` las otras ocho.
const TILE_KEYS: [char; 16] = ['a', 's', 'd', 'f', 'g', 'h', 'j', 'k', 'z', 'x', 'c', 'v', 'b', 'n', 'm', ','];

/// Los matices de los dos grupos de pistas, y su versión apagada.
pub(crate) fn audio_tint() -> (u32, u32) {
    (hue::main(), skin::mix(tok::screen(), hue::main(), 0.22))
}
pub(crate) fn midi_tint() -> (u32, u32) {
    (hue::indigo(), skin::mix(tok::screen(), hue::indigo(), 0.22))
}
/// Parámetros de la envolvente de volumen.
const LOCKABLE_ENV: [Param; 8] =
    [Param::Atk, Param::Hold, Param::Dec, Param::Sus, Param::Rel, Param::AtkShape, Param::DecShape, Param::RelShape];

/// Dibujito (12×10) de la opción `o` de MODE o DIR, o el de LOOP.
fn icon(c: &mut Canvas, x: i32, y: i32, p: Param, o: u8, color: u32) {
    let mut path = |points: &[(i32, i32)]| {
        for w in points.windows(2) {
            c.line(x + w[0].0, y + w[0].1, x + w[1].0, y + w[1].1, color);
        }
    };
    match (p, o) {
        // PTCH: diente de sierra (velocidad y tono van juntos).
        (Param::Mode, 0) => path(&[(0, 9), (5, 0), (5, 9), (10, 0), (10, 9)]),
        // CPLX: barras de espectro.
        (Param::Mode, 1) => {
            for (k, h) in [4, 9, 6, 10, 3].into_iter().enumerate() {
                c.rect(x + k as i32 * 2 + k as i32 / 2, y + 10 - h, 2, h, color);
            }
        }
        // BEAT: golpes.
        (Param::Mode, 2) => {
            for (k, h) in [10, 5, 2, 10, 5, 2].into_iter().enumerate() {
                c.rect(x + k as i32 * 2, y + 10 - h, 1, h, color);
            }
        }
        // TONE: onda.
        (Param::Mode, 3) => path(&[(0, 5), (1, 2), (3, 0), (5, 2), (6, 5), (7, 8), (9, 10), (11, 8), (12, 5)]),
        // TEXT: granos.
        (Param::Mode, 4) => {
            for (dx, dy) in [(0, 6), (2, 1), (5, 4), (4, 8), (8, 0), (9, 6), (11, 3)] {
                c.rect(x + dx, y + dy, 2, 2, color);
            }
        }
        // TAPE: los dos carretes de una cinta.
        (Param::Mode, _) => {
            for cx in [2, 9] {
                for (dx, dy) in [(0, 1), (1, 0), (2, 0), (3, 1), (3, 2), (2, 3), (1, 3), (0, 2)] {
                    c.rect(x + cx + dx - 2, y + 3 + dy, 1, 1, color);
                }
            }
            c.rect(x, y + 8, 12, 1, color);
        }
        // Arpegio. TRUE: las notas como se cargaron.
        (Param::ArpMode, ARP_TRUE) => {
            for (dx, dy) in [(0, 5), (3, 1), (6, 8), (9, 3)] {
                c.rect(x + dx, y + dy, 3, 2, color);
            }
        }
        (Param::ArpMode, ARP_UP) => path(&[(0, 9), (3, 9), (3, 6), (6, 6), (6, 3), (9, 3), (9, 0), (12, 0)]),
        (Param::ArpMode, ARP_DOWN) => path(&[(0, 0), (3, 0), (3, 3), (6, 3), (6, 6), (9, 6), (9, 9), (12, 9)]),
        (Param::ArpMode, ARP_CYCLE) => path(&[(0, 9), (6, 0), (12, 9)]),
        // SHFL: dos caminos que se cruzan.
        (Param::ArpMode, ARP_SHUFFLE) => {
            path(&[(0, 1), (3, 1), (9, 8), (12, 8)]);
            path(&[(0, 8), (3, 8), (9, 1), (12, 1)]);
        }
        // RND: un dado.
        (Param::ArpMode, _) => {
            for (dx, dy) in [(1, 0), (9, 0), (5, 4), (1, 8), (9, 8)] {
                c.rect(x + dx, y + dy, 2, 2, color);
            }
        }
        (Param::Dir, 0) => path(&[(0, 5), (11, 5), (7, 1), (11, 5), (7, 9)]),
        (Param::Dir, 1) => path(&[(11, 5), (0, 5), (4, 1), (0, 5), (4, 9)]),
        (Param::Dir, _) => path(&[(4, 1), (0, 5), (4, 9), (0, 5), (11, 5), (7, 1), (11, 5), (7, 9)]),
        // LOOP. AUTO: la marca del punto de loop de un slice y su vuelta.
        (Param::Loop, LOOP_AUTO) => {
            path(&[(1, 0), (1, 10)]);
            path(&[(8, 0), (10, 2), (8, 4), (10, 2), (5, 2), (4, 3), (4, 8), (5, 10), (10, 10), (12, 8), (12, 5)]);
        }
        // OFF: de corrido hasta el final.
        (Param::Loop, LOOP_OFF) => {
            path(&[(0, 5), (9, 5), (6, 2), (9, 5), (6, 8)]);
            path(&[(12, 1), (12, 9)]);
        }
        // ON: una vuelta con su flecha.
        _ => path(&[(7, 0), (9, 2), (7, 4), (9, 2), (2, 2), (0, 4), (0, 8), (2, 10), (10, 10), (12, 8), (12, 5)]),
    }
}

/// Parámetro con la forma de la pendiente de una perilla de la envolvente.
fn shape_of(p: Param) -> Option<Param> {
    match p {
        Param::Atk => Some(Param::AtkShape),
        Param::Dec => Some(Param::DecShape),
        Param::Rel => Some(Param::RelShape),
        _ => None,
    }
}

/// La forma `shape` (0 LIN, 1 EXP, 2 LOG) sobre un avance 0..1 que sube
/// (`rising`) o baja; devuelve cuánto del recorrido lleva.
fn shaped(shape: u8, rising: bool, t: f32) -> f32 {
    let f = |x: f32| match shape {
        1 => x * x * x,
        2 => 1.0 - (1.0 - x).powi(3),
        _ => x,
    };
    if rising { f(t) } else { 1.0 - f(1.0 - t) }
}
pub(crate) fn cursor_bg() -> u32 {
    tele_ui::fxdraw::cursor_bg()
}
pub(crate) fn play_ink() -> u32 {
    tok::go()
}
fn off_bg() -> u32 {
    tok::well()
}
/// Zoom máximo de la onda: la vista nunca muestra menos que esto del sample.
const MIN_SPAN: f32 = 0.0005;
/// Qué parte del ancho de la onda, junto a cada borde, deja la vista pegada
/// a ese borde al hacer zoom.
const STICKY: f32 = 0.2;
/// Las rejillas que ofrece el menú de GRID, y en cuántas columnas.
const GRIDS: [usize; 11] = [2, 3, 4, 5, 8, 12, 16, 24, 32, 48, 64];
const GRID_COLS: usize = 6;
/// Menú LOOP: la primera opción lo quita; las demás son `slices::LOOP_POINTS`.
const LOOP_OPTIONS: usize = slices::LOOP_POINTS.len() + 1;
const LOOP_COLS: usize = 6;
/// Color del loop de un slice en la onda.
fn loop_ink() -> u32 {
    hue::coral()
}

/// Un tono del visor: su color, más o menos encendido.
fn glass(alpha: f32) -> u32 {
    skin::glass(alpha)
}
/// La onda fuera de lo que suena: a medio encender.
fn wave_dim() -> u32 {
    skin::glass(0.45)
}

/// El punto de loop de la opción `i` del menú (`None` = sin loop).
fn loop_option(i: usize) -> Option<f32> {
    i.checked_sub(1).and_then(|i| slices::LOOP_POINTS.get(i)).map(|&(n, d)| n as f32 / d as f32)
}
/// Columnas del menú QUANT.
const QUANT_COLS: usize = 6;
/// Bancos que muestra a la vez el menú SELECT (los demás, con la rueda o las flechas).
/// Entre qué tempos puede estar un sample.
const SAMPLE_BPM: (f64, f64) = (20.0, 400.0);

/// Lo que CLEAR pidió borrar y espera el enter que lo confirma.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Clear {
    /// El sample de la pista: su slot queda libre.
    Sample(usize),
    /// Todos los trigs de la pista en el pattern.
    Trigs(usize),
}

/// Menú abierto desde un botón de la barra de la onda.
#[derive(Clone, PartialEq, Debug)]
enum WaveMenu {
    /// Rejillas: la opción bajo el cursor.
    Grid(usize),
    /// Tempo del sample.
    Tempo(BpmField),
    /// Cuánto espera el sample disparado a mano: la opción bajo el cursor.
    Quant(usize),
    /// Entradas de la interfaz que se mezclan con la pista: la opción bajo
    /// el cursor (0 = ninguna, n = la entrada n).
    Input(usize),
    /// Punto de loop del slice elegido: la opción bajo el cursor.
    Loop(usize),
}

impl WaveMenu {
    /// El botón del que cuelga.
    fn button(&self) -> Button {
        match self {
            WaveMenu::Grid(_) => Button::Grid,
            WaveMenu::Tempo(_) => Button::Tempo,
            WaveMenu::Quant(_) => Button::Quant,
            WaveMenu::Input(_) => Button::Input,
            WaveMenu::Loop(_) => Button::Loop,
        }
    }
}

/// Sensibilidad (1 a 9) que corresponde a `x` sobre un riel que empieza en
/// `x0` y mide `w`.
/// Un medidor en la franja `r`: de -48 dB a la izquierda a 0 dB a la
/// derecha, verde, amarillo desde -12 y rojo desde -3 (lo apagado, en el
/// mismo color oscuro). Devuelve cuántos píxeles quedaron encendidos.
fn meter_band(c: &mut Canvas, r: Rect, level: f32) -> i32 {
    const FLOOR: f32 = -48.0;
    let x_at = |db: f32| (((db - FLOOR) / -FLOOR).clamp(0.0, 1.0) * r.w as f32) as i32;
    let db = 20.0 * level.max(1e-6).log10();
    let lit = if level > 0.0 { x_at(db) } else { 0 };
    for (k, (a, b)) in [(0, x_at(-12.0)), (x_at(-12.0), x_at(-3.0)), (x_at(-3.0), r.w)].into_iter().enumerate() {
        let (on, off) = col::meter()[k];
        c.rect(r.x + a, r.y, b - a, r.h, off);
        let end = b.min(lit);
        if end > a {
            c.rect(r.x + a, r.y, end - a, r.h, on);
        }
    }
    lit
}

/// La llave de la salida MIDI de la máquina: del color de las pistas MIDI
/// si está abierta, con el borde rojo si está cerrada.
pub(crate) fn midi_switch(c: &mut Canvas, r: Rect, open: bool) {
    tele_ui::fxdraw::switch(c, r, open, midi_tint().0);
}

/// En la página de la envolvente, dónde va su curva: después de la perilla
/// REL (índice que devuelve), con el lugar que sobra en la fila. `None` en
/// otras páginas o si no queda lugar.
fn envelope_slot(r: Rect, cw: i32, params: &[Param]) -> Option<(usize, Rect)> {
    if !params.contains(&Param::Hold) {
        return None;
    }
    let after = params.iter().position(|&p| p == Param::Rel)?;
    let w = r.w - 16 - params.len() as i32 * cw - 36;
    (w >= 80).then(|| (after, Rect { x: r.x + 8 + (after as i32 + 1) * cw + 12, y: r.y + 36, w, h: 84 }))
}

/// Columnas del menú de entradas.
const INPUT_COLS: usize = 8;

/// Marco de un menú colgado de `chip` (que queda marcado mientras está
/// abierto), con su título. Devuelve el recuadro.
fn popup(c: &mut Canvas, chip: Rect, w: i32, h: i32, title: &str) -> Rect {
    let r = Rect { x: (chip.cx() - w / 2).clamp(8, (c.w as i32 - 8 - w).max(8)), y: chip.y + chip.h + 5, w, h };
    skin::round_frame(c, Rect { x: chip.x - 2, y: chip.y - 2, w: chip.w + 4, h: chip.h + 4 }, 3, tok::focus());
    skin::sheet(c, r);
    skin::panel(c, Rect { x: r.x + 3, y: r.y + 23, w: r.w - 6, h: r.h - 26 });
    skin::spaced(c, r.x + 10, r.y + 4, &title.to_lowercase(), 1, tok::ink());
    r
}

/// Una opción de un menú, como tecla: la vigente queda apretada (y su
/// leyenda toma el color `lit`); la del cursor lleva el contorno del foco.
/// Devuelve el color de la leyenda y cuánto baja.
fn option_key(c: &mut Canvas, b: Rect, on: bool, at: bool, lit: u32) -> (u32, i32) {
    let dy = skin::chip(c, b, on);
    if at {
        skin::round_frame(c, Rect { x: b.x - 2, y: b.y - 2, w: b.w + 4, h: b.h + 4 }, 3, tok::focus());
    }
    (if on { lit } else if at { tok::ink() } else { tok::label() }, dy)
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) enum View {
    #[default]
    Main,
    Patterns,
    Browser,
    /// Traer o armar un proyecto del Octatrack.
    Ot,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Area {
    #[default]
    Seq,
    Wave,
    Knobs,
    /// La secuencia del arpegiador (en la página ARP de una pista MIDI).
    Arp,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Tab {
    #[default]
    Step,
    Roll,
    All,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Button {
    Grid,
    /// El punto de loop del slice elegido.
    Loop,
    Input,
    Quant,
    /// Libera el slot de sample de la pista (pregunta antes).
    Clear,
    /// Borra los trigs de la pista (pregunta antes).
    ClearTrigs,
    Tempo,
    Follow,
    Mode,
    Double,
    Zoom,
    Patterns,
    Browser,
    /// En la barra de título: el anterior, el siguiente y la leyenda del
    /// pattern, que abre su ficha (entre los dos, PATTERNS).
    Prev,
    Next,
    /// RETRIG: vuelve a empezar el pattern (como el de la miniatura).
    Retrig,
    /// En la barra de la onda: corta el sample que suena en la pista.
    Stop,
    Config,
    /// La llave del modo teclado (como Bloq Mayús).
    Keys,
    /// Guarda con nombre la toma sin guardar de la pista.
    SaveTake,
    /// La llave de la salida MIDI de la máquina.
    MidiOut,
    /// Giran los trigs de la pista un paso, a la izquierda o a la derecha.
    RotLeft,
    RotRight,
    /// Los modos del ROLL: dibujar notas o elegirlas y moverlas.
    RollDraw,
    RollSelect,
}

/// Lo que mueve el volumen de una pista cada paso de la rueda (de 0 a 127).
const LEVEL_WHEEL: i32 = 3;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Tile(usize),
    /// En la barra de título: uno de los 16 patterns del banco que suena.
    TitlePattern(usize),
    /// La onda de una pista de audio sin sample: abre el navegador.
    EmptyWave,
    /// Cuadradito de mute de una pista.
    Mute(usize),
    /// El deslizador de nivel de una pista: VOL en las de audio, VEL en las MIDI.
    Level(usize),
    /// Marca del fin de una pista, en la fila de pasos que empieza en x y mide w.
    End(usize, i32, i32),
    PageTab(usize),
    Knob(usize),
    /// La cifra debajo de una perilla: doble clic la deja escribir.
    KnobValue(usize),
    /// Casilla de una forma de pendiente (`u8`), al lado de la perilla `usize`.
    Shape(usize, u8),
    /// Opción `u8` de un parámetro de pocas opciones (perilla `usize`).
    Choice(usize, u8),
    /// El recuadro de la onda del LFO `usize`.
    LfoBox(usize),
    /// Una lista de la página LFO (perilla `usize`): la rueda la desplaza.
    LfoList(usize),
    /// La perilla de probabilidad de la condición del trig.
    CondProb,
    /// CADA B vueltas (2..=8) de una condición A:B.
    CondEvery(u32),
    /// La vuelta A (1..=8) de una condición A:B.
    CondLap(u32),
    /// El recuadro del microtiming.
    MicroBox,
    /// Botón de la onda dibujada del LFO `usize`: 0 rampa, 1 limpiar.
    LfoButton(usize, u8),
    /// Nodo de la cadena de efectos (slot), su botón de quitar, el de
    /// agregar y una opción del menú de plugins.
    FxNode(usize),
    FxRemove(usize),
    FxSwitch(usize),
    FxAdd,
    FxPick(usize),
    /// En el menú de plugins: pasar a otro nivel (los VST, una marca,
    /// volver) y elegir un VST del catálogo.
    FxGo(FxLevel),
    FxVst(usize),
    /// El panel de un VST: abrir su ventana, asignar perillas, guardar un
    /// preset, la lista de presets y una de sus filas.
    VstOpen,
    VstAssign,
    VstSave,
    VstPreset,
    VstPresetPick(usize),
    /// Una fila del menú de perillas de la miniatura: 0 = volver al valor
    /// inicial; 1..=8, esa perilla.
    MacroPick(usize),
    Step(usize, usize),
    SeqTab(Tab),
    SeqPage(usize),
    Hold,
    /// Un p-lock del paso bajo el cursor (índice del parámetro).
    Lock(usize),
    /// Una fila de la lista de pasos con p-locks.
    LockStep(usize),
    /// La lista entera de p-locks: la rueda la desplaza.
    LockList,
    /// Una de las 16 scenes, para elegirla.
    SceneNum(usize),
    /// Una scene de la lista (su fila).
    SceneGroup(usize),
    /// Un p-lock de la scene elegida (índice del parámetro).
    SceneLock(usize),
    /// Los botones grandes A (false) y B (true) del crossfader: después del
    /// botón, el número de scene la manda a ese extremo.
    SceneArm(bool),
    /// El botón para escribir p-locks en la scene elegida.
    SceneHold,
    /// La lista entera de scenes: la rueda la desplaza.
    SceneList,
    /// El slider del crossfader: x y ancho de su riel.
    Xfade(i32, i32),
    /// Un botón de forma del crossfade.
    XfadeCurve(u8),
    Wave,
    Minimap,
    Piano,
    Roll,
    Len(usize),
    Spd(usize),
    /// Opción del menú abierto.
    Menu(usize),
    Button(Button),
    /// En el menú de un botón de la onda: una rejilla, el número del tempo, uno de sus
    /// botones (0 = partir, 1 = doblar, 2 = volver al adivinado) y el fondo.
    GridPick(usize),
    /// En el menú GRID: borrar todos los slices.
    GridClear,
    /// Una opción del menú LOOP.
    LoopPick(usize),
    /// Una espera del menú QUANT.
    QuantPick(usize),
    /// Una opción del menú de entradas (0 = ninguna).
    InputPick(usize),
    /// La llave THRU del menú de entradas de una pista MIDI.
    InputThru,
    /// Un pattern del menú SELECT.
    /// Un control de la ficha del pattern.
    Cfg(Cfg),
    /// En la secuencia del arpegiador: la columna de un paso (para dibujar),
    /// su llave de encendido y un botón (0 y 1 giran, 2 limpia).
    ArpCell(usize),
    ArpOn(usize),
    ArpButton(u8),
    TempoNumber,
    TempoButton(u8),
    Popup,
}

/// La nota de la tecla 1 en el teclado: C3.
const KEY_C3: u8 = 48;

/// Semitonos sobre C3 de una tecla: los números son las blancas (1 = C3 …
/// 0 = E4) y, con `sharps`, las letras de abajo las negras (q = C#3, w = D#3,
/// r = F#3, t = G#3, y = A#3, i = C#4, o = D#4; e y u caen entre E-F y B-C).
fn key_note(c: char, sharps: bool) -> Option<u8> {
    const WHITE: [u8; 10] = [0, 2, 4, 5, 7, 9, 11, 12, 14, 16];
    match c {
        '1'..='9' => Some(WHITE[c as usize - '1' as usize]),
        '0' => Some(WHITE[9]),
        'q' if sharps => Some(1),
        'w' if sharps => Some(3),
        'r' if sharps => Some(6),
        't' if sharps => Some(8),
        'y' if sharps => Some(10),
        'i' if sharps => Some(13),
        'o' if sharps => Some(15),
        _ => None,
    }
}

/// El slice (desde 1) que dispara una tecla en una pista de audio: los
/// números son del 1 al 10 (el 0 es el 10) y, con `row`, la fila de abajo
/// sigue del 11 (q) al 20 (p).
fn key_slice(c: char, row: bool) -> Option<usize> {
    const ROW: [char; 10] = ['q', 'w', 'e', 'r', 't', 'y', 'u', 'i', 'o', 'p'];
    match c {
        '1'..='9' => Some(c as usize - '0' as usize),
        '0' => Some(10),
        _ if row => ROW.iter().position(|&k| k == c).map(|i| 11 + i),
        _ => None,
    }
}

/// Lo que dura encendido un botón de un disparo al apretarlo.
const PRESS_FLASH: Duration = Duration::from_millis(150);

/// Mitad encendido, mitad apagado (4 veces por segundo): lo que titila
/// mientras algo espera su marca.
pub(crate) fn blink_on() -> bool {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    (ms / 125).is_multiple_of(2)
}

/// Alto de la barra del avance del pattern, sobre la línea de los atajos.
const PROGRESS_H: i32 = 3;
/// Desde dónde la barra avisa (roja, parpadeando) que el pattern termina.
const PROGRESS_LATE: f32 = 0.75;

/// Alto de los botones de número de scene (fáciles de clickear).
const SCENE_CELL_H: i32 = 28;

/// El parámetro que mueve el deslizador de nivel de una pista.
fn level_param(track: usize) -> Param {
    if is_midi(track) { Param::Vel } else { Param::Vol }
}

/// A qué lugar de la cadena va un efecto soltado en `x`: cuántos de los
/// otros nodos (por la x de sus centros) le quedan a la izquierda.
fn fx_drop(centers: impl Iterator<Item = i32>, x: i32) -> usize {
    centers.filter(|&cx| cx < x).count()
}

/// Lo que se copia y se pega en la pantalla principal.
#[derive(Clone)]
enum Clip {
    /// Una página de pasos de una pista.
    Page(Vec<Trig>),
    /// Un paso, con su trig y todos sus p-locks, y si la pista era MIDI.
    Trig(Box<Trig>, bool),
    /// Un efecto de la cadena: su plugin y sus perillas.
    Fx(u16, [u8; FX_PARAMS]),
    /// Los p-locks de una pista en una scene, y si la pista era MIDI.
    Scene(Box<Locks>, bool),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Drag {
    /// Perilla: índice, punto y valor de partida.
    Knob(usize, i32, i32, i32),
    SliceStart(usize),
    SliceEnd(usize),
    /// Borde compartido: fin de un slice e inicio del siguiente.
    SliceEdge(usize),
    /// El punto de loop de un slice.
    SliceLoop(usize),
    /// El slice entero: índice, distancia del punto agarrado a su inicio y x
    /// del clic (`i32::MIN` cuando ya se empezó a mover).
    SliceBody(usize, f32, i32),
    /// Tecla del piano que está sonando.
    Piano(u8),
    /// Escuchando una fila del ROLL (⌘+clic): la nota que suena.
    Listen(u8),
    /// Un paso disparado a mano (⌥+clic): en una pista MIDI la nota suena
    /// hasta que suelten.
    Fire,
    /// El recuadro que elige notas del ROLL: fila y paso donde empezó y donde está.
    RollBox((usize, usize), (usize, usize)),
    /// Moviendo las notas elegidas del ROLL: la celda agarrada, cuántas filas
    /// y pasos se corrieron y si el puntero ya salió de esa celda.
    RollMove((usize, usize), (i32, i32), bool),
    /// Dibujando la onda de un LFO: cuál y el último punto del trazo.
    Lfo(usize, i32, i32),
    /// La perilla de probabilidad de COND: punto y paso de partida (0..=21).
    Prob(i32, i32, i32),
    /// Moviendo el microtiming en su recuadro.
    Micro,
    /// Dibujando la secuencia del arpegiador: el último punto del trazo.
    Arp(i32, i32),
    Pan,
    /// Fin de una pista: la pista y la fila de pasos (x y ancho) donde se mueve.
    Length(usize, i32, i32),
    /// Pintando trigs: la pista, si se encienden o se apagan y el último paso tocado.
    Paint(usize, bool, usize),
    /// Moviendo el crossfader: x y ancho de su riel.
    Xfade(i32, i32),
    /// El deslizador de nivel de una pista: la pista, la x y el valor de
    /// partida y el ancho del riel.
    Level(usize, i32, i32, i32),
    /// Un nodo de la cadena de FX apretado: su slot, la x del clic y la de
    /// ahora, si ya estaba elegido y si se lo empezó a arrastrar.
    FxNode(usize, i32, i32, bool, bool),
}

impl Drag {
    fn is_slice(self) -> bool {
        matches!(self, Drag::SliceStart(_) | Drag::SliceEnd(_) | Drag::SliceEdge(_) | Drag::SliceLoop(_) | Drag::SliceBody(..))
    }
}

/// Teclado de la pista MIDI: notas a la vista, el renglón de arriba (canal,
/// nota y velocidad) y el margen que le queda a los costados y abajo.
const PIANO_FIRST: i32 = 12;
const PIANO_KEYS: i32 = 73;
const PIANO_TOP: i32 = 30;
const PIANO_PAD: i32 = 8;

fn is_black(note: i32) -> bool {
    [1, 3, 6, 8, 10].contains(&note.rem_euclid(12))
}

/// Dónde está el teclado y cuánto miden sus teclas blancas (`white` es el
/// paso de una a la otra; `h`, su alto).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Piano {
    x: i32,
    y: i32,
    white: i32,
    h: i32,
}

impl Piano {
    fn whites() -> i32 {
        (PIANO_FIRST..PIANO_FIRST + PIANO_KEYS).filter(|&n| !is_black(n)).count() as i32
    }

    /// El más grande que entra en el recuadro: de lado a lado y hasta casi el
    /// borde de abajo, centrado. Las teclas no llegan a ser más anchas que
    /// la mitad de su alto, para que sigan pareciendo teclas.
    fn fit(inner: Rect) -> Self {
        let h = (inner.h - PIANO_TOP - PIANO_PAD).max(24);
        let white = ((inner.w - 2 * PIANO_PAD) / Self::whites()).clamp(6, (h / 2).max(6));
        Self { x: inner.x + (inner.w - Self::whites() * white) / 2, y: inner.y + PIANO_TOP, white, h }
    }

    /// Todo lo que ocupa.
    fn zone(self) -> Rect {
        Rect { x: self.x, y: self.y, w: Self::whites() * self.white, h: self.h }
    }

    /// Rectángulo de cada tecla. Las negras van a caballo de dos blancas.
    fn keys(self) -> impl Iterator<Item = (u8, Rect)> {
        let (bw, bh) = ((self.white * 3 / 5) | 1, (self.h * 3 + 2) / 5);
        let mut white = 0;
        (PIANO_FIRST..PIANO_FIRST + PIANO_KEYS).map(move |n| {
            let r = if is_black(n) {
                Rect { x: self.x + white * self.white - 1 - bw / 2, y: self.y, w: bw, h: bh }
            } else {
                white += 1;
                Rect { x: self.x + (white - 1) * self.white, y: self.y, w: self.white - 1, h: self.h }
            };
            (n as u8, r)
        })
    }

    /// Tecla bajo el punto: las negras van encima de las blancas.
    fn note_at(self, x: i32, y: i32) -> Option<u8> {
        let hit = |black: bool| self.keys().find(|&(n, r)| is_black(n as i32) == black && r.contains(x, y)).map(|k| k.0);
        hit(true).or_else(|| hit(false))
    }

    /// Dónde va el nombre de una nota, de `w` de ancho. En una tecla blanca,
    /// adentro y abajo. Las negras son angostas (y las blancas pueden serlo):
    /// ahí va en una etiqueta colgada debajo, sin salirse del teclado; el
    /// `bool` dice que es ese caso. `None` si la nota no está a la vista.
    fn label(self, note: i32, w: i32) -> Option<(Rect, bool)> {
        let (_, k) = self.keys().find(|&(n, _)| n as i32 == note)?;
        if !is_black(note) && w + 2 <= k.w {
            return Some((Rect { x: k.x + (k.w - w) / 2, y: k.y + k.h - 18, w, h: 16 }, false));
        }
        let (zone, w) = (self.zone(), w + 6);
        let x = (k.x + (k.w - w) / 2).clamp(zone.x, (zone.x + zone.w - w).max(zone.x));
        Some((Rect { x, y: (k.y + k.h + 2).min(zone.y + zone.h - 17), w, h: 16 }, true))
    }
}

/// Semitonos que muestra el dibujo de la secuencia del arpegiador hacia
/// cada lado del cero (lo que pasa de ahí se ve en el número).
const ARP_VIEW: i32 = 12;

/// Alto del recuadro de perillas en la página LFO, que lleva tres columnas.
const LFO_PANEL_H: i32 = 270;
/// Alto del panel de la página TRIG: la condición con su grilla A:B y el microtiming.
const TRIG_PANEL_H: i32 = 216;

/// Lugar, entre los parámetros visibles de la página LFO, del valor `field`
/// del LFO `n`.
fn lfo_index(n: usize, field: usize) -> usize {
    n * LFO_FIELDS + LFO_ORDER.iter().position(|&f| f == field).unwrap_or(0)
}
/// Teclas del piano que quedan fuera de la escala elegida.
fn key_out() -> (u32, u32) {
    (0x8c8c8c, 0x474747)
}
/// Las otras notas del acorde, un tono más oscuro que la principal.
fn key_chord() -> u32 {
    skin::mix(tok::back(), hue::indigo(), 0.7)
}

/// La rueda del crossfader (de 0 a 127). Despacio va de a 1, para no perder
/// resolución; cuanto más rápido gira, más avanza cada vuelta (hasta 6). Con
/// ⌘, de a 8. Arrastrado va con el ratón.
#[derive(Default)]
pub(crate) struct XfadeWheel {
    /// La última vuelta: cuándo, hacia dónde y la velocidad (vueltas por
    /// segundo, suavizada).
    last: Option<(Instant, bool, f32)>,
}

impl XfadeWheel {
    /// Lo que suma esta vuelta (negativo hacia abajo).
    pub(crate) fn step(&mut self, lines: f32, command: bool, now: Instant) -> i32 {
        let up = lines > 0.0;
        let speed = match self.last {
            Some((at, was_up, speed)) if was_up == up && now.duration_since(at) < Duration::from_millis(250) => {
                let dt = now.duration_since(at).as_secs_f32().max(1.0 / 120.0);
                (speed + lines.abs() / dt) / 2.0
            }
            _ => 0.0,
        };
        self.last = Some((now, up, speed));
        let each = if command {
            8
        } else {
            match speed {
                s if s < 8.0 => 1,
                s if s < 16.0 => 2,
                s if s < 30.0 => 4,
                _ => 6,
            }
        };
        let n = (lines.abs().round() as i32).max(1) * each;
        if up { n } else { -n }
    }
}
/// Tecla que está tocando el secuenciador (o la pista, por MIDI IN).
fn key_playing() -> u32 {
    col::acid()
}
/// Lo menos que se ve encendida una nota que tocó la pista.
const FLASH: Duration = Duration::from_millis(90);

/// Dónde quedó dibujada la secuencia del arpegiador: la rejilla, el ancho
/// de un paso y el alto de un semitono.
#[derive(Clone, Copy, Default)]
struct ArpGeo {
    area: Rect,
    cell: i32,
    px: i32,
}

/// Picos de un tramo: (sample, ancho, desde, hasta) → mínimo y máximo por columna.
type WaveCache = ((usize, usize, usize, usize), Vec<(f32, f32)>);

/// Dónde quedó dibujada la rejilla del ROLL, para ubicar los clics.
#[derive(Clone, Copy, Default)]
struct RollGeo {
    area: Rect,
    cell: f32,
    row_h: i32,
    first_step: usize,
    top: usize,
}

/// En qué nivel está el menú de plugins: los de fábrica (con la entrada a
/// los VST al final), las marcas de VST o los plugins de una.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum FxLevel {
    #[default]
    Root,
    Vendors,
    Plugins(usize),
}

pub struct Gui {
    /// La máquina se está mostrando con gráficos (las teclas cambian).
    pub active: bool,
    pub(crate) view: View,
    area: Area,
    tab: Tab,
    /// Paso bajo el cursor (0..512) y página a la vista.
    step: usize,
    page: usize,
    /// La página sigue al paso que suena.
    follow: bool,
    /// Páginas que muestra el ROLL (1, 2, 4 u 8).
    roll_zoom: usize,
    /// Fila del cursor en el ROLL (número de slice o nota) y primera fila a la vista.
    roll_row: u8,
    roll_top: usize,
    roll_track: usize,
    roll: RollGeo,
    /// El ROLL en modo SELECT (si no, DRAW).
    roll_select: bool,
    /// Pasos elegidos en el ROLL, y el pattern y la pista donde valen.
    roll_sel: Vec<usize>,
    roll_sel_of: (usize, usize),
    /// Lo que ya estaba elegido al empezar un recuadro con Shift.
    roll_sel_before: Vec<usize>,
    hits: Vec<(Rect, Hit)>,
    drag: Option<Drag>,
    /// P-lock elegido para borrar: pista, paso y parámetro.
    lock_sel: Option<(usize, usize, usize)>,
    /// La lista de p-locks: pista y paso con los que se acomodó, cuánto se corrió (px) y lo máximo que puede.
    lock_view: (usize, usize, i32),
    lock_max: i32,
    /// La scene elegida (0..16) y su p-lock elegido para borrar: pista, scene y parámetro.
    scene: usize,
    scene_sel: Option<(usize, usize, usize)>,
    /// La lista de scenes: como `lock_view`, con pista y scene.
    scene_view: (usize, usize, i32),
    scene_max: i32,
    /// Borde de slice bajo el ratón (se resalta: se puede arrastrar).
    hover: Option<Drag>,
    /// Menú abierto: largo (`true`) o velocidad, de qué pista y dónde cuelga.
    menu: Option<(bool, usize, i32, i32)>,
    /// Efecto elegido en la cadena (slot) de la página FX.
    pub(crate) fx_node: usize,
    /// Menú de plugins abierto: slot a cambiar (`None` = agregar) y dónde cuelga.
    fx_menu: Option<(Option<usize>, i32, i32)>,
    /// Nivel del menú de plugins, su primera fila a la vista y cuántas tiene.
    fx_level: FxLevel,
    fx_top: usize,
    fx_rows: usize,
    /// Escribiendo el nombre de un preset de VST para guardarlo.
    pub(crate) vst_naming: Option<String>,
    /// La lista de presets de un VST, abierta, y dónde cuelga.
    vst_list: Option<(Vec<String>, Rect)>,
    /// Menú de perillas de la miniatura abierto: para qué parámetro (de la
    /// pista elegida) y dónde cuelga.
    macro_menu: Option<(Param, i32, i32)>,
    /// La fila de ese menú que tiene el ratón encima (como `Hit::MacroPick`).
    macro_hover: Option<usize>,
    /// En la página FX, el foco está en el nodo elegido de la cadena y no en
    /// una de sus perillas: ⌫ quita el efecto en vez de volver la perilla a
    /// su valor inicial.
    fx_focus: bool,
    /// Slot del efecto que ⌫ pidió quitar: espera el enter que lo confirma.
    pub(crate) fx_confirm: Option<usize>,
    /// Pestaña del secuenciador a la que volver al salir de la página FX.
    /// Último clic en una perilla (cuál y cuándo), para el doble clic.
    knob_click: Option<(usize, std::time::Instant)>,
    /// Lo mismo para las pistas de arriba.
    tile_click: Option<(usize, std::time::Instant)>,
    /// Último clic en la onda (x y cuándo): dos seguidos agregan un slice.
    wave_click: Option<(i32, std::time::Instant)>,
    /// Origen del teclado de la pista MIDI, como quedó dibujado.
    piano: Piano,
    /// Teclas que tocó el secuenciador, encendidas hasta cuándo (las cortas
    /// duran al menos `FLASH` en pantalla), y de qué pista MIDI.
    flash: [Option<Instant>; 128],
    flash_track: usize,
    /// Paso de la secuencia del arpegiador bajo el cursor, y su dibujo.
    arp_step: usize,
    arp_grid: ArpGeo,
    /// Dónde quedó el recuadro de la onda de cada LFO.
    lfo_boxes: [Rect; LFOS],
    /// El recuadro del microtiming, para convertir el ratón en un valor.
    micro_box: Rect,
    /// Cada lista de la página LFO: su primera fila a la vista y el valor
    /// que tenía elegido la última vez (`-1` = todavía no se dibujó).
    lfo_view: [(i32, i32); LFOS * LFO_FIELDS],
    /// Cuántas filas muestra cada lista de la página LFO.
    lfo_rows: [i32; LFOS * LFO_FIELDS],
    wave: Option<WaveCache>,
    /// La onda de la miniatura del host: de qué es y sus picos.
    tile_wave: Option<TileWave>,
    /// Se está moviendo el crossfader de la miniatura.
    pub(crate) tile_drag: Option<tile::TileDrag>,
    /// Un aviso en el renglón de la miniatura (por qué no graba, qué quedó
    /// grabado) y desde cuándo; y si en el cuadro anterior había una toma.
    pub(crate) tile_note: Option<(String, Instant)>,
    pub(crate) tile_had_take: bool,
    /// Qué muestran las dieciséis teclas de la miniatura, qué página de la
    /// pista, y el banco (y su página) que se está mirando para elegir pattern.
    pub(crate) tile_mode: tile::TileMode,
    pub(crate) tile_page: usize,
    /// La perilla de la miniatura que mueve el trackpad y lo que todavía no
    /// llegó a un paso.
    pub(crate) knob_scroll: Option<(usize, f32)>,
    pub(crate) tile_bank: usize,
    pub(crate) tile_bank_page: usize,
    mini: Option<WaveCache>,
    /// Tramo del sample a la vista (0..1) y de qué sample es.
    view_a: f32,
    view_b: f32,
    wave_of: usize,
    wave_rect: Rect,
    /// Slice elegido y último valor de SLIC visto (la vista lo sigue).
    slice: usize,
    last_slic: u8,
    grid_n: usize,
    /// Menú abierto de la barra de la onda, y dónde quedaron dibujados sus
    /// botones (GRID, BPM, QUANT).
    wave_menu: Option<WaveMenu>,
    wave_chips: [Rect; 5],
    /// Menú SELECT abierto: el pattern bajo el cursor y el primer banco a
    /// la vista. Y dónde quedó dibujado su botón.
    /// La ficha del pattern actual, abierta desde su leyenda: la fila con foco.
    pattern_cfg: Option<usize>,
    pattern_chip: Rect,
    /// El botón MIDI de la barra de título (el menú es del host).
    pub(crate) midi_chip: Rect,
    /// Último archivo soltado: cuándo y en qué pista (varios seguidos llenan
    /// pistas contiguas).
    last_drop: Option<(Instant, usize)>,
    /// Archivos soltados que pisarían una pista cargada: esperan confirmación.
    pending: Vec<(PathBuf, usize)>,
    /// Lo último que se tocó fueron los botones de pista: ⌫ resetea la elegida.
    tile_focus: bool,
    /// Pista cuyo deslizador de nivel fue lo último que se tocó: ⌫ lo vuelve
    /// a su valor inicial.
    level_focus: Option<usize>,
    /// De dónde a dónde (en y) van las cajas de las pistas: ahí la rueda mueve el nivel.
    rail_y: (i32, i32),
    /// Pista que espera confirmación para resetearse.
    pub(crate) reset_confirm: Option<usize>,
    /// Escribiendo el nombre con que se guarda una toma: su slot, lo escrito
    /// y si todavía es el nombre propuesto (lo primero que se teclea lo reemplaza).
    pub(crate) take_name: Option<(usize, String, bool)>,
    /// Dónde quedó el botón SAVE TAKE.
    take_chip: Rect,
    /// Lo que CLEAR espera que le confirmen.
    pub(crate) clear_confirm: Option<Clear>,
    /// Lo que muestra el medidor de entrada de cada pista (cae despacio,
    /// como una aguja) y cuándo se lo movió por última vez.
    in_meter: [f32; TRACKS],
    in_meter_at: Option<Instant>,
    /// Lo último que se copió en la pantalla principal: es lo que se pega.
    clip: Option<Clip>,
    /// Lo último que se tocó fue el panel de scenes: copiar copia de ahí.
    scene_focus: bool,
    /// Lo último que se eligió fue una página de pasos (y no un paso):
    /// copiar copia la página entera.
    page_focus: bool,
    /// Lo que muestra la grilla de pads de una superficie de control: el
    /// primer banco y la primera columna de patterns a la vista.
    pub(crate) surface_at: (usize, usize),
    /// La página de slices que muestran sus botones de disparo.
    pub(crate) surface_slices: usize,
    /// Con el detalle abierto, los pads disparan slices en vez de mostrar la
    /// secuencia; y la página de slices que tienen.
    pub(crate) pads_slices: bool,
    /// Los pads son los mutes de las dieciséis pistas, por encima de eso.
    pub(crate) pads_mutes: bool,
    pads_page: usize,
    /// La página de scenes en esos botones, con A o B apretado.
    pub(crate) surface_scenes: usize,
    /// El tramo de la secuencia que muestran sus pads (ver `step_pads_from`).
    surface_step: usize,
    /// La última vez que una superficie pidió su grilla de pads, y de qué
    /// tamaño: mientras haya una conectada, PATTERNS marca lo que muestra.
    pub(crate) surface_seen: std::cell::Cell<Option<(usize, usize, Instant)>>,
    /// Apretado A (false) o B (true): el próximo número de scene va a ese
    /// extremo del crossfader, como SCENE A/B + un trig en el Octatrack.
    pub(crate) scene_arm: Option<bool>,
    /// Modo teclado (Bloq Mayús o la llave KEYS): en una pista MIDI, también
    /// las letras de abajo de los números tocan (los sostenidos).
    keys_mode: bool,
    /// Teclas que están sonando: la tecla, la pista MIDI y la nota. La última
    /// es la que suena (una nota por pista, como un sinte mono).
    held_keys: Vec<(char, usize, u8)>,
    pub(crate) xfade_wheel: XfadeWheel,
    /// El último botón de un disparo apretado (RETRIG, anterior, siguiente) y
    /// cuándo: se enciende un instante, para que se vea que lo tomó.
    pressed: Option<(Button, Instant)>,
    /// El último clic en un pattern de la barra de título (para el doble).
    title_click: Option<(Instant, usize)>,
    /// El pattern de la barra recién apretado: su tecla se ve hundida un instante.
    title_down: Option<(usize, Instant)>,
    /// Escribiendo el valor de una perilla: cuál (su lugar en la página y su
    /// parámetro) y lo escrito.
    pub(crate) knob_edit: Option<(usize, Param, Field)>,
    pub(crate) patterns: crate::patterns::PatternsView,
    pub(crate) browser: crate::browser::Browser,
    pub(crate) ot: crate::otview::OtView,
}

impl Default for Gui {
    fn default() -> Self {
        Self {
            active: false,
            view: View::Main,
            area: Area::Seq,
            tab: Tab::Step,
            step: 0,
            page: 0,
            follow: true,
            roll_zoom: 1,
            roll_row: 0,
            roll_top: 0,
            roll_track: usize::MAX,
            roll: RollGeo::default(),
            roll_select: false,
            roll_sel: Vec::new(),
            roll_sel_of: (0, 0),
            roll_sel_before: Vec::new(),
            hits: Vec::new(),
            drag: None,
            lock_sel: None,
            lock_view: (usize::MAX, 0, 0),
            lock_max: 0,
            scene: 0,
            keys_mode: false,
            held_keys: Vec::new(),
            xfade_wheel: XfadeWheel::default(),
            pressed: None,
            title_click: None,
            title_down: None,
            knob_edit: None,
            scene_arm: None,
            scene_sel: None,
            scene_view: (usize::MAX, 0, 0),
            scene_max: 0,
            hover: None,
            menu: None,
            fx_node: 0,
            fx_menu: None,
            fx_level: FxLevel::Root,
            fx_top: 0,
            fx_rows: 0,
            vst_naming: None,
            vst_list: None,
            macro_menu: None,
            macro_hover: None,
            fx_focus: false,
            fx_confirm: None,
            knob_click: None,
            tile_click: None,
            wave_click: None,
            piano: Piano::default(),
            flash: [None; 128],
            flash_track: usize::MAX,
            arp_step: 0,
            arp_grid: ArpGeo::default(),
            lfo_boxes: [Rect::default(); LFOS],
            micro_box: Rect::default(),
            lfo_view: [(-1, -1); LFOS * LFO_FIELDS],
            lfo_rows: [0; LFOS * LFO_FIELDS],
            wave: None,
            tile_wave: None,
            tile_drag: None,
            tile_note: None,
            tile_had_take: false,
            tile_mode: tile::TileMode::Grid,
            tile_page: 0,
            knob_scroll: None,
            tile_bank: 0,
            tile_bank_page: 0,
            mini: None,
            view_a: 0.0,
            view_b: 1.0,
            wave_of: 0,
            wave_rect: Rect { x: 0, y: 0, w: 1, h: 1 },
            slice: 0,
            last_slic: 0,
            grid_n: 0,
            wave_menu: None,
            wave_chips: [Rect { x: 0, y: 0, w: 0, h: 0 }; 5],
            pattern_cfg: None,
            pattern_chip: Rect { x: 0, y: 0, w: 0, h: 0 },
            midi_chip: Rect { x: 0, y: 0, w: 0, h: 0 },
            last_drop: None,
            pending: Vec::new(),
            tile_focus: false,
            level_focus: None,
            rail_y: (0, 0),
            reset_confirm: None,
            clear_confirm: None,
            take_name: None,
            take_chip: Rect { x: 0, y: 0, w: 0, h: 0 },
            in_meter: [0.0; TRACKS],
            in_meter_at: None,
            clip: None,
            scene_focus: false,
            page_focus: false,
            surface_at: (0, 0),
            surface_slices: 0,
            pads_slices: false,
            pads_mutes: false,
            pads_page: 0,
            surface_scenes: 0,
            surface_step: 0,
            surface_seen: Default::default(),
            patterns: Default::default(),
            browser: Default::default(),
            ot: Default::default(),
        }
    }
}

impl Gui {
    /// Hay un menú abierto que se queda con todas las teclas.
    pub(crate) fn menu_open(&self) -> bool {
        self.wave_menu.is_some() || self.macro_menu.is_some() || self.pattern_cfg.is_some() || self.knob_edit.is_some() || self.reset_confirm.is_some() || self.clear_confirm.is_some() || self.take_name.is_some() || self.fx_confirm.is_some()
    }

    fn frac_at(&self, x: i32) -> f32 {
        let r = self.wave_rect;
        (self.view_a + (x - r.x) as f32 / r.w.max(1) as f32 * (self.view_b - self.view_a)).clamp(0.0, 1.0)
    }

    fn x_of(&self, f: f32) -> i32 {
        let r = self.wave_rect;
        r.x + ((f - self.view_a) / (self.view_b - self.view_a).max(1e-9) * r.w as f32).round() as i32
    }

    /// Cambia el zoom dejando `center` en su lugar. Salvo cerca de un borde
    /// del sample al que la vista está pegada: ahí lo que queda en su lugar es
    /// el borde, porque quien acerca junto al principio (o al final) quiere
    /// verlo, no perderlo de a poco por no apuntar justo al primer píxel.
    fn zoom(&mut self, factor: f32, center: f32) {
        let before = (self.view_b - self.view_a).max(1e-9);
        let mut k = ((center - self.view_a) / before).clamp(0.0, 1.0);
        let slack = before * 0.005;
        let mut center = center;
        if self.view_a <= slack && k <= STICKY {
            (center, k) = (0.0, 0.0);
        } else if self.view_b >= 1.0 - slack && k >= 1.0 - STICKY {
            (center, k) = (1.0, 1.0);
        }
        let span = (before * factor).clamp(MIN_SPAN, 1.0);
        self.set_view(center - span * k, span);
    }

    fn set_view(&mut self, a: f32, span: f32) {
        let span = span.clamp(MIN_SPAN, 1.0);
        let a = a.clamp(0.0, 1.0 - span);
        (self.view_a, self.view_b) = (a, a + span);
    }

    /// Trae un tramo a la vista si no se ve entero.
    fn show(&mut self, a: f32, b: f32) {
        let span = self.view_b - self.view_a;
        if a >= self.view_a && b <= self.view_b {
            return;
        }
        if b - a > span {
            self.set_view(a - (b - a) * 0.1, (b - a) * 1.2);
        } else {
            self.set_view((a + b) / 2.0 - span / 2.0, span);
        }
    }
}

pub(crate) fn colors(track: usize) -> (u32, u32) {
    if is_midi(track) { midi_tint() } else { audio_tint() }
}

pub(crate) fn panel(c: &mut Canvas, r: Rect, title: &str, focus: bool) {
    // Una cara; con el foco, el contorno fino de las marcas.
    skin::panel(c, r);
    if focus {
        skin::focus(c, r);
    }
    if !title.is_empty() {
        text_raw(c, r.x + 8, r.y + 3, title, tok::label());
        c.rect(r.x + 4, r.y + 20, r.w - 8, 1, skin::rule());
    }
}

/// Pestañas en fila; devuelve la zona de cada una.
fn tabs(c: &mut Canvas, mut x: i32, y: i32, names: &[&str], on: usize, color: u32) -> Vec<Rect> {
    let mut zones = Vec::new();
    for (i, n) in names.iter().enumerate() {
        let w = text_w(n) + 16;
        skin::chip_label(c, Rect { x, y, w, h: 18 }, &n.to_lowercase(), i == on, color);
        zones.push(Rect { x, y, w, h: 18 });
        x += w + 4;
    }
    zones
}

/// Botón chico alineado a la derecha en `*x`; devuelve su zona y corre `*x`.
fn chip(c: &mut Canvas, x: &mut i32, y: i32, label: &str, on: bool, color: u32) -> Rect {
    let w = text_w(label) + 12;
    *x -= w;
    let r = Rect { x: *x, y, w, h: 17 };
    skin::chip_label(c, r, &label.to_lowercase(), on, color);
    *x -= 6;
    r
}

/// Lo mismo, pero empieza en `*x` y lo corre a la derecha.
fn chip_from(c: &mut Canvas, x: &mut i32, y: i32, label: &str, on: bool, color: u32) -> Rect {
    let mut right = *x + text_w(label) + 12;
    let r = chip(c, &mut right, y, label, on, color);
    *x = r.x + r.w + 6;
    r
}

impl TeletrackUi {
    /// El sample que tiene asignada la pista en la part actual.
    pub(crate) fn track_sample(&self, track: usize) -> Option<&Arc<tele_dsp::Sample>> {
        self.track_slot(track).map(|slot| &self.pool[slot].sample)
    }

    /// Nombre a mostrar: el sample, o canal y nota en una pista MIDI.
    fn track_name(&self, track: usize) -> Option<String> {
        if is_midi(track) {
            let params = &self.part().tracks[track].params;
            match params[Param::Chan as usize] {
                0 => None,
                ch => Some(format!("ch{ch} {}", note_name(params[Param::Note as usize]))),
            }
        } else {
            self.track_sample(track).map(|s| s.name.clone())
        }
    }

    pub(crate) fn select_track(&mut self, track: usize) {
        if track != self.track {
            self.track = track.min(ALL_TRACKS - 1);
            if matches!(self.target, Target::Step(_)) {
                self.target = Target::Part;
            }
            if is_midi(self.track) && self.gui.area == Area::Wave {
                self.gui.area = Area::Seq;
            }
            self.clamp_cursor();
            self.move_cursor(self.gui.step);
        }
    }

    fn trig(&self, track: usize, step: usize) -> Trig {
        self.pat().tracks[track].trigs[step.min(STEPS - 1)]
    }

    fn toggle_trig(&mut self, track: usize, step: usize) {
        let on = !self.trig(track, step).on;
        self.set_trig(track, step, on);
    }

    /// Toma (o suelta) el paso del cursor para p-lockear: las perillas escriben ahí.
    fn toggle_hold(&mut self) {
        let step = self.gui.step;
        if self.target == Target::Step(step) {
            self.target = Target::Part;
        } else {
            if !self.trig(self.track, step).on {
                self.set_trig(self.track, step, true);
            }
            self.target = Target::Step(step);
        }
    }

    /// Último paso al que llega el cursor: el final de la última página en uso.
    fn last_step(&self) -> usize {
        self.pat().track_pages(self.track) * PAGE - 1
    }

    fn move_cursor(&mut self, step: usize) {
        self.gui.step = step.min(self.last_step());
        self.gui.page_focus = false;
        if self.gui.page != self.gui.step / PAGE {
            self.gui.page = self.gui.step / PAGE;
            self.gui.follow = false;
        }
        if matches!(self.target, Target::Step(_)) {
            self.target = Target::Step(self.gui.step);
        }
    }

    /// El primer paso de los que entran en los pads de una superficie. Va con
    /// la página a la vista, que es más larga que la grilla: adentro de ella
    /// vale el tramo elegido. Siguiendo lo que suena, el que suena.
    fn step_pads_from(&self, cols: usize, rows: usize) -> usize {
        let per = tele_ui::steps::block_len(cols, rows);
        let pos = self.playhead(self.track, self.host_playing);
        let from = if self.gui.follow && pos >= 0 {
            pos as usize
        } else if self.gui.surface_step / PAGE == self.gui.page {
            self.gui.surface_step
        } else {
            self.gui.page * PAGE
        };
        from.min(self.pat().track_len(self.track) - 1) / per * per
    }

    pub(crate) fn step_pads(&self, cols: usize, rows: usize) -> Vec<tele_ui::SurfacePad> {
        use tele_ui::steps::StepPad;
        // Como en la pantalla: azul las de audio, violeta las MIDI.
        const AUDIO: u8 = 7;
        const MIDI: u8 = 8;
        let track = self.track;
        let head = usize::try_from(self.playhead(track, self.host_playing)).ok();
        let color = if is_midi(track) { MIDI } else { AUDIO };
        tele_ui::steps::step_pads(cols, rows, self.step_pads_from(cols, rows), self.pat().track_len(track), color, head, |s| {
            let trig = self.trig(track, s);
            if trig.on {
                StepPad::Trig
            } else if trig.has_locks() {
                StepPad::Locks
            } else {
                StepPad::Empty
            }
        })
    }

    pub(crate) fn press_step_pad(&mut self, col: usize, row: usize, cols: usize, rows: usize) {
        use tele_ui::steps::{StepHit, step_hit};
        let first = self.step_pads_from(cols, rows);
        match step_hit(col, row, cols, rows, first, self.pat().track_len(self.track)) {
            Some(StepHit::Step(step)) => {
                self.toggle_trig(self.track, step);
                // El cursor va al paso sin dejar de seguir lo que suena.
                let follow = self.gui.follow;
                self.gui.surface_step = step;
                self.move_cursor(step);
                self.gui.follow = follow;
            }
            Some(StepHit::Block(from)) => self.show_step_pads(from),
            None => {}
        }
    }

    pub(crate) fn scroll_step_pads(&mut self, by: i32, cols: usize, rows: usize) {
        let per = tele_ui::steps::block_len(cols, rows) as i32;
        let to = self.step_pads_from(cols, rows) as i32 + by * per;
        if (0..self.pat().track_len(self.track) as i32).contains(&to) {
            self.show_step_pads(to as usize);
        }
    }

    /// Lleva la grilla a un tramo, y la pantalla a su página.
    fn show_step_pads(&mut self, from: usize) {
        self.gui.surface_step = from;
        self.gui.follow = false;
        self.gui.page = from / PAGE;
    }

    fn set_page(&mut self, page: usize) {
        let page = page.min(self.pat().track_pages(self.track) - 1);
        self.gui.page = page;
        // Elegida la página, copiar es copiarla entera.
        self.gui.page_focus = true;
        self.gui.follow = false;
        self.gui.step = page * PAGE + self.gui.step % PAGE;
        if matches!(self.target, Target::Step(_)) {
            self.target = Target::Step(self.gui.step);
        }
    }

    /// Largo de una pista (o del pattern, en el modo por pattern).
    pub(crate) fn set_length(&mut self, track: usize, length: i32) {
        let id = self.pattern_index();
        let length = length.clamp(1, STEPS as i32) as usize;
        if self.pat().per_track {
            let speed = self.pat().tracks[track].speed as usize;
            self.set_track_scale(track, length, speed);
        } else {
            self.pat_mut(id).length = length as u16;
            self.send_meta(id);
        }
        self.move_cursor(self.gui.step);
    }

    /// Menú de largo: arriba, cuatro flechas que lo ajustan de a pasos (y
    /// dejan el menú abierto); abajo, los largos usuales.
    const LEN_STEPS: [(&str, i32); 4] = [("◀◀ 16", -16), ("◀ 1", -1), ("1 ▶", 1), ("16 ▶▶", 16)];
    const LEN_PRESETS: [i32; 12] = [8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256, 512];

    /// Elige una opción del menú de largo o de velocidad.
    fn menu_pick(&mut self, length: bool, track: usize, i: usize) {
        if length {
            let now = self.pat().track_len(track) as i32;
            if let Some(&(_, step)) = Self::LEN_STEPS.get(i) {
                self.set_length(track, now + step);
            } else if let Some(&n) = Self::LEN_PRESETS.get(i - Self::LEN_STEPS.len()) {
                self.set_length(track, n);
                self.gui.menu = None;
            }
        } else {
            let p = self.pat();
            let now = if p.per_track { p.tracks[track].speed } else { p.speed } as i32;
            self.set_speed(track, i as i32 - now);
            self.gui.menu = None;
        }
    }

    /// El menú abierto, encima de todo.
    fn draw_menu(&mut self, c: &mut Canvas) {
        let Some((length, track, right, y)) = self.gui.menu else { return };
        let p = self.pat();
        let len = p.track_len(track);
        let speed = if p.per_track { p.tracks[track].speed } else { p.speed } as usize;
        let labels: Vec<String> =
            if length { Self::LEN_PRESETS.iter().map(|n| n.to_string()).collect() } else { SPEEDS.iter().map(|s| s.0.to_string()).collect() };
        let current = if length { len.to_string() } else { SPEEDS[speed.min(SPEEDS.len() - 1)].0.to_string() };
        let (cols, cw, ch) = (4, 60, 22);
        let rows = labels.len().div_ceil(cols) as i32;
        // El largo lleva arriba la fila de flechas, separada de los valores.
        let stepper = if length { ch + 10 } else { 0 };
        let (w, h) = (cols as i32 * cw + 8, 26 + stepper + rows * ch + 4);
        let x = (right - w).max(8);
        let y = y.min(c.h as i32 - h - 30);
        let (color, _) = colors(track);
        skin::sheet(c, Rect { x, y, w, h });
        skin::panel(c, Rect { x: x + 3, y: y + 23, w: w - 6, h: h - 26 });
        let title = format!("{} {current} · {}", if length { "LEN" } else { "SPD" }, track_label(track));
        text(c, x + 8, y + 4, &title, col::bright());
        let mut item = 0;
        if length {
            // Flechas: un bloque propio, con otro fondo.
            c.rect(x + 4, y + 24 + ch + 4, w - 8, 1, skin::rule());
            for (i, (label, _)) in Self::LEN_STEPS.iter().enumerate() {
                let r = Rect { x: x + 4 + i as i32 * cw, y: y + 26, w: cw - 2, h: ch - 2 };
                skin::chip_label(c, r, &label.to_lowercase(), false, tok::lit());
                self.gui.hits.push((r, Hit::Menu(item)));
                item += 1;
            }
        }
        for (i, label) in labels.iter().enumerate() {
            let r = Rect { x: x + 4 + (i % cols) as i32 * cw, y: y + 26 + stepper + (i / cols) as i32 * ch, w: cw - 2, h: ch - 2 };
            let on = *label == current;
            skin::chip_label(c, r, &label.to_lowercase(), on, color);
            self.gui.hits.push((r, Hit::Menu(item)));
            item += 1;
        }
    }

    fn set_speed(&mut self, track: usize, delta: i32) {
        let id = self.pattern_index();
        let next = |s: u8| (s as i32 + delta).clamp(0, SPEEDS.len() as i32 - 1) as usize;
        if self.pat().per_track {
            let seq = &self.pat().tracks[track];
            let (length, speed) = (seq.length as usize, next(seq.speed));
            self.set_track_scale(track, length, speed);
        } else {
            let speed = next(self.pat().speed) as u8;
            self.pat_mut(id).speed = speed;
            self.send_meta(id);
        }
    }

    /// Alterna entre "cada pista con su largo" y "un largo para todo".
    pub(crate) fn toggle_scale_mode(&mut self, id: usize) {
        let track = self.track;
        let p = self.pat_mut(id);
        if p.per_track {
            (p.length, p.speed) = (p.track_len(track) as u16, p.tracks[track].speed);
            p.per_track = false;
        } else {
            // Cada pista hereda lo que venía sonando.
            let (length, speed) = (p.length.max(1), p.speed);
            for seq in p.tracks.iter_mut() {
                (seq.length, seq.speed) = (length, speed);
            }
            (p.per_track, p.length) = (true, 0);
        }
        self.send_pattern(id);
    }

    /// Duplica el largo copiando lo que hay.
    fn double_length(&mut self) {
        self.gui.pressed = Some((Button::Double, Instant::now()));
        let id = self.pattern_index();
        let (per_track, track) = (self.pat().per_track, self.track);
        let len = self.pat().track_len(track);
        let new = (len * 2).min(STEPS);
        let p = self.pat_mut(id);
        for (t, seq) in p.tracks.iter_mut().enumerate() {
            if per_track && t != track {
                continue;
            }
            for s in len..new {
                seq.trigs[s] = seq.trigs[s - len];
            }
            if per_track {
                seq.length = new as u16;
            }
        }
        if !per_track {
            p.length = new as u16;
        }
        self.send_pattern(id);
        self.message = format!("LEN {new}");
    }

    /// Gira los trigs de la pista (con sus p-locks) un paso, en círculo
    /// dentro de su largo: lo que sale por un borde entra por el otro.
    fn rotate_trigs(&mut self, right: bool) {
        self.gui.pressed = Some((if right { Button::RotRight } else { Button::RotLeft }, Instant::now()));
        let (id, track) = (self.pattern_index(), self.track);
        let len = self.pat().track_len(track).min(STEPS);
        let selected = self.roll_selected();
        let trigs = &mut self.pat_mut(id).tracks[track].trigs[..len];
        if right {
            trigs.rotate_right(1);
        } else {
            trigs.rotate_left(1);
        }
        self.send_pattern(id);
        // Lo elegido en el ROLL gira con sus notas.
        let turn = |s: usize| if s >= len { s } else { (s + if right { 1 } else { len - 1 }) % len };
        self.roll_choose(selected.into_iter().map(turn).collect());
    }

    /// Copiar con el atajo de la plataforma: el pattern bajo el cursor en
    /// PATTERNS; en la pantalla principal, el efecto elegido si se está en
    /// la cadena de FX y, si no, el paso del cursor con sus p-locks, o la
    /// página de pasos entera si lo último que se eligió fue la página.
    fn copy_here(&mut self) -> bool {
        match self.gui.view {
            View::Patterns if self.gui.patterns.typing() => return false,
            View::Patterns => match self.gui.patterns.bank_sel {
                Some(bank) => self.copy_bank(bank),
                None => self.copy_pattern(self.gui.patterns.cursor),
            },
            View::Main if self.gui.scene_focus => self.copy_scene(),
            View::Main if self.gui.area == Area::Knobs && self.fx_page().is_some() => self.copy_fx(),
            View::Main if self.gui.page_focus => self.copy_page(),
            View::Main => self.copy_trig(),
            _ => return false,
        }
        true
    }

    fn paste_here(&mut self) -> bool {
        match self.gui.view {
            View::Patterns if !self.gui.patterns.typing() => self.paste_pattern(self.gui.patterns.cursor),
            View::Main => match self.gui.clip.clone() {
                Some(Clip::Scene(locks, midi)) => self.paste_scene(*locks, midi),
                Some(Clip::Fx(plugin, values)) => self.paste_fx(plugin, values),
                Some(Clip::Page(trigs)) => self.paste_page(&trigs),
                Some(Clip::Trig(trig, midi)) => self.paste_trig(*trig, midi),
                None => {}
            },
            _ => return false,
        }
        true
    }

    /// Copia los p-locks de la pista actual en la scene elegida.
    fn copy_scene(&mut self) {
        let (scene, track) = (self.gui.scene, self.track);
        let locks = self.part().scenes[scene][track];
        let n = locks.iter().filter(|&&v| v != NO_LOCK).count();
        self.gui.clip = Some(Clip::Scene(Box::new(locks), is_midi(track)));
        self.message = format!("{} {} · {} · {n} p-locks", t("tt.scene_copied"), scene + 1, track_label(track));
    }

    /// Pega los p-locks copiados sobre los de la pista actual en la scene
    /// elegida: quedan iguales, los que tenía se pierden. Así pasan de una
    /// pista a otra, o de una scene a otra.
    fn paste_scene(&mut self, locks: Locks, midi: bool) {
        let (part, scene, track) = (self.part_index(), self.gui.scene, self.track);
        if midi != is_midi(track) {
            self.message = t("tt.scene_paste_kind").to_string();
            return;
        }
        self.part_mut(part).scenes[scene][track] = locks;
        self.send(Cmd::SceneLocks { part, scene, track, locks });
        self.gui.scene_sel = None;
        let n = locks.iter().filter(|&&v| v != NO_LOCK).count();
        self.message = format!("{} {} · {} · {n} p-locks", t("tt.scene_pasted"), scene + 1, track_label(track));
    }

    /// Copia el efecto elegido de la cadena: qué plugin es y cómo están sus
    /// perillas en la part (los p-locks y las scenes no viajan).
    fn copy_fx(&mut self) {
        let Some(slot) = self.fx_page().filter(|s| self.fx_chain().contains(s)) else {
            self.message = t("tt.fx_copy_none").to_string();
            return;
        };
        let pt = &self.part().tracks[self.track];
        let (plugin, values) = (pt.fx[slot], std::array::from_fn(|n| pt.params[Param::fx(slot, n) as usize]));
        self.gui.clip = Some(Clip::Fx(plugin, values));
        self.message = format!("{} {} · {}", t("tt.fx_copied"), self.fx_name(plugin), track_label(self.track));
    }

    /// Pega el efecto copiado como uno más en la cadena de la pista actual,
    /// justo después del elegido (al final, si no se está en la página FX):
    /// no pisa ninguno. Si no queda lugar, no pega y lo dice.
    fn paste_fx(&mut self, plugin: u16, values: [u8; FX_PARAMS]) {
        let (name, track) = (self.fx_name(plugin), track_label(self.track));
        let failed = |key: &'static str| t(key).replace("{fx}", &name).replace("{track}", &track).replace("{n}", &FX_SLOTS.to_string());
        if is_midi(self.track) {
            self.message = failed("tt.fx_paste_midi");
            return;
        }
        if self.fx_chain().len() >= FX_SLOTS {
            self.message = failed("tt.fx_full");
            return;
        }
        // Un VST pegado es otro plugin, con el mismo estado: no el mismo sonando en dos cadenas.
        let plugin = self.vst_of(plugin).map_or(plugin, |i| self.vst_clone(i));
        // Después del efecto elegido, si se está en la cadena; si no, al final.
        match self.insert_fx(self.fx_page(), plugin, values) {
            Some(slot) => {
                // Queda a la vista, elegido en la cadena.
                (self.page, self.param, self.gui.area, self.gui.fx_focus) = (2, 0, Area::Knobs, true);
                self.clamp_cursor();
                let n = self.fx_chain().iter().position(|&s| s == slot).unwrap_or(0) + 1;
                self.message = format!("{} {name} · {track} FX {n}", t("tt.fx_pasted"));
            }
            None => self.message = failed("tt.fx_full"),
        }
    }

    fn fx_name(&self, plugin: u16) -> String {
        self.catalog.get(plugin).map_or("—".to_string(), |e| e.name.clone())
    }

    /// Copia el paso del cursor: su trig, con la condición, el microtiming
    /// y todos sus p-locks.
    fn copy_trig(&mut self) {
        let (track, step) = (self.track, self.gui.step);
        let trig = self.trig(track, step);
        let n = trig.locks.iter().filter(|&&v| v != NO_LOCK).count();
        self.gui.clip = Some(Clip::Trig(Box::new(trig), is_midi(track)));
        self.message = format!("{} {} · {} · {n} p-locks", t("tt.trig_copied"), step + 1, track_label(track));
    }

    /// Pega el paso copiado sobre el del cursor: queda igual, lo que tenía
    /// se pierde. Así pasa de un paso a otro, o de una pista a otra.
    fn paste_trig(&mut self, trig: Trig, midi: bool) {
        let (id, track, step) = (self.pattern_index(), self.track, self.gui.step);
        if midi != is_midi(track) {
            self.message = t("tt.trig_paste_kind").to_string();
            return;
        }
        self.pat_mut(id).tracks[track].trigs[step] = trig;
        self.send_pattern(id);
        self.message = format!("{} {} · {}", t("tt.trig_pasted"), step + 1, track_label(track));
    }

    fn copy_page(&mut self) {
        let from = self.gui.page * PAGE;
        self.gui.clip = Some(Clip::Page(self.pat().tracks[self.track].trigs[from..from + PAGE].to_vec()));
        self.message = format!("{} {}", t("tt.page_copied"), self.gui.page + 1);
    }

    fn paste_page(&mut self, clip: &[Trig]) {
        let (id, track, from) = (self.pattern_index(), self.track, self.gui.page * PAGE);
        self.pat_mut(id).tracks[track].trigs[from..from + PAGE].copy_from_slice(clip);
        self.send_pattern(id);
        self.message = format!("{} {}", t("tt.page_pasted"), self.gui.page + 1);
    }

    /// Mute de la pista. En modo solo (alguna pista en solo), sale del solo
    /// y desmutea todo.
    pub(crate) fn toggle_mute(&mut self, track: usize) {
        let before = self.silenced_all();
        if self.solos.iter().any(|&s| s) {
            self.solos = [false; ALL_TRACKS];
            self.mutes = [false; ALL_TRACKS];
        } else {
            self.mutes[track] = !self.mutes[track];
        }
        self.send_silenced(before);
    }

    /// ⌘+mute: la pista entra al grupo de solo (o sale, si ya estaba). Con
    /// alguna en solo suenan sólo las del grupo, aunque tengan su mute.
    pub(crate) fn toggle_solo(&mut self, track: usize) {
        let before = self.silenced_all();
        self.solos[track] = !self.solos[track];
        self.send_silenced(before);
    }

    /// La pista no se oye: por su mute, porque hay otras en solo o, si es
    /// MIDI, porque la salida MIDI de la máquina está cerrada.
    pub(crate) fn silenced(&self, track: usize) -> bool {
        if is_midi(track) && self.midi_off {
            return true;
        }
        if self.solos.iter().any(|&s| s) { !self.solos[track] } else { self.mutes[track] }
    }

    /// Abre o cierra la salida MIDI de la máquina. Cerrada no sale ningún
    /// mensaje: lo que sonaba se corta y las pistas MIDI quedan calladas.
    pub(crate) fn set_midi_off(&mut self, off: bool) {
        if off == self.midi_off {
            return;
        }
        let before = self.silenced_all();
        self.midi_off = off;
        self.send(Cmd::MidiOff { on: off });
        self.send_silenced(before);
    }

    pub(crate) fn silenced_all(&self) -> [bool; ALL_TRACKS] {
        std::array::from_fn(|t| self.silenced(t))
    }

    /// Le avisa al hilo de audio de las pistas que cambiaron desde `before`.
    pub(crate) fn send_silenced(&mut self, before: [bool; ALL_TRACKS]) {
        for (track, was) in before.into_iter().enumerate() {
            let on = self.silenced(track);
            if on != was {
                self.send(Cmd::Mute { track, on });
            }
        }
    }

    /// Parámetros con p-lock en un paso de la pista elegida: etiqueta y valor.
    /// Parámetros con p-lock en el paso, en el orden en que se listan.
    fn lock_params(&self, step: usize) -> Vec<Param> {
        let locks = self.trig(self.track, step).locks;
        ALL_PARAMS.into_iter().filter(|&p| locks[p as usize] != NO_LOCK).collect()
    }

    /// El p-lock elegido, si sigue siendo del paso bajo el cursor y existe.
    fn selected_lock(&self) -> Option<usize> {
        let (track, step, p) = self.gui.lock_sel?;
        (track == self.track && step == self.gui.step && self.trig(track, step).locks[p] != NO_LOCK).then_some(p)
    }

    /// Elige el p-lock anterior o siguiente del paso (o el primero).
    fn move_lock_selection(&mut self, d: i32) {
        let all = self.lock_params(self.gui.step);
        if all.is_empty() {
            return;
        }
        let i = match self.selected_lock().and_then(|p| all.iter().position(|&q| q as usize == p)) {
            Some(i) => (i as i32 + d).clamp(0, all.len() as i32 - 1) as usize,
            None => 0,
        };
        self.gui.lock_sel = Some((self.track, self.gui.step, all[i] as usize));
    }

    /// Borra el p-lock elegido y deja elegido el que sigue. `false` si no
    /// había ninguno elegido.
    fn remove_selected_lock(&mut self) -> bool {
        let Some(p) = self.selected_lock() else { return false };
        let (id, track, step) = (self.pattern_index(), self.track, self.gui.step);
        let before = self.lock_params(step);
        let i = before.iter().position(|&q| q as usize == p).unwrap_or(0);
        self.pat_mut(id).tracks[track].trigs[step].locks[p] = NO_LOCK;
        self.send_trig(id, track, step);
        let after = self.lock_params(step);
        self.gui.lock_sel = after.get(i.min(after.len().saturating_sub(1))).map(|&q| (track, step, q as usize));
        true
    }

    /// Cambia el valor del p-lock elegido. `false` si no había ninguno.
    fn edit_selected_lock(&mut self, delta: i32) -> bool {
        let Some(p) = self.selected_lock() else { return false };
        let (id, track, step) = (self.pattern_index(), self.track, self.gui.step);
        let lock = &mut self.pat_mut(id).tracks[track].trigs[step].locks[p];
        *lock = ALL_PARAMS[p].clamp(*lock as i32 + delta);
        self.send_trig(id, track, step);
        true
    }

    /// Los parámetros con lock de una scene en la pista elegida.
    fn scene_params(&self, scene: usize) -> Vec<Param> {
        let locks = self.part().scenes[scene][self.track];
        ALL_PARAMS.into_iter().filter(|&p| locks[p as usize] != NO_LOCK).collect()
    }

    /// El p-lock de scene elegido, si sigue siendo de la scene y la pista de ahora y existe.
    fn selected_scene_lock(&self) -> Option<usize> {
        let (track, scene, p) = self.gui.scene_sel?;
        (track == self.track && scene == self.gui.scene && self.part().scenes[scene][track][p] != NO_LOCK).then_some(p)
    }

    fn send_scene(&mut self, scene: usize) {
        let (part, track) = (self.part_index(), self.track);
        let locks = self.song.part(part).scenes[scene][track];
        self.send(Cmd::SceneLocks { part, scene, track, locks });
    }

    /// Borra el p-lock de scene elegido y deja elegido el que sigue.
    fn remove_selected_scene_lock(&mut self) -> bool {
        let Some(p) = self.selected_scene_lock() else { return false };
        let (part, track, scene) = (self.part_index(), self.track, self.gui.scene);
        let i = self.scene_params(scene).iter().position(|&q| q as usize == p).unwrap_or(0);
        self.part_mut(part).scenes[scene][track][p] = NO_LOCK;
        self.send_scene(scene);
        let after = self.scene_params(scene);
        self.gui.scene_sel = after.get(i.min(after.len().saturating_sub(1))).map(|&q| (track, scene, q as usize));
        true
    }

    fn edit_selected_scene_lock(&mut self, delta: i32) -> bool {
        let Some(p) = self.selected_scene_lock() else { return false };
        let (part, track, scene) = (self.part_index(), self.track, self.gui.scene);
        let lock = &mut self.part_mut(part).scenes[scene][track][p];
        *lock = ALL_PARAMS[p].clamp(*lock as i32 + delta);
        self.send_scene(scene);
        true
    }

    /// Elige una de las 16 scenes; si se están escribiendo p-locks de scene, siguen en la nueva.
    fn pick_scene(&mut self, scene: usize) {
        self.gui.scene = scene.min(SCENES - 1);
        self.gui.scene_sel = None;
        self.gui.area = Area::Seq;
        if matches!(self.target, Target::Scene(_)) {
            self.target = Target::Scene(self.gui.scene);
        }
    }

    /// Pone el crossfader según la x del ratón sobre su riel.
    fn xfade_to(&mut self, mx: i32, x: i32, w: i32) {
        self.set_xfade(((mx - x) * 127 + w / 2) / w.max(1));
    }

    /// Toma (o suelta) la scene elegida para p-lockear: las perillas escriben ahí.
    fn toggle_scene_hold(&mut self) {
        self.gui.scene_focus = true;
        let scene = self.gui.scene;
        self.target = if self.target == Target::Scene(scene) { Target::Part } else { Target::Scene(scene) };
    }

    fn step_locks(&self, step: usize) -> Vec<(String, String)> {
        self.describe_locks(self.trig(self.track, step).locks)
    }

    /// Nombre y valor de cada parámetro con lock.
    fn describe_locks(&self, locks: Locks) -> Vec<(String, String)> {
        ALL_PARAMS
            .into_iter()
            .filter(|&p| locks[p as usize] != NO_LOCK)
            .map(|p| {
                let name = match p.fx_slot() {
                    Some((slot, _)) => format!("FX{} {}", slot + 1, self.label(p)),
                    None => self.label(p),
                };
                (name, self.fmt_value(p, locks[p as usize]))
            })
            .collect()
    }

    // ---------- slices ----------

    fn slot(&self) -> Option<usize> {
        self.track_slot(self.track)
    }

    fn cur_slices(&self) -> Vec<slices::Slice> {
        self.slot().map_or_else(Vec::new, |s| self.pool[s].slices.clone())
    }

    /// Dobla (o parte al medio) el tempo del sample: el arreglo típico cuando
    /// se adivinó mal. Pasado de rango, da la vuelta.
    /// Cambia el tempo del sample y corre sus slices en proporción: cada
    /// borde sigue en el mismo tiempo musical (contado desde el principio).
    fn retempo_sample(&mut self, slot: usize, bpm: Option<f32>) {
        let from = self.sample_bpm(slot);
        self.set_sample_tempo(slot, bpm);
        let to = self.sample_bpm(slot);
        let old = self.slices(slot).to_vec();
        if (from - to).abs() > 1e-3 && !old.is_empty() {
            let moved = slices::retempo(&old, from, to);
            self.gui.slice = self.gui.slice.min(moved.len().saturating_sub(1));
            // Ya no son una rejilla pareja del sample entero.
            self.gui.grid_n = 0;
            self.set_slices(slot, moved);
        }
    }

    fn scale_tempo(&mut self, factor: f32) {
        let Some(slot) = self.slot() else { return };
        let mut bpm = self.sample_bpm(slot) * factor;
        if bpm > 320.0 {
            bpm /= 8.0;
        } else if bpm < 40.0 {
            bpm *= 8.0;
        }
        self.retempo_sample(slot, Some(bpm));
    }

    fn nudge_tempo(&mut self, delta: f32) {
        if let Some(slot) = self.slot() {
            self.retempo_sample(slot, Some(self.sample_bpm(slot) + delta));
        }
    }

    fn select_slice(&mut self, i: usize) {
        let all = self.cur_slices();
        if let Some(&(a, b, _)) = all.get(i) {
            self.gui.slice = i;
            self.gui.show(a, b);
        }
    }

    /// Pasa al pattern anterior o al siguiente (del que ya está en cola, si
    /// hay uno), sin salirse de los bancos que existen.
    pub(crate) fn step_pattern(&mut self, delta: i32) {
        // El botón de ese lado se enciende un instante (también con { }).
        self.gui.pressed = Some((if delta < 0 { Button::Prev } else { Button::Next }, Instant::now()));
        let queued = self.shared.queued.load(Ordering::Relaxed);
        let from = if queued >= 0 { queued as usize } else { self.pattern_index() };
        // Del primero al último de su banco: nunca pasa a otro.
        let first = from / PATTERNS * PATTERNS;
        let to = (from as i32 + delta).clamp(first as i32, (first + PATTERNS - 1) as i32) as usize;
        if to != from {
            self.select_pattern(to);
        }
    }

    /// Un clic en uno de los 16 patterns de la barra de título: lo elige (o
    /// lo pone en cola); dos seguidos sobre el que suena, RETRIG.
    fn title_pattern(&mut self, n: usize) {
        let current = self.pattern_index();
        let id = current / PATTERNS * PATTERNS + n;
        let now = Instant::now();
        let again = self.gui.title_click.is_some_and(|(when, last)| last == id && now.duration_since(when) < Duration::from_millis(500));
        self.gui.title_click = Some((now, id));
        self.gui.title_down = Some((id, now));
        if id != current {
            self.select_pattern(id);
        } else if again {
            self.gui.title_click = None;
            self.press(Button::Retrig);
        }
    }

    /// Abre (o cierra) la ficha del pattern actual, colgada de su leyenda.
    fn toggle_pattern_cfg(&mut self) {
        self.gui.patterns.rename = None;
        self.gui.pattern_cfg = if self.gui.pattern_cfg.is_some() { None } else { Some(Cfg::Name.row()) };
    }

    /// Una tecla con la ficha abierta: ↑ ↓ eligen la fila y ← → su valor;
    /// también valen las teclas de PATTERNS. Mientras se escribe el nombre,
    /// son todas del nombre.
    fn pattern_cfg_key(&mut self, key: KeyEvent) {
        if self.rename_key(key) {
            return;
        }
        let Some(row) = self.gui.pattern_cfg else { return };
        let id = self.pattern_index();
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::Esc => self.gui.pattern_cfg = None,
            KeyCode::Enter if row != Cfg::Name.row() => self.gui.pattern_cfg = None,
            KeyCode::Enter | KeyCode::Char('r' | 'R') => {
                self.gui.pattern_cfg = Some(Cfg::Name.row());
                self.start_rename(id);
            }
            KeyCode::Up => self.gui.pattern_cfg = Some(row.saturating_sub(1)),
            KeyCode::Down => self.gui.pattern_cfg = Some((row + 1).min(CFG_ROWS - 1)),
            KeyCode::Left => self.cfg_nudge(id, row, -1, shift),
            KeyCode::Right => self.cfg_nudge(id, row, 1, shift),
            KeyCode::Char(c @ '1'..='4') => self.cfg_apply(id, Cfg::Part(c as u8 - b'1'), false),
            KeyCode::Char('9') => self.pattern_speed(id, -1),
            KeyCode::Char('0') => self.pattern_speed(id, 1),
            KeyCode::Char('t' | 'T') => self.toggle_scale_mode(id),
            KeyCode::Char('c' | 'C') => self.cycle_change(id),
            // Con la ficha a la vista se puede ir de pattern en pattern.
            KeyCode::Char('{') => self.step_pattern(-1),
            KeyCode::Char('}') => self.step_pattern(1),
            _ => {}
        }
    }

    /// El ratón con la ficha abierta: los controles, la rueda sobre una fila
    /// y, afuera, un clic la cierra.
    fn pattern_cfg_mouse(&mut self, e: MouseEvent) {
        let hit = self.gui.hits.iter().rev().find(|(r, _)| r.contains(e.x, e.y)).map(|&(_, h)| h);
        let id = self.pattern_index();
        // Cualquier clic que no sea en el nombre lo deja de escribir.
        if e.kind == MouseKind::Down && hit != Some(Hit::Cfg(Cfg::Name)) {
            self.gui.patterns.rename = None;
        }
        match (e.kind, hit) {
            (MouseKind::Down, Some(Hit::Cfg(cfg))) => {
                self.gui.pattern_cfg = Some(cfg.row());
                self.cfg_apply(id, cfg, e.command);
            }
            (MouseKind::Wheel(lines), Some(Hit::Cfg(cfg))) => self.cfg_nudge(id, cfg.row(), if tele_gfx::turn(lines) > 0.0 { 1 } else { -1 }, e.command),
            (MouseKind::Down, Some(Hit::Popup)) => {}
            // El anterior y el siguiente no la cierran; SELECT la cambia por su menú.
            (MouseKind::Down, Some(Hit::Button(b @ (Button::Prev | Button::Next)))) => self.press(b),
            (MouseKind::Down, _) => self.gui.pattern_cfg = None,
            _ => {}
        }
    }

    /// Parte el sample en `n` slices iguales.
    fn set_grid(&mut self, n: usize) {
        let Some(slot) = self.slot() else { return };
        self.gui.grid_n = n;
        let made = slices::grid(n);
        self.message = format!("GRID {n} · {} slices", made.len());
        self.set_slices(slot, made);
        self.gui.slice = 0;
    }

    /// El campo donde se escribe el nombre de la toma, colgado de SAVE TAKE.
    fn draw_take_name(&mut self, c: &mut Canvas) {
        let Some((slot, name, proposed)) = self.gui.take_name.clone() else { return };
        // La toma ya no está (otra pista, se regrabó): se cierra.
        if self.slot() != Some(slot) || !self.pool[slot].fresh.get() {
            self.gui.take_name = None;
            return;
        }
        let r = popup(c, self.gui.take_chip, 380, 84, t("tt.take_title"));
        self.gui.hits.push((r, Hit::Popup));
        let field = Rect { x: r.x + 10, y: r.y + 30, w: r.w - 20, h: 22 };
        skin::screen(c, field);
        skin::round_frame(c, field, 2, tok::focus());
        if proposed {
            c.rect(field.x + 6, field.y + 3, text_w(&name) + 4, field.h - 6, skin::cur());
            text(c, field.x + 8, field.y + 3, &name, tok::lit());
        } else {
            c.text(field.x + 8, field.y + 3, &format!("{name}_"), tok::lit());
        }
        text_r(c, field.x + field.w - 6, field.y + 3, ".wav", glass(0.5));
        text(c, r.x + 10, r.y + r.h - 22, t("tt.take_hint"), col::dim());
    }

    /// El punto de loop a la vista: el del slice elegido (fracción del
    /// slice) o, si el sample no tiene slices, el del sample entero.
    fn loop_now(&self, slot: usize) -> Option<f32> {
        let e = &self.pool[slot];
        if e.slices.is_empty() { e.whole_loop } else { e.slices.get(self.gui.slice).and_then(|s| s.2) }
    }

    /// Lo pone (o lo quita): `all` = el mismo en todos los slices.
    fn set_loop_now(&mut self, slot: usize, all: bool, at: Option<f32>) {
        if self.pool[slot].slices.is_empty() {
            self.set_whole_loop(slot, at);
        } else {
            self.set_slice_loop(slot, (!all).then_some(self.gui.slice), at);
        }
    }

    /// Borra todos los slices del sample (lo que antes hacía CLEAR).
    fn clear_slices(&mut self, slot: usize) {
        self.set_slices(slot, Vec::new());
        self.gui.grid_n = 0;
        self.message = t("tt.grid_cleared").into();
    }

    /// La espera (`QUANT_*`) de la pista a la vista: la de su sample (cuánto
    /// espera un disparo a mano) o, sin sample y en las MIDI, la de grabar.
    fn quant_now(&self) -> u8 {
        self.slot().map_or(self.rec_quant[self.track], |slot| self.pool[slot].quant)
    }

    fn set_quant_now(&mut self, quant: u8) {
        let quant = quant.min(QUANT_COUNT as u8 - 1);
        match self.slot() {
            Some(slot) => self.set_sample_quant(slot, quant),
            None => self.rec_quant[self.track] = quant,
        }
    }

    /// Última opción del menú de entradas: las de la interfaz o, en una
    /// pista MIDI, los dieciséis canales y «todos».
    fn input_last(&self) -> usize {
        if is_midi(self.track) { crate::MIDI_IN_ALL as usize } else { self.input_channels.min(MAX_INPUTS as usize) }
    }

    /// El botón QUANT de una pista sin sample (o MIDI): la espera con que graba.
    fn rec_quant_chip(&mut self, c: &mut Canvas, bx: &mut i32, y: i32, color: u32) {
        let quant = self.rec_quant[self.track];
        let zone = chip(c, bx, y, &format!("U QUANT {}", quant_label(quant)), quant != QUANT_DIRECT, color);
        self.gui.hits.push((zone, Hit::Button(Button::Quant)));
        self.gui.wave_chips[2] = zone;
    }

    /// Abre el menú de un botón de la barra de la onda; si era el que estaba
    /// abierto, lo cierra.
    fn open_wave_menu(&mut self, button: Button) {
        // Las entradas y la espera valen también para una pista sin sample
        // y para las MIDI.
        if matches!(button, Button::Input | Button::Quant) {
            let open = self.gui.wave_menu.take().is_some_and(|m| m.button() == button);
            if !open {
                self.gui.wave_menu = Some(if button == Button::Input { WaveMenu::Input((self.track_inputs(self.track).0 as usize).min(self.input_last())) } else { WaveMenu::Quant(self.quant_now() as usize) });
            }
            return;
        }
        let Some(slot) = self.slot() else { return };
        if self.gui.wave_menu.take().is_some_and(|m| m.button() == button) {
            return;
        }
        self.gui.wave_menu = Some(match button {
            // El cursor, en la rejilla vigente; sin ninguna, en la de 16.
            Button::Grid => WaveMenu::Grid(GRIDS.iter().position(|&g| g == self.gui.grid_n).or(GRIDS.iter().position(|&g| g == 16)).unwrap_or(0)),
            Button::Loop => {
                // El loop es del slice elegido o, sin slices, del sample entero.
                let lap = self.loop_now(slot);
                // El cursor, en el punto vigente; si no es uno del menú, en la mitad.
                let at = (0..LOOP_OPTIONS).find(|&i| match (loop_option(i), lap) {
                    (Some(a), Some(b)) => (a - b).abs() < 1e-3,
                    (a, b) => a.is_none() && b.is_none(),
                });
                WaveMenu::Loop(at.unwrap_or(6))
            }
            _ => WaveMenu::Tempo(BpmField::new(self.sample_bpm(slot) as f64, SAMPLE_BPM, Instant::now())),
        });
    }

    /// Una tecla con un menú de la onda abierto: son todas suyas.
    fn wave_menu_key(&mut self, code: KeyCode) {
        if let Some(WaveMenu::Quant(cursor)) = self.gui.wave_menu {
            let last = QUANT_COUNT - 1;
            let to = match code {
                KeyCode::Esc | KeyCode::Char('u') => None,
                KeyCode::Enter => {
                    self.set_quant_now(cursor as u8);
                    None
                }
                KeyCode::Left => Some(cursor.saturating_sub(1)),
                KeyCode::Right => Some((cursor + 1).min(last)),
                KeyCode::Up if cursor >= QUANT_COLS => Some(cursor - QUANT_COLS),
                KeyCode::Down if cursor + QUANT_COLS <= last => Some(cursor + QUANT_COLS),
                _ => Some(cursor),
            };
            self.gui.wave_menu = to.map(WaveMenu::Quant);
            return;
        }
        if let Some(WaveMenu::Input(cursor)) = self.gui.wave_menu {
            let last = self.input_last();
            self.gui.wave_menu = match code {
                KeyCode::Esc | KeyCode::Char('i') => None,
                KeyCode::Enter => {
                    self.pick_input(cursor);
                    Some(WaveMenu::Input(cursor))
                }
                KeyCode::Char('t') if is_midi(self.track) => {
                    self.toggle_thru();
                    Some(WaveMenu::Input(cursor))
                }
                KeyCode::Left => Some(WaveMenu::Input(cursor.saturating_sub(1))),
                KeyCode::Right => Some(WaveMenu::Input((cursor + 1).min(last))),
                KeyCode::Up => Some(WaveMenu::Input(cursor.saturating_sub(INPUT_COLS))),
                KeyCode::Down => Some(WaveMenu::Input((cursor + INPUT_COLS).min(last))),
                _ => Some(WaveMenu::Input(cursor)),
            };
            return;
        }
        let Some(menu) = self.gui.wave_menu.take() else { return };
        let Some(slot) = self.slot() else { return };
        self.gui.wave_menu = match menu {
            WaveMenu::Grid(cursor) => {
                let last = GRIDS.len() - 1;
                let to = match code {
                    KeyCode::Esc | KeyCode::Char('g') => None,
                    KeyCode::Enter => {
                        self.set_grid(GRIDS[cursor]);
                        None
                    }
                    KeyCode::Backspace | KeyCode::Delete => {
                        self.clear_slices(slot);
                        None
                    }
                    KeyCode::Left => Some(cursor.saturating_sub(1)),
                    KeyCode::Right => Some((cursor + 1).min(last)),
                    KeyCode::Up if cursor >= GRID_COLS => Some(cursor - GRID_COLS),
                    KeyCode::Down if cursor < GRID_COLS => Some((cursor + GRID_COLS).min(last)),
                    _ => Some(cursor),
                };
                to.map(WaveMenu::Grid)
            }
            WaveMenu::Quant(cursor) => Some(WaveMenu::Quant(cursor)),
            WaveMenu::Input(cursor) => Some(WaveMenu::Input(cursor)),
            WaveMenu::Loop(cursor) => {
                let last = LOOP_OPTIONS - 1;
                let to = match code {
                    KeyCode::Esc | KeyCode::Char('o') => None,
                    KeyCode::Enter => {
                        self.set_loop_now(slot, false, loop_option(cursor));
                        None
                    }
                    KeyCode::Left => Some(cursor.saturating_sub(1)),
                    KeyCode::Right => Some((cursor + 1).min(last)),
                    KeyCode::Up if cursor >= LOOP_COLS => Some(cursor - LOOP_COLS),
                    KeyCode::Down if cursor + LOOP_COLS <= last => Some(cursor + LOOP_COLS),
                    _ => Some(cursor),
                };
                to.map(WaveMenu::Loop)
            }
            WaveMenu::Tempo(mut field) => match code {
                KeyCode::Char('b') => None,
                KeyCode::Char('[' | ']') => {
                    self.scale_tempo(if code == KeyCode::Char('[') { 0.5 } else { 2.0 });
                    field.set(self.sample_bpm(slot) as f64);
                    Some(WaveMenu::Tempo(field))
                }
                code => match field.key(code, Instant::now()) {
                    Key::Stay => Some(WaveMenu::Tempo(field)),
                    Key::Cancel => None,
                    Key::Confirm(typed) => {
                        if let Some(bpm) = typed {
                            self.retempo_sample(slot, Some(bpm as f32));
                        }
                        None
                    }
                },
            },
        };
    }

    /// El ratón con un menú de la onda abierto: se queda con todo. Un clic
    /// afuera lo cierra y, si cayó en otro de los botones, abre el suyo.
    fn wave_menu_mouse(&mut self, e: MouseEvent, hit: Option<Hit>) {
        // Las entradas: cada clic prende o apaga una y el menú sigue abierto
        // (se eligen hasta dos); un clic afuera lo cierra y además hace lo
        // suyo (como queda abierto, si no el clic siguiente se perdía).
        if let Some(WaveMenu::Input(cursor)) = self.gui.wave_menu {
            match (e.kind, hit) {
                (MouseKind::Down, Some(Hit::InputPick(i))) => {
                    self.pick_input(i);
                    self.gui.wave_menu = Some(WaveMenu::Input(i));
                }
                (MouseKind::Move, Some(Hit::InputPick(i))) => self.gui.wave_menu = Some(WaveMenu::Input(i)),
                (MouseKind::Down, Some(Hit::InputThru)) => self.toggle_thru(),
                (MouseKind::Down, Some(Hit::Popup)) => {}
                (MouseKind::Down, Some(Hit::Button(Button::Input))) => self.gui.wave_menu = None,
                (MouseKind::Down, _) => {
                    self.gui.wave_menu = None;
                    self.gui_mouse(e);
                }
                _ => self.gui.wave_menu = Some(WaveMenu::Input(cursor)),
            }
            return;
        }
        if let Some(WaveMenu::Quant(cursor)) = self.gui.wave_menu {
            match (e.kind, hit) {
                (MouseKind::Down, Some(Hit::QuantPick(i))) => {
                    self.set_quant_now(i as u8);
                    self.gui.wave_menu = None;
                }
                (MouseKind::Move, Some(Hit::QuantPick(i))) => self.gui.wave_menu = Some(WaveMenu::Quant(i)),
                (MouseKind::Down, Some(Hit::Popup)) => {}
                (MouseKind::Down, Some(Hit::Button(Button::Quant))) => self.gui.wave_menu = None,
                (MouseKind::Down, Some(Hit::Button(other @ (Button::Grid | Button::Loop | Button::Tempo | Button::Input)))) => {
                    self.gui.wave_menu = None;
                    self.open_wave_menu(other);
                }
                (MouseKind::Down, _) => self.gui.wave_menu = None,
                _ => self.gui.wave_menu = Some(WaveMenu::Quant(cursor)),
            }
            return;
        }
        let Some(menu) = self.gui.wave_menu.take() else { return };
        let Some(slot) = self.slot() else { return };
        let inside = matches!(hit, Some(Hit::GridPick(_) | Hit::GridClear | Hit::QuantPick(_) | Hit::LoopPick(_) | Hit::TempoNumber | Hit::TempoButton(_) | Hit::Popup));
        let own = hit == Some(Hit::Button(menu.button()));
        if e.kind == MouseKind::Down && !inside && !(own && matches!(menu, WaveMenu::Tempo(_))) {
            if let Some(Hit::Button(other @ (Button::Grid | Button::Loop | Button::Quant | Button::Tempo | Button::Input))) = hit
                && !own
            {
                self.open_wave_menu(other);
            }
            return;
        }
        self.gui.wave_menu = match (menu, e.kind) {
            (WaveMenu::Grid(cursor), kind) => match (kind, hit) {
                (MouseKind::Down, Some(Hit::GridPick(i))) => {
                    self.set_grid(GRIDS[i]);
                    None
                }
                (MouseKind::Down, Some(Hit::GridClear)) => {
                    self.clear_slices(slot);
                    None
                }
                (MouseKind::Move, Some(Hit::GridPick(i))) => Some(WaveMenu::Grid(i)),
                _ => Some(WaveMenu::Grid(cursor)),
            },
            (WaveMenu::Quant(cursor), _) => Some(WaveMenu::Quant(cursor)),
            (WaveMenu::Input(cursor), _) => Some(WaveMenu::Input(cursor)),
            (WaveMenu::Loop(cursor), kind) => match (kind, hit) {
                (MouseKind::Down, Some(Hit::LoopPick(i))) => {
                    // Con shift, el mismo punto para todos los slices del sample.
                    self.set_loop_now(slot, e.shift, loop_option(i));
                    None
                }
                (MouseKind::Move, Some(Hit::LoopPick(i))) => Some(WaveMenu::Loop(i)),
                _ => Some(WaveMenu::Loop(cursor)),
            },
            (WaveMenu::Tempo(mut field), kind) => {
                let spot = match hit {
                    Some(Hit::TempoNumber) => Some(Spot::Number),
                    _ if own => Some(Spot::Opener),
                    _ => None,
                };
                let now = Instant::now();
                let mut open = true;
                match (kind, spot, hit) {
                    (MouseKind::Wheel(lines), Some(_), _) => {
                        if let Some(bpm) = field.wheel(tele_gfx::turn(lines), e.command, now) {
                            self.retempo_sample(slot, Some(bpm as f32));
                        }
                    }
                    // Un clic suelto en el botón cierra, como abrió; el doble entra a escribir.
                    (MouseKind::Down, Some(spot), _) => open = field.click(spot, now) || spot == Spot::Number,
                    (MouseKind::Down, _, Some(Hit::TempoButton(which))) => {
                        match which {
                            0 => self.scale_tempo(0.5),
                            1 => self.scale_tempo(2.0),
                            _ => self.retempo_sample(slot, None),
                        }
                        field.set(self.sample_bpm(slot) as f64);
                    }
                    _ => {}
                }
                open.then_some(WaveMenu::Tempo(field))
            }
        };
    }

    /// Agrega un borde en `f`: parte el slice que lo contiene, o abre uno
    /// nuevo hasta el siguiente.
    fn add_slice_at(&mut self, f: f32) {
        let Some(slot) = self.slot() else { return };
        let mut all = self.cur_slices();
        if all.len() >= MAX_SLICES {
            self.message = t("tt.max_slices").into();
            return;
        }
        if all.is_empty() {
            all = if f > 0.001 && f < 0.999 { vec![(0.0, f, None), (f, 1.0, None)] } else { vec![(0.0, 1.0, None)] };
        } else if let Some(i) = all.iter().position(|s| f > s.0 && f < s.1) {
            let end = all[i].1;
            all[i].1 = f;
            all.insert(i + 1, (f, end, None));
        } else {
            let end = all.iter().map(|s| s.0).filter(|&a| a > f).fold(1.0, f32::min);
            all.push((f, end, None));
        }
        self.set_slices(slot, all);
        self.gui.slice = self.cur_slices().iter().position(|s| (s.0 - f).abs() < 1e-6).unwrap_or(0);
        self.gui.grid_n = 0;
    }

    fn delete_slice(&mut self) {
        let Some(slot) = self.slot() else { return };
        let mut all = self.cur_slices();
        if self.gui.slice < all.len() {
            all.remove(self.gui.slice);
            self.set_slices(slot, all);
            self.gui.slice = self.gui.slice.saturating_sub(1);
            self.gui.grid_n = 0;
        }
    }

    /// Mueve el inicio o el fin del slice elegido.
    fn nudge_slice(&mut self, end: bool, delta: f32) {
        let Some(slot) = self.slot() else { return };
        let mut all = self.cur_slices();
        let Some(s) = all.get_mut(self.gui.slice) else { return };
        if end {
            s.1 = (s.1 + delta).clamp(s.0 + 1e-5, 1.0);
        } else {
            s.0 = (s.0 + delta).clamp(0.0, s.1 - 1e-5);
        }
        let start = s.0;
        self.set_slices(slot, all);
        self.gui.slice = self.cur_slices().iter().position(|s| (s.0 - start).abs() < 1e-7).unwrap_or(self.gui.slice);
    }

    /// El slice elegido pasa a ser el que dispara la pista (o el paso sostenido).
    fn assign_slice(&mut self) {
        if self.gui.slice < self.cur_slices().len() {
            self.set_absolute(Param::Slic, self.gui.slice as u8 + 1);
            self.gui.last_slic = self.gui.slice as u8 + 1;
        }
    }

    // ---------- ROLL ----------

    /// Parámetro y valores de las filas del ROLL, de arriba hacia abajo.
    fn roll_rows(&self) -> (Param, Vec<u8>) {
        if is_midi(self.track) {
            (Param::Note, (0..=127).rev().collect())
        } else {
            (Param::Slic, (0..=self.cur_slices().len().min(MAX_SLICES) as u8).collect())
        }
    }

    fn roll_value(&self, p: Param, step: usize) -> u8 {
        match self.trig(self.track, step).locks[p as usize] {
            NO_LOCK => self.part().tracks[self.track].params[p as usize],
            v => v,
        }
    }

    /// Pone (o quita) un trig que dispara `value` en el paso.
    fn roll_toggle(&mut self, value: u8, step: usize) {
        let (p, _) = self.roll_rows();
        let (id, track) = (self.pattern_index(), self.track);
        let base = self.part().tracks[track].params[p as usize];
        let trig = self.trig(track, step);
        if trig.on && self.roll_value(p, step) == value {
            self.set_trig(track, step, false);
            return;
        }
        let trig = &mut self.pat_mut(id).tracks[track].trigs[step];
        trig.on = true;
        trig.locks[p as usize] = if value == base { NO_LOCK } else { value };
        self.send_trig(id, track, step);
    }

    fn set_roll_select(&mut self, on: bool) {
        self.gui.roll_select = on;
        self.gui.roll_sel.clear();
        if matches!(self.gui.drag, Some(Drag::RollBox(..) | Drag::RollMove(..))) {
            self.gui.drag = None;
        }
    }

    /// Fila del ROLL de la nota puesta en `step`.
    fn roll_row_of(&self, step: usize) -> Option<usize> {
        if !self.trig(self.track, step).on {
            return None;
        }
        let (p, rows) = self.roll_rows();
        let value = self.roll_value(p, step);
        rows.iter().position(|&v| v == value)
    }

    /// Los pasos elegidos en el ROLL que siguen teniendo una nota.
    fn roll_selected(&self) -> Vec<usize> {
        if self.gui.roll_sel_of != (self.pattern_index(), self.track) {
            return Vec::new();
        }
        self.gui.roll_sel.iter().copied().filter(|&s| self.roll_row_of(s).is_some()).collect()
    }

    fn roll_choose(&mut self, mut steps: Vec<usize>) {
        steps.sort_unstable();
        steps.dedup();
        self.gui.roll_sel = steps;
        self.gui.roll_sel_of = (self.pattern_index(), self.track);
    }

    /// Un clic en el ROLL en modo SELECT: en una nota la elige y la agarra
    /// (con Shift, la suma o la saca); en un lugar vacío empieza un recuadro.
    fn roll_grab(&mut self, x: i32, y: i32, shift: bool) {
        let Some((row, step)) = self.roll_point(x, y) else { return };
        let mut selected = self.roll_selected();
        if self.roll_row_of(step) == Some(row) {
            if shift {
                match selected.iter().position(|&s| s == step) {
                    Some(i) => {
                        selected.remove(i);
                    }
                    None => selected.push(step),
                }
                return self.roll_choose(selected);
            }
            if !selected.contains(&step) {
                self.roll_choose(vec![step]);
            }
            self.gui.drag = Some(Drag::RollMove((row, step), (0, 0), false));
        } else {
            self.gui.roll_sel_before = if shift { selected } else { Vec::new() };
            self.roll_choose(self.gui.roll_sel_before.clone());
            self.gui.drag = Some(Drag::RollBox((row, step), (row, step)));
        }
    }

    /// El recuadro del ROLL va de la celda `a` a la `b`: elige las notas que toca.
    fn roll_box_to(&mut self, a: (usize, usize), b: (usize, usize)) {
        let mut steps = self.gui.roll_sel_before.clone();
        let rows = a.0.min(b.0)..=a.0.max(b.0);
        steps.extend((a.1.min(b.1)..=a.1.max(b.1)).filter(|&s| self.roll_row_of(s).is_some_and(|r| rows.contains(&r))));
        self.roll_choose(steps);
        self.gui.drag = Some(Drag::RollBox(a, b));
    }

    /// Cuánto se puede correr lo elegido (filas, pasos) sin que ninguna nota
    /// se salga: el grupo frena entero en los bordes y no se deforma.
    fn roll_reach(&self, rows: i32, steps: i32) -> (i32, i32) {
        let selected = self.roll_selected();
        let (Some(&first), Some(&last)) = (selected.first(), selected.last()) else { return (0, 0) };
        let at = || selected.iter().filter_map(|&s| self.roll_row_of(s));
        let (top, bottom) = (at().min().unwrap_or(0) as i32, at().max().unwrap_or(0) as i32);
        let count = self.roll_rows().1.len() as i32;
        let end = self.pat().track_len(self.track).max(last + 1).min(STEPS) as i32;
        (rows.clamp(-top, count - 1 - bottom), steps.clamp(-(first as i32), end - 1 - last as i32))
    }

    /// Mueve las notas elegidas, cada una con todos sus p-locks. La que cae
    /// en un paso ocupado por otra la reemplaza (hay un trig por paso).
    fn roll_move(&mut self, rows: i32, steps: i32) {
        let (rows, steps) = self.roll_reach(rows, steps);
        if (rows, steps) == (0, 0) {
            return;
        }
        let (p, values) = self.roll_rows();
        let (id, track) = (self.pattern_index(), self.track);
        let base = self.part().tracks[track].params[p as usize];
        let selected = self.roll_selected();
        let moved: Vec<(usize, Trig)> = selected
            .iter()
            .filter_map(|&s| {
                let mut trig = self.trig(track, s);
                if rows != 0 {
                    let value = values[(self.roll_row_of(s)? as i32 + rows) as usize];
                    trig.locks[p as usize] = if value == base { NO_LOCK } else { value };
                }
                Some(((s as i32 + steps) as usize, trig))
            })
            .collect();
        let trigs = &mut self.pat_mut(id).tracks[track].trigs;
        for &s in &selected {
            trigs[s] = Trig::default();
        }
        for &(s, trig) in &moved {
            trigs[s] = trig;
        }
        self.send_pattern(id);
        self.roll_choose(moved.into_iter().map(|(s, _)| s).collect());
    }

    /// Borra las notas elegidas, con sus p-locks. `false` = no había.
    fn roll_delete(&mut self) -> bool {
        let selected = self.roll_selected();
        if selected.is_empty() {
            return false;
        }
        let (id, track) = (self.pattern_index(), self.track);
        for s in selected {
            self.pat_mut(id).tracks[track].trigs[s] = Trig::default();
        }
        self.send_pattern(id);
        self.gui.roll_sel.clear();
        true
    }

    /// Suelta el arrastre o la selección del ROLL. `false` = no había.
    fn roll_escape(&mut self) -> bool {
        if matches!(self.gui.drag, Some(Drag::RollBox(..) | Drag::RollMove(..))) {
            self.gui.drag = None;
            return true;
        }
        let any = !self.roll_selected().is_empty();
        self.gui.roll_sel.clear();
        any
    }

    /// Hace sonar la fila `value` del ROLL sin tocar la secuencia: en una
    /// pista MIDI la nota sale a su destino hasta que suelten el ratón (con
    /// la velocity y los demás locks del trig, si en esa celda hay uno); en
    /// una de audio se dispara el slice.
    fn roll_listen(&mut self, value: u8, step: usize) {
        if !is_midi(self.track) {
            self.fire_slice(self.track, value);
            return;
        }
        let trig = self.trig(self.track, step);
        let mut locks = if trig.on && self.roll_value(Param::Note, step) == value { trig.locks } else { EMPTY_LOCKS };
        locks[Param::Note as usize] = value;
        self.send(Cmd::Play { track: self.track - TRACKS, on: true, locks });
        self.gui.drag = Some(Drag::Listen(value));
    }

    // ---------- teclado ----------

    /// La zona siguiente de la pantalla principal (shift+tab; el tab solo
    /// va a PATTERNS y vuelve).
    fn next_area(&mut self) {
        let order: &[Area] = match (is_midi(self.track), self.arp_page()) {
            (true, true) => &[Area::Knobs, Area::Arp, Area::Seq],
            (true, false) => &[Area::Knobs, Area::Seq],
            _ => &[Area::Wave, Area::Knobs, Area::Seq],
        };
        let i = order.iter().position(|&a| a == self.gui.area).unwrap_or(0);
        self.gui.area = order[(i + 1) % order.len()];
    }

    fn toggle_keys_mode(&mut self) {
        self.set_keys_mode(!self.gui.keys_mode);
    }

    /// Bloq Mayús. En macOS la ventana avisa cuando cambia su luz: apretada
    /// al prenderse, soltada al apagarse, y el modo teclado la sigue. En el
    /// resto llega la tecla de verdad: cada toque lo prende o lo apaga.
    fn caps_lock(&mut self, kind: KeyEventKind) {
        match kind {
            KeyEventKind::Press if cfg!(target_os = "macos") => self.set_keys_mode(true),
            KeyEventKind::Release if cfg!(target_os = "macos") => self.set_keys_mode(false),
            KeyEventKind::Press => self.toggle_keys_mode(),
            _ => {}
        }
    }

    fn set_keys_mode(&mut self, on: bool) {
        if self.gui.keys_mode == on {
            return;
        }
        self.gui.keys_mode = on;
        self.message = t(if self.gui.keys_mode { "tt.keys_on" } else { "tt.keys_off" }).to_string();
        // Lo que quedaba sonando se corta.
        let held = std::mem::take(&mut self.gui.held_keys);
        for (_, track, _) in held {
            self.play_note(track, None);
        }
    }

    /// Una tecla que toca: los números disparan los slices de una pista de
    /// audio (como un clic en el slice) o tocan notas en una MIDI, de C3 a
    /// E4; en el modo teclado, las letras de abajo siguen con los slices 11
    /// a 20 en audio y son los sostenidos en MIDI. `None`
    /// si la tecla no es de estas.
    fn play_key(&mut self, key: &KeyEvent) -> Option<bool> {
        if key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER | KeyModifiers::ALT) {
            return None;
        }
        let KeyCode::Char(c) = key.code else { return None };
        let c = c.to_ascii_lowercase();
        let midi = is_midi(self.track);
        let (offset, n) = if midi {
            (key_note(c, self.gui.keys_mode)?, 0)
        } else {
            (0, key_slice(c, self.gui.keys_mode)?)
        };
        // Mantenida, no vuelve a disparar.
        if key.kind == KeyEventKind::Repeat {
            return Some(true);
        }
        if !midi {
            let Some(slot) = self.slot() else { return Some(true) };
            if n > self.slices(slot).len() {
                self.message = format!("{} {n}", t("tt.no_slice"));
                return Some(true);
            }
            self.gui.slice = n - 1;
            if matches!(self.target, Target::Step(_)) {
                self.set_absolute(Param::Slic, n as u8);
            }
            self.fire_slice(self.track, n as u8);
            return Some(true);
        }
        let (track, note) = (self.track - TRACKS, KEY_C3 + offset);
        // Con un paso tomado, la nota queda en el paso.
        if matches!(self.target, Target::Step(_)) {
            self.set_absolute(Param::Note, note);
        }
        self.gui.held_keys.retain(|k| k.0 != c);
        self.gui.held_keys.push((c, track, note));
        self.play_note(track, Some(note));
        Some(true)
    }

    /// Soltaron una tecla: si tocaba la nota que suena, se corta o vuelve a
    /// la anterior que sigue apretada en esa pista. En macOS, soltar Bloq
    /// Mayús es que se apagó.
    pub(crate) fn gui_key_release(&mut self, key: KeyEvent) -> bool {
        if key.code == KeyCode::CapsLock {
            self.caps_lock(key.kind);
            return true;
        }
        let KeyCode::Char(c) = key.code else { return false };
        let c = c.to_ascii_lowercase();
        let Some(i) = self.gui.held_keys.iter().position(|k| k.0 == c) else { return false };
        let (_, track, _) = self.gui.held_keys.remove(i);
        let sounding = i == self.gui.held_keys.len();
        if sounding {
            match self.gui.held_keys.iter().rev().find(|k| k.1 == track) {
                Some(&(_, _, back)) => self.play_note(track, Some(back)),
                None => self.play_note(track, None),
            }
        }
        true
    }

    /// Una tecla con la miniatura elegida en el composer: el teclado de tocar
    /// (slices o notas, Bloq Mayús) y `{` `}` para cambiar de pattern, igual
    /// que en la ventana.
    pub(crate) fn gui_tile_key(&mut self, mut key: KeyEvent) -> bool {
        if key.kind == KeyEventKind::Release {
            return self.gui_key_release(key);
        }
        if let KeyCode::Char(c) = key.code
            && c.is_uppercase()
            && !key.modifiers.contains(KeyModifiers::SHIFT)
        {
            key.code = KeyCode::Char(c.to_ascii_lowercase());
        }
        if key.code == KeyCode::CapsLock {
            self.caps_lock(key.kind);
            return true;
        }
        // En la miniatura, 1…8 mutean o desmutean las pistas que muestran
        // sus botones (las de audio o, con MIDI, las MIDI).
        if let KeyCode::Char(n @ '1'..='8') = key.code
            && !key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER | KeyModifiers::ALT)
        {
            if key.kind == KeyEventKind::Press {
                self.toggle_mute(self.tile_base() + (n as usize - '1' as usize));
            }
            return true;
        }
        if let Some(used) = self.play_key(&key) {
            return used;
        }
        if key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::SUPER | KeyModifiers::ALT) {
            return false;
        }
        // Esc suelta A, B, PTN o BANK: las teclas vuelven a ser los trigs.
        if key.code == KeyCode::Esc {
            return self.tile_release();
        }
        match key.code {
            KeyCode::Char('{') => self.step_pattern(-1),
            KeyCode::Char('}') => self.step_pattern(1),
            // Dos filas del teclado son las dieciséis teclas de la miniatura.
            KeyCode::Char(k) => match TILE_KEYS.iter().position(|&t| t == k) {
                Some(i) => self.tile_key_press(i),
                None => return false,
            },
            _ => return false,
        }
        true
    }

    pub(crate) fn open_patterns(&mut self) {
        self.gui.patterns.cursor = self.pattern_index();
        self.gui.view = View::Patterns;
    }

    pub(crate) fn gui_key(&mut self, mut key: KeyEvent) -> bool {
        // Escribiendo el valor de una perilla: todas las teclas son suyas.
        if self.gui.knob_edit.is_some() {
            self.knob_edit_key(key.code);
            return true;
        }
        // Y escribiendo el nombre de una toma.
        if let Some((slot, mut name, mut proposed)) = self.gui.take_name.take() {
            match key.code {
                KeyCode::Esc => {}
                KeyCode::Enter => match self.save_take(slot, &name) {
                    Ok(()) => {}
                    // No se pudo (ya existe, nombre vacío): sigue abierto.
                    Err(why) => {
                        self.message = why;
                        self.gui.take_name = Some((slot, name, proposed));
                    }
                },
                code => {
                    match code {
                        KeyCode::Backspace | KeyCode::Delete if proposed => name.clear(),
                        KeyCode::Backspace => {
                            name.pop();
                        }
                        KeyCode::Char(ch) if ch.is_alphanumeric() || " -_.+()#".contains(ch) => {
                            if proposed {
                                name.clear();
                            }
                            if name.chars().count() < 40 {
                                name.push(ch);
                            }
                        }
                        _ => {
                            self.gui.take_name = Some((slot, name, proposed));
                            return true;
                        }
                    }
                    proposed = false;
                    self.message.clear();
                    self.gui.take_name = Some((slot, name, proposed));
                }
            }
            return true;
        }
        // Una mayúscula sin shift es Bloq Mayús: los atajos son los de siempre.
        if let KeyCode::Char(c) = key.code
            && c.is_uppercase()
            && !key.modifiers.contains(KeyModifiers::SHIFT)
        {
            key.code = KeyCode::Char(c.to_ascii_lowercase());
        }
        if let Some(track) = self.gui.reset_confirm.take() {
            if key.code == KeyCode::Enter {
                self.reset_track(track);
                self.message = format!("{} {}", track_label(track), t("tt.reset_done"));
            }
            return true;
        }
        if let Some(what) = self.gui.clear_confirm.take() {
            if key.code == KeyCode::Enter {
                match what {
                    Clear::Sample(track) => {
                        self.free_sample(track);
                        self.message = format!("{} · {}", track_label(track), t("tt.clear_sample_done"));
                    }
                    Clear::Trigs(track) => {
                        self.clear_trigs(track);
                        self.message = format!("{} · {}", track_label(track), t("tt.clear_trigs_done"));
                    }
                }
            }
            return true;
        }
        if let Some(slot) = self.gui.fx_confirm.take() {
            if key.code == KeyCode::Enter && self.fx_chain().contains(&slot) {
                let name = self.fx_entry(slot).map_or("—".to_string(), |e| e.name.clone());
                self.remove_fx(slot);
                self.message = format!("{} {name} · {}", t("tt.fx_removed"), track_label(self.track));
            }
            return true;
        }
        if !self.gui.pending.is_empty() {
            let pending = std::mem::take(&mut self.gui.pending);
            if key.code == KeyCode::Enter {
                for (path, track) in pending {
                    self.load_into(&path, track);
                }
            }
            return true;
        }
        if tele_ui::command(key.modifiers) {
            return match key.code {
                KeyCode::Char('c' | 'C') => self.copy_here(),
                KeyCode::Char('v' | 'V') => self.paste_here(),
                _ => false,
            };
        }
        if self.gui.pattern_cfg.is_some() {
            self.pattern_cfg_key(key);
            return true;
        }
        match self.gui.view {
            View::Patterns => return self.patterns_key(key),
            View::Browser => return self.browser_key(key),
            View::Ot => return self.ot_key(key),
            View::Main => {}
        }
        if self.gui.wave_menu.is_some() {
            self.wave_menu_key(key.code);
            return true;
        }
        // Escribiendo el nombre de un preset de VST: todas las teclas son suyas.
        if let Some(name) = self.gui.vst_naming.as_mut() {
            match key.code {
                KeyCode::Enter => {
                    let name = self.gui.vst_naming.take().unwrap_or_default();
                    if let Some(i) = self.fx_page().and_then(|s| self.vst_at(s)) {
                        self.vst_save_preset(i, &name);
                    }
                }
                KeyCode::Esc => self.gui.vst_naming = None,
                KeyCode::Backspace => {
                    name.pop();
                }
                KeyCode::Char(ch) if !ch.is_control() && name.chars().count() < 32 => name.push(ch),
                _ => {}
            }
            return true;
        }
        if self.gui.vst_list.take().is_some() {
            return true;
        }
        // Cualquier tecla cierra el menú abierto (esc, sólo eso).
        let fx_menu = self.gui.fx_menu.take().is_some() | self.gui.macro_menu.take().is_some();
        if (self.gui.menu.take().is_some() || fx_menu) && key.code == KeyCode::Esc {
            return true;
        }
        // Bloq Mayús prende y apaga el modo teclado; los números (y, en ese
        // modo, las letras de abajo) tocan slices o notas.
        if key.code == KeyCode::CapsLock {
            self.caps_lock(key.kind);
            return true;
        }
        if let Some(used) = self.play_key(&key) {
            return used;
        }
        // Esc suelta el A o B apretado sin elegir scene.
        if key.code == KeyCode::Esc && self.gui.scene_arm.take().is_some() {
            return true;
        }
        // Con el deslizador de nivel de una pista tocado, borrar lo vuelve a su valor inicial.
        if matches!(key.code, KeyCode::Backspace | KeyCode::Delete)
            && let Some(track) = self.gui.level_focus
        {
            self.set_level(track, level_param(track).info().default as i32);
            return true;
        }
        // Con un p-lock elegido, borrar (cualquiera de las dos teclas) lo quita.
        if matches!(key.code, KeyCode::Backspace | KeyCode::Delete) && (self.remove_selected_lock() || self.remove_selected_scene_lock()) {
            return true;
        }
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        // Y las flechas ↑↓ cambian su valor ahí mismo; esc lo suelta.
        if self.selected_lock().is_some() {
            match key.code {
                KeyCode::Up => return self.edit_selected_lock(if shift { 8 } else { 1 }),
                KeyCode::Down => return self.edit_selected_lock(if shift { -8 } else { -1 }),
                KeyCode::Esc => {
                    self.gui.lock_sel = None;
                    return true;
                }
                _ => {}
            }
        }
        if self.selected_scene_lock().is_some() {
            match key.code {
                KeyCode::Up => return self.edit_selected_scene_lock(if shift { 8 } else { 1 }),
                KeyCode::Down => return self.edit_selected_scene_lock(if shift { -8 } else { -1 }),
                KeyCode::Esc => {
                    self.gui.scene_sel = None;
                    return true;
                }
                _ => {}
            }
        }
        // En el ROLL en modo SELECT, borrar y esc son de las notas elegidas.
        if self.gui.area == Area::Seq && self.gui.tab == Tab::Roll && self.gui.roll_select && !self.gui.tile_focus {
            let used = match key.code {
                KeyCode::Backspace | KeyCode::Delete => self.roll_delete(),
                KeyCode::Esc => self.roll_escape(),
                _ => false,
            };
            if used {
                return true;
            }
        }
        let pages = self.pages().len();
        match key.code {
            KeyCode::Left | KeyCode::Right if shift && self.gui.area == Area::Seq && key.modifiers.contains(KeyModifiers::ALT) => {
                self.rotate_trigs(key.code == KeyCode::Right);
            }
            // Enter dispara el RETRIG, como el botón; con shift, lo de la zona
            // (trig, slice, plugin, paso del arpegio).
            KeyCode::Enter if !shift => self.press(Button::Retrig),
            // Con los botones de pista tocados, ⌫ resetea la elegida (pregunta antes).
            KeyCode::Backspace | KeyCode::Delete if self.gui.tile_focus => self.gui.reset_confirm = Some(self.track),
            // Tab va a PATTERNS (y desde ahí vuelve); las zonas, con shift.
            KeyCode::Tab => self.open_patterns(),
            KeyCode::BackTab => {
                (self.gui.tile_focus, self.gui.level_focus) = (false, None);
                self.next_area();
            }
            KeyCode::PageUp => self.page = (self.page + pages - 1) % pages,
            KeyCode::PageDown => self.page = (self.page + 1) % pages,
            KeyCode::Esc => {
                if self.target == Target::Part {
                    return false;
                }
                self.target = Target::Part;
            }
            KeyCode::Backspace if !matches!(self.gui.area, Area::Knobs | Area::Arp) => self.clear_lock(false),
            KeyCode::Char('l' | 'L') => self.open_browser(),
            KeyCode::Char('{') => self.step_pattern(-1),
            KeyCode::Char('}') => self.step_pattern(1),
            // ← → cambian de pista (las de audio y después las MIDI), en
            // cualquier zona. Con ⌥ hacen lo de la zona: otra perilla, otro
            // paso, otro slice; con shift, lo suyo de siempre.
            KeyCode::Left | KeyCode::Right if !shift && !key.modifiers.contains(KeyModifiers::ALT) => {
                let next = if key.code == KeyCode::Left { self.track.saturating_sub(1) } else { self.track + 1 };
                self.select_track(next.min(ALL_TRACKS - 1));
            }
            _ => {
                let used = match self.gui.area {
                    Area::Seq => self.seq_key(key.code, shift),
                    Area::Wave => self.wave_key(key.code, shift),
                    Area::Knobs => self.knobs_key(key.code, shift),
                    Area::Arp => self.arp_key(key.code, shift),
                };
                if !used && !self.common_key(key.code) {
                    return false;
                }
            }
        }
        self.clamp_cursor();
        true
    }

    fn common_key(&mut self, code: KeyCode) -> bool {
        match code {
            KeyCode::Char('v') => {
                self.gui.tab = match self.gui.tab {
                    Tab::Step => Tab::Roll,
                    Tab::Roll => Tab::All,
                    Tab::All => Tab::Step,
                }
            }
            KeyCode::Char('k') => self.toggle_hold(),
            KeyCode::Char('s' | 'S') => self.toggle_scene_hold(),
            KeyCode::Char('m') => self.toggle_mute(self.track),
            KeyCode::Char(c @ ('n' | 'o' | 'z' | 'x' | 'Z' | 'X' | ',' | '.' | '<' | '>')) => {
                let track = self.track;
                let used = self.key_char(c);
                if let Target::Scene(n) = self.target {
                    self.gui.scene = n;
                }
                // El crossfader no tiene dónde verse: que al menos lo diga.
                if matches!(c, ',' | '.' | '<' | '>') {
                    let part = self.part();
                    self.message = format!("XFADE {} · SCENE A{:02} → B{:02}", self.xfade(), part.scene_a + 1, part.scene_b + 1);
                }
                if self.track != track {
                    if matches!(self.target, Target::Step(_)) {
                        self.target = Target::Part;
                    }
                    if is_midi(self.track) && self.gui.area == Area::Wave {
                        self.gui.area = Area::Seq;
                    }
                    self.move_cursor(self.gui.step);
                }
                return used;
            }
            _ => return false,
        }
        true
    }

    fn seq_key(&mut self, code: KeyCode, shift: bool) -> bool {
        let (track, step) = (self.track, self.gui.step);
        let roll = self.gui.tab == Tab::Roll;
        match code {
            KeyCode::Delete => {
                if matches!(self.target, Target::Step(_) | Target::Scene(_)) {
                    self.clear_lock(true);
                } else {
                    // Borra el paso entero: trig y p-locks.
                    let id = self.pattern_index();
                    self.pat_mut(id).tracks[track].trigs[step] = Trig::default();
                    self.send_trig(id, track, step);
                }
            }
            KeyCode::Enter if roll => self.roll_toggle(self.gui.roll_row, step),
            KeyCode::Enter => self.toggle_trig(track, step),
            KeyCode::Left | KeyCode::Right => {
                let d = if code == KeyCode::Left { -1 } else { 1 };
                if shift {
                    self.set_length(track, self.pat().track_len(track) as i32 + d);
                } else {
                    self.move_cursor((step as i32 + d).max(0) as usize);
                }
            }
            KeyCode::Up | KeyCode::Down => {
                let up = code == KeyCode::Up;
                if shift {
                    self.set_length(track, self.pat().track_len(track) as i32 + if up { 16 } else { -16 });
                } else if roll {
                    let (_, rows) = self.roll_rows();
                    let i = rows.iter().position(|&v| v == self.gui.roll_row).unwrap_or(0);
                    let i = if up { i.saturating_sub(1) } else { (i + 1).min(rows.len() - 1) };
                    self.gui.roll_row = rows[i];
                } else {
                    let next = if up { track.saturating_sub(1) } else { track + 1 };
                    self.select_track(next.min(ALL_TRACKS - 1));
                }
            }
            KeyCode::Char('[') => self.set_page(self.gui.page.saturating_sub(1)),
            KeyCode::Char(']') => self.set_page(self.gui.page + 1),
            KeyCode::Char(')') => self.move_lock_selection(1),
            KeyCode::Char('(') => self.move_lock_selection(-1),
            KeyCode::Char('f') => self.gui.follow = !self.gui.follow,
            KeyCode::Char('r') => self.gui.roll_zoom = if self.gui.roll_zoom >= 8 { 1 } else { self.gui.roll_zoom * 2 },
            KeyCode::Char('e') if roll => self.set_roll_select(!self.gui.roll_select),
            KeyCode::Char('t') => self.toggle_scale_mode(self.pattern_index()),
            KeyCode::Char('D') => self.double_length(),
            _ => return false,
        }
        true
    }

    fn wave_key(&mut self, code: KeyCode, shift: bool) -> bool {
        let count = self.cur_slices().len();
        let px = (self.gui.view_b - self.gui.view_a) / self.gui.wave_rect.w.max(1) as f32;
        match code {
            KeyCode::Left | KeyCode::Right => {
                let d = if code == KeyCode::Left { -1 } else { 1 };
                if shift {
                    self.nudge_slice(false, d as f32 * px);
                } else if count > 0 {
                    self.select_slice((self.gui.slice as i32 + d).clamp(0, count as i32 - 1) as usize);
                }
            }
            KeyCode::Up | KeyCode::Down => {
                let up = code == KeyCode::Up;
                if shift {
                    self.nudge_slice(true, if up { px } else { -px });
                } else {
                    let center = match self.cur_slices().get(self.gui.slice) {
                        Some(&(a, b, _)) => (a + b) / 2.0,
                        None => (self.gui.view_a + self.gui.view_b) / 2.0,
                    };
                    self.gui.zoom(if up { 0.5 } else { 2.0 }, center);
                }
            }
            KeyCode::Enter => self.assign_slice(),
            KeyCode::Delete => self.delete_slice(),
            KeyCode::Char('g') => self.open_wave_menu(Button::Grid),
            KeyCode::Char('o') => self.open_wave_menu(Button::Loop),
            KeyCode::Char('i') => self.open_wave_menu(Button::Input),
            KeyCode::Char('u') => self.open_wave_menu(Button::Quant),
            KeyCode::Char('b') => self.open_wave_menu(Button::Tempo),
            KeyCode::Char('[') => self.scale_tempo(0.5),
            KeyCode::Char(']') => self.scale_tempo(2.0),
            KeyCode::Char('a') => {
                // Parte el slice elegido por la mitad (o crea el primero).
                let mid = self.cur_slices().get(self.gui.slice).map_or(0.0, |&(a, b, _)| (a + b) / 2.0);
                self.add_slice_at(mid);
            }
            _ => return false,
        }
        true
    }

    /// En la página FX, con el foco en el nodo elegido de la cadena (y no en
    /// una perilla).
    fn node_focus(&self) -> bool {
        self.gui.fx_focus && self.fx_page().is_some_and(|slot| self.fx_chain().contains(&slot))
    }

    fn knobs_key(&mut self, code: KeyCode, shift: bool) -> bool {
        let p = self.current_param();
        match code {
            // Con shift, en la página FX: el efecto anterior o siguiente.
            KeyCode::Left | KeyCode::Right if shift && self.fx_page().is_some() => {
                let chain = self.fx_chain();
                let at = chain.iter().position(|&s| s == self.gui.fx_node).unwrap_or(0);
                let next = if code == KeyCode::Left { at.saturating_sub(1) } else { (at + 1).min(chain.len().saturating_sub(1)) };
                if let Some(&slot) = chain.get(next) {
                    self.gui.fx_node = slot;
                    self.param = 0;
                }
                self.gui.fx_focus = true;
            }
            // Con el foco en el nodo, `o` lo apaga o lo prende.
            KeyCode::Char('o') if self.node_focus() => self.switch_fx(self.gui.fx_node),
            // Con el foco en el nodo, ⌫ quita el efecto: pregunta antes.
            KeyCode::Delete | KeyCode::Backspace if !shift && self.node_focus() => self.gui.fx_confirm = Some(self.gui.fx_node),
            // Desde el nodo, la primera flecha baja a la perilla en la que estaba el cursor.
            KeyCode::Left | KeyCode::Right if self.node_focus() => self.gui.fx_focus = false,
            KeyCode::Left => self.param = self.param.saturating_sub(1),
            KeyCode::Right => self.param += 1,
            KeyCode::Up | KeyCode::Down => {
                self.gui.fx_focus = false;
                let step = if shift { 8 } else { 1 };
                self.edit(p, if code == KeyCode::Up { step } else { -step });
            }
            KeyCode::Enter => {
                let info = p.info();
                if let Some(slot) = self.fx_page() {
                    self.cycle_plugin(slot);
                } else if info.max - info.min == 1 {
                    // Una llave (LOOP, LEG, ARP): enter la da vuelta.
                    self.set_absolute(p, if self.target_value(p) > info.min { info.min } else { info.max });
                }
            }
            // Borrar vuelve la perilla a su valor inicial (con shift, en un paso
            // o una scene, quita todos los locks).
            KeyCode::Delete | KeyCode::Backspace if shift && self.target != Target::Part => self.clear_lock(true),
            // Asignando perillas de un VST, quita la elegida.
            KeyCode::Delete | KeyCode::Backspace if self.vst_knob_assigning(p).is_some() => {
                if let (Some(i), Some((_, n))) = (self.vst_knob_assigning(p), p.fx_slot()) {
                    self.vst_drop_knob(i, n);
                }
            }
            KeyCode::Delete | KeyCode::Backspace => self.reset_param(p),
            _ => return false,
        }
        true
    }

    /// Teclas de la secuencia del arpegiador.
    fn arp_key(&mut self, code: KeyCode, shift: bool) -> bool {
        let step = self.gui.arp_step.min(ARP_STEPS - 1);
        let seq = self.part().tracks[self.track];
        let (offset, off) = (seq.arp[step] as i32, seq.arp_off >> step & 1 != 0);
        match code {
            KeyCode::Left | KeyCode::Right if shift => self.rotate_arp(code == KeyCode::Right),
            KeyCode::Left => self.gui.arp_step = step.saturating_sub(1),
            KeyCode::Right => self.gui.arp_step = (step + 1).min(ARP_STEPS - 1),
            KeyCode::Up => self.set_arp_offset(step, offset + if shift { 12 } else { 1 }),
            KeyCode::Down => self.set_arp_offset(step, offset - if shift { 12 } else { 1 }),
            KeyCode::Enter => self.toggle_arp_step(step),
            KeyCode::Delete | KeyCode::Backspace if shift => self.clear_arp(),
            // El paso vuelve a como vino: encendido y sin correr la nota.
            KeyCode::Delete | KeyCode::Backspace => {
                self.set_arp_offset(step, 0);
                if off {
                    self.toggle_arp_step(step);
                }
            }
            _ => return false,
        }
        true
    }

    /// La pista cuya onda dibujada usa el LFO `n` (la `T` que tiene elegida),
    /// si eligió una.
    fn lfo_owner(&self, n: usize) -> Option<usize> {
        let wave = self.target_value(Param::lfo(n, LFO_WAVE));
        wave.checked_sub(LFO_DESIGN).map(|k| k as usize % TRACKS + if is_midi(self.track) { TRACKS } else { 0 })
    }

    /// Dibuja con el ratón la onda de un LFO en su recuadro: cada columna
    /// del trazo le da su valor al paso que le toca (con el corrimiento de
    /// PHS), y entre un punto y el anterior se unen con una recta.
    fn lfo_paint(&mut self, n: usize, e: MouseEvent, from: Option<(i32, i32)>) {
        let b = self.gui.lfo_boxes[n];
        let Some(owner) = self.lfo_owner(n) else { return };
        if b.w <= 1 || b.h <= 2 {
            return;
        }
        let phase = self.target_value(Param::lfo(n, LFO_PHASE));
        let (x0, y0) = from.unwrap_or((e.x, e.y));
        let mid = b.y + b.h / 2;
        let mut set = Vec::new();
        for x in x0.min(e.x)..=x0.max(e.x) {
            let y = if e.x == x0 { e.y } else { y0 + (e.y - y0) * (x - x0) / (e.x - x0) };
            let at = lfo_shift(((x - b.x).clamp(0, b.w - 1)) as f32 / b.w as f32, phase);
            let step = ((at * LFO_STEPS as f32) as usize).min(LFO_STEPS - 1);
            let value = ((mid - y) * 127 / (b.h / 2)).clamp(-127, 127);
            // Cerca del centro, cero.
            set.push((step, if value.abs() < 6 { 0 } else { value as i8 }));
        }
        self.edit_design(owner, |t| {
            for (step, value) in set {
                t.design[step] = value;
            }
        });
        self.gui.drag = Some(Drag::Lfo(n, e.x, e.y));
    }

    /// Dibuja la secuencia del arpegiador con el ratón: el paso bajo el
    /// puntero corre la nota lo que diga la altura (y si estaba apagado, se
    /// enciende). Arrastrando de costado se dibuja de un trazo: los pasos
    /// que quedaron entre el punto anterior (`from`) y éste caen sobre la
    /// línea que los une, aunque el ratón haya pasado de largo.
    fn arp_paint(&mut self, e: MouseEvent, from: Option<(i32, i32)>) {
        let g = self.gui.arp_grid;
        if g.cell <= 0 || g.px <= 0 {
            return;
        }
        let column = |x: i32| (x - g.area.x).div_euclid(g.cell).clamp(0, ARP_STEPS as i32 - 1);
        let (x0, y0) = from.unwrap_or((e.x, e.y));
        let (first, last) = (column(x0), column(e.x));
        for step in first.min(last)..=first.max(last) {
            // El de partida ya se dibujó con el punto anterior.
            if step == first && first != last {
                continue;
            }
            let center = g.area.x + step * g.cell + g.cell / 2;
            let y = if step == last { e.y } else { y0 + (e.y - y0) * (center - x0) / (e.x - x0) };
            let offset = (ARP_VIEW - (y - g.area.y).div_euclid(g.px)).clamp(-ARP_VIEW, ARP_VIEW);
            self.set_arp_offset(step as usize, offset);
            if self.part().tracks[self.track].arp_off >> step & 1 != 0 {
                self.toggle_arp_step(step as usize);
            }
        }
        self.gui.arp_step = last as usize;
        self.gui.drag = Some(Drag::Arp(e.x, e.y));
    }

    // ---------- ratón y archivos ----------

    fn press(&mut self, b: Button) {
        if matches!(b, Button::Retrig | Button::Clear | Button::ClearTrigs | Button::Stop) {
            self.gui.pressed = Some((b, Instant::now()));
        }
        match b {
            Button::Grid | Button::Loop | Button::Quant | Button::Tempo | Button::Input => self.open_wave_menu(b),
            // Los dos preguntan antes (enter confirma).
            Button::Clear => {
                if self.slot().is_some() {
                    self.gui.clear_confirm = Some(Clear::Sample(self.track));
                }
            }
            Button::ClearTrigs => {
                if self.pat().tracks[self.track].trigs.iter().any(|t| *t != Trig::default()) {
                    self.gui.clear_confirm = Some(Clear::Trigs(self.track));
                }
            }
            Button::Follow => self.gui.follow = !self.gui.follow,
            Button::Mode => self.toggle_scale_mode(self.pattern_index()),
            Button::Double => self.double_length(),
            Button::RotLeft => self.rotate_trigs(false),
            Button::RotRight => self.rotate_trigs(true),
            Button::RollDraw => self.set_roll_select(false),
            Button::RollSelect => self.set_roll_select(true),
            Button::Zoom => self.gui.roll_zoom = if self.gui.roll_zoom >= 8 { 1 } else { self.gui.roll_zoom * 2 },
            Button::Patterns => self.open_patterns(),
            Button::Browser => self.open_browser(),
            Button::Prev => self.step_pattern(-1),
            Button::Next => self.step_pattern(1),
            Button::Retrig => self.retrigger(),
            Button::Stop => self.stop_track(self.track),
            Button::Keys => self.toggle_keys_mode(),
            Button::SaveTake => {
                if let Some(slot) = self.slot().filter(|&s| self.pool[s].fresh.get()) {
                    self.gui.take_name = Some((slot, self.take_name_idea(slot), true));
                }
            }
            Button::MidiOut => self.set_midi_off(!self.midi_off),
            Button::Config => self.toggle_pattern_cfg(),
        }
    }

    /// El punto `f` del tramo `a..b` del sample (fracciones), llevado a la
    /// marca más cercana del QUANT del sample: múltiplos de sus N pasos, al
    /// tempo del sample, contados desde `a`. FREE y PLEN lo dejan donde está.
    pub(crate) fn quantized_point(&self, slot: usize, a: f32, b: f32, f: f32) -> f32 {
        let Some(e) = self.pool.get(slot) else { return f };
        let Some(steps) = quant_steps(e.quant) else { return f };
        let seconds = e.sample.len() as f64 / e.sample.sample_rate.max(1.0) as f64;
        // Lo que dura una marca, como fracción del sample.
        let unit = steps as f64 / 4.0 * 60.0 / self.sample_bpm(slot).max(1.0) as f64 / seconds.max(1e-9);
        if unit <= 0.0 || unit >= (b - a) as f64 {
            return a;
        }
        let mut k = ((f - a) as f64 / unit).round().max(0.0);
        // La última marca cae antes del final del tramo.
        while k > 0.0 && a as f64 + k * unit >= b as f64 - 1e-9 {
            k -= 1.0;
        }
        (a as f64 + k * unit) as f32
    }

    /// Clic en la onda: elige un slice y lo hace sonar. Con shift agarra un
    /// borde o el slice entero para moverlo; con el modificador de atajos
    /// (Command / Ctrl) suena desde ahí.
    fn wave_down(&mut self, e: MouseEvent) {
        self.gui.area = Area::Wave;
        let all = self.cur_slices();
        // Los bordes sólo se agarran con shift.
        let grab = if e.shift { self.edge_at(e.x) } else { None };
        let f = self.gui.frac_at(e.x);
        if e.command && e.shift {
            return self.loop_here(e.x);
        }
        if e.command {
            // Con el modificador suena desde donde se clickeó: dentro del slice que
            // lo contiene, o del sample entero si no hay.
            let sel = self.gui.slice;
            let inside = |s: &slices::Slice| f >= s.0 && f < s.1;
            let i = if all.get(sel).is_some_and(inside) { Some(sel) } else { all.iter().position(inside) };
            if let Some(i) = i {
                self.gui.slice = i;
            }
            // El punto se ajusta a la marca del QUANT del sample, contada desde
            // el inicio del slice: así entra a tiempo con lo que ya suena.
            let (a, b) = i.map_or((0.0, 1.0), |i| (all[i].0, all[i].1));
            let f = self.slot().map_or(f, |slot| self.quantized_point(slot, a, b, f));
            self.fire_slice_from(self.track, i.map_or(0, |i| i as u8 + 1), f);
            return;
        }
        match grab {
            Some(d) => {
                if let Drag::SliceStart(i) | Drag::SliceEnd(i) | Drag::SliceEdge(i) | Drag::SliceLoop(i) = d {
                    self.gui.slice = i;
                }
                self.gui.drag = Some(d);
            }
            None => {
                // Dos clics seguidos fuera de todo slice agregan uno ahí.
                let now = std::time::Instant::now();
                let inside_any = all.iter().any(|s| f >= s.0 && f < s.1);
                let twice = !inside_any && self.gui.wave_click.is_some_and(|(x, at)| (x - e.x).abs() <= 4 && now.duration_since(at).as_millis() < 350);
                self.gui.wave_click = (!twice).then_some((e.x, now));
                if twice {
                    return self.add_slice_at(f);
                }
                // Adentro de un slice: lo elige y lo hace sonar; con shift, si
                // arrastran, lo mueve entero (sin sonar). Con varios encimados
                // gana el elegido.
                let inside = |s: &slices::Slice| f >= s.0 && f < s.1;
                let sel = self.gui.slice;
                let i = if all.get(sel).is_some_and(inside) { Some(sel) } else { all.iter().position(inside) };
                if let Some(i) = i {
                    self.gui.slice = i;
                    if e.shift {
                        self.gui.drag = Some(Drag::SliceBody(i, f - all[i].0, e.x));
                        return;
                    }
                    // Con un paso sostenido, el paso pasa a disparar este slice.
                    if matches!(self.target, Target::Step(_)) {
                        self.set_absolute(Param::Slic, i as u8 + 1);
                    }
                    // Suena desde el principio del slice (o desde STRT); si
                    // ya era el que sonaba, el clic lo corta.
                    self.fire_or_stop(i as u8 + 1);
                } else {
                    // Fuera de todo slice (o sin ninguno), el sample entero.
                    self.fire_or_stop(0);
                }
            }
        }
    }

    /// El clic sobre un slice (0 = el sample entero) de la pista elegida: lo
    /// hace sonar, salvo que sea justo el que suena, que entonces se corta.
    /// Con otro sonando, pasa a éste sin detenerse.
    /// Los slices del sample de la pista elegida, de a `n` por página, para
    /// los botones de disparo de una superficie: cuántos hay y la página a
    /// la vista (sin salirse de las que hay).
    pub(crate) fn slice_page(&self, n: usize) -> (usize, usize) {
        let count = if is_midi(self.track) { 0 } else { self.cur_slices().len() };
        (count, self.gui.surface_slices.min(count.saturating_sub(1) / n.max(1)))
    }

    /// Pasa a los `n` slices de al lado en los botones de disparo.
    pub(crate) fn scroll_slices(&mut self, by: i32, n: usize) {
        let (count, page) = self.slice_page(n);
        self.gui.surface_slices = (page as i32 + by).clamp(0, (count.saturating_sub(1) / n.max(1)) as i32) as usize;
    }

    /// La luz de cada botón: encendido donde hay un slice, latiendo el que
    /// suena. Sin slices, el primero es el sample entero.
    pub(crate) fn slice_lights(&self, n: usize) -> Vec<tele_ui::PadLight> {
        let first = self.slice_page(n).1 * n;
        self.slices_lit(first, n)
    }

    /// Las luces de `n` slices de la pista elegida, desde `first`.
    fn slices_lit(&self, first: usize, n: usize) -> Vec<tele_ui::PadLight> {
        use tele_ui::PadLight;
        let count = self.slice_page(n).0;
        let (slices, at) = (self.cur_slices(), self.playing_at(self.track));
        (first..first + n)
            .map(|i| match slices.get(i).filter(|_| count > 0) {
                Some(s) if at.is_some_and(|at| at >= s.0 && at < s.1) => PadLight::Playing,
                Some(_) => PadLight::On,
                None if count == 0 && i == 0 && !is_midi(self.track) && self.slot().is_some() => if at.is_some() { PadLight::Playing } else { PadLight::On },
                None => PadLight::Off,
            })
            .collect()
    }

    /// Con A o B apretado, los botones son las scenes: late la de ese lado y
    /// se encienden las que tienen algo.
    pub(crate) fn scene_lights(&self, side: bool, n: usize) -> Vec<tele_ui::PadLight> {
        use tele_ui::PadLight;
        let now = self.scene_index(side);
        (self.scene_page(n) * n..)
            .take(n)
            .map(|s| match self.part().scenes.get(s) {
                Some(_) if s == now => PadLight::Playing,
                Some(scene) if scene.iter().any(|locks| *locks != EMPTY_LOCKS) => PadLight::On,
                _ => PadLight::Off,
            })
            .collect()
    }

    /// La página de scenes a la vista, sin salirse de las que hay.
    pub(crate) fn scene_page(&self, n: usize) -> usize {
        self.gui.surface_scenes.min((SCENES - 1) / n.max(1))
    }

    /// Las flechas ← →: la página de scenes con A o B apretado, o la de slices.
    pub(crate) fn scroll_triggers(&mut self, by: i32, n: usize) {
        if self.gui.scene_arm.is_some() {
            self.gui.surface_scenes = (self.scene_page(n) as i32 + by).clamp(0, ((SCENES - 1) / n.max(1)) as i32) as usize;
        } else {
            self.scroll_slices(by, n);
        }
    }

    /// Dispara el slice del botón `i` (el sample entero, si no tiene slices).
    pub(crate) fn fire_slice_button(&mut self, i: usize, n: usize) {
        self.fire_slice_at(self.slice_page(n).1 * n + i);
    }

    /// Dispara el slice `slice` (desde 0) de la pista elegida.
    fn fire_slice_at(&mut self, slice: usize) {
        let count = self.slice_page(1).0;
        if is_midi(self.track) || self.slot().is_none() {
            return;
        }
        if slice < count {
            self.fire_slice(self.track, slice as u8 + 1);
        } else if count == 0 && slice == 0 {
            self.fire_slice(self.track, 0);
        }
    }

    /// La página de slices de los pads, sin salirse de las que hay.
    fn pads_page(&self, per: usize) -> usize {
        self.gui.pads_page.min(self.slice_page(1).0.saturating_sub(1) / per)
    }

    /// Los pads como slices: los de la pista elegida, en azul (en verde el que
    /// suena); la última fila, las ocho pistas de audio para pasar de una a
    /// otra: fuerte la elegida, latiendo las que suenan.
    pub(crate) fn slice_pads(&self, cols: usize, rows: usize) -> Vec<tele_ui::SurfacePad> {
        use tele_ui::{PadLight, SurfacePad};
        const BLUE: u8 = 7;
        const GREEN: u8 = 4;
        const WHITE: u8 = 11;
        let per = tele_ui::steps::block_len(cols, rows);
        let mut pads: Vec<SurfacePad> = self
            .slices_lit(self.pads_page(per) * per, per)
            .into_iter()
            .map(|light| if light == PadLight::Playing { SurfacePad { color: GREEN, light: PadLight::On } } else { SurfacePad { color: BLUE, light } })
            .collect();
        pads.extend((0..cols).map(|t| {
            let light = match t {
                _ if t >= TRACKS => PadLight::Off,
                _ if t == self.track => PadLight::On,
                _ if self.playing_at(t).is_some() => PadLight::Playing,
                _ if self.track_slot(t).is_some() => PadLight::Dim,
                _ => PadLight::Off,
            };
            SurfacePad { color: WHITE, light }
        }));
        pads
    }

    pub(crate) fn press_slice_pad(&mut self, col: usize, row: usize, cols: usize, rows: usize) {
        let per = tele_ui::steps::block_len(cols, rows);
        if row + 1 < rows {
            self.fire_slice_at(self.pads_page(per) * per + row * cols + col);
        } else if col < TRACKS {
            self.select_track(col);
            self.gui.pads_page = 0;
        }
    }

    pub(crate) fn scroll_slice_pads(&mut self, by: i32, cols: usize, rows: usize) {
        let per = tele_ui::steps::block_len(cols, rows);
        let last = self.slice_page(1).0.saturating_sub(1) / per;
        self.gui.pads_page = (self.pads_page(per) as i32 + by).clamp(0, last as i32) as usize;
    }

    fn fire_or_stop(&mut self, slice: u8) {
        let track = self.track;
        // El que suena es el slice por donde va la voz, no el que se disparó:
        // con LEN de varios, ya pudo haber pasado a otro.
        let sounding = self.playing_at(track).is_some_and(|at| match self.cur_slices().get((slice as usize).wrapping_sub(1)) {
            Some(s) => at >= s.0 && at < s.1,
            None => self.shared.playing_slice[track].load(Ordering::Relaxed) == 0,
        });
        if sounding {
            self.stop_track(track);
        } else {
            self.fire_slice(track, slice);
        }
    }

    /// Shift+⌘+clic en la onda: el slice de ahí hace loop desde ese punto (en
    /// el cruce por cero más cercano). Sobre su marca de loop, se lo quita.
    fn loop_here(&mut self, x: i32) {
        // Sin slices, el punto de loop es del sample entero.
        if let Some(slot) = self.slot().filter(|&s| self.pool[s].slices.is_empty()) {
            if self.pool[slot].whole_loop.is_some_and(|l| (self.gui.x_of(l) - x).abs() <= 4) {
                return self.set_whole_loop(slot, None);
            }
            let f = self.snap_to_zero(slot, self.gui.frac_at(x));
            return self.set_whole_loop(slot, Some(f));
        }
        let (Some(i), Some(slot)) = (self.slice_under(x), self.slot()) else {
            self.message = t("tt.loop_needs_slices").into();
            return;
        };
        self.gui.slice = i;
        let s = self.cur_slices()[i];
        if slices::loop_start(&s).is_some_and(|l| (self.gui.x_of(l) - x).abs() <= 4) {
            return self.set_slice_loop(slot, Some(i), None);
        }
        let f = self.snap_to_zero(slot, self.gui.frac_at(x));
        let at = ((f - s.0) / (s.1 - s.0).max(1e-9)).clamp(0.0, slices::LOOP_LAST);
        self.set_slice_loop(slot, Some(i), Some(at));
    }

    /// El slice bajo el punto `x` de la onda: con varios encimados, el elegido.
    fn slice_under(&self, x: i32) -> Option<usize> {
        let (all, f) = (self.cur_slices(), self.gui.frac_at(x));
        let inside = |s: &slices::Slice| f >= s.0 && f < s.1;
        if all.get(self.gui.slice).is_some_and(inside) { Some(self.gui.slice) } else { all.iter().position(inside) }
    }

    /// Cuánto se mueve un borde por paso de rueda: 4 píxeles de onda (con
    /// ⌘, 1), como fracción del sample.
    fn wheel_step(&self, fine: bool) -> f32 {
        let per_px = (self.gui.view_b - self.gui.view_a) / self.gui.wave_rect.w.max(1) as f32;
        per_px * if fine { 1.0 } else { 4.0 }
    }

    /// Shift+rueda de costado adentro de un slice: lo corre entero (inicio y
    /// fin), sin cambiarle el largo ni sacarlo del sample.
    fn wheel_slice(&mut self, x: i32, d: i32, fine: bool) {
        let (Some(i), step) = (self.slice_under(x), self.wheel_step(fine)) else { return };
        let all = self.cur_slices();
        let len = all[i].1 - all[i].0;
        let a = (all[i].0 + step * d as f32).clamp(0.0, (1.0 - len).max(0.0));
        self.replace_slice(i, (a, a + len, all[i].2));
    }

    /// Shift+rueda vertical adentro de un slice: lo agranda (`d` > 0) o lo
    /// achica moviendo a la vez el inicio y el fin, cada uno un paso, en
    /// sentidos opuestos (el centro queda). No baja de un píxel de onda ni
    /// sale del sample: el borde que llega al principio o al final se queda
    /// ahí y el otro sigue.
    fn stretch_slice(&mut self, x: i32, d: i32, fine: bool) {
        let (Some(i), step) = (self.slice_under(x), self.wheel_step(fine)) else { return };
        let (a, b, lap) = self.cur_slices()[i];
        let min = self.wheel_step(true);
        let delta = step * d as f32;
        let (mut na, mut nb) = ((a - delta).max(0.0), (b + delta).min(1.0));
        if nb - na < min {
            // Achicado al mínimo: alrededor de su centro.
            let mid = ((a + b) / 2.0).clamp(min / 2.0, 1.0 - min / 2.0);
            (na, nb) = (mid - min / 2.0, mid + min / 2.0);
        }
        self.replace_slice(i, (na, nb, lap));
    }

    /// Cambia el slice `i` (guardado y ordenado) y lo deja elegido.
    fn replace_slice(&mut self, i: usize, s: slices::Slice) {
        let Some(slot) = self.slot() else { return };
        let mut all = self.cur_slices();
        all[i] = s;
        self.set_slices(slot, all);
        self.gui.slice = self.cur_slices().iter().position(|&n| (n.0 - s.0).abs() < 1e-7 && (n.1 - s.1).abs() < 1e-7).unwrap_or(i);
    }

    /// Borde de slice a tiro del punto `x`: el más cercano; si es a la vez
    /// fin de un slice e inicio del siguiente, se mueven juntos.
    fn edge_at(&self, x: i32) -> Option<Drag> {
        let all = self.cur_slices();
        let sel = self.gui.slice;
        let mut best: Option<(i32, Drag)> = None;
        let mut offer = |f: f32, own: bool, d: Drag| {
            // A igual distancia gana el borde del slice elegido.
            let dist = (self.gui.x_of(f) - x).abs() * 2 + if own { 0 } else { 1 };
            if dist <= 11 && best.is_none_or(|b| dist < b.0) {
                best = Some((dist, d));
            }
        };
        for (i, &(a, b, _)) in all.iter().enumerate() {
            let joined = i > 0 && (all[i - 1].1 - a).abs() < 1e-6;
            offer(a, i == sel, if joined { Drag::SliceEdge(i) } else { Drag::SliceStart(i) });
            if !all.get(i + 1).is_some_and(|n| (n.0 - b).abs() < 1e-6) {
                offer(b, i == sel, Drag::SliceEnd(i));
            }
        }
        // Las marcas de loop, después: donde coinciden con un borde gana el borde.
        for (i, s) in all.iter().enumerate() {
            if let Some(l) = slices::loop_start(s) {
                offer(l, i == sel, Drag::SliceLoop(i));
            }
        }
        best.map(|b| b.1)
    }

    /// Dispara a mano el paso `step` de la pista, con todos sus p-locks,
    /// como si pasara la secuencia por él (haya trig o no). En una pista
    /// MIDI la nota suena hasta que suelten el botón.
    fn fire_step(&mut self, track: usize, step: usize) {
        let locks = self.trig(track, step).locks;
        if is_midi(track) {
            self.send(Cmd::Play { track: track - TRACKS, on: true, locks });
            self.gui.drag = Some(Drag::Fire);
        } else {
            self.send(Cmd::Fire { track, locks });
        }
    }

    /// Clic (o arrastre) sobre el teclado: la nota pasa a ser la de la pista
    /// (o la del paso sostenido) y suena hasta que suelten.
    fn piano_press(&mut self, e: MouseEvent) {
        let Some(note) = self.gui.piano.note_at(e.x, e.y) else { return };
        if !is_midi(self.track) || self.gui.drag == Some(Drag::Piano(note)) {
            return;
        }
        self.set_absolute(Param::Note, note);
        self.play_note(self.track - TRACKS, Some(note));
        self.gui.drag = Some(Drag::Piano(note));
    }

    fn drag_slice(&mut self, d: Drag, x: i32, snap: bool) {
        let Some(slot) = self.slot() else { return };
        let mut f = self.gui.frac_at(x);
        // Con shift, un borde cae en el cruce por cero más cercano: así no hace clic.
        if snap && matches!(d, Drag::SliceStart(_) | Drag::SliceEnd(_) | Drag::SliceEdge(_) | Drag::SliceLoop(_)) {
            f = self.snap_to_zero(slot, f);
        }
        let mut all = self.cur_slices();
        match d {
            Drag::SliceStart(i) if i < all.len() => all[i].0 = f.min(all[i].1 - 1e-5).max(0.0),
            Drag::SliceEnd(i) if i < all.len() => all[i].1 = f.max(all[i].0 + 1e-5).min(1.0),
            Drag::SliceEdge(i) if i > 0 && i < all.len() => {
                let f = f.clamp(all[i - 1].0 + 1e-5, all[i].1 - 1e-5);
                all[i - 1].1 = f;
                all[i].0 = f;
            }
            Drag::SliceLoop(i) if i < all.len() => {
                let (a, b, _) = all[i];
                all[i].2 = Some(((f - a) / (b - a).max(1e-9)).clamp(0.0, slices::LOOP_LAST));
            }
            Drag::SliceBody(i, grab, from) if i < all.len() => {
                if from != i32::MIN {
                    // Un clic con el pulso flojo no mueve nada.
                    if (x - from).abs() < 3 {
                        return;
                    }
                    self.gui.drag = Some(Drag::SliceBody(i, grab, i32::MIN));
                }
                let len = all[i].1 - all[i].0;
                let a = (f - grab).clamp(0.0, (1.0 - len).max(0.0));
                all[i] = (a, a + len, all[i].2);
            }
            _ => return,
        }
        self.set_slices_live(slot, all);
    }

    /// La fracción del sample del cruce por cero más cercano a `f`. Busca
    /// hasta 50 ms o 12 píxeles de onda, lo que sea más; si no hay, `f`.
    fn snap_to_zero(&self, slot: usize, f: f32) -> f32 {
        let Some(entry) = self.pool.get(slot) else { return f };
        let s = &entry.sample;
        let n = s.len();
        if n < 2 {
            return f;
        }
        let r = self.gui.wave_rect;
        let per_px = (self.gui.view_b - self.gui.view_a) * n as f32 / r.w.max(1) as f32;
        let reach = ((s.sample_rate * 0.05) as usize).max((per_px * 12.0) as usize);
        let at = (f as f64 * n as f64).round() as usize;
        slices::zero_crossing(s, at, reach).map_or(f, |i| (i as f64 / n as f64) as f32)
    }

    fn roll_cell(&self, x: i32, y: i32) -> Option<(u8, usize)> {
        let g = self.gui.roll;
        if !g.area.contains(x, y) || g.cell <= 0.0 || g.row_h <= 0 {
            return None;
        }
        let (_, rows) = self.roll_rows();
        let row = g.top + ((y - g.area.y) / g.row_h) as usize;
        let step = g.first_step + ((x - g.area.x) as f32 / g.cell) as usize;
        Some((*rows.get(row)?, step.min(STEPS - 1)))
    }

    /// La celda del ROLL (fila y paso) más cercana al puntero, aunque se haya
    /// salido del dibujo.
    fn roll_point(&self, x: i32, y: i32) -> Option<(usize, usize)> {
        let g = self.gui.roll;
        if g.area.w <= 0 || g.area.h <= 0 || g.cell <= 0.0 || g.row_h <= 0 {
            return None;
        }
        let x = x.clamp(g.area.x, g.area.x + g.area.w - 1);
        let y = y.clamp(g.area.y, g.area.y + g.area.h - 1);
        let row = g.top + ((y - g.area.y) / g.row_h) as usize;
        let step = g.first_step + ((x - g.area.x) as f32 / g.cell) as usize;
        Some((row.min(self.roll_rows().1.len() - 1), step.min(STEPS - 1)))
    }

    pub(crate) fn gui_mouse(&mut self, e: MouseEvent) {
        if self.gui.pattern_cfg.is_some() {
            return self.pattern_cfg_mouse(e);
        }
        match self.gui.view {
            View::Patterns => return self.patterns_mouse(e),
            View::Browser => return self.browser_mouse(e),
            View::Ot => return self.ot_mouse(e),
            View::Main => {}
        }
        let hit = self.gui.hits.iter().rev().find(|(r, _)| r.contains(e.x, e.y)).map(|&(_, h)| h);
        // Escribiendo el nombre de una toma, un clic lo cancela (en su campo, no).
        if e.kind == MouseKind::Down && self.gui.take_name.is_some() {
            if hit != Some(Hit::Popup) {
                self.gui.take_name = None;
            }
            if matches!(hit, Some(Hit::Popup | Hit::Button(Button::SaveTake))) {
                return;
            }
        }
        // Escribiendo el valor de una perilla, un clic en otro lado lo confirma.
        if e.kind == MouseKind::Down
            && let Some((i, ..)) = self.gui.knob_edit
            && hit != Some(Hit::KnobValue(i))
        {
            self.apply_knob_edit();
        }
        if self.gui.wave_menu.is_some() {
            return self.wave_menu_mouse(e, hit);
        }
        // El menú de perillas de la miniatura: una fila asigna el parámetro a
        // esa perilla (la que ya lo tiene lo suelta) o lo vuelve a su valor.
        if self.gui.macro_menu.is_some() && e.kind == MouseKind::Move {
            self.gui.macro_hover = match hit {
                Some(Hit::MacroPick(k)) => Some(k),
                _ => None,
            };
            return;
        }
        if let (Some((p, ..)), MouseKind::Down) = (self.gui.macro_menu, e.kind) {
            (self.gui.macro_menu, self.gui.macro_hover) = (None, None);
            match hit {
                Some(Hit::MacroPick(0)) => self.reset_param(p),
                Some(Hit::MacroPick(k)) => {
                    let to = (self.track, p);
                    let held = self.macros()[k - 1] == Some(to);
                    self.assign_macro(k - 1, (!held).then_some(to));
                }
                _ => {}
            }
            return;
        }
        // Con un menú abierto, el clic elige una opción o lo cierra.
        if let (Some(_), MouseKind::Wheel(lines)) = (self.gui.fx_menu, e.kind) {
            // La rueda corre las listas largas (el dibujo la acota).
            self.gui.fx_top = (self.gui.fx_top as i32 - (lines * 3.0).round() as i32).max(0) as usize;
            return;
        }
        if let (Some((slot, x, y)), MouseKind::Down) = (self.gui.fx_menu, e.kind) {
            self.gui.fx_menu = None;
            let plugin = match hit {
                Some(Hit::FxPick(i)) => Some(i as u16),
                Some(Hit::FxVst(i)) => tele_vst::shared::catalog().get(i).cloned().map(|info| self.vst_new(info)),
                Some(Hit::FxGo(level)) => {
                    (self.gui.fx_menu, self.gui.fx_level, self.gui.fx_top) = (Some((slot, x, y)), level, 0);
                    None
                }
                _ => None,
            };
            if let Some(plugin) = plugin {
                match slot {
                    Some(slot) => self.set_fx(slot, plugin),
                    None => {
                        self.add_fx(plugin);
                    }
                }
                self.param = 0;
                // Un VST recién puesto abre su ventana.
                if let Some(i) = self.vst_of(plugin) {
                    self.vst_open(i, false);
                }
            }
            return;
        }
        // Con la lista de presets de un VST abierta, el clic elige uno o la cierra.
        if e.kind == MouseKind::Down && self.gui.vst_list.take().is_some() {
            if let (Some(Hit::VstPresetPick(k)), Some(i)) = (hit, self.fx_page().and_then(|s| self.vst_at(s))) {
                self.vst_load_preset(i, k);
            }
            return;
        }
        // Escribiendo el nombre de un preset, un clic en otro lado lo deja.
        if e.kind == MouseKind::Down && hit != Some(Hit::VstSave) {
            self.gui.vst_naming = None;
        }
        if let (Some((length, track, ..)), MouseKind::Down) = (self.gui.menu, e.kind) {
            match hit {
                Some(Hit::Menu(i)) => self.menu_pick(length, track, i),
                _ => self.gui.menu = None,
            }
            return;
        }
        match (e.kind, hit) {
            (MouseKind::Up, _) => {
                if let Some(Drag::Piano(_) | Drag::Listen(_) | Drag::Fire) = self.gui.drag
                    && is_midi(self.track)
                {
                    self.play_note(self.track - TRACKS, None);
                }
                let moved = self.gui.drag.is_some_and(|d| d.is_slice() && !matches!(d, Drag::SliceBody(_, _, from) if from != i32::MIN));
                if moved && let Some(slot) = self.slot() {
                    // Recién al soltar se ordena y se guarda al lado del audio.
                    let start = self.cur_slices().get(self.gui.slice).map(|s| s.0);
                    let all = self.cur_slices();
                    self.set_slices(slot, all);
                    if let Some(start) = start {
                        self.gui.slice = self.cur_slices().iter().position(|s| (s.0 - start).abs() < 1e-7).unwrap_or(0);
                    }
                }
                match self.gui.drag.take() {
                    // Soltado en otro lugar de la cadena: el efecto va ahí.
                    Some(Drag::FxNode(slot, _, x, _, true)) => {
                        let name = self.fx_entry(slot).map_or("—".to_string(), |e| e.name.clone());
                        let to = fx_drop(self.gui.hits.iter().filter_map(|(r, h)| matches!(h, Hit::FxNode(s) if *s != slot).then_some(r.x + r.w / 2)), x);
                        self.move_fx(slot, to);
                        self.gui.fx_focus = true;
                        self.message = format!("{name} · {} FX {}", track_label(self.track), to + 1);
                    }
                    // Un clic, sin arrastrar, en el que ya estaba elegido: el menú para cambiarlo.
                    Some(Drag::RollMove(_, (rows, steps), true)) => self.roll_move(rows, steps),
                    // Un clic, sin arrastrar, en una de varias elegidas: queda sola.
                    Some(Drag::RollMove((_, step), _, false)) => self.roll_choose(vec![step]),
                    Some(Drag::FxNode(slot, _, _, true, false)) => self.gui.fx_menu = Some((Some(slot), e.x, e.y + 12)),
                    _ => {}
                }
            }
            (MouseKind::Move, _) => match self.gui.drag {
                Some(Drag::Level(track, x, start, w)) => self.set_level(track, start + ((e.x - x) as f32 * 127.0 / w.max(1) as f32).round() as i32),
                Some(Drag::FxNode(slot, from, _, chosen, moved)) => self.gui.drag = Some(Drag::FxNode(slot, from, e.x, chosen, moved || (e.x - from).abs() > 6)),
                Some(Drag::Knob(i, x, y, start)) => {
                    if let Some(&p) = self.visible_params().get(i) {
                        // Las perillas de pocas opciones (MODE, DIR, LOOP...) piden
                        // un buen tramo de arrastre por opción: no se pasan de largo.
                        let info = p.info();
                        let px = if info.max - info.min <= 16 { 24 } else { 1 };
                        let mut value = p.clamp(start + ((e.x - x) - (e.y - y)) / px);
                        // Imán: cerca de un valor con nombre (una fracción del
                        // delay), el arrastre se queda en él.
                        let snaps = p.fx_slot().and_then(|(slot, n)| Some(self.fx_entry(slot)?.snaps(n))).unwrap_or_default();
                        let reach = |s: u8| if s < 28 { 1 } else { 2 };
                        if let Some(&s) = snaps.iter().filter(|&&s| s.abs_diff(value) <= reach(s)).min_by_key(|&&s| s.abs_diff(value)) {
                            value = s;
                        }
                        self.set_absolute(p, value);
                    }
                }
                Some(Drag::Prob(x, y, start)) => {
                    let step = (start + ((e.x - x) - (e.y - y)) / 6).clamp(0, COND_STEPS as i32) as u8;
                    self.set_absolute(Param::Cond, cond_from_percent_step(step));
                }
                Some(Drag::Micro) => self.micro_to(e.x),
                Some(Drag::Pan) => self.pan_to(e.x),
                Some(Drag::Length(track, x, w)) => {
                    // El fin se pega al borde de paso más cercano de la página.
                    let near = (1..=PAGE).min_by_key(|&i| (lane_end(x, w, i) - e.x).abs()).unwrap_or(PAGE);
                    let length = (self.gui.page * PAGE + near) as i32;
                    if length != self.pat().track_len(track) as i32 {
                        self.set_length(track, length);
                    }
                }
                Some(Drag::Paint(track, on, last)) => {
                    if let Some(Hit::Step(t, step)) = hit
                        && t == track
                        && step != last
                    {
                        // Si el ratón saltó pasos entre un evento y otro, también se pintan.
                        let (a, b) = (last.min(step), last.max(step));
                        for s in a..=b {
                            if self.trig(track, s).on != on {
                                self.set_trig(track, s, on);
                            }
                        }
                        self.gui.drag = Some(Drag::Paint(track, on, step));
                        self.move_cursor(step);
                    }
                }
                Some(Drag::Xfade(x, w)) => self.xfade_to(e.x, x, w),
                Some(Drag::Piano(_)) => self.piano_press(e),
                // Arrastrando, suena la fila por la que se pasa.
                Some(Drag::Listen(now)) => {
                    if let Some((value, step)) = self.roll_cell(e.x, e.y)
                        && value != now
                    {
                        self.gui.roll_row = value;
                        self.roll_listen(value, step);
                    }
                }
                Some(Drag::RollBox(from, _)) => {
                    if let Some(to) = self.roll_point(e.x, e.y) {
                        self.roll_box_to(from, to);
                    }
                }
                Some(Drag::RollMove(from, _, moved)) => {
                    if let Some(to) = self.roll_point(e.x, e.y) {
                        let by = self.roll_reach(to.0 as i32 - from.0 as i32, to.1 as i32 - from.1 as i32);
                        self.gui.drag = Some(Drag::RollMove(from, by, moved || to != from));
                    }
                }
                Some(Drag::Arp(x, y)) => self.arp_paint(e, Some((x, y))),
                Some(Drag::Lfo(n, x, y)) => self.lfo_paint(n, e, Some((x, y))),
                Some(d) => self.drag_slice(d, e.x, e.shift),
                // Sólo con shift un borde se marca como agarrable.
                None => self.gui.hover = if hit == Some(Hit::Wave) && e.shift { self.edge_at(e.x) } else { None },
            },
            (MouseKind::Down, Some(hit)) => {
                self.message.clear();
                // El atajo de copiar y pegar va a las scenes si lo último tocado fue su panel.
                // Un clic en cualquier lado deja la pista como estaba.
                self.gui.reset_confirm = None;
                self.gui.clear_confirm = None;
                self.gui.fx_confirm = None;
                match hit {
                    Hit::FxNode(_) | Hit::FxAdd => self.gui.fx_focus = true,
                    Hit::Knob(_) | Hit::KnobValue(_) | Hit::Choice(..) | Hit::Shape(..) => self.gui.fx_focus = false,
                    _ => {}
                }
                self.gui.tile_focus = matches!(hit, Hit::Tile(_) | Hit::Mute(_));
                self.gui.level_focus = if let Hit::Level(track) = hit { Some(track) } else { None };
                self.gui.scene_focus = matches!(
                    hit,
                    Hit::SceneNum(_) | Hit::SceneGroup(_) | Hit::SceneLock(_) | Hit::SceneArm(_) | Hit::SceneHold | Hit::SceneList | Hit::Xfade(..) | Hit::XfadeCurve(_)
                );
                match hit {
                    // El deslizador se agarra donde esté: un clic no hace saltar el nivel.
                    Hit::Level(track) => {
                        let w = self.gui.hits.iter().rev().find(|(_, h)| *h == hit).map_or(100, |(z, _)| z.w - 3);
                        self.gui.drag = Some(Drag::Level(track, e.x, self.level(track) as i32, w));
                        self.show_level(track);
                    }
                    Hit::Mute(track) if e.command => self.toggle_solo(track),
                    Hit::Mute(track) => self.toggle_mute(track),
                    Hit::Tile(track) => {
                        self.select_track(track);
                        // Doble clic en una pista de audio: abre el cargador de samples.
                        let now = std::time::Instant::now();
                        let twice = self.gui.tile_click.is_some_and(|(k, at)| k == track && now.duration_since(at).as_millis() < 400);
                        self.gui.tile_click = (!twice).then_some((track, now));
                        if twice && !is_midi(track) {
                            self.open_browser();
                        }
                    }
                    Hit::PageTab(i) => {
                        self.page = i;
                        self.gui.area = Area::Knobs;
                        self.clamp_cursor();
                    }
                    Hit::SeqTab(tab) => {
                        self.gui.tab = tab;
                        self.gui.area = Area::Seq;
                    }
                    Hit::SeqPage(page) => {
                        self.gui.area = Area::Seq;
                        self.set_page(page);
                    }
                    Hit::Hold => self.toggle_hold(),
                    Hit::Lock(p) => {
                        self.gui.area = Area::Seq;
                        let pick = (self.track, self.gui.step, p);
                        self.gui.lock_sel = (self.gui.lock_sel != Some(pick)).then_some(pick);
                        self.gui.scene_sel = None;
                    }
                    Hit::LockStep(step) => {
                        self.gui.area = Area::Seq;
                        self.move_cursor(step);
                        self.gui.lock_sel = None;
                        self.move_lock_selection(0);
                    }
                    Hit::Button(b) => self.press(b),
                    Hit::TitlePattern(n) => self.title_pattern(n),
                    Hit::Wave => self.wave_down(e),
                    Hit::EmptyWave => self.open_browser(),
                    Hit::Piano => self.piano_press(e),
                    Hit::LockList | Hit::SceneList => self.gui.area = Area::Seq,
                    Hit::SceneNum(n) => {
                        // Con A o B apretado, la scene va a ese extremo. El botón
                        // queda apretado: se puede seguir cambiando de scene.
                        if let Some(side) = self.gui.scene_arm {
                            self.select_scene(side, n);
                        }
                        self.pick_scene(n);
                    }
                    Hit::SceneGroup(n) => self.pick_scene(n),
                    Hit::SceneArm(side) => {
                        self.gui.area = Area::Seq;
                        self.gui.scene_arm = (self.gui.scene_arm != Some(side)).then_some(side);
                    }
                    Hit::SceneHold => self.toggle_scene_hold(),
                    Hit::XfadeCurve(k) => self.set_xfade_curve(k),
                    Hit::Xfade(x, w) => {
                        self.gui.drag = Some(Drag::Xfade(x, w));
                        self.xfade_to(e.x, x, w);
                    }
                    Hit::SceneLock(p) => {
                        self.gui.area = Area::Seq;
                        let pick = (self.track, self.gui.scene, p);
                        self.gui.scene_sel = (self.gui.scene_sel != Some(pick)).then_some(pick);
                        self.gui.lock_sel = None;
                    }
                    Hit::ArpCell(_) => {
                        self.gui.area = Area::Arp;
                        self.arp_paint(e, None);
                    }
                    Hit::LfoList(i) => {
                        self.gui.area = Area::Knobs;
                        self.param = i;
                    }
                    Hit::CondProb => {
                        self.gui.area = Area::Knobs;
                        self.param = 0;
                        let now = std::time::Instant::now();
                        let twice = self.gui.knob_click.is_some_and(|(k, at)| k == 0 && now.duration_since(at).as_millis() < 400);
                        self.gui.knob_click = (!twice).then_some((0, now));
                        if twice {
                            self.reset_param(Param::Cond);
                        } else {
                            let step = cond_percent_step(self.target_value(Param::Cond)) as i32;
                            self.gui.drag = Some(Drag::Prob(e.x, e.y, step));
                        }
                    }
                    Hit::CondEvery(b) => self.cond_pick(Some(b), None),
                    Hit::CondLap(a) => self.cond_pick(None, Some(a)),
                    Hit::MicroBox => {
                        self.gui.area = Area::Knobs;
                        self.param = 1;
                        self.micro_to(e.x);
                        self.gui.drag = Some(Drag::Micro);
                    }
                    Hit::LfoBox(n) => {
                        self.gui.area = Area::Knobs;
                        self.param = lfo_index(n, LFO_WAVE);
                        self.lfo_paint(n, e, None);
                    }
                    Hit::LfoButton(n, kind) => {
                        self.gui.area = Area::Knobs;
                        self.param = lfo_index(n, LFO_WAVE);
                        if let Some(owner) = self.lfo_owner(n) {
                            self.edit_design(owner, |t| match kind {
                                0 => t.design_interp = if t.design_interp != 0 { 0 } else { u16::MAX },
                                _ => (t.design, t.design_interp) = ([0; LFO_STEPS], 0),
                            });
                        }
                    }
                    Hit::ArpOn(step) => {
                        self.gui.area = Area::Arp;
                        self.gui.arp_step = step;
                        self.toggle_arp_step(step);
                    }
                    Hit::ArpButton(b) => {
                        self.gui.area = Area::Arp;
                        match b {
                            0 => self.rotate_arp(false),
                            1 => self.rotate_arp(true),
                            _ => self.clear_arp(),
                        }
                    }
                    Hit::Minimap => {
                        self.gui.area = Area::Wave;
                        self.gui.drag = Some(Drag::Pan);
                        self.pan_to(e.x);
                    }
                    Hit::Knob(i) | Hit::KnobValue(i) => {
                        self.gui.area = Area::Knobs;
                        self.param = i;
                        // Doble clic: en la perilla abre el menú que la asigna
                        // a una perilla de la miniatura (o, con un paso o una
                        // scene tomados, quita el lock); en la cifra, deja
                        // escribir el valor.
                        let now = std::time::Instant::now();
                        let twice = self.gui.knob_click.is_some_and(|(k, at)| k == i && now.duration_since(at).as_millis() < 400);
                        self.gui.knob_click = (!twice).then_some((i, now));
                        if let Some(&p) = self.visible_params().get(i)
                            && twice
                        {
                            if matches!(hit, Hit::KnobValue(_)) {
                                self.gui.drag = None;
                                self.gui.knob_edit = Some((i, p, Field::default()));
                            } else if self.target != Target::Part {
                                self.reset_param(p);
                            } else {
                                self.gui.drag = None;
                                (self.gui.macro_menu, self.gui.macro_hover) = (Some((p, e.x, e.y + 12)), None);
                            }
                        } else if let Some(&p) = self.visible_params().get(i) {
                            self.gui.drag = Some(Drag::Knob(i, e.x, e.y, self.target_value(p) as i32));
                        }
                    }
                    Hit::Choice(i, value) => {
                        self.gui.area = Area::Knobs;
                        self.param = i;
                        if let Some(&p) = self.visible_params().get(i) {
                            self.set_absolute(p, value);
                        }
                    }
                    Hit::FxNode(slot) => {
                        self.gui.area = Area::Knobs;
                        // Al soltar se sabe qué fue: un clic (en el ya elegido
                        // abre su menú) o un arrastre a otro lugar de la cadena.
                        let chosen = self.gui.fx_node == slot;
                        if !chosen {
                            self.gui.fx_node = slot;
                            self.param = 0;
                        }
                        self.gui.drag = Some(Drag::FxNode(slot, e.x, e.x, chosen, false));
                    }
                    Hit::FxAdd => {
                        self.gui.area = Area::Knobs;
                        self.gui.fx_menu = Some((None, e.x, e.y + 12));
                    }
                    Hit::FxRemove(slot) => {
                        self.gui.area = Area::Knobs;
                        self.remove_fx(slot);
                    }
                    Hit::FxSwitch(slot) => {
                        self.gui.area = Area::Knobs;
                        self.switch_fx(slot);
                    }
                    Hit::FxPick(_) | Hit::MacroPick(_) | Hit::FxGo(_) | Hit::FxVst(_) | Hit::VstPresetPick(_) => {}
                    Hit::VstOpen | Hit::VstAssign => {
                        if let Some(i) = self.fx_page().and_then(|s| self.vst_at(s)) {
                            self.vst_open(i, hit == Hit::VstAssign);
                        }
                    }
                    // SAVE pide el nombre; otro clic (o enter) guarda.
                    Hit::VstSave => match (self.gui.vst_naming.take(), self.fx_page().and_then(|s| self.vst_at(s))) {
                        (Some(name), Some(i)) => self.vst_save_preset(i, &name),
                        _ => self.gui.vst_naming = Some(String::new()),
                    },
                    Hit::VstPreset => {
                        if let Some(i) = self.fx_page().and_then(|s| self.vst_at(s)) {
                            self.gui.vst_list = Some((self.vst_presets(i), Rect::default()));
                        }
                    }
                    Hit::Shape(i, shape) => {
                        self.gui.area = Area::Knobs;
                        self.param = i;
                        if let Some(sp) = self.visible_params().get(i).and_then(|&p| shape_of(p)) {
                            self.set_absolute(sp, shape);
                        }
                    }
                    Hit::Len(track) | Hit::Spd(track) => {
                        self.select_track(track);
                        self.gui.area = Area::Seq;
                        // Abre el menú colgado del botón.
                        if let Some(&(zone, _)) = self.gui.hits.iter().rev().find(|(_, h)| *h == hit) {
                            self.gui.menu = Some((matches!(hit, Hit::Len(_)), track, zone.x + zone.w, zone.y + zone.h + 2));
                        }
                    }
                    // Los de un menú abierto se atienden antes de llegar acá.
                    Hit::Menu(_) | Hit::GridPick(_) | Hit::GridClear | Hit::LoopPick(_) | Hit::QuantPick(_) | Hit::InputPick(_) | Hit::InputThru | Hit::Cfg(_) | Hit::TempoNumber | Hit::TempoButton(_) | Hit::Popup => {}
                    // Con el modificador no cambia nada: hace sonar la fila.
                    Hit::Roll if e.command => {
                        self.gui.area = Area::Seq;
                        if let Some((value, step)) = self.roll_cell(e.x, e.y) {
                            self.gui.roll_row = value;
                            self.roll_listen(value, step);
                        }
                    }
                    Hit::Roll if self.gui.roll_select => {
                        self.gui.area = Area::Seq;
                        if let Some((value, step)) = self.roll_cell(e.x, e.y) {
                            self.gui.roll_row = value;
                            self.move_cursor(step);
                            self.roll_grab(e.x, e.y, e.shift);
                        }
                    }
                    Hit::Roll => {
                        self.gui.area = Area::Seq;
                        if let Some((value, step)) = self.roll_cell(e.x, e.y) {
                            self.gui.roll_row = value;
                            self.roll_toggle(value, step);
                            self.move_cursor(step);
                        }
                    }
                    Hit::End(track, x, w) => {
                        self.select_track(track);
                        self.gui.drag = Some(Drag::Length(track, x, w));
                    }
                    Hit::Step(track, step) => {
                        // Un clic pone o quita el trig; con el modificador sólo
                        // elige el paso (para verlo o ponerle locks).
                        self.select_track(track);
                        self.gui.area = Area::Seq;
                        if e.alt {
                            // Con ⌥ suena el paso como está, sin tocarlo.
                            self.fire_step(track, step);
                        } else if !e.command {
                            // Arrastrar sigue poniendo (o quitando) lo mismo en cada paso que cruza.
                            let on = !self.trig(track, step).on;
                            self.set_trig(track, step, on);
                            self.gui.drag = Some(Drag::Paint(track, on, step));
                        }
                        self.move_cursor(step);
                    }
                }
            }
            // Shift y la rueda de costado adentro de un slice: lo corre entero.
            (MouseKind::HWheel(lines), Some(Hit::Wave)) if e.shift => {
                if self.slice_under(e.x).is_some() {
                    self.wheel_slice(e.x, if lines > 0.0 { 1 } else { -1 }, e.command);
                }
            }
            (MouseKind::Wheel(lines), Some(hit)) => {
                // Un valor sube con el gesto hacia arriba, como al arrastrarlo.
                let d = if tele_gfx::turn(lines) > 0.0 { 1 } else { -1 };
                // Lo que se desplaza (listas, zoom) va con la rueda tal cual.
                let by = if lines > 0.0 { 1 } else { -1 };
                match hit {
                    // Una lista se desplaza sin elegir nada: ni cambia el valor
                    // ni mueve el cursor (y va como cualquier lista).
                    Hit::LfoList(i) => self.lfo_scroll(i, by),
                    // En toda la caja de una pista, no sólo sobre el deslizador.
                    // El volumen va de a 3 (con el modificador, de a 1: fino).
                    Hit::Level(track) => self.set_level(track, self.level(track) as i32 + d * if e.command { 1 } else { LEVEL_WHEEL }),
                    Hit::Tile(track) | Hit::Mute(track) if (self.gui.rail_y.0..self.gui.rail_y.1).contains(&e.y) => {
                        self.set_level(track, self.level(track) as i32 + d * if e.command { 1 } else { LEVEL_WHEEL })
                    }
                    Hit::CondProb => {
                        self.param = 0;
                        let step = (cond_percent_step(self.target_value(Param::Cond)) as i32 + d).clamp(0, COND_STEPS as i32) as u8;
                        self.set_absolute(Param::Cond, cond_from_percent_step(step));
                    }
                    Hit::MicroBox => {
                        self.param = 1;
                        self.edit(Param::Micr, d);
                    }
                    Hit::Choice(i, _) if self.is_lfo_list(i) => self.lfo_scroll(i, d),
                    Hit::Knob(i) | Hit::KnobValue(i) => {
                        (self.param, self.gui.fx_focus) = (i, false);
                        if let Some(&p) = self.visible_params().get(i) {
                            self.edit(p, d);
                        }
                    }
                    Hit::ArpCell(step) | Hit::ArpOn(step) => {
                        self.gui.arp_step = step;
                        let offset = self.part().tracks[self.track].arp[step] as i32;
                        self.set_arp_offset(step, offset + d);
                    }
                    Hit::Xfade(..) => {
                        let step = self.gui.xfade_wheel.step(lines, e.command, Instant::now());
                        self.set_xfade(self.xfade() as i32 - step);
                    }
                    Hit::SceneList | Hit::SceneGroup(_) | Hit::SceneNum(_) | Hit::SceneLock(_) if !(e.command && matches!(hit, Hit::SceneLock(_))) => {
                        self.gui.scene_view.2 = (self.gui.scene_view.2 - by * 20).clamp(0, self.gui.scene_max);
                    }
                    Hit::SceneLock(p) => {
                        self.gui.area = Area::Seq;
                        self.gui.scene_sel = Some((self.track, self.gui.scene, p));
                        self.edit_selected_scene_lock(d);
                    }
                    // La rueda recorre la lista de p-locks…
                    Hit::LockList | Hit::LockStep(_) => self.gui.lock_view.2 = (self.gui.lock_view.2 - by * 20).clamp(0, self.gui.lock_max),
                    Hit::Lock(_) if !e.command => self.gui.lock_view.2 = (self.gui.lock_view.2 - by * 20).clamp(0, self.gui.lock_max),
                    // …y con ⌘ sobre un p-lock cambia su valor.
                    Hit::Lock(p) => {
                        // La rueda sobre un p-lock lo elige y cambia su valor.
                        self.gui.area = Area::Seq;
                        self.gui.lock_sel = Some((self.track, self.gui.step, p));
                        self.edit_selected_lock(d);
                    }
                    // Shift y la rueda vertical adentro de un slice: su largo.
                    // Los dedos para arriba lo agrandan.
                    Hit::Wave if e.shift && self.slice_under(e.x).is_some() => self.stretch_slice(e.x, d, e.command),
                    Hit::Wave | Hit::Minimap => {
                        let f = self.gui.frac_at(e.x);
                        self.gui.zoom(if by > 0 { 0.8 } else { 1.25 }, f);
                    }
                    Hit::Button(Button::Tempo) => self.nudge_tempo(d as f32 * if e.command { 0.1 } else { 1.0 }),
                    Hit::Len(track) => self.set_length(track, self.pat().track_len(track) as i32 + d),
                    Hit::Spd(track) => self.set_speed(track, d),
                    Hit::Roll => {
                        let (_, rows) = self.roll_rows();
                        self.gui.roll_top = (self.gui.roll_top as i32 - by * 2).clamp(0, rows.len() as i32 - 1) as usize;
                        // El cursor acompaña a lo que se ve.
                        self.gui.roll_row = rows[self.gui.roll_top.min(rows.len() - 1)];
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// El trackpad sobre una perilla de la ventana: la mueve lo mismo que
    /// arrastrarla (un paso por píxel; las de pocas opciones, uno cada 24).
    /// Lo que no llega a un paso queda para el próximo.
    pub(crate) fn gui_scroll(&mut self, x: i32, y: i32, px: f32) -> bool {
        if self.gui.view == View::Ot && px.abs() >= 1.0 {
            self.ot_scroll(-(px / 20.0).round().clamp(-8.0, 8.0) as i32);
            return true;
        }
        if self.gui.view != View::Main || self.gui.drag.is_some() {
            return false;
        }
        let hit = self.gui.hits.iter().rev().find(|(r, _)| r.contains(x, y)).map(|&(_, h)| h);
        let Some(Hit::Knob(i) | Hit::KnobValue(i)) = hit else { return false };
        let Some(&p) = self.visible_params().get(i) else { return false };
        let info = p.info();
        let per = if info.max - info.min <= 16 { 24.0 } else { 1.0 };
        let key = MACROS + i;
        let pending = match self.gui.knob_scroll {
            Some((of, pending)) if of == key && pending * px >= 0.0 => pending,
            _ => 0.0,
        } + px / per;
        let whole = pending.trunc();
        self.gui.knob_scroll = Some((key, pending - whole));
        if whole != 0.0 {
            (self.param, self.gui.fx_focus) = (i, false);
            self.edit(p, whole as i32);
        }
        true
    }

    /// Clic en los botones de la barra de título (valen en todas las vistas).
    pub(crate) fn gui_title_hit(&mut self, e: MouseEvent) -> bool {
        if e.kind != MouseKind::Down {
            return false;
        }
        let hit = self.gui.hits.iter().rev().find(|(r, _)| r.contains(e.x, e.y)).map(|&(_, h)| h);
        match hit {
            Some(Hit::Button(Button::Patterns)) if self.gui.view == View::Patterns => self.gui.view = View::Main,
            Some(Hit::Button(Button::Browser)) if self.gui.view == View::Browser => self.gui.view = View::Main,
            Some(Hit::Button(b @ (Button::Patterns | Button::Browser | Button::Prev | Button::Next | Button::Config))) => self.press(b),
            Some(Hit::TitlePattern(n)) => self.title_pattern(n),
            _ => return false,
        }
        true
    }

    /// Centra la vista de la onda en el punto `x` de la tira de arriba.
    fn pan_to(&mut self, x: i32) {
        let r = self.gui.wave_rect;
        let f = ((x - r.x) as f32 / r.w.max(1) as f32).clamp(0.0, 1.0);
        let span = self.gui.view_b - self.gui.view_a;
        self.gui.set_view(f - span / 2.0, span);
    }

    /// Carga un archivo en una pista y avisa.
    pub(crate) fn load_into(&mut self, path: &Path, track: usize) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match self.load_wav(path) {
            Ok(slot) => {
                self.assign(track, slot);
                let n = self.pool[slot].slices.len();
                self.message = if n > 0 {
                    format!("{name} → {} · {n} slices", track_label(track))
                } else {
                    format!("{name} → {}", track_label(track))
                };
            }
            Err(e) => self.message = e,
        }
    }

    /// Un archivo soltado sobre la ventana: va a la pista elegida. Si llegan
    /// varios seguidos, los siguientes van a las pistas que siguen; los que
    /// pisarían una pista cargada esperan confirmación.
    pub(crate) fn gui_drop(&mut self, path: &Path) {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if !tele_dsp::Sample::is_audio(path) {
            self.message = format!("{name}: {}", t("tt.only_wav"));
            return;
        }
        let now = Instant::now();
        let burst = self.gui.last_drop.filter(|(when, _)| now.duration_since(*when) < Duration::from_secs(1));
        let track = match burst {
            Some((_, last)) if last + 1 < TRACKS => last + 1,
            Some(_) => {
                self.message = format!("{name}: {}", t("tt.no_empty"));
                return;
            }
            None if is_midi(self.track) => {
                self.message = t("tt.audio_only").into();
                return;
            }
            None => self.track,
        };
        self.gui.last_drop = Some((now, track));
        if burst.is_some() && self.track_sample(track).is_some() {
            self.gui.pending.push((path.to_path_buf(), track));
            return;
        }
        self.load_into(path, track);
    }

    // ---------- dibujo ----------

    pub(crate) fn draw_gui(&mut self, c: &mut Canvas, top: i32, host: &HostView) {
        let (w, h) = (c.w as i32, c.h as i32);
        c.rect(0, top, w, h - top, col::bg());
        self.gui.hits.clear();
        self.draw_title(c, top, w);
        match self.gui.view {
            View::Patterns => self.draw_patterns(c, top + 29, host),
            View::Browser => self.draw_browser(c, top + 29),
            View::Ot => self.draw_ot(c, top + 29),
            View::Main => self.draw_main(c, top, host),
        }
        self.draw_pattern_cfg(c);
        skin::footer(c, Rect { x: 4, y: h - 19, w: w - 8, h: 17 });
        self.draw_pattern_progress(c, 0, h - 20 - PROGRESS_H, w, host);
        if let Some(track) = self.gui.reset_confirm {
            let what = t(if is_midi(track) { "tt.reset_midi" } else { "tt.reset_audio" });
            text(c, 12, h - 18, &format!("{} {}{what} · {}", t("tt.reset_q"), track_label(track), t("tt.reset_keys")), hue::sun());
        } else if let Some(what) = self.gui.clear_confirm {
            let (track, ask) = match what {
                Clear::Sample(track) => (track, t("tt.clear_sample_q")),
                Clear::Trigs(track) => (track, t("tt.clear_trigs_q")),
            };
            text(c, 12, h - 18, &format!("{} {}{ask} · {}", t("tt.reset_q"), track_label(track), t("tt.reset_keys")), hue::sun());
        } else if let Some(slot) = self.gui.fx_confirm {
            let n = self.fx_chain().iter().position(|&s| s == slot).unwrap_or(0) + 1;
            let name = self.fx_entry(slot).map_or("—".to_string(), |e| e.name.clone());
            let ask = t("tt.fx_remove_q").replace("{fx}", &format!("FX {n} · {name}")).replace("{track}", &track_label(self.track));
            text(c, 12, h - 18, &ask, hue::sun());
        } else if !self.gui.pending.is_empty() {
            let tracks: Vec<String> = self.gui.pending.iter().map(|p| track_label(p.1)).collect();
            text(c, 12, h - 18, &format!("{} {} · {}", t("tt.confirm_replace"), tracks.join(", "), t("tt.confirm_keys")), hue::sun());
        } else if self.message.is_empty() {
            let hint = match (self.gui.view, self.gui.area, self.gui.tab) {
                (View::Patterns, ..) => t("tt.hint.patterns"),
                (View::Browser, ..) => t("tt.hint.browser"),
                (View::Ot, ..) => t("tt.hint.ot"),
                (_, Area::Wave, _) => t("tt.hint.wave"),
                (_, Area::Knobs, _) => t("tt.hint.knobs"),
                (_, Area::Arp, _) => t("tt.hint.arp"),
                (_, Area::Seq, Tab::Roll) if self.gui.roll_select => t("tt.hint.roll_select"),
                (_, Area::Seq, Tab::Roll) => t("tt.hint.roll"),
                (_, Area::Seq, _) => t("tt.hint.seq"),
            };
            text(c, 12, h - 18, &hint.replace("{cmd}", tele_ui::COMMAND_LABEL), tok::label_dim());
        } else {
            text(c, 12, h - 18, &self.message, tok::label());
        }
    }

    /// Escribe en la perilla `i` lo tipeado: el valor más parecido.
    fn apply_knob_edit(&mut self) {
        let Some((i, p, field)) = self.gui.knob_edit.take() else { return };
        // Sin escribir nada queda como estaba.
        if self.visible_params().get(i) != Some(&p) || field.untouched() {
            return;
        }
        let typed = field.text().to_string();
        let info = p.info();
        if let Some(v) = closest_value(&typed, (info.min..=info.max).map(|v| (v, self.fmt_value(p, v)))) {
            self.set_absolute(p, v);
        } else {
            self.message = format!("{}: {typed}?", self.label(p));
        }
    }

    /// Una tecla mientras se escribe el valor de una perilla.
    fn knob_edit_key(&mut self, code: KeyCode) {
        let Some((_, _, field)) = self.gui.knob_edit.as_mut() else { return };
        match code {
            KeyCode::Enter => self.apply_knob_edit(),
            KeyCode::Esc => self.gui.knob_edit = None,
            code => field.key(code),
        }
    }

    /// La cifra de una perilla, o el campo donde se la escribe, en `zone`
    /// (que es también la del doble clic).
    fn knob_value(&mut self, c: &mut Canvas, i: usize, p: Param, zone: Rect, shown: &str, color: u32) {
        let (cx, y, w) = (zone.cx(), zone.y + 2, zone.w);
        match self.gui.knob_edit.as_ref().filter(|e| e.0 == i && e.1 == p) {
            Some((_, _, field)) => field.draw(c, cx, y - 2, 20, w, shown),
            None => text_c(c, cx, y, shown, color),
        }
        self.gui.hits.push((zone, Hit::KnobValue(i)));
    }

    /// Si un botón de un disparo se ve encendido: recién apretado, o
    /// titilando mientras espera (RETRIG su marca; anterior o siguiente, el
    /// pattern en cola hacia su lado).
    fn one_shot_lit(&self, b: Button) -> bool {
        if self.gui.pressed.is_some_and(|(p, at)| p == b && at.elapsed() < PRESS_FLASH) {
            return true;
        }
        let queued = self.shared.queued.load(Ordering::Relaxed);
        let current = self.pattern_index() as i32;
        let waiting = match b {
            Button::Retrig => self.retrig_pending(),
            Button::Prev => queued >= 0 && queued < current,
            Button::Next => queued >= 0 && queued > current,
            _ => false,
        };
        waiting && blink_on()
    }

    /// La barra del avance del pattern (en la ventana, de lado a lado sobre
    /// los atajos; en la miniatura, bajo las teclas):
    /// verde y, pasado el 75 %, roja y parpadeando al ritmo (dos veces por
    /// negra) porque está por volver a empezar.
    fn draw_pattern_progress(&self, c: &mut Canvas, x: i32, y: i32, w: i32, host: &HostView) {
        let Some(at) = self.pattern_progress() else { return };
        let late = at > PROGRESS_LATE;
        if late && (host.beat * 2.0).rem_euclid(1.0) >= 0.5 {
            return;
        }
        let color = if late { col::red() } else { col::meter()[0].0 };
        c.rect(x, y, ((w as f32 * at).round() as i32).clamp(0, w), PROGRESS_H, color);
    }

    fn draw_main(&mut self, c: &mut Canvas, top: i32, host: &HostView) {
        let (w, h) = (c.w as i32, c.h as i32);
        let playing = host.playing;
        self.gui.step = self.gui.step.min(self.last_step());
        self.gui.page = self.gui.page.min(self.pat().track_pages(self.track) - 1);
        let pos = self.shared.pos[self.track].load(Ordering::Relaxed);
        if self.gui.follow && playing && pos >= 0 {
            self.gui.page = pos as usize / PAGE;
        }
        self.sync_fx_mode();
        if self.gui.area == Area::Arp && !self.arp_page() {
            self.gui.area = Area::Knobs;
        }
        self.draw_rail(c, top + 37, w, playing);
        self.draw_source(c, Rect { x: 16, y: top + 111, w: w - 32, h: 140 });
        // Página FX: la cadena arriba (más baja que las perillas), las perillas
        // del efecto elegido en su recuadro y el secuenciador en lo que queda.
        let mut y = top + 261;
        if self.fx_page().is_some() {
            self.draw_knobs(c, Rect { x: 16, y, w: w - 32, h: 96 });
            self.draw_fx(c, Rect { x: 16, y: y + 106, w: w - 32, h: 132 });
            y += 248;
        } else if self.lfo_page() {
            // Página LFO: los tres LFO, cada uno con su recuadro.
            self.draw_knobs(c, Rect { x: 16, y, w: w - 32, h: LFO_PANEL_H });
            y += LFO_PANEL_H + 10;
        } else if self.trig_page() {
            self.draw_knobs(c, Rect { x: 16, y, w: w - 32, h: TRIG_PANEL_H });
            y += TRIG_PANEL_H + 10;
        } else if self.arp_page() {
            // Página ARP: debajo de las perillas, la secuencia para dibujar
            // (con más alto por semitono si la ventana da).
            self.draw_knobs(c, Rect { x: 16, y, w: w - 32, h: 132 });
            let px = if h >= 900 { 4 } else { 3 };
            let tall = 52 + (2 * ARP_VIEW + 1) * px;
            self.draw_arp(c, Rect { x: 16, y: y + 142, w: w - 32, h: tall }, px);
            y += 152 + tall;
        } else {
            self.draw_knobs(c, Rect { x: 16, y, w: w - 32, h: 132 });
            y += 142;
        }
        self.draw_seq(c, Rect { x: 16, y, w: w - 32, h: h - 28 - y }, playing);
        self.draw_menu(c);
        self.draw_fx_menu(c);
        self.draw_vst_list(c);
        self.draw_macro_menu(c);
        self.draw_wave_menu(c);
        self.draw_take_name(c);
    }

    /// La ficha del pattern actual, colgada de su leyenda.
    fn draw_pattern_cfg(&mut self, c: &mut Canvas) {
        let Some(row) = self.gui.pattern_cfg else { return };
        let id = self.pattern_index();
        let title = format!("PATTERN {}", pattern_label(id));
        let r = popup(c, self.gui.pattern_chip, CFG_W + 8, 32 + CFG_ROWS as i32 * CFG_ROW_H + 24, &title);
        self.gui.hits.push((r, Hit::Popup));
        for (zone, cfg) in self.draw_cfg(c, r.x + 4, r.y + 32, id, Some(row)) {
            self.gui.hits.push((zone, Hit::Cfg(cfg)));
        }
        let typing = self.gui.patterns.rename.is_some();
        text(c, r.x + 10, r.y + r.h - 22, t(if typing { "tempo.hint" } else { "tt.cfg_hint" }), col::dim());
    }

    /// El menú abierto de la barra de la onda, colgado de su botón.
    /// El botón INPUT de la barra de la onda, encendido con alguna entrada
    /// elegida («IN 3» en mono, «IN 3+4» en estéreo).
    fn input_chip(&mut self, c: &mut Canvas, bx: &mut i32, y: i32) {
        let midi = is_midi(self.track);
        let label = match self.track_inputs(self.track) {
            (0, _) => "I INPUT".to_string(),
            (crate::MIDI_IN_ALL, _) if midi => "I IN ALL".to_string(),
            (l, _) if midi => format!("I IN CH {l}"),
            _ if self.machine_input(self.track).is_some() => format!("I IN {:.14}", self.machine_input(self.track).unwrap_or_default().to_uppercase()),
            (l, 0) => format!("I IN {l}"),
            (l, r) => format!("I IN {l}+{r}"),
        };
        let on = self.track_inputs(self.track).0 > 0;
        let zone = chip(c, bx, y, &label, on, if midi { midi_tint().0 } else { audio_tint().0 });
        self.gui.hits.push((zone, Hit::Button(Button::Input)));
        self.gui.wave_chips[3] = zone;
    }

    /// Opción `i` del menú de entradas: 0 las saca todas; n prende o apaga la entrada n.
    fn pick_input(&mut self, i: usize) {
        let track = self.track;
        if i == 0 || is_midi(track) {
            // Una pista MIDI escucha un canal (o todos): elegir otro lo reemplaza.
            self.set_inputs(track, i as u8, 0);
        } else {
            self.toggle_input(track, i as u8);
        }
    }

    fn toggle_thru(&mut self) {
        self.set_thru(self.track, !self.track_thru(self.track));
    }

    fn draw_input_menu(&mut self, c: &mut Canvas, cursor: usize) {
        let midi = is_midi(self.track);
        let n = self.input_last();
        let (cw, ch, gap) = (52, 24, 4);
        let count = n + 1;
        let cols = count.min(INPUT_COLS) as i32;
        let rows = count.div_ceil(INPUT_COLS) as i32;
        let w = (20 + cols * (cw + gap) - gap).max(380);
        let title = format!("{} {}", t(if midi { "tt.midi_input_title" } else { "tt.input_title" }), track_label(self.track));
        let title = if midi { title } else { format!("{title} · {}", tele_ui::MachineUi::audio_ins_of(self)) };
        // Las de audio son los mismos cables de la patchera: lo dice abajo.
        let more = if midi { 0 } else { 16 };
        let other = self.machine_input(self.track).map(|m| format!("{} {}", t("tt.input_machine"), m.to_uppercase()));
        let hint = if let Some(from) = &other { from.as_str() } else if midi { t("tt.midi_input_hint") } else if n == 0 { t("tt.no_inputs") } else { t("tt.input_hint") };
        let w = w.max(text_w(hint) + 20);
        let r = popup(c, self.gui.wave_chips[3], w, 30 + rows * (ch + gap) - gap + 30 + more, &title);
        self.gui.hits.push((r, Hit::Popup));
        let (l, rr) = self.track_inputs(self.track);
        for i in 0..count {
            let b = Rect { x: r.x + 10 + (i % INPUT_COLS) as i32 * (cw + gap), y: r.y + 30 + (i / INPUT_COLS) as i32 * (ch + gap), w: cw, h: ch };
            let side = match i as u8 {
                0 => None,
                k if k == l && rr == 0 => Some("M"),
                k if k == l => Some("L"),
                k if k == rr => Some("R"),
                _ => None,
            };
            let on = side.is_some() || (i == 0 && l == 0);
            let at = cursor == i;
            let (ink, dy) = option_key(c, b, on, at, if midi { midi_tint().0 } else { audio_tint().0 });
            let label = match (i, side) {
                (0, _) => "—".to_string(),
                (k, _) if midi && k == crate::MIDI_IN_ALL as usize => "ALL".to_string(),
                (k, _) if midi => k.to_string(),
                (k, Some(s)) => format!("{k} {s}"),
                (k, None) => k.to_string(),
            };
            text_c(c, b.cx(), b.y + 3 + dy, &label, ink);
            self.gui.hits.push((b, Hit::InputPick(i)));
        }
        if midi {
            // La llave THRU, en lo que sobra de la última fila.
            let on = self.track_thru(self.track);
            let key = Rect { x: r.x + r.w - 10 - 40, y: r.y + 30 + (rows - 1) * (ch + gap) + 3, w: 40, h: 18 };
            let out = self.part().tracks[self.track].params[Param::Chan as usize];
            let label = if out == 0 { "T THRU > CH OFF".to_string() } else { format!("T THRU > CH {out}") };
            let x = key.x - 8 - text_w(&label);
            text(c, x, key.y, &label, if on { midi_tint().0 } else { col::dim() });
            skin::switch(c, key, on, midi_tint().0);
            self.gui.hits.push((Rect { x, y: key.y - 3, w: key.x + key.w - x, h: ch }, Hit::InputThru));
        }
        text(c, r.x + 10, r.y + r.h - 22 - more, hint, col::dim());
        if more > 0 {
            text(c, r.x + 10, r.y + r.h - 22, t("tt.input_patch"), col::dim());
        }
    }

    fn draw_wave_menu(&mut self, c: &mut Canvas) {
        if let Some(WaveMenu::Input(cursor)) = self.gui.wave_menu {
            return self.draw_input_menu(c, cursor);
        }
        if let Some(WaveMenu::Quant(cursor)) = self.gui.wave_menu {
            // Con sample es lo que espera un disparo a mano; sin él (y en
            // las MIDI), cuándo empieza y termina una toma.
            let ink = if is_midi(self.track) { midi_tint().0 } else { audio_tint().0 };
            let (cw, ch, gap) = (52, 24, 4);
            let rows = QUANT_COUNT.div_ceil(QUANT_COLS) as i32;
            let w = 20 + QUANT_COLS as i32 * (cw + gap) - gap;
            let title = if self.slot().is_some() { "WAIT BEFORE A HAND TRIGGER (STEPS)" } else { t("tt.rec_quant_title") };
            let r = popup(c, self.gui.wave_chips[2], w, 30 + rows * (ch + gap) - gap + 30, title);
            self.gui.hits.push((r, Hit::Popup));
            let now = self.quant_now() as usize;
            for i in 0..QUANT_COUNT {
                let b = Rect { x: r.x + 10 + (i % QUANT_COLS) as i32 * (cw + gap), y: r.y + 30 + (i / QUANT_COLS) as i32 * (ch + gap), w: cw, h: ch };
                let (on, at) = (now == i, cursor == i);
                let (ink, dy) = option_key(c, b, on, at, ink);
                text_c(c, b.cx(), b.y + 3 + dy, &quant_label(i as u8), ink);
                self.gui.hits.push((b, Hit::QuantPick(i)));
            }
            text(c, r.x + 10, r.y + r.h - 22, "4 = BEAT · 16 = BAR · PLEN = PATTERN", col::dim());
            return;
        }
        let Some(menu) = self.gui.wave_menu.clone() else { return };
        let Some(slot) = self.slot() else {
            self.gui.wave_menu = None;
            return;
        };
        let chips = self.gui.wave_chips;
        match menu {
            WaveMenu::Input(_) => {}
            WaveMenu::Grid(cursor) => {
                let (cw, ch, gap) = (40, 24, 4);
                let rows = GRIDS.len().div_ceil(GRID_COLS) as i32;
                let w = 20 + GRID_COLS as i32 * (cw + gap) - gap;
                let r = popup(c, chips[0], w, 30 + rows * (ch + gap) - gap + 30 + ch + gap, t("tt.grid_title"));
                self.gui.hits.push((r, Hit::Popup));
                // Debajo de las rejillas: borrar todos los slices.
                let b = Rect { x: r.x + 10, y: r.y + 30 + rows * (ch + gap), w: w - 20, h: ch };
                let (ink, dy) = option_key(c, b, false, false, audio_tint().0);
                text_c(c, b.cx(), b.y + 3 + dy, t("tt.grid_clear"), ink);
                self.gui.hits.push((b, Hit::GridClear));
                for (i, &n) in GRIDS.iter().enumerate() {
                    let b = Rect { x: r.x + 10 + (i % GRID_COLS) as i32 * (cw + gap), y: r.y + 30 + (i / GRID_COLS) as i32 * (ch + gap), w: cw, h: ch };
                    // Llena, la vigente; con marco, la que está bajo el cursor.
                    let (on, at) = (self.gui.grid_n == n, cursor == i);
                    let (ink, dy) = option_key(c, b, on, at, audio_tint().0);
                    text_c(c, b.cx(), b.y + 3 + dy, &n.to_string(), ink);
                    self.gui.hits.push((b, Hit::GridPick(i)));
                }
                text(c, r.x + 10, r.y + r.h - 22, t("tt.menu_hint"), col::dim());
            }
            WaveMenu::Loop(cursor) => {
                let (cw, ch, gap) = (60, 24, 4);
                let rows = LOOP_OPTIONS.div_ceil(LOOP_COLS) as i32;
                let w = 20 + LOOP_COLS as i32 * (cw + gap) - gap;
                let title = if self.pool[slot].slices.is_empty() { format!("{} · SAMPLE", t("tt.loop_title")) } else { format!("{} · SLICE {}", t("tt.loop_title"), self.gui.slice + 1) };
                let r = popup(c, chips[4], w, 30 + rows * (ch + gap) - gap + 66, &title);
                self.gui.hits.push((r, Hit::Popup));
                let now = self.loop_now(slot);
                for i in 0..LOOP_OPTIONS {
                    let b = Rect { x: r.x + 10 + (i % LOOP_COLS) as i32 * (cw + gap), y: r.y + 30 + (i / LOOP_COLS) as i32 * (ch + gap), w: cw, h: ch };
                    let option = loop_option(i);
                    let on = match (option, now) {
                        (Some(a), Some(b)) => (a - b).abs() < 1e-3,
                        (a, b) => a.is_none() && b.is_none(),
                    };
                    let at = cursor == i;
                    let (ink, dy) = option_key(c, b, on, at, loop_ink());
                    let label = if option.is_none() { "OFF".to_string() } else { slices::loop_label(option) };
                    text_c(c, b.cx(), b.y + 3 + dy, &label, ink);
                    self.gui.hits.push((b, Hit::LoopPick(i)));
                }
                text(c, r.x + 10, r.y + r.h - 58, t("tt.loop_hint"), col::dim());
                text(c, r.x + 10, r.y + r.h - 40, t("tt.loop_hint2"), col::dim());
                text(c, r.x + 10, r.y + r.h - 22, &t("tt.loop_hint3").replace("{cmd}", tele_ui::COMMAND_LABEL), col::dim());
            }
            WaveMenu::Quant(_) => {}
            WaveMenu::Tempo(field) => {
                // Como el del proyecto, con la fuente un poco más chica.
                const SCALE: i32 = 3;
                let r = popup(c, chips[1], 264, 104, t("tt.bpm_title"));
                self.gui.hits.push((r, Hit::Popup));
                let (lo, hi) = field.range();
                text_r(c, r.x + r.w - 10, r.y + 4, &format!("{lo:.0}–{hi:.0}"), if field.out_of_range() { col::red() } else { col::dim() });
                let (fx, fy, fw) = (r.x + 10, r.y + 26, BpmField::width(SCALE));
                field.draw(c, fx, fy, SCALE);
                text(c, fx + fw + 14, fy + 16 * SCALE - 22, "BPM", col::mid());
                self.gui.hits.push((Rect { x: r.x + 1, y: r.y + 22, w: fw + 52, h: 16 * SCALE + 8 }, Hit::TempoNumber));
                // A la derecha: partir al medio, doblar y volver al adivinado.
                let bx = r.x + r.w - 78;
                let guessed = self.pool[slot].tempo.is_none();
                let buttons = [("÷2", Rect { x: bx, y: fy + 2, w: 32, h: 20 }, false), ("×2", Rect { x: bx + 36, y: fy + 2, w: 32, h: 20 }, false), ("~ AUTO", Rect { x: bx, y: fy + 26, w: 68, h: 20 }, guessed)];
                for (which, (label, b, on)) in buttons.into_iter().enumerate() {
                    skin::chip_label(c, b, &label.to_lowercase(), on, audio_tint().0);
                    self.gui.hits.push((b, Hit::TempoButton(which as u8)));
                }
                text(c, r.x + 10, r.y + r.h - 22, t(if field.typing() { "tempo.hint" } else { "tempo.hint_wheel" }), col::dim());
            }
        }
    }

    /// Paso que suena en una pista (-1 si está detenido).
    fn playhead(&self, track: usize, playing: bool) -> i32 {
        if playing { self.shared.pos[track].load(Ordering::Relaxed) } else { -1 }
    }

    pub(crate) fn draw_title(&mut self, c: &mut Canvas, top: i32, w: i32) {
        for y in 0..28 {
            c.rect(0, top + y, w, 1, skin::mix(tok::frame(), tok::frame(), y as f32 / 27.0));
        }
        c.rect(0, top + 28, w, 1, tok::groove());
        // El nombre del modelo, con la raya de su matiz.
        c.rect(16, top + 8, 3, 12, audio_tint().0);
        skin::spaced(c, 25, top + 6, "teletrack", 1, tok::ink());
        // El pattern y su nombre, en un botón: un clic abre su ficha (nombre,
        // part, largo, velocidad…).
        let pattern = self.pattern_index();
        let (label, name) = (pattern_label(pattern).to_lowercase(), self.song.names[pattern].clone());
        let x = 114;
        let lw = text_w(&label) + if name.is_empty() { 0 } else { text_w(" - ") + text_w(&name) };
        let zone = Rect { x, y: top + 6, w: lw + 12, h: 17 };
        let open = self.gui.pattern_cfg.is_some();
        // Lo que suena se lee encendido, en su pantalla.
        skin::screen(c, Rect { x: zone.x, y: zone.y - 1, w: zone.w, h: zone.h + 2 });
        if open {
            skin::round_frame(c, Rect { x: zone.x, y: zone.y - 1, w: zone.w, h: zone.h + 2 }, 2, tok::focus());
        }
        c.text(x + 6, top + 6, &label, tok::lit());
        if !name.is_empty() {
            let nx = x + 6 + text_w(&label);
            text(c, nx, top + 6, " - ", skin::glass(0.5));
            text_raw(c, nx + text_w(" - "), top + 6, &name, skin::glass(0.8));
        }
        self.gui.hits.push((zone, Hit::Button(Button::Config)));
        self.gui.pattern_chip = zone;
        let mut rx = w - 16;
        text_r(c, rx, top + 6, t("back"), col::dim());
        rx -= text_w(t("back")) + 12;
        let zone = chip(c, &mut rx, top + 6, "L SAMPLES", self.gui.view == View::Browser, audio_tint().0);
        self.gui.hits.push((zone, Hit::Button(Button::Browser)));
        // Puertos MIDI y clock: el host lo dibuja encendido y abre su menú.
        self.gui.midi_chip = chip(c, &mut rx, top + 6, "MIDI", false, audio_tint().0);
        // Y su llave: apagada, de la máquina no sale ningún mensaje MIDI.
        let zone = Rect { x: rx - 36, y: top + 6, w: 36, h: 17 };
        midi_switch(c, zone, !self.midi_off);
        self.gui.hits.push((zone, Hit::Button(Button::MidiOut)));
        rx -= zone.w + 10;
        let zone = chip(c, &mut rx, top + 6, "⇪ KEYS", self.gui.keys_mode, audio_tint().0);
        self.gui.hits.push((zone, Hit::Button(Button::Keys)));
        // Lugar para el banco más largo y el nombre más largo: los botones no se mueven.
        let mut x = x + text_w("PATTERN AA01 - ") + NAME_MAX as i32 * 8 + 12 + 6;
        // El anterior, la vista de todos los patterns y el siguiente.
        let patterns = self.gui.view == View::Patterns;
        for (label, button) in [("<<", Button::Prev), ("PATTERNS", Button::Patterns), (">>", Button::Next)] {
            let lit = if button == Button::Patterns { patterns } else { self.one_shot_lit(button) };
            let zone = chip_from(c, &mut x, top + 6, label, lit, audio_tint().0);
            self.gui.hits.push((zone, Hit::Button(button)));
        }
        let queued = self.shared.queued.load(Ordering::Relaxed);
        // Los 16 patterns del banco que suena: un clic lo elige y dos sobre
        // el actual lo vuelven a empezar (RETRIG). Si no entran, no van.
        x += 6;
        let each = ((rx - 10 - x) / PATTERNS as i32).min(30);
        if each >= 20 {
            let bank = pattern / PATTERNS;
            let waiting = self.retrig_pending() && blink_on();
            // Hundido se nota poco en una tecla tan chica: dura más que el
            // destello de los otros botones, y también lo hace cada clic.
            const SUNK: Duration = Duration::from_millis(320);
            let flash = self.gui.pressed.is_some_and(|(p, at)| p == Button::Retrig && at.elapsed() < SUNK);
            let clicked = self.gui.title_down.filter(|(_, at)| at.elapsed() < SUNK).map(|(id, _)| id);
            for n in 0..PATTERNS {
                let id = bank * PATTERNS + n;
                let r = Rect { x: x + n as i32 * each, y: top + 6, w: each - 3, h: 17 };
                let (current, next) = (id == pattern, queued == id as i32);
                // El actual, encendido y sin apretar (invita al doble clic);
                // se hunde un instante con RETRIG y titila mientras espera
                // su marca. El que está en cola titila en amarillo.
                let dy = skin::chip(c, r, (current && flash) || clicked == Some(id));
                let label = format!("{}", n + 1);
                let empty = self.song.patterns[id].is_none();
                let off = if empty { skin::mix(tok::frame(), tok::label(), 0.35) } else { tok::label() };
                let color = match (current, next) {
                    (true, _) if !waiting || flash => audio_tint().0,
                    (false, true) if blink_on() => hue::sun(),
                    _ => off,
                };
                text(c, r.cx() - text_w(&label) / 2, r.y + dy, &label, color);
                self.gui.hits.push((r, Hit::TitlePattern(n)));
            }
            x += PATTERNS as i32 * each;
        }
        x += 10;
        // Lo que sigue va si le queda lugar antes de las llaves.
        let put = |c: &mut Canvas, x: &mut i32, s: &str, color: u32| {
            if *x + text_w(s) <= rx - 8 {
                text(c, *x, top + 6, s, color);
            }
            *x += text_w(s) + 8;
        };
        // El pattern en cola, cuando es de otro banco (los de éste titilan).
        if queued >= 0 && queued as usize / PATTERNS != pattern / PATTERNS {
            put(c, &mut x, &format!("→ {}", pattern_label(queued as usize).to_lowercase()), hue::sun());
        }
        let chain = self.shared.chain_pos.load(Ordering::Relaxed);
        if chain >= 0 {
            put(c, &mut x, &format!("· chain {}/{}", chain + 1, self.song.chain.len()), play_ink());
        }
        // Sólo mientras se espera la tecla de un prefijo o se edita una scene.
        match (self.prefix, self.target) {
            (Some(p), _) => put(c, &mut x, &format!("⟨{p:?}⟩").to_lowercase(), tok::lit()),
            (None, Target::Scene(n)) => put(c, &mut x, &format!("⟨scene {}⟩", n + 1), tok::lit()),
            _ => {}
        }
    }

    /// El nivel (0..1, pico con caída) de la entrada que se mezcla en la
    /// pista, o `None` si no tiene ninguna elegida.
    fn input_meter(&mut self, track: usize) -> Option<f32> {
        if is_midi(track) || self.track_inputs(track).0 == 0 {
            return None;
        }
        // Una vez por cuadro, todas caen: la mitad cada 150 ms.
        let now = Instant::now();
        let fresh = self.gui.in_meter_at.is_none_or(|at| now.duration_since(at) > Duration::from_millis(5));
        if fresh {
            let dt = self.gui.in_meter_at.map_or(0.0, |at| now.duration_since(at).as_secs_f32());
            let fall = 0.5f32.powf(dt / 0.15);
            for (t, m) in self.gui.in_meter.iter_mut().enumerate() {
                let peak = f32::from_bits(self.shared.input_peak[t].swap(0, Ordering::Relaxed));
                *m = peak.max(*m * fall);
            }
            self.gui.in_meter_at = Some(now);
        }
        Some(self.gui.in_meter[track])
    }

    /// El nivel de una pista en la part: su VOL, o su VEL si es MIDI.
    pub(crate) fn level(&self, track: usize) -> u8 {
        self.part().tracks[track].params[level_param(track) as usize]
    }

    fn set_level(&mut self, track: usize, value: i32) {
        let p = level_param(track);
        let value = p.clamp(value);
        if value != self.level(track) {
            self.set_param(track, p, value);
        }
        self.show_level(track);
    }

    /// El nivel desde una superficie: no elige la pista, así se mezclan varias
    /// sin que cambie lo que se ve.
    pub(crate) fn mix_level(&mut self, track: usize, value: u8) {
        let p = level_param(track);
        let value = p.clamp(value as i32);
        if value != self.level(track) {
            self.set_part_param(self.part_index(), track, p, value);
        }
        self.message = format!("{} {} {}", track_label(track), p.label(), self.level(track));
    }

    /// La pista cuyo nivel se toca pasa a ser la elegida y, si su perilla
    /// está a la vista (VOL en la página AMP), el cursor va a ella: se la ve
    /// moverse junto con el deslizador. Abajo, el valor.
    fn show_level(&mut self, track: usize) {
        let p = level_param(track);
        self.select_track(track);
        if let Some(i) = self.visible_params().iter().position(|&q| q == p) {
            self.param = i;
        }
        self.message = format!("{} {} {}", track_label(track), p.label(), self.level(track));
    }

    /// Las 16 pistas como fichas: nombre, el compás que suena, el nivel y mute.
    fn draw_rail(&mut self, c: &mut Canvas, y: i32, w: i32, playing: bool) {
        self.gui.rail_y = (y, y + 62);
        let pitch = (w - 32 - 16) / ALL_TRACKS as i32;
        for track in 0..ALL_TRACKS {
            let playhead = self.playhead(track, playing);
            let bar = (playhead.max(0) as usize / 16) * 16;
            let r = Rect { x: 16 + track as i32 * pitch + if is_midi(track) { 16 } else { 0 }, y, w: pitch - 2, h: 62 };
            let name = self.track_name(track);
            let (on, muted, sel) = (name.is_some(), self.silenced(track), track == self.track);
            let (color, dark) = colors(track);
            // Una tecla por pista: la elegida queda apretada. Arriba, en un
            // hueco, su nombre con la raya de su matiz (tenue si está callada).
            let _ = dark;
            let dy = skin::key(c, r, sel);
            let band_r = Rect { x: r.x + 3, y: r.y + 3 + dy, w: r.w - 6, h: 16 };
            let label = track_label(track).to_lowercase();
            skin::inlay(c, band_r, 2, tok::well());
            if let Some(level) = self.input_meter(track) {
                // Con una entrada elegida, la cabecera mide lo que entra.
                let lit = meter_band(c, band_r, level);
                text(c, r.x + 10, r.y + 3 + dy, &label, if lit > text_w(&label) + 8 { skin::over(tok::go()) } else { tok::label() });
            } else {
                if on {
                    c.rect(r.x + 5, r.y + 5 + dy, 2, 12, if muted { skin::mix(tok::well(), color, 0.25) } else { color });
                }
                text(c, r.x + 10, r.y + 3 + dy, &label, if !on { tok::off() } else if muted { tok::label_dim() } else { tok::ink() });
            }
            // La luz de la pista: de su matiz si suena, amarilla si está en solo y
            // apagada si está muteada (o la calla el solo de otra).
            let m = Rect { x: r.x + r.w - 16, y: r.y + 3, w: 13, h: 13 };
            let lamp = Rect { x: m.x + 2, y: m.y + 5 + dy, w: 9, h: 4 };
            skin::led(c, lamp, if self.solos[track] { Some(hue::sun()) } else { (!muted).then_some(colors(track).0) });
            let chars = ((r.w - 8) / 8).max(1) as usize;
            let shown: String = name.as_deref().unwrap_or("—").chars().take(chars).collect();
            text_raw(c, r.x + 4, r.y + 21 + dy, &shown, if on { tok::label() } else { tok::off() });
            let sw = ((r.w - 8) / 16).max(2);
            let len = self.pat().track_len(track);
            for s in 0..16 {
                let lit = bar + s < len && self.trig(track, bar + s).on;
                let here = playhead == (bar + s) as i32;
                c.rect(r.x + 4 + s as i32 * sw, r.y + 41 + dy, sw - 1, 6, if here { tok::ink() } else if lit { color } else { tok::unlit() });
            }
            // El nivel de la pista (VOL; VEL en una MIDI), para mezclar desde acá.
            let rail = Rect { x: r.x + 4, y: r.y + 52, w: r.w - 8, h: 7 };
            let at = rail.x + self.level(track) as i32 * (rail.w - 3) / 127;
            c.rect(rail.x, rail.y + 1, rail.w, 3, tok::groove());
            // Encendido mientras la pista no esté callada, tenga sample o no
            // (puede sonar por su entrada).
            c.rect(rail.x, rail.y + 1, at - rail.x, 3, if muted { skin::mix(tok::groove(), color, 0.3) } else { color });
            c.rect(at, rail.y - 1, 3, rail.h, if self.gui.level_focus == Some(track) { tok::lit() } else if muted { tok::label_dim() } else { tok::ink() });
            if sel {
                skin::round_frame(c, Rect { x: r.x - 2, y: r.y - 2, w: r.w + 4, h: r.h + 4 }, 5, tok::focus());
            }
            self.gui.hits.push((r, Hit::Tile(track)));
            self.gui.hits.push((Rect { x: m.x - 3, y: r.y, w: m.w + 6, h: 19 }, Hit::Mute(track)));
            self.gui.hits.push((Rect { x: rail.x, y: rail.y - 2, w: rail.w, h: r.y + r.h - rail.y + 2 }, Hit::Level(track)));
        }
    }

    /// La fuente de la pista: la onda del sample, o la nota en una pista MIDI.
    fn draw_source(&mut self, c: &mut Canvas, r: Rect) {
        let track = self.track;
        let name = self.track_name(track);
        let focus = self.gui.area == Area::Wave;
        let title = format!("{} · {}", track_label(track).to_lowercase(), name.as_deref().unwrap_or("—"));
        panel(c, r, &title, focus);
        if focus {
            focus_frame(c, r);
        }
        let inner = Rect { x: r.x + 8, y: r.y + 24, w: r.w - 16, h: r.h - 30 };
        // La onda se ve en el visor.
        skin::screen(c, inner);
        if is_midi(track) {
            return self.draw_keyboard(c, r, inner);
        }
        let Some(slot) = self.slot() else {
            text_c(c, inner.x + inner.w / 2, inner.y + inner.h / 2 - 8, t("tt.drop_here"), skin::glass(0.5));
            self.gui.hits.push((inner, Hit::EmptyWave));
            // Sin sample también se le puede mezclar una entrada.
            let mut bx = r.x + r.w - 8;
            self.rec_quant_chip(c, &mut bx, r.y + 2, audio_tint().0);
            self.input_chip(c, &mut bx, r.y + 2);
            return;
        };
        let sample = Arc::clone(&self.pool[slot].sample);
        let all = self.pool[slot].slices.clone();
        let ptr = Arc::as_ptr(&sample) as usize;
        if self.gui.wave_of != ptr {
            // Otro sample: la interfaz arranca limpia.
            self.gui.wave_of = ptr;
            (self.gui.view_a, self.gui.view_b) = (0.0, 1.0);
            self.gui.slice = 0;
            self.gui.grid_n = 0;
        }
        self.gui.slice = self.gui.slice.min(all.len().saturating_sub(1));
        // La vista sigue al slice que eligen las perillas.
        let slic = self.target_value(Param::Slic);
        if slic != self.gui.last_slic {
            self.gui.last_slic = slic;
            if slic > 0 && (slic as usize) <= all.len() {
                self.gui.slice = slic as usize - 1;
                let (a, b, _) = all[self.gui.slice];
                self.gui.show(a, b);
            }
        }

        // Botones y datos, en la barra del panel.
        let mut bx = r.x + r.w - 8;
        let zone = chip(c, &mut bx, r.y + 2, "CLEAR", self.one_shot_lit(Button::Clear) || matches!(self.gui.clear_confirm, Some(Clear::Sample(_))), audio_tint().0);
        self.gui.hits.push((zone, Hit::Button(Button::Clear)));
        // Una toma sin guardar: se le pone nombre (y hasta entonces se
        // puede volver a grabar encima).
        let fresh = self.pool[slot].fresh.get();
        if fresh {
            let zone = chip(c, &mut bx, r.y + 2, "SAVE TAKE", true, hue::sun());
            self.gui.hits.push((zone, Hit::Button(Button::SaveTake)));
            self.gui.take_chip = zone;
        }
        // Tempo del sample: con «~» mientras sea el adivinado.
        let guessed = if self.pool[slot].tempo.is_none() { "~" } else { "" };
        let zone = chip(c, &mut bx, r.y + 2, &format!("B BPM {guessed}{:.1}", self.sample_bpm(slot)), false, audio_tint().0);
        self.gui.hits.push((zone, Hit::Button(Button::Tempo)));
        self.gui.wave_chips[1] = zone;
        let grid = if self.gui.grid_n > 0 { format!("G GRID {}", self.gui.grid_n) } else { "G GRID".to_string() };
        let zone = chip(c, &mut bx, r.y + 2, &grid, self.gui.grid_n > 0, audio_tint().0);
        self.gui.hits.push((zone, Hit::Button(Button::Grid)));
        self.gui.wave_chips[0] = zone;
        // El loop del slice elegido: dónde empieza, o «—» si no tiene.
        let lap = self.loop_now(slot);
        let zone = chip(c, &mut bx, r.y + 2, &format!("O LOOP {}", slices::loop_label(lap)), lap.is_some(), loop_ink());
        self.gui.hits.push((zone, Hit::Button(Button::Loop)));
        self.gui.wave_chips[4] = zone;
        let quant = format!("U QUANT {}", quant_label(self.pool[slot].quant));
        let zone = chip(c, &mut bx, r.y + 2, &quant, self.pool[slot].quant != QUANT_DIRECT, audio_tint().0);
        self.gui.hits.push((zone, Hit::Button(Button::Quant)));
        self.gui.wave_chips[2] = zone;
        let zone = chip(c, &mut bx, r.y + 2, "■ STOP", self.one_shot_lit(Button::Stop), audio_tint().0);
        self.gui.hits.push((zone, Hit::Button(Button::Stop)));
        self.input_chip(c, &mut bx, r.y + 2);
        let span = self.gui.view_b - self.gui.view_a;
        let info = format!(
            "{}{:.2} s · {:.1} kHz · {} slices · zoom ×{:.0}",
            if fresh { "TAKE · " } else { "" },
            sample.len() as f32 / sample.sample_rate.max(1.0),
            sample.sample_rate / 1000.0,
            all.len(),
            1.0 / span.max(MIN_SPAN)
        );
        // En modo TSTR: si la versión estirada ya está, se está haciendo o no
        // se puede hacer (entonces suena como cinta).
        let info = match self.stretch_key(self.track) {
            Some(key) if self.stretch.has(key) => format!("{info} · CPLX ok"),
            Some(_) if self.stretch.busy() > 0 => format!("{info} · CPLX …"),
            Some(_) => format!("{info} · CPLX —"),
            None => info,
        };
        text_r(c, bx - 4, r.y + 3, &info, col::dim());

        // Tira de arriba: el sample entero y qué parte se ve.
        let mini = Rect { x: inner.x + 1, y: inner.y + 1, w: inner.w - 2, h: 11 };
        let wave = Rect { x: inner.x + 1, y: inner.y + 14, w: inner.w - 2, h: inner.h - 15 };
        self.gui.wave_rect = wave;
        let n = sample.len();
        let key = (ptr, mini.w as usize, 0, n);
        if self.gui.mini.as_ref().is_none_or(|m| m.0 != key) {
            self.gui.mini = Some((key, sample.peaks(0, n, key.1)));
        }
        if let Some((_, cols)) = &self.gui.mini {
            for (i, &(lo, hi)) in cols.iter().enumerate() {
                let amp = (hi.max(-lo) * 5.0) as i32;
                c.rect(mini.x + i as i32, mini.y + 5 - amp, 1, amp * 2 + 1, wave_dim());
            }
        }
        for &(a, ..) in &all {
            c.rect(mini.x + (a * mini.w as f32) as i32, mini.y, 1, 3, audio_tint().0);
        }
        let (va, vb) = (mini.x + (self.gui.view_a * mini.w as f32) as i32, mini.x + (self.gui.view_b * mini.w as f32) as i32);
        c.frame(va, mini.y, (vb - va).max(3), mini.h, tok::focus());
        self.gui.hits.push((Rect { x: mini.x, y: mini.y - 1, w: mini.w, h: mini.h + 3 }, Hit::Minimap));

        // La onda del tramo a la vista.
        c.rect(inner.x + 2, inner.y + 13, inner.w - 4, 1, skin::glass(0.2));
        let (ia, ib) = ((self.gui.view_a * n as f32) as usize, ((self.gui.view_b * n as f32).ceil() as usize).min(n));
        let key = (ptr, wave.w as usize, ia, ib);
        if self.gui.wave.as_ref().is_none_or(|w| w.0 != key) {
            self.gui.wave = Some((key, sample.peaks(ia.min(ib), ib, key.1)));
        }
        // Lo que suena, según STRT, LEN y LOOP: desde el slice que dice SLIC;
        // sin SLIC, desde el elegido en la onda (el que suena al tocarlo); y si
        // el sample no tiene slices, todo.
        let shown = match slic {
            v @ 1.. if (v as usize) <= all.len() => Some(v as usize - 1),
            _ => (self.gui.slice < all.len()).then_some(self.gui.slice),
        };
        let backward = (self.target_value(Param::Dir) == 1) != (self.target_value(Param::Rate) < 64);
        let table = self.slice_table(slot);
        let span = span_of(
            Some(&table),
            shown.map_or(0, |i| i as u8 + 1),
            self.target_value(Param::Strt),
            self.target_value(Param::Len),
            self.target_value(Param::Loop),
            backward,
            None,
        );
        let clip = |x: i32| x.clamp(wave.x, wave.x + wave.w);
        let (xa, xb) = (clip(self.gui.x_of(span.start)), clip(self.gui.x_of(span.end)));
        if xb > xa {
            c.rect(xa, wave.y, xb - xa, wave.h, skin::glass(0.13));
        }
        // Donde se queda dando vueltas, un poco más claro.
        if let Some((la, lb)) = span.lap.map(|(a, b)| (clip(self.gui.x_of(a)), clip(self.gui.x_of(b)))).filter(|(a, b)| b > a) {
            c.rect(la, wave.y, lb - la, wave.h, skin::mix(tok::screen(), loop_ink(), 0.16));
        }
        if let Some(&(a, b, _)) = all.get(self.gui.slice) {
            let (sa, sb) = (clip(self.gui.x_of(a)), clip(self.gui.x_of(b)));
            if sb > sa {
                c.rect(sa, wave.y + wave.h - 3, sb - sa, 3, col::acid());
            }
        }
        let mid = wave.y + wave.h / 2;
        let half = (wave.h / 2 - 3) as f32;
        c.rect(wave.x, mid, wave.w, 1, skin::glass(0.18));
        if let Some((_, cols)) = &self.gui.wave {
            for (i, &(lo, hi)) in cols.iter().enumerate() {
                let x = wave.x + i as i32;
                let (ya, yb) = (mid - (hi * half) as i32, mid - (lo * half) as i32);
                c.rect(x, ya, 1, (yb - ya).max(1), if x >= xa && x < xb { audio_tint().0 } else { wave_dim() });
            }
        }
        // Por dónde va sonando el sample.
        if let Some(x) = self.playing_at(self.track).map(|f| self.gui.x_of(f)).filter(|&x| x >= wave.x && x < wave.x + wave.w) {
            c.rect(x, wave.y, 1, wave.h, col::bright());
        }
        // Sin slices, el loop del sample entero: su raya con la «L» y la
        // franja hasta el final.
        if let Some(xl) = self.pool[slot].whole_loop.filter(|_| all.is_empty()).map(|l| self.gui.x_of(l)) {
            let (l, r) = (clip(xl), clip(self.gui.x_of(1.0)));
            if r > l {
                c.rect(l, wave.y + wave.h - 7, r - l, 3, loop_ink());
            }
            if xl >= wave.x && xl < wave.x + wave.w {
                for y in (wave.y..wave.y + wave.h - 7).step_by(4) {
                    c.rect(xl, y, 1, 2, loop_ink());
                }
                c.rect(xl, wave.y + wave.h - 22, 11, 15, loop_ink());
                text(c, xl + 2, wave.y + wave.h - 23, "L", skin::over(loop_ink()));
            }
        }
        // Slices: inicio con su número; el fin se marca sólo si no es el
        // inicio del siguiente.
        let mut last_label = -1000;
        for (i, &(a, b, _)) in all.iter().enumerate() {
            let sel = i == self.gui.slice;
            let (xs, xe) = (self.gui.x_of(a), self.gui.x_of(b));
            // Su loop: una raya punteada donde empieza, con su «L», y una
            // franja desde ahí hasta el fin del slice.
            if let Some(xl) = slices::loop_start(&all[i]).map(|l| self.gui.x_of(l)) {
                let (l, r) = (clip(xl), clip(xe));
                if r > l {
                    c.rect(l, wave.y + wave.h - 7, r - l, 3, loop_ink());
                }
                if xl >= wave.x && xl < wave.x + wave.w {
                    for y in (wave.y..wave.y + wave.h - 7).step_by(4) {
                        c.rect(xl, y, 1, 2, loop_ink());
                    }
                    c.rect(xl, wave.y + wave.h - 22, 11, 15, loop_ink());
                    text(c, xl + 2, wave.y + wave.h - 23, "L", skin::over(loop_ink()));
                }
            }
            let color = if sel { tok::ink() } else { skin::glass(0.6) };
            // Tocado a mano y esperando su QUANT: una franja que titila.
            if sel && self.track_waiting(self.track) && blink_on() {
                let (l, r) = (xs.max(wave.x), xe.min(wave.x + wave.w));
                c.rect(l, wave.y, (r - l).max(1), 4, col::acid());
            }
            if xs >= wave.x && xs < wave.x + wave.w {
                c.rect(xs, wave.y, 1, wave.h, color);
                if sel {
                    c.rect(xs, wave.y, 5, 5, col::acid());
                }
                if sel || xs - last_label >= 20 {
                    text(c, xs + 3, wave.y + if sel { 5 } else { 0 }, &(i + 1).to_string(), color);
                    last_label = xs;
                }
            }
            let shared = all.get(i + 1).is_some_and(|n| (n.0 - b).abs() < 1e-6);
            if (!shared || sel) && xe > wave.x && xe <= wave.x + wave.w {
                c.rect(xe - 1, wave.y, 1, wave.h, if sel { col::acid() } else { col::dim() });
                if sel {
                    c.rect(xe - 5, wave.y + wave.h - 8, 5, 5, col::acid());
                }
            }
        }
        // El borde que se arrastra (o el que está bajo el ratón), más grueso.
        let edge = match self.gui.drag.filter(|d| d.is_slice()).or(self.gui.hover) {
            Some(Drag::SliceStart(i) | Drag::SliceEdge(i)) => all.get(i).map(|s| s.0),
            Some(Drag::SliceEnd(i)) => all.get(i).map(|s| s.1),
            Some(Drag::SliceLoop(i)) => all.get(i).and_then(slices::loop_start),
            _ => None,
        };
        if let Some(x) = edge.map(|f| self.gui.x_of(f)).filter(|&x| x >= wave.x && x <= wave.x + wave.w) {
            c.rect(x - 1, wave.y, 3, wave.h, col::acid());
            c.rect(x - 3, wave.y + wave.h / 2 - 6, 7, 12, col::acid());
        }
        self.gui.hits.push((wave, Hit::Wave));
    }

    /// Pista MIDI: un teclado con la nota de la pista encendida.
    fn draw_keyboard(&mut self, c: &mut Canvas, r: Rect, inner: Rect) {
        // En la barra: la espera con que graba y el canal que escucha.
        let mut bx = r.x + r.w - 8;
        self.rec_quant_chip(c, &mut bx, r.y + 2, midi_tint().0);
        self.input_chip(c, &mut bx, r.y + 2);
        text_r(c, bx - 4, r.y + 3, "MIDI", col::dim());
        let playing = self.sounding_keys();
        // Lo que muestra: el acorde del paso sostenido, o el de la part.
        let v = |p| self.target_value(p);
        let (notes, count) = chord(v);
        let notes = &notes[..count];
        let (key, scale, tran) = (v(Param::Key), v(Param::Scal), v(Param::Tran) as i32 - 64);
        let piano = Piano::fit(inner);
        // El lecho del teclado, hundido en el frente.
        let bed = piano.zone();
        skin::inlay(c, Rect { x: bed.x - 3, y: bed.y - 3, w: bed.w + 6, h: bed.h + 6 }, 2, tok::groove());
        let down = match self.gui.drag {
            Some(Drag::Piano(n)) => n as i32,
            _ => -1,
        };
        let notes_and_playing: Vec<u8> = notes.iter().copied().chain((0..128u8).filter(|&n| playing[n as usize] && !notes.contains(&n))).collect();
        // Blancas primero, negras encima. Las notas de la pista quedan
        // encendidas (la que está sonando, más clara) y, con una escala
        // puesta, las teclas que no son de ella se apagan.
        let lit = |n: i32| {
            if n == down {
                Some(col::bright())
            } else if (0..128).contains(&n) && playing[n as usize] {
                Some(key_playing())
            } else if n == notes[0] as i32 {
                Some(midi_tint().0)
            } else {
                notes.contains(&(n as u8)).then_some(key_chord())
            }
        };
        for black in [false, true] {
            for (n, k) in piano.keys().filter(|&(n, _)| is_black(n as i32) == black) {
                let n = n as i32;
                let outside = key != 0 && quantize(n, key, scale) != n;
                let plain = match (black, outside) {
                    (false, false) => 0xe4e4e4,
                    // Las negras, oscuras también en una paleta clara.
                    (true, false) => if skin::is_light() { tok::ink() } else { tok::frame() },
                    (false, true) => key_out().0,
                    (true, true) => key_out().1,
                };
                let held = n == down || ((0..128).contains(&n) && playing[n as usize]);
                piano_key(c, k, black, lit(n).unwrap_or(plain), held);
            }
        }
        // El nombre de cada nota, en su tecla (si dos se pisan, gana la primera).
        let mut taken: Vec<Rect> = Vec::new();
        for &n in &notes_and_playing {
            let name = note_name(n);
            let Some((r, tag)) = piano.label(n as i32, text_w(&name)) else { continue };
            let free = |q: &Rect| r.x + r.w + 1 < q.x || q.x + q.w + 1 < r.x || r.y + r.h + 1 < q.y || q.y + q.h + 1 < r.y;
            if !taken.iter().all(free) {
                continue;
            }
            taken.push(r);
            let face = lit(n as i32).unwrap_or(midi_tint().0);
            if tag {
                c.rect(r.x - 1, r.y - 1, r.w + 2, r.h + 2, col::black());
                c.rect(r.x, r.y, r.w, r.h, face);
            }
            text(c, r.x + if tag { 3 } else { 0 }, r.y, &name, skin::over(face));
        }
        let info = match v(Param::Chan) {
            0 => "channel OFF".to_string(),
            ch => {
                let names: Vec<String> = notes.iter().map(|&n| note_name(n)).collect();
                let mut info = format!("channel {ch} · note {} · velocity {}", names.join(" "), v(Param::Vel));
                if tran != 0 {
                    info += &format!(" · transpose {tran:+}");
                }
                if key != 0 {
                    info += &format!(" · key {} {}", self.fmt_value(Param::Key, key), self.fmt_value(Param::Scal, scale));
                }
                if v(Param::Arp) != 0 {
                    info += &format!(" · arp {}", self.fmt_value(Param::ArpMode, v(Param::ArpMode)));
                }
                info
            }
        };
        text(c, piano.x, inner.y + 6, &info, col::bright());
        self.gui.piano = piano;
        self.gui.hits.push((piano.zone(), Hit::Piano));
    }

    /// Las teclas que está tocando la pista MIDI a la vista: lo que suena
    /// ahora, más lo que atacó hace menos de `FLASH` (aunque ya terminó).
    fn sounding_keys(&mut self) -> [bool; 128] {
        let m = self.track - TRACKS;
        let now = Instant::now();
        let struck = [0, 1].map(|i| self.shared.struck[m][i].swap(0, Ordering::Relaxed));
        let sounding = [0, 1].map(|i| self.shared.sounding[m][i].load(Ordering::Relaxed));
        // Otra pista: lo que se juntó mientras no se la miraba no cuenta.
        if self.gui.flash_track != m {
            self.gui.flash_track = m;
            self.gui.flash = [None; 128];
        } else {
            for n in 0..128 {
                if struck[n >> 6] >> (n & 63) & 1 == 1 {
                    self.gui.flash[n] = Some(now + FLASH);
                }
            }
        }
        std::array::from_fn(|n| sounding[n >> 6] >> (n & 63) & 1 == 1 || self.gui.flash[n].is_some_and(|t| t > now))
    }

    /// Las filas del ROLL que suenan ahora, vengan de la secuencia o de lo que
    /// se toca en vivo: las notas de una pista MIDI o el slice de una de audio.
    fn roll_sounding(&mut self) -> Vec<u8> {
        if is_midi(self.track) {
            let keys = self.sounding_keys();
            return (0..128u8).filter(|&n| keys[n as usize]).collect();
        }
        let playing = self.shared.playing_at[self.track].load(Ordering::Relaxed) != crate::NOT_PLAYING;
        playing.then(|| self.shared.playing_slice[self.track].load(Ordering::Relaxed)).into_iter().collect()
    }

    /// La secuencia del arpegiador de la pista: una columna por paso, con
    /// lo que corre la nota (en semitonos) dibujado como una barra desde el
    /// cero. Debajo de cada una va su valor, que es también la llave que
    /// enciende o apaga el paso. Los pasos de más allá del largo (LEN) se
    /// ven apagados.
    fn draw_arp(&mut self, c: &mut Canvas, r: Rect, px: i32) {
        let focus = self.gui.area == Area::Arp;
        panel(c, r, "", focus);
        if focus {
            focus_frame(c, r);
        }
        let seq = self.part().tracks[self.track];
        let (len, running) = (self.arp_len(), seq.params[Param::Arp as usize] != 0);
        let at = self.shared.arp_at[self.track - TRACKS].load(Ordering::Relaxed);
        text(c, r.x + 8, r.y + 6, t("tt.arp_seq"), if running { col::fg() } else { col::mid() });
        let mut x = r.x + r.w - 8;
        for (button, label) in [(2, t("tt.arp_clear")), (1, "ROT >>"), (0, "<< ROT")] {
            let zone = chip(c, &mut x, r.y + 6, label, false, midi_tint().0);
            self.gui.hits.push((zone, Hit::ArpButton(button)));
        }
        let cell = ((r.w - 60) / ARP_STEPS as i32).min(96);
        let grid = Rect { x: r.x + 44, y: r.y + 28, w: cell * ARP_STEPS as i32, h: (2 * ARP_VIEW + 1) * px };
        let row = |v: i32| grid.y + (ARP_VIEW - v) * px;
        skin::screen(c, grid);
        for (v, label) in [(ARP_VIEW, "+12"), (0, "0"), (-ARP_VIEW, "-12")] {
            text_r(c, grid.x - 6, row(v) + px / 2 - 8, label, col::dim());
        }
        for i in 0..ARP_STEPS {
            let x = grid.x + i as i32 * cell;
            let (offset, off, inside) = (seq.arp[i] as i32, seq.arp_off >> i & 1 != 0, i < len);
            // Una raya cada cuatro, para contar los pasos de un vistazo.
            if i > 0 {
                c.rect(x, grid.y, 1, grid.h, if i % 4 == 0 { col::line() } else { col::panel() });
            }
            c.rect(x + 1, row(0) + px / 2, cell - 1, 1, col::line());
            let playing = at == i as i32;
            let color = if !inside {
                midi_tint().1
            } else if off {
                col::line()
            } else if playing {
                col::bright()
            } else {
                midi_tint().0
            };
            let shown = offset.clamp(-ARP_VIEW, ARP_VIEW);
            let (from, to) = (row(shown.max(0)), row(shown.min(0)) + px);
            if off {
                c.frame(x + 3, from, cell - 6, to - from, color);
            } else {
                c.rect(x + 3, from, cell - 6, to - from, color);
            }
            if playing {
                c.rect(x + 1, grid.y, cell - 2, 2, play_ink());
            }
            if focus && i == self.gui.arp_step {
                c.frame(x, grid.y, cell, grid.h, tok::focus());
            }
            let b = Rect { x: x + 2, y: grid.y + grid.h + 3, w: cell - 4, h: 16 };
            let value = match (off, offset) {
                (true, _) => "—".to_string(),
                (_, 0) => "0".to_string(),
                _ => format!("{offset:+}"),
            };
            skin::chip_label(c, b, &value, !(off || !inside), midi_tint().0);
            self.gui.hits.push((Rect { x, y: grid.y, w: cell, h: grid.h }, Hit::ArpCell(i)));
            self.gui.hits.push((b, Hit::ArpOn(i)));
        }
        self.gui.arp_grid = ArpGeo { area: grid, cell, px };
    }

    fn draw_knobs(&mut self, c: &mut Canvas, r: Rect) {
        let focus = self.gui.area == Area::Knobs;
        panel(c, r, "", focus);
        if focus {
            focus_frame(c, r);
        }
        let names: Vec<&str> = self.pages().iter().map(|p| p.0).collect();
        for (i, zone) in tabs(c, r.x + 8, r.y + 6, &names, self.page, col::acid()).into_iter().enumerate() {
            self.gui.hits.push((zone, Hit::PageTab(i)));
        }
        // A qué le escriben las perillas.
        let (what, color) = match self.target {
            Target::Part => (format!("PART {}", self.part_index() % PARTS + 1), col::dim()),
            Target::Step(s) => (format!("P-LOCK · STEP {}", s + 1), col::red()),
            Target::Scene(n) => (format!("SCENE {}", n + 1), col::red()),
        };
        text_r(c, r.x + r.w - 8, r.y + 7, &what, color);
        if self.fx_page().is_some() {
            text_r(c, r.x + r.w - 16 - text_w(&what), r.y + 7, &format!("{} ·", t("tt.fx_chain").replace("{cmd}", tele_ui::COMMAND_LABEL)), col::mid());
            self.draw_chain(c, r);
        } else if self.lfo_page() {
            self.draw_lfo(c, r, focus);
        } else if self.trig_page() {
            self.draw_trig(c, r, focus);
        } else {
            self.draw_knob_row(c, r, focus);
        }
    }

    /// La página LFO: los tres LFO de la pista, cada uno en su columna, con
    /// sus perillas (SPD, DEP, PHS), listas (DST, WAV), botones (MUL, TRG) y
    /// un recuadro con la onda, donde se dibujan las T1..T8.
    fn draw_lfo(&mut self, c: &mut Canvas, r: Rect, focus: bool) {
        let colw = (r.w - 32) / LFOS as i32;
        for n in 0..LFOS {
            let col_r = Rect { x: r.x + 8 + n as i32 * (colw + 8), y: r.y + 30, w: colw, h: r.h - 38 };
            skin::round_frame(c, col_r, 3, skin::rule());
            let at = |field| Param::lfo(n, field);
            let active = self.target_value(at(LFO_DEP)) > 0 && self.target_value(at(LFO_DEST)) > 0;
            text(c, col_r.x + 8, col_r.y + 2, &format!("LFO {}", n + 1), if active { col::acid() } else { col::mid() });
            c.rect(col_r.x + 1, col_r.y + 19, col_r.w - 2, 1, col::line());
            // Izquierda: destino y botones. Derecha: perillas y onda.
            let (lx, lw) = (col_r.x + 8, 182);
            let (rx, rw) = (lx + lw + 8, col_r.x + col_r.w - 8 - (lx + lw + 8));
            self.lfo_list(c, Rect { x: lx, y: col_r.y + 20, w: lw, h: 0 }, 4, lfo_index(n, LFO_DEST), "DST", focus);
            self.lfo_buttons(c, Rect { x: lx, y: col_r.y + 112, w: lw, h: 0 }, 4, lfo_index(n, LFO_MULT), "MUL", focus);
            self.lfo_buttons(c, Rect { x: lx, y: col_r.y + 170, w: lw, h: 0 }, 4, lfo_index(n, LFO_TRIG), "TRG", focus);
            let kw = rw / 3;
            for (k, field) in [LFO_SPD, LFO_DEP, LFO_PHASE].into_iter().enumerate() {
                let zone = Rect { x: rx + k as i32 * kw, y: col_r.y + 20, w: kw - 2, h: 76 };
                self.knob_cell(c, zone, lfo_index(n, field), focus);
            }
            let wave_y = col_r.y + 100;
            self.lfo_list(c, Rect { x: rx, y: wave_y, w: 60, h: 0 }, 5, lfo_index(n, LFO_WAVE), "WAV", focus);
            let b = Rect { x: rx + 66, y: wave_y + 16, w: rw - 66, h: 90 };
            self.draw_lfo_wave(c, b, n);
        }
    }

    /// La página TRIG: a la izquierda la condición (botones para las
    /// especiales y para cada A:B, y una perilla sólo para la probabilidad) y
    /// a la derecha el microtiming con su regla.
    fn draw_trig(&mut self, c: &mut Canvas, r: Rect, focus: bool) {
        let inner = Rect { x: r.x + 8, y: r.y + 30, w: r.w - 16, h: r.h - 38 };
        let cond_w = inner.w * 11 / 20;
        self.draw_cond(c, Rect { x: inner.x, y: inner.y, w: cond_w, h: inner.h }, focus);
        self.draw_micro(c, Rect { x: inner.x + cond_w + 8, y: inner.y, w: inner.w - cond_w - 8, h: inner.h }, focus);
    }

    /// Un botón de opción: se prende si está elegida y lleva su golpe.
    fn option_button(&mut self, c: &mut Canvas, b: Rect, label: &str, chosen: bool, lit: u32, hit: Hit) {
        skin::chip(c, b, chosen);
        text_c(c, b.cx(), b.y + 1, label, if chosen { lit } else { tok::label() });
        self.gui.hits.push((b, hit));
    }

    fn draw_cond(&mut self, c: &mut Canvas, b: Rect, focus: bool) {
        let (sel, locked) = (focus && self.param == 0, self.is_locked(Param::Cond));
        let value = self.target_value(Param::Cond);
        let lit = if locked { self.lock_color() } else { col::acid() };
        skin::round_frame(c, b, 3, if sel { tok::focus() } else { skin::rule() });
        text(c, b.x + 8, b.y + 2, "COND", if sel { tok::lit() } else { tok::label_dim() });
        text_r(c, b.x + b.w - 8, b.y + 2, &cond_name(value), if locked { lit } else { col::bright() });
        c.rect(b.x + 4, b.y + 19, b.w - 8, 1, skin::rule());
        // Los botones a la izquierda y, a la derecha, la perilla de probabilidad.
        let knob_w = 96;
        let (x, w) = (b.x + 8, b.w - 16 - knob_w);
        // Las que no son de A:B, en grupos con su rótulo: cada par es una
        // condición y su negada.
        let groups: [(&str, &[(u8, &str)]); 5] = [
            ("", &[(0, "ALWAYS")]),
            ("LAP 1", &[(7, "1ST"), (8, "!1ST")]),
            ("PREVIOUS", &[(3, "PRE"), (4, "!PRE")]),
            ("ABOVE", &[(5, "NEI"), (6, "!NEI")]),
            ("FILL", &[(1, "FILL"), (2, "!FILL")]),
        ];
        let gap = 12;
        let bw = (w - 4 * gap - 4 * 2) / 9;
        let mut bx = x;
        for (caption, buttons) in groups {
            text(c, bx, b.y + 24, caption, col::dim());
            for &(code, name) in buttons {
                let at = Rect { x: bx, y: b.y + 40, w: bw, h: 18 };
                self.option_button(c, at, name, value == code, lit, Hit::Choice(0, code));
                bx += bw + 2;
            }
            bx += gap - 2;
        }
        // A:B en dos pasos: cada cuántas vueltas (B) y en cuál dispara (A).
        let (a, every) = cond_ratio(value).unwrap_or((0, 0));
        let label_w = 56;
        let sw = (w - label_w - 7 * 2).min(8 * 48) / 8;
        text(c, x, b.y + 72, "EVERY", col::mid());
        for k in 0..7u32 {
            let bb = k + 2;
            let at = Rect { x: x + label_w + k as i32 * (sw + 2), y: b.y + 70, w: sw, h: 18 };
            self.option_button(c, at, &bb.to_string(), every == bb, lit, Hit::CondEvery(bb));
        }
        text(c, x, b.y + 96, "LAP", col::mid());
        for lap in 1..=8u32 {
            let at = Rect { x: x + label_w + (lap as i32 - 1) * (sw + 2), y: b.y + 94, w: sw, h: 18 };
            if lap <= every {
                self.option_button(c, at, &lap.to_string(), a == lap, lit, Hit::CondLap(lap));
            } else {
                // Fuera del ciclo elegido: no se puede.
                skin::inlay(c, at, 2, tok::well());
                text_c(c, at.cx(), at.y + 1, &lap.to_string(), tok::edge());
            }
        }
        // El ciclo dibujado: una celda por vuelta, llena donde dispara. Sólo
        // se puede saber de las que dependen de la vuelta y de nada más.
        let known = value == 0 || value == 7 || value == 8 || every > 0;
        let laps = if every > 0 { every } else { 8 };
        for lap in 0..8u32 {
            let at = Rect { x: x + label_w + lap as i32 * (sw + 2), y: b.y + 120, w: sw, h: 12 };
            let inside = lap < laps;
            let fires = known && inside && cond_passes(value, lap, true, true, 0);
            if inside {
                skin::led(c, Rect { x: at.x, y: at.y + 3, w: at.w, h: 5 }, fires.then_some(lit));
            }
        }
        text(c, x, b.y + 119, "FIRES", col::dim());
        let phrase = match value {
            0 => "fires every time".to_string(),
            1 => "only in fill mode (there is none: never fires)".to_string(),
            2 => "outside fill mode (always fires)".to_string(),
            3 => "if this track's previous condition passed".to_string(),
            4 => "if this track's previous condition did not pass".to_string(),
            5 => "if the track above's condition passed".to_string(),
            6 => "if the track above's condition did not pass".to_string(),
            7 => "only on the first lap of the pattern".to_string(),
            8 => "on every lap but the first".to_string(),
            9..=29 => "fires {p} of the time".replace("{p}", &cond_name(value)),
            _ => "fires on lap {a} of every {b}".replace("{a}", &a.to_string()).replace("{b}", &every.to_string()),
        };
        text(c, x, b.y + b.h - 22, &phrase, if locked { lit } else { col::bright() });
        // La probabilidad.
        let zone = Rect { x: b.x + b.w - knob_w, y: b.y + 26, w: knob_w - 8, h: 100 };
        c.rect(zone.x - 5, b.y + 24, 1, b.h - 28, col::line());
        let step = cond_percent_step(value);
        let dragged = matches!(self.gui.drag, Some(Drag::Prob(..)));
        let cx = zone.cx();
        text_c(c, cx, zone.y + 2, "PROB", if dragged { col::acid() } else { col::mid() });
        let (ring, pointer) = if step > 0 && locked { (lit, lit) } else if dragged { (colors(self.track).0, tok::lit()) } else { (colors(self.track).0, tok::ink()) };
        skin::knob_steps(c, cx, zone.y + 40, 16, step as usize, COND_STEPS as usize + 1, ring, pointer);
        let shown = if step > 0 { cond_name(value) } else { "—".into() };
        text_c(c, cx, zone.y + 62, &shown, if step > 0 { if locked { lit } else { col::bright() } } else { col::dim() });
        self.gui.hits.push((zone, Hit::CondProb));
    }

    fn draw_micro(&mut self, c: &mut Canvas, b: Rect, focus: bool) {
        let Some(&p) = self.visible_params().get(1) else { return };
        let (sel, locked) = (focus && self.param == 1, self.is_locked(p));
        let value = self.target_value(p);
        let lit = if locked { self.lock_color() } else { col::acid() };
        skin::round_frame(c, b, 3, if sel { tok::focus() } else { skin::rule() });
        text(c, b.x + 8, b.y + 2, "MICRO", if sel { tok::lit() } else { tok::label_dim() });
        text_r(c, b.x + b.w - 8, b.y + 2, &self.fmt_value(p, value), if locked { lit } else { col::bright() });
        c.rect(b.x + 1, b.y + 19, b.w - 2, 1, col::line());
        let kz = Rect { x: b.x + 8, y: b.y + 26, w: 96, h: 76 };
        self.knob_cell(c, kz, 1, focus);
        // La regla: el centro es la rejilla; a cada lado, hasta un paso entero.
        let rb = Rect { x: kz.x + kz.w + 12, y: b.y + 30, w: b.x + b.w - 8 - (kz.x + kz.w + 12), h: b.h - 38 };
        skin::screen(c, rb);
        let (mid, cx, half) = (rb.y + rb.h / 2 - 4, rb.x + rb.w / 2, (rb.w - 16) / 2);
        let at = |k: i32| cx + k * half / 24;
        c.rect(at(-24), mid, at(24) - at(-24) + 1, 1, col::mid());
        for k in -24..=24 {
            let len = match k {
                0 => 30,
                _ if k % 12 == 0 => 14,
                _ if k % 6 == 0 => 10,
                _ => 4,
            };
            c.rect(at(k), mid - len, 1, len * 2 + 1, if k == 0 { col::bright() } else if k % 6 == 0 { col::mid() } else { col::dim() });
        }
        let k = (value as i32 - 64).clamp(-(MICRO_MAX as i32), MICRO_MAX as i32);
        if k != 0 {
            c.rect(at(k.min(0)), mid - 3, at(k.max(0)) - at(k.min(0)) + 1, 7, if locked { skin::hot() } else { cursor_bg() });
            c.rect(at(k.min(0)), mid, at(k.max(0)) - at(k.min(0)) + 1, 1, lit);
        }
        c.rect(at(k) - 1, mid - 24, 3, 49, lit);
        c.rect(at(k) - 3, mid - 24, 7, 5, lit);
        text(c, rb.x + 6, rb.y + 4, "< EARLY", col::dim());
        text_r(c, rb.x + rb.w - 6, rb.y + 4, "LATE >", col::dim());
        let low = rb.y + rb.h - 15;
        text_c(c, at(-12), low, "-1/2", col::dim());
        text_c(c, cx, low, "0", col::mid());
        text_c(c, at(12), low, "+1/2", col::dim());
        self.gui.hits.push((rb, Hit::MicroBox));
        self.gui.micro_box = rb;
    }

    /// Elige la condición A:B cambiando sólo su B (`every`) o su A (`lap`):
    /// al cambiar el ciclo la vuelta se queda si todavía cabe.
    fn cond_pick(&mut self, every: Option<u32>, lap: Option<u32>) {
        self.gui.area = Area::Knobs;
        self.param = 0;
        let (a, b) = cond_ratio(self.target_value(Param::Cond)).unwrap_or((1, 0));
        let b = every.unwrap_or(b);
        if b == 0 {
            return;
        }
        let a = lap.unwrap_or(if a <= b { a } else { 1 });
        if let Some(code) = cond_of_ratio(a, b) {
            self.set_absolute(Param::Cond, code);
        }
    }

    /// El microtiming que corresponde al punto `x` de su recuadro.
    fn micro_to(&mut self, x: i32) {
        let b = self.gui.micro_box;
        let half = ((b.w - 16) / 2).max(1);
        let k = (((x - (b.x + b.w / 2)) as f32 / half as f32 * 24.0).round() as i32).clamp(-(MICRO_MAX as i32), MICRO_MAX as i32);
        self.set_absolute(Param::Micr, (64 + k) as u8);
    }

    /// ¿La perilla `i` de la página es una de las listas (DST o WAV)?
    fn is_lfo_list(&self, i: usize) -> bool {
        self.lfo_page() && self.visible_params().get(i).and_then(|p| p.lfo_field()).is_some_and(|(_, f)| f == LFO_DEST || f == LFO_WAVE)
    }

    /// Desplaza la lista `i` de la página LFO `d` filas (positivo = hacia
    /// arriba), sin tocar lo que hay elegido.
    fn lfo_scroll(&mut self, i: usize, d: i32) {
        let Some(&p) = self.visible_params().get(i) else { return };
        let (count, rows) = (p.info().max as i32 + 1, self.gui.lfo_rows[i]);
        let first = self.gui.lfo_view[i].0;
        if first >= 0 {
            self.gui.lfo_view[i].0 = (first - d).clamp(0, (count - rows).max(0));
        }
    }

    fn lock_color(&self) -> u32 {
        col::red()
    }

    /// Una perilla con su rótulo y su valor, dentro de `zone`.
    fn knob_cell(&mut self, c: &mut Canvas, zone: Rect, i: usize, focus: bool) {
        let Some(&p) = self.visible_params().get(i) else { return };
        let (sel, locked) = (focus && i == self.param, self.is_locked(p));
        if sel {
            skin::round_frame(c, zone, 3, tok::focus());
        }
        let value = self.target_value(p);
        let dragged = matches!(self.gui.drag, Some(Drag::Knob(d, ..)) if d == i);
        let lock = self.lock_color();
        let cx = zone.cx();
        text_c(c, cx, zone.y + 2, &self.label(p), if sel || dragged { col::acid() } else { col::mid() });
        let (ring, pointer) = if locked { (lock, lock) } else if dragged { (colors(self.track).0, tok::lit()) } else { (colors(self.track).0, tok::ink()) };
        param_knob(c, cx, zone.y + 34, 16, p, value, ring, pointer);
        self.macro_tag(c, zone, p);
        self.gui.hits.push((zone, Hit::Knob(i)));
        let shown = self.fmt_value(p, value);
        let at = Rect { x: zone.x, y: zone.y + 54, w: zone.w, h: 20 };
        self.knob_value(c, i, p, at, &shown, if locked { lock } else { col::bright() });
    }

    /// Una lista de `rows` filas con la opción elegida resaltada; la rueda y
    /// ↑↓ cambian de opción, y la lista sigue a la elegida.
    fn lfo_list(&mut self, c: &mut Canvas, at: Rect, rows: i32, i: usize, label: &str, focus: bool) {
        let Rect { x, y, w, .. } = at;
        let Some(&p) = self.visible_params().get(i) else { return };
        let (sel, locked) = (focus && i == self.param, self.is_locked(p));
        let lit = if locked { self.lock_color() } else { col::acid() };
        text(c, x, y, label, if sel { col::acid() } else { col::mid() });
        let area = Rect { x, y: y + 16, w, h: rows * 18 };
        let (value, count) = (self.target_value(p) as i32, p.info().max as i32 + 1);
        self.gui.hits.push((area, Hit::LfoList(i)));
        // La lista sólo sigue a la elegida cuando ésta cambia (con un clic, las
        // teclas o un lock); la rueda la corre sin tocarla.
        let (mut first, seen) = self.gui.lfo_view[i];
        let max_first = (count - rows).max(0);
        if first < 0 {
            first = value - rows / 2;
        } else if seen != value {
            first = first.clamp(value - rows + 1, value);
        }
        let first = first.clamp(0, max_first);
        self.gui.lfo_view[i] = (first, value);
        self.gui.lfo_rows[i] = rows;
        for row in 0..rows.min(count) {
            let o = first + row;
            let b = Rect { x, y: area.y + row * 18, w: w - 6, h: 18 };
            let chosen = o == value;
            skin::chip(c, b, chosen);
            let name: String = self.fmt_value(p, o as u8).chars().take(((b.w - 8) / 8) as usize).collect();
            text(c, b.x + 4, b.y + 1, &name, if chosen { lit } else { tok::label() });
            self.gui.hits.push((b, Hit::Choice(i, o as u8)));
        }
        if count > rows {
            let thumb = (area.h * rows / count).max(6);
            c.rect(x + w - 3, area.y, 3, area.h, col::line());
            c.rect(x + w - 3, area.y + (area.h - thumb) * first / (count - rows), 3, thumb, col::mid());
        }
        if sel {
            c.frame(area.x - 2, area.y - 2, area.w + 4, area.h + 4, col::acid());
        }
    }

    /// Un botón por cada opción, `per_row` por fila.
    fn lfo_buttons(&mut self, c: &mut Canvas, at: Rect, per_row: i32, i: usize, label: &str, focus: bool) {
        let Rect { x, y, w, .. } = at;
        let Some(&p) = self.visible_params().get(i) else { return };
        let (sel, locked) = (focus && i == self.param, self.is_locked(p));
        let lit = if locked { self.lock_color() } else { col::acid() };
        text(c, x, y, label, if sel { col::acid() } else { col::mid() });
        let (value, bw) = (self.target_value(p), (w - (per_row - 1) * 2) / per_row);
        let count = p.info().max as i32 + 1;
        for o in 0..count {
            let b = Rect { x: x + (o % per_row) * (bw + 2), y: y + 16 + (o / per_row) * 20, w: bw, h: 18 };
            let chosen = o == value as i32;
            skin::chip(c, b, chosen);
            let name = self.fmt_value(p, o as u8);
            text_c(c, b.cx(), b.y + 1, &name, if chosen { lit } else { tok::label() });
            self.gui.hits.push((b, Hit::Choice(i, o as u8)));
        }
        if sel {
            let rows = (count + per_row - 1) / per_row;
            c.frame(x - 2, y + 14, w + 4, rows * 20 + 2, col::acid());
        }
    }

    /// El recuadro con la onda del LFO `n`, corrida lo que diga PHS. Si es
    /// una de las T1..T8 se dibuja ahí con el ratón.
    fn draw_lfo_wave(&mut self, c: &mut Canvas, b: Rect, n: usize) {
        let wave = self.target_value(Param::lfo(n, LFO_WAVE));
        let phase = self.target_value(Param::lfo(n, LFO_PHASE));
        let editable = self.lfo_owner(n);
        skin::screen(c, b);
        if editable.is_some() {
            skin::round_frame(c, b, 2, midi_tint().0);
        }
        let mid = b.y + b.h / 2;
        c.rect(b.x + 1, mid, b.w - 2, 1, glass(0.2));
        for q in 1..4 {
            c.rect(b.x + b.w * q / 4, b.y + 1, 1, b.h - 2, col::panel());
        }
        let part = *self.part();
        let midi = is_midi(self.track);
        let color = if editable.is_some() { midi_tint().0 } else { col::acid() };
        let mut last = None;
        for px in 1..b.w - 1 {
            let frac = px as f32 / b.w as f32;
            // El azar se ve como ocho escalones.
            let rnd = ((((frac * 8.0) as u32 + 1).wrapping_mul(2_654_435_761) >> 8) & 255) as f32 / 127.5 - 1.0;
            let v = lfo_shape(&part, midi, wave, lfo_shift(frac, phase), rnd);
            let y = mid - (v * (b.h / 2 - 3) as f32).round() as i32;
            c.rect(b.x + px, y.min(mid), 1, (y - mid).abs() + 1, col::line());
            if let Some(prev) = last {
                c.line(b.x + px - 1, prev, b.x + px, y, color);
            }
            last = Some(y);
        }
        // Por dónde va la onda ahora, como el punto de la envolvente.
        if let Some(at) = self.lfo_at(self.track, n) {
            let rnd = ((((at * 8.0) as u32 + 1).wrapping_mul(2_654_435_761) >> 8) & 255) as f32 / 127.5 - 1.0;
            let v = lfo_shape(&part, midi, wave, lfo_shift(at, phase), rnd);
            let (x, y) = (b.x + 1 + (at * (b.w - 2) as f32) as i32, mid - (v * (b.h / 2 - 3) as f32).round() as i32);
            c.rect(x - 3, y - 3, 7, 7, col::bg());
            c.rect(x - 2, y - 2, 5, 5, col::bright());
        }
        self.gui.hits.push((b, Hit::LfoBox(n)));
        self.gui.lfo_boxes[n] = b;
        if let Some(owner) = editable {
            let ramped = self.part().tracks[owner].design_interp != 0;
            let mut x = b.x + b.w;
            for (kind, label) in [(1, "CLEAR"), (0, "RAMP")] {
                let zone = chip(c, &mut x, b.y + b.h + 4, label, kind == 0 && ramped, midi_tint().0);
                self.gui.hits.push((zone, Hit::LfoButton(n, kind)));
            }
        }
    }

    /// Las perillas de la página (o del efecto elegido) dentro de `r`.
    fn draw_knob_row(&mut self, c: &mut Canvas, r: Rect, focus: bool) {
        let params = self.visible_params();
        let cw = ((r.w - 16) / params.len().max(8) as i32).min(128);
        let env = envelope_slot(r, cw, &params);
        for (i, &p) in params.iter().enumerate() {
            // Las que siguen a REL, después del recuadro de la envolvente.
            let shift = env.filter(|&(after, _)| i > after).map_or(0, |(_, b)| b.w + 24);
            let zone = Rect { x: r.x + 8 + i as i32 * cw + 4 + shift, y: r.y + 32, w: cw - 8, h: 92 };
            let cx = zone.x + zone.w / 2;
            let (sel, locked) = (focus && i == self.param, self.is_locked(p));
            if sel {
                skin::round_frame(c, zone, 3, tok::focus());
            }
            let info = p.info();
            let value = self.target_value(p);
            let lock = col::red();
            let dragged = matches!(self.gui.drag, Some(Drag::Knob(d, ..)) if d == i);
            text_c(c, cx, zone.y + 4, &self.label(p), if sel || dragged { col::acid() } else { col::mid() });
            let (ring, pointer) = if locked { (lock, lock) } else if dragged { (colors(self.track).0, tok::lit()) } else { (colors(self.track).0, tok::ink()) };
            self.macro_tag(c, zone, p);
            self.gui.hits.push((zone, Hit::Knob(i)));
            let lit = if locked { lock } else { col::acid() };
            // Opción de un efecto (hasta tres): nombres, cuál está elegida y
            // si es la pendiente de un filtro, que lleva su dibujo.
            let fx_choice = p.fx_slot().and_then(|(slot, n)| {
                let entry = self.fx_entry(slot)?;
                let teleplug::ParamKind::Choice { options } = &entry.params.get(n)?.kind else { return None };
                let slope = matches!(entry.graph, Some(crate::fx::FxGraph::Filter { slope: Some(s), .. }) if s == n);
                (options.len() <= 3).then(|| (options.clone(), entry.plain(n, value) as usize, slope))
            });
            // Interruptor de un efecto: su id, para el dibujo.
            let fx_toggle = p.fx_slot().and_then(|(slot, n)| {
                let info = self.fx_entry(slot)?.params.get(n)?;
                matches!(info.kind, teleplug::ParamKind::Toggle).then(|| info.id.clone())
            });
            match p {
                // Sí o no: una llave, con su dibujo si se lo conoce.
                _ if fx_toggle.is_some() => {
                    let on = value >= 64;
                    let drawn = fx_icon(c, cx - 32, zone.y + 39, fx_toggle.as_deref().unwrap_or(""), if on { lit } else { col::mid() });
                    let b = Rect { x: if drawn { cx - 12 } else { cx - 20 }, y: zone.y + 35, w: 40, h: 18 };
                    tele_ui::fxdraw::switch(c, b, on, lit);
                    text_c(c, cx, zone.y + 70, &self.fmt_value(p, value), if locked { lock } else { col::bright() });
                    self.gui.hits.push((Rect { x: b.x - 22, y: b.y - 4, w: b.w + 24, h: b.h + 8 }, Hit::Choice(i, if on { 0 } else { 127 })));
                }
                _ if fx_choice.is_some() => {
                    let (options, current, slope) = fx_choice.unwrap_or_default();
                    let bw = (zone.w - 6).min(76);
                    let top = zone.y + 28 + (3 - options.len() as i32) * 10;
                    for (o, name) in options.iter().enumerate() {
                        let b = Rect { x: cx - bw / 2, y: top + o as i32 * 20, w: bw, h: 18 };
                        let chosen = o == current;
                        skin::chip(c, b, chosen);
                        let ink = if chosen { lit } else { col::mid() };
                        let known = !slope && fx_icon(c, b.x + (b.w - 16 - text_w(name)).max(4) / 2, b.y + 4, name, ink);
                        let room = if slope || known { 16 } else { 0 };
                        let lx = b.x + (b.w - room - text_w(name)).max(4) / 2;
                        if slope {
                            // Un corte: suave para 12 dB, empinado para 24.
                            let ink = if chosen { lit } else { col::mid() };
                            let knee = if o == 0 { 4 } else { 7 };
                            c.line(lx, b.y + 6, lx + knee, b.y + 6, ink);
                            c.line(lx + knee, b.y + 6, lx + if o == 0 { 12 } else { 10 }, b.y + 14, ink);
                        }
                        text(c, lx + room, b.y + 1, name, if chosen { lit } else { tok::label() });
                        // El valor de perilla que cae en esa opción.
                        let v = (o as f32 / (options.len().max(2) - 1) as f32 * 127.0).round() as u8;
                        self.gui.hits.push((b, Hit::Choice(i, v)));
                    }
                }
                // Pocas opciones: un botón por cada una, con su dibujo.
                Param::Mode | Param::Dir | Param::Loop | Param::ArpMode => {
                    let cols = if matches!(p, Param::Dir | Param::Loop) { 1 } else { 2 };
                    let bw = if cols == 2 { (zone.w - 8) / 2 } else { (zone.w - 6).min(76) };
                    let x0 = cx - (bw * cols + 2 * (cols - 1)) / 2;
                    for o in 0..=info.max {
                        let b = Rect { x: x0 + (o as i32 % cols) * (bw + 2), y: zone.y + 28 + (o as i32 / cols) * 20, w: bw, h: 18 };
                        let chosen = o == value;
                        skin::chip(c, b, chosen);
                        let name = self.fmt_value(p, o);
                        let lx = b.x + (b.w - 16 - text_w(&name)).max(4) / 2;
                        icon(c, lx, b.y + 4, p, o, if chosen { lit } else { col::mid() });
                        text(c, lx + 16, b.y + 1, &name, if chosen { lit } else { tok::label() });
                        self.gui.hits.push((b, Hit::Choice(i, o)));
                    }
                }
                // Sí o no: una llave.
                Param::Leg | Param::Arp => {
                    let on = value > 0;
                    let b = Rect { x: cx - 20, y: zone.y + 35, w: 40, h: 18 };
                    tele_ui::fxdraw::switch(c, b, on, lit);
                    text_c(c, cx, zone.y + 70, &self.fmt_value(p, value), if locked { lock } else { col::bright() });
                    self.gui.hits.push((Rect { x: b.x - 4, y: b.y - 4, w: b.w + 6, h: b.h + 8 }, Hit::Choice(i, !on as u8)));
                }
                _ => {
                    param_knob(c, cx, zone.y + 44, 19, p, value, ring, pointer);
                    let shown: String = self.fmt_value(p, value).chars().take((zone.w / 8) as usize).collect();
                    let at = Rect { x: zone.x, y: zone.y + 68, w: zone.w, h: 20 };
                    self.knob_value(c, i, p, at, &shown, if locked { lock } else { col::bright() });
                }
            }
            // Selector de la forma de la pendiente: tres casillas con el
            // dibujo de cada curva; la elegida, encendida.
            if let Some(sp) = shape_of(p) {
                let (current, on) = (self.target_value(sp), self.is_locked(sp));
                let lit = if on { lock } else { col::acid() };
                for shape in 0..3u8 {
                    let b = Rect { x: cx + 26, y: zone.y + 22 + shape as i32 * 15, w: 18, h: 14 };
                    let chosen = shape == current;
                    skin::chip(c, b, chosen);
                    // La curva: sube en el ataque, baja en las otras.
                    let (w, h) = (b.w - 7, b.h - 7);
                    let at = |k: i32| {
                        let done = shaped(shape, p == Param::Atk, k as f32 / w as f32);
                        let level = if p == Param::Atk { done } else { 1.0 - done };
                        (b.x + 3 + k, b.y + 3 + h - (h as f32 * level).round() as i32)
                    };
                    for k in 0..w {
                        let (from, to) = (at(k), at(k + 1));
                        c.line(from.0, from.1, to.0, to.1, if chosen { lit } else { col::mid() });
                    }
                    self.gui.hits.push((b, Hit::Shape(i, shape)));
                }
            }
        }
        // (Un VST sin perillas asignadas lo dice en su cabecera.)
        if params.is_empty() && self.fx_page().and_then(|s| self.vst_at(s)).is_none() {
            text(c, r.x + 16, r.y + 60, t(if self.fx_chain().is_empty() { "tt.fx_none" } else { "tt.empty_slot" }), col::dim());
        }
        // En la página de la envolvente, su curva justo después de REL.
        if let Some((_, b)) = env {
            self.draw_envelope(c, b);
        }
    }

    /// El switch de un efecto de la cadena: lo apaga o lo vuelve a prender.
    fn switch_fx(&mut self, slot: usize) {
        let off = !self.fx_is_off(slot);
        self.set_fx_off(slot, off);
        let name = self.fx_entry(slot).map_or("—".to_string(), |e| e.name.clone());
        self.message = format!("{name} · {}", t(if off { "tt.fx_switched_off" } else { "tt.fx_switched_on" }));
    }

    /// En la página FX, el efecto elegido es uno que existe.
    fn sync_fx_mode(&mut self) {
        if self.fx_page().is_some() {
            let chain = self.fx_chain();
            if !chain.contains(&self.gui.fx_node) {
                self.gui.fx_node = chain.first().copied().unwrap_or(0);
                self.clamp_cursor();
            }
        }
    }

    /// La cadena de efectos de la pista: sample → efectos → salida. Cada
    /// efecto es un nodo que se elige, se cambia o se quita.
    fn draw_chain(&mut self, c: &mut Canvas, r: Rect) {
        let (color, _) = colors(self.track);
        let (y, h, gap) = (r.y + 34, 52, 30);
        let mut x = r.x + 20;
        let arrow = |c: &mut Canvas, x: i32| {
            let my = y + h / 2;
            c.line(x - gap + 2, my, x - 3, my, col::mid());
            c.line(x - 3, my, x - 8, my - 4, col::mid());
            c.line(x - 3, my, x - 8, my + 4, col::mid());
        };
        let node = |c: &mut Canvas, x: i32, w: i32, label: &str, name: &str, frame: u32, bg: u32, ink: u32| {
            // Cada nodo es una tecla: el elegido queda apretado, con su contorno.
            let on = bg == cursor_bg();
            skin::key(c, Rect { x, y, w, h }, on);
            if on {
                skin::round_frame(c, Rect { x: x - 2, y: y - 2, w: w + 4, h: h + 4 }, 4, frame);
            }
            text(c, x + 10, y + 6, label, tok::label_dim());
            let shown: String = name.chars().take(((w - 20) / 8) as usize).collect();
            text(c, x + 10, y + 27, &shown, ink);
        };
        // De dónde viene: el sample de la pista.
        let sample = self.fmt_value(Param::Smpl, self.part().tracks[self.track].params[Param::Smpl as usize]);
        node(c, x, 132, &track_label(self.track), &sample, color, col::panel2(), col::fg());
        x += 132 + gap;
        let chain = self.fx_chain();
        let chosen = self.fx_page();
        let (first, pitch) = (x, 148 + gap);
        for (i, &slot) in chain.iter().enumerate() {
            arrow(c, x);
            let on = chosen == Some(slot);
            let name = self.fx_entry(slot).map_or("—".to_string(), |e| e.name.clone());
            let zone = Rect { x, y, w: 148, h };
            // El que se está arrastrando deja su hueco apagado: va en la silueta.
            let lifted = matches!(self.gui.drag, Some(Drag::FxNode(s, _, _, _, true)) if s == slot);
            let off = self.fx_is_off(slot);
            if lifted {
                node(c, x, zone.w, &format!("FX {}", i + 1), &name, col::line(), col::panel(), col::dim());
            } else {
                // Apagado, su nombre queda en gris.
                node(c, x, zone.w, &format!("FX {}", i + 1), &name, if on { col::acid() } else { col::mid() }, if on { cursor_bg() } else { col::panel2() }, if off { col::dim() } else { col::bright() });
            }
            // Con el foco en el nodo (y no en una perilla), sus esquinas.
            if on && !lifted && self.gui.area == Area::Knobs && self.gui.fx_focus {
                focus_frame(c, zone);
            }
            self.gui.hits.push((zone, Hit::FxNode(slot)));
            // Quitar.
            let del = Rect { x: x + zone.w - 20, y: y + 3, w: 17, h: 17 };
            text_c(c, del.x + del.w / 2, del.y, "×", if on { col::acid() } else { col::mid() });
            self.gui.hits.push((del, Hit::FxRemove(slot)));
            // Su switch: la luz dice si está prendido.
            let switch = Rect { x: del.x - 30, y: y + 3, w: 26, h: 17 };
            skin::led(c, Rect { x: switch.x + 6, y: switch.y + 7, w: 14, h: 4 }, (!off).then_some(color));
            self.gui.hits.push((switch, Hit::FxSwitch(slot)));
            x += zone.w + gap;
        }
        if chain.len() < FX_SLOTS {
            arrow(c, x);
            let zone = Rect { x, y: y + 8, w: 36, h: h - 16 };
            c.frame(zone.x, zone.y, zone.w, zone.h, col::acid());
            text_c(c, zone.x + zone.w / 2, zone.y + 9, "+", col::acid());
            self.gui.hits.push((zone, Hit::FxAdd));
            x += zone.w + gap;
        }
        arrow(c, x);
        node(c, x, 100, "OUT", "VOL · PAN", col::mid(), col::panel2(), col::fg());
        // Arrastrando un efecto: su silueta sigue al ratón y una marca dice
        // entre cuáles va a quedar.
        if let Some(Drag::FxNode(slot, from, now, _, true)) = self.gui.drag
            && let Some(i) = chain.iter().position(|&s| s == slot)
        {
            let centers = (0..chain.len()).filter(|&k| k != i).map(|k| first + k as i32 * pitch + 74);
            let to = fx_drop(centers, now);
            if to != i {
                let mx = first + (if to > i { to + 1 } else { to }) as i32 * pitch - gap / 2;
                c.rect(mx - 1, y - 5, 3, h + 10, col::acid());
            }
            let gx = first + i as i32 * pitch + now - from;
            let name = self.fx_entry(slot).map_or("—".to_string(), |e| e.name.clone());
            node(c, gx, 148, &format!("FX {}", to + 1), &name, col::acid(), cursor_bg(), col::bright());
            c.frame(gx + 1, y + 1, 146, h - 2, col::acid());
        }
    }

    /// Recuadro con las perillas del efecto elegido en la cadena.
    fn draw_fx(&mut self, c: &mut Canvas, r: Rect) {
        let focus = self.gui.area == Area::Knobs;
        let chain = self.fx_chain();
        let title = match self.fx_page().filter(|s| chain.contains(s)) {
            Some(slot) => {
                let n = chain.iter().position(|&s| s == slot).unwrap_or(0) + 1;
                format!("FX {n} · {}", self.fx_entry(slot).map_or("—".to_string(), |e| e.name.to_uppercase()))
            }
            None => "FX".to_string(),
        };
        panel(c, r, &title.to_lowercase(), focus);
        match self.fx_page().filter(|s| chain.contains(s)).and_then(|s| self.vst_at(s)) {
            Some(i) => self.draw_vst_bar(c, r, i, text_w(&title)),
            None => text_r(c, r.x + r.w - 8, r.y + 7, &format!("enter: {}", t("tt.next_fx")), col::dim()),
        }
        self.draw_knob_row(c, r, focus && !self.node_focus());
        // La curva del efecto, si la declara, a la derecha de sus perillas.
        let knobs = self.visible_params().len() as i32;
        let cw = ((r.w - 16) / knobs.max(8)).min(128);
        let x = r.x + 8 + knobs * cw + 20;
        let w = (r.x + r.w - 12 - x).min(520);
        self.draw_response(c, Rect { x: r.x + r.w - 12 - w, y: r.y + 30, w, h: 94 });
    }

    /// Respuesta en frecuencia del efecto elegido (20 Hz a 20 kHz, de +24 a
    /// -36 dB), con los valores que tienen sus perillas.
    fn draw_response(&self, c: &mut Canvas, r: Rect) {
        let Some(slot) = self.fx_page() else { return };
        let Some(entry) = self.fx_entry(slot) else { return };
        let Some(crate::fx::FxGraph::Filter { hp, lp, reso, slope }) = entry.graph else { return };
        if r.w < 160 {
            return;
        }
        let raw = |n: Option<usize>| n.map(|n| (n, self.target_value(Param::fx(slot, n))));
        // El pasa-altos en su mínimo y el pasa-bajos en su máximo no actúan.
        let hp_hz = raw(hp).filter(|&(_, v)| v > 0).map(|(n, v)| entry.plain(n, v));
        let lp_hz = raw(lp).filter(|&(_, v)| v < 127).map(|(n, v)| entry.plain(n, v));
        let q = raw(reso).map_or(0.0, |(n, v)| entry.plain(n, v) / 100.0);
        let steep = raw(slope).is_some_and(|(n, v)| entry.plain(n, v) >= 0.5);
        let locked = [hp, lp, reso, slope].into_iter().flatten().any(|n| self.is_locked(Param::fx(slot, n)));
        let color = match (locked, self.target) {
            (false, _) => col::acid(),
            (true, Target::Scene(_)) => col::red(),
            (true, _) => col::red(),
        };
        tele_ui::fxdraw::filter_response(c, r, hp_hz, lp_hz, q, steep, color);
    }

    /// Menú de plugins: para agregar un efecto o cambiar el de un nodo.
    /// El menú que asigna un parámetro a una de las perillas de la miniatura:
    /// cada fila dice qué tiene esa perilla ahora.
    fn draw_macro_menu(&mut self, c: &mut Canvas) {
        let Some((p, x, y)) = self.gui.macro_menu else { return };
        let title = t("tt.macro_pick").replace("{param}", &self.label(p));
        let (w, ch) = ((text_w(&title) + 16).max(248), 22);
        let h = 26 + (MACROS as i32 + 1) * ch + 10;
        let (x, y) = (x.min(c.w as i32 - w - 8).max(8), y.min(c.h as i32 - h - 30).max(8));
        skin::sheet(c, Rect { x, y, w, h });
        skin::panel(c, Rect { x: x + 3, y: y + 23, w: w - 6, h: h - 26 });
        text(c, x + 8, y + 4, &title, col::bright());
        for k in 0..MACROS {
            let row = Rect { x: x + 4, y: y + 26 + k as i32 * ch, w: w - 8, h: ch - 2 };
            // En verde, la que ya tiene este parámetro y la que está bajo el ratón.
            let on = self.macros()[k] == Some((self.track, p)) || self.gui.macro_hover == Some(k + 1);
            skin::chip(c, row, on);
            text(c, row.x + 8, row.y + 2, &macro_name(k).to_string(), if on { tok::lit() } else { tok::ink() });
            let (holds, ink) = match (self.macros()[k], self.macro_label(k)) {
                (Some((track, _)), Some(label)) => (format!("{} {label}", track_label(track)), col::fg()),
                _ => (t("tt.macro_free").to_string(), col::dim()),
            };
            text(c, row.x + 32, row.y + 2, &holds, if on { tok::lit() } else { ink });
            self.gui.hits.push((row, Hit::MacroPick(k + 1)));
        }
        let row = Rect { x: x + 4, y: y + 32 + MACROS as i32 * ch, w: w - 8, h: ch - 2 };
        let on = self.gui.macro_hover == Some(0);
        skin::chip(c, row, on);
        text(c, row.x + 8, row.y + 2, t("tt.macro_reset"), if on { tok::lit() } else { tok::label_dim() });
        self.gui.hits.push((row, Hit::MacroPick(0)));
    }

    /// La marca de una perilla que también está en la miniatura: cuál es.
    fn macro_tag(&self, c: &mut Canvas, zone: Rect, p: Param) {
        if let Some(k) = self.macro_of(self.track, p) {
            text(c, zone.x + 3, zone.y + 20, &macro_name(k).to_string(), colors(self.track).0);
        }
    }

    /// El VST de la perilla `p`, si es de uno que está asignando perillas.
    fn vst_knob_assigning(&self, p: Param) -> Option<usize> {
        let (slot, _) = p.fx_slot()?;
        self.vst_at(slot).filter(|&i| self.vsts[i].assign && !self.node_focus())
    }

    /// Los botones de un VST, en la cabecera de su panel: abrir su ventana,
    /// asignar perillas, guardar un preset y el visor del preset elegido.
    fn draw_vst_bar(&mut self, c: &mut Canvas, r: Rect, i: usize, title_w: i32) {
        let v = &self.vsts[i];
        let (open, assign, preset) = (v.plugin.as_ref().is_some_and(|p| p.editor_open()), v.assign, v.preset.clone());
        let (error, knobs) = (v.error.clone(), v.knobs.iter().flatten().count());
        let naming = self.gui.vst_naming.clone();
        let y = r.y + 5;
        let mut x = r.x + 20 + title_w + 16;
        for (label, hit, on, color) in [("open", Hit::VstOpen, open, tok::lit()), ("assign", Hit::VstAssign, assign, col::red()), ("save", Hit::VstSave, naming.is_some(), tok::lit())] {
            let zone = chip_from(c, &mut x, y, label, on, color);
            self.gui.hits.push((zone, hit));
        }
        let b = Rect { x: x + 6, y: y - 1, w: 264, h: 19 };
        skin::screen(c, b);
        let mut note = String::new();
        match &naming {
            Some(name) => {
                skin::round_frame(c, b, 2, tok::focus());
                let shown: String = name.chars().rev().take(30).collect::<Vec<_>>().into_iter().rev().collect();
                text(c, b.x + 6, b.y + 1, &format!("{shown}_"), tok::lit());
                note = t("vst.name_hint").to_string();
            }
            None => {
                let name = if preset.is_empty() { "preset —".to_string() } else { preset.to_lowercase() };
                let shown: String = name.chars().take(29).collect();
                text(c, b.x + 6, b.y + 1, &shown, if preset.is_empty() { col::dim() } else { tok::lit() });
                text_r(c, b.x + b.w - 6, b.y + 1, "▾", col::mid());
                self.gui.hits.push((b, Hit::VstPreset));
                if let Some((_, at)) = self.gui.vst_list.as_mut() {
                    *at = b;
                }
            }
        }
        if let Some(e) = error {
            note = format!("{} · {e}", t("vst.not_loaded"));
        } else if note.is_empty() && assign {
            note = t("vst.assigning").to_string();
        } else if note.is_empty() && knobs == 0 {
            note = t("vst.assign_hint").to_string();
        }
        let room = ((r.x + r.w - 76 - (b.x + b.w + 12)) / 8).max(0) as usize;
        let shown: String = note.chars().take(room).collect();
        text(c, b.x + b.w + 12, r.y + 7, &shown, if assign && naming.is_none() { col::red() } else { col::dim() });
        text_r(c, r.x + r.w - 8, r.y + 7, &format!("{knobs} / {FX_PARAMS}"), col::dim());
    }

    /// La lista de presets de un VST, colgando de su visor.
    fn draw_vst_list(&mut self, c: &mut Canvas) {
        let Some((names, at)) = self.gui.vst_list.clone() else { return };
        let current = self.fx_page().and_then(|s| self.vst_at(s)).map(|i| self.vsts[i].preset.clone()).unwrap_or_default();
        let rh = 22;
        let sheet = Rect { x: at.x, y: at.y + at.h + 3, w: at.w, h: names.len().max(1) as i32 * rh + 8 };
        skin::sheet(c, sheet);
        skin::panel(c, Rect { x: sheet.x + 3, y: sheet.y + 3, w: sheet.w - 6, h: sheet.h - 6 });
        if names.is_empty() {
            text(c, sheet.x + 12, sheet.y + 6, t("vst.no_presets"), col::dim());
        }
        for (k, name) in names.iter().enumerate() {
            let row = Rect { x: sheet.x + 4, y: sheet.y + 4 + k as i32 * rh, w: sheet.w - 8, h: rh - 2 };
            let on = *name == current;
            skin::chip(c, row, on);
            let shown: String = name.to_lowercase().chars().take(28).collect();
            text(c, row.x + 8, row.y + 2, &shown, if on { tok::lit() } else { tok::label() });
            self.gui.hits.push((row, Hit::VstPresetPick(k)));
        }
    }

    /// Menú de plugins. La última fila de los de fábrica entra a los VST:
    /// primero las marcas y, dentro de cada una, sus plugins; las listas
    /// largas corren con la rueda.
    fn draw_fx_menu(&mut self, c: &mut Canvas) {
        let Some((slot, x, y)) = self.gui.fx_menu else {
            (self.gui.fx_level, self.gui.fx_top) = (FxLevel::Root, 0);
            return;
        };
        let current = slot.map(|s| self.part().tracks[self.track].fx[s] as usize);
        // Cada fila: nombre, aclaración a la derecha, qué hace y si es el puesto.
        let mut rows: Vec<(String, String, Option<Hit>, bool)> = Vec::new();
        let back = |level: FxLevel| ("< ..".to_string(), String::new(), Some(Hit::FxGo(level)), false);
        let mut title = t("tt.fx_pick").to_string();
        match self.gui.fx_level {
            FxLevel::Root => {
                rows.extend(self.catalog.entries.iter().take(self.fx_native).enumerate().map(|(i, e)| (e.name.clone(), String::new(), Some(Hit::FxPick(i)), current == Some(i))));
                rows.push((t("vst.menu").to_string(), ">".into(), Some(Hit::FxGo(FxLevel::Vendors)), false));
            }
            level => {
                let catalog = tele_vst::shared::catalog();
                let vendors = tele_vst::shared::vendors(&catalog);
                title = "vst".into();
                match level {
                    FxLevel::Plugins(v) => {
                        rows.push(back(FxLevel::Vendors));
                        if let Some(vendor) = vendors.get(v) {
                            if !vendor.is_empty() {
                                title = vendor.to_lowercase().chars().take(22).collect();
                            }
                            rows.extend(tele_vst::shared::of_vendor(&catalog, vendor).into_iter().map(|i| (catalog[i].name.clone(), catalog[i].format.tag().to_string(), Some(Hit::FxVst(i)), false)));
                        }
                    }
                    _ => {
                        rows.push(back(FxLevel::Root));
                        if vendors.is_empty() {
                            rows.push((t("vst.empty").to_string(), String::new(), None, false));
                        }
                        rows.extend(vendors.iter().enumerate().map(|(i, v)| {
                            let name = if v.is_empty() { t("vst.no_vendor").to_string() } else { v.clone() };
                            (name, tele_vst::shared::of_vendor(&catalog, v).len().to_string(), Some(Hit::FxGo(FxLevel::Plugins(i))), false)
                        }));
                    }
                }
            }
        }
        let (w, ch) = (if self.gui.fx_level == FxLevel::Root { 176 } else { 288 }, 22);
        let fit = (((c.h as i32 - 30 - 8 - 30) / ch).max(4) as usize).min(rows.len());
        self.gui.fx_top = self.gui.fx_top.min(rows.len() - fit);
        (self.gui.fx_rows, _) = (rows.len(), ());
        let top = self.gui.fx_top;
        let h = 26 + fit as i32 * ch + 4;
        let (x, y) = (x.min(c.w as i32 - w - 8).max(8), y.min(c.h as i32 - h - 30).max(8));
        skin::sheet(c, Rect { x, y, w, h });
        skin::panel(c, Rect { x: x + 3, y: y + 23, w: w - 6, h: h - 26 });
        text(c, x + 8, y + 4, &title, col::bright());
        if rows.len() > fit {
            text_r(c, x + w - 8, y + 4, &format!("{}-{} / {}", top + 1, top + fit, rows.len()), col::dim());
        }
        for (line, (name, tag, hit, on)) in rows.into_iter().skip(top).take(fit).enumerate() {
            let row = Rect { x: x + 4, y: y + 26 + line as i32 * ch, w: w - 8, h: ch - 2 };
            skin::chip(c, row, on);
            let room = ((row.w - 16 - if tag.is_empty() { 0 } else { text_w(&tag) + 12 }) / 8).max(4) as usize;
            let shown: String = name.to_lowercase().chars().take(room).collect();
            text(c, row.x + 8, row.y + 2, &shown, if on { tok::lit() } else if hit.is_none() { col::dim() } else { tok::label() });
            text_r(c, row.x + row.w - 8, row.y + 2, &tag, col::dim());
            if let Some(hit) = hit {
                self.gui.hits.push((row, hit));
            }
        }
    }

    /// Curva de la envolvente de volumen como queda con ATK, HOLD, SUS y REL
    /// (con los locks del paso o la scene elegidos).
    fn draw_envelope(&self, c: &mut Canvas, r: Rect) {
        if r.w < 80 {
            return;
        }
        let v = |p: Param| self.target_value(p) as f32 / 127.0;
        let (atk, hold, dec, sus, rel) = (v(Param::Atk), v(Param::Hold), v(Param::Dec), v(Param::Sus), v(Param::Rel));
        skin::screen(c, r);
        let (left, base, top) = (r.x + 6, r.y + r.h - 7, r.y + 8);
        let level = |l: f32| base - ((base - top) as f32 * l) as i32;
        // Cada tramo ocupa hasta un cuarto del ancho; el resto es el nivel sostenido.
        let seg = (r.w - 12) / 4;
        let end = r.x + r.w - 7;
        let x1 = left + (seg as f32 * atk) as i32;
        let forever = hold >= 1.0;
        let color = if LOCKABLE_ENV.iter().any(|&p| self.is_locked(p)) {
            col::red()
        } else {
            col::acid()
        };
        // Puntos de la curva: ataque, hold, caída a SUS y soltar. REL dice
        // cuánto tarda en apagarse desde el sustain: en 0 se corta ahí mismo y
        // al máximo no se apaga (línea plana hasta el final).
        let infinite = self.target_value(Param::Rel) >= 127;
        let x2 = if forever { end } else { x1 + (seg as f32 * hold) as i32 };
        let x3 = if forever { end } else { x2 + (seg as f32 * dec * (1.0 - sus)).max(1.0) as i32 };
        let sus_y = if forever { top } else { level(sus) };
        let last = if forever || sus == 0.0 {
            (x3, sus_y)
        } else if infinite {
            (end, sus_y)
        } else {
            (x3 + ((end - x3) as f32 * rel * sus) as i32, base)
        };
        let points = [(left, base), (x1, top), (x2, top), (x3, sus_y), (x3, sus_y), last];
        // Forma de cada tramo (sólo las pendientes la tienen).
        let shapes = [self.target_value(Param::AtkShape), 0, self.target_value(Param::DecShape), 0, self.target_value(Param::RelShape)];
        let on_curve = |i: usize, t: f32| {
            let (a, b): ((i32, i32), (i32, i32)) = (points[i], points[i + 1]);
            let s = shaped(shapes[i], i == 0, t);
            (a.0 + ((b.0 - a.0) as f32 * t).round() as i32, a.1 + ((b.1 - a.1) as f32 * s).round() as i32)
        };
        for i in 0..5 {
            if points[i] == points[i + 1] {
                continue;
            }
            let n = if shapes[i] == 0 || points[i].1 == points[i + 1].1 { 1 } else { 16 };
            for k in 0..n {
                let (a, b) = (on_curve(i, k as f32 / n as f32), on_curve(i, (k + 1) as f32 / n as f32));
                c.line(a.0, a.1, b.0, b.1, color);
            }
        }
        // Marcas donde empieza cada tramo.
        for x in [left, x1, x2, x3] {
            c.line(x, base + 2, x, base + 4, col::mid());
        }
        // Por dónde va la envolvente de la voz que suena.
        if let Some((stage, done)) = self.envelope_at(self.track) {
            let (x, y) = on_curve((stage as usize).min(4), done);
            c.rect(x - 3, y - 3, 7, 7, col::bg());
            c.rect(x - 2, y - 2, 5, 5, col::bright());
        }
    }

    /// Un carril con los 64 pasos de la página a la vista. `big` escribe más
    /// dentro de cada paso.
    #[allow(clippy::too_many_arguments)]
    fn draw_lane(&mut self, c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, track: usize, playhead: i32, big: bool) {
        let (color, dark) = colors(track);
        let length = self.pat().track_len(track);
        let cursor = track == self.track;
        let first = self.gui.page * PAGE;
        for i in 0..PAGE {
            let s = first + i;
            let (sx, sw) = (lane_x(x, w, i), lane_w(w, i));
            let trig = self.trig(track, s);
            let (inside, muted) = (s < length, self.silenced(track));
            let sounding = trig.on && inside && !muted;
            if big {
                // Un pad por paso: encendido con su trig (tenue si la pista
                // está callada), y el que suena, con su borde de luz.
                let state = if !inside { skin::Pad::Dead } else if sounding { skin::Pad::Lit } else if trig.on { skin::Pad::Dim } else { skin::Pad::Off };
                let ink = skin::pad(c, Rect { x: sx, y, w: sw - 2, h }, color, state, playhead == s as i32);
                // Como las teclas de la miniatura: su número en el compás,
                // subrayado (en letra chica, para que entren los de dos
                // cifras), más claro el de cada negra y con su recuadro.
                let label = (i % 16 + 1).to_string();
                if inside {
                    let pad = Rect { x: sx, y, w: sw - 2, h };
                    if i % 4 == 0 {
                        skin::pad_mark(c, pad, state, ink);
                    }
                    let ink = if state == skin::Pad::Off && i % 4 == 0 { tok::label() } else { ink };
                    let (cx, ty, lw) = (pad.cx(), y + (h - 12) / 2 - 1, tele_gfx::widgets::small_w(&label));
                    tele_gfx::widgets::small_c(c, cx, ty, &label, ink);
                    c.rect(cx - lw / 2, ty + 14, lw - 1, 1, ink);
                }
            } else {
                c.rect(sx, y, sw - 2, h, if !inside { tok::groove() } else if i % 4 == 0 { col::panel2() } else { off_bg() });
                if trig.on {
                    c.rect(sx, y, sw - 2, h, if sounding { color } else { dark });
                }
                if playhead == s as i32 {
                    c.frame(sx - 1, y - 1, sw, h + 2, tok::ink());
                }
            }
            if trig.has_locks() {
                let (lw, lh) = if big { (5, 5) } else { (3, 3) };
                c.rect(sx + (sw - 2 - lw) / 2, y + if big { 4 } else { 2 }, lw, lh, if big && sounding { skin::mix(color, skin::over(color), 0.75) } else { tok::alert() });
            }
            if cursor && s == self.gui.step {
                // Con la página elegida, el foco está en ella: el paso queda tenue.
                let lit = self.gui.area == Area::Seq && !self.gui.page_focus;
                skin::round_frame(c, Rect { x: sx - 2, y: y - 2, w: sw + 2, h: h + 4 }, 4, if lit { tok::focus() } else { tok::label_dim() });
            }
            self.gui.hits.push((Rect { x: sx - 1, y, w: sw, h }, Hit::Step(track, s)));
        }
        // Fin de la pista, si cae en esta página.
        if length > first && length <= first + PAGE {
            let ex = lane_end(x, w, length - first);
            let held = matches!(self.gui.drag, Some(Drag::Length(t, ..)) if t == track);
            let shade = if held { col::bright() } else { end_ink() };
            c.rect(ex - 1, y - 3, 3, h + 6, shade);
            c.rect(ex - 3, y - 5, 7, 3, shade);
            self.gui.hits.push((Rect { x: ex - 5, y: y - 5, w: 11, h: h + 8 }, Hit::End(track, x, w)));
        }
    }

    /// Las páginas de la pista elegida: cuál se ve, cuál suena y qué tienen.
    fn draw_pages(&mut self, c: &mut Canvas, x: i32, y: i32, w: i32, playhead: i32) {
        let track = self.track;
        let (color, _) = colors(track);
        let pages = self.pat().track_pages(track);
        let length = self.pat().track_len(track);
        for page in 0..MAX_PAGES {
            let (a, b) = (x + page as i32 * w / MAX_PAGES as i32, x + (page as i32 + 1) * w / MAX_PAGES as i32);
            let r = Rect { x: a, y, w: b - a - 4, h: 16 };
            let used = page < pages;
            let viewed = page == self.gui.page;
            // Cada página, en su huequito; la que se ve, con el fondo de lo elegido.
            skin::inlay(c, r, 2, if viewed { cursor_bg() } else if used { tok::well() } else { tok::groove() });
            // Con el foco en la página (lo que se copia), su contorno.
            if viewed && self.gui.page_focus && self.gui.area == Area::Seq {
                skin::round_frame(c, Rect { x: r.x - 1, y: r.y - 1, w: r.w + 2, h: r.h + 2 }, 2, col::acid());
            }
            text(c, r.x + 4, r.y, &(page + 1).to_string(), if viewed { tok::lit() } else if used { tok::label_dim() } else { tok::edge() });
            if used {
                // Miniatura: una raya por paso con trig.
                let tx = |i: usize| r.x + 16 + i as i32 * (r.w - 20) / PAGE as i32;
                for i in 0..PAGE {
                    let s = page * PAGE + i;
                    if s < length && self.trig(track, s).on {
                        c.rect(tx(i), r.y + 4, (tx(i + 1) - tx(i)).max(1), 8, color);
                    }
                }
                if playhead >= 0 && playhead as usize / PAGE == page {
                    let i = playhead as usize % PAGE;
                    c.rect(tx(i), r.y + 2, 1, 12, tok::ink());
                }
                self.gui.hits.push((r, Hit::SeqPage(page)));
            }
        }
    }

    fn draw_seq(&mut self, c: &mut Canvas, r: Rect, playing: bool) {
        let focus = self.gui.area == Area::Seq;
        panel(c, r, t("tt.sequencer"), focus);
        let track = self.track;
        let (color, _) = colors(track);
        let label = format!("STEP {}", track_label(track));
        let on = match self.gui.tab {
            Tab::Step => 0,
            Tab::Roll => 1,
            Tab::All => 2,
        };
        let zones = tabs(c, r.x + 112, r.y + 1, &[&label, "ROLL", "ALL"], on, color);
        for (zone, tab) in zones.iter().zip([Tab::Step, Tab::Roll, Tab::All]) {
            self.gui.hits.push((*zone, Hit::SeqTab(tab)));
        }
        // Escala de la pista y botones, a la derecha de la barra.
        let p = self.pat();
        let (per_track, len) = (p.per_track, p.track_len(track));
        let speed = SPEEDS[(if per_track { p.tracks[track].speed } else { p.speed } as usize).min(SPEEDS.len() - 1)].0;
        let mut bx = r.x + r.w - 8;
        let zone = chip(c, &mut bx, r.y + 2, "CLEAR", self.one_shot_lit(Button::ClearTrigs) || matches!(self.gui.clear_confirm, Some(Clear::Trigs(_))), color);
        self.gui.hits.push((zone, Hit::Button(Button::ClearTrigs)));
        let zone = chip(c, &mut bx, r.y + 2, "D ×2", self.one_shot_lit(Button::Double), color);
        self.gui.hits.push((zone, Hit::Button(Button::Double)));
        let zone = chip(c, &mut bx, r.y + 2, "F FOLLOW", self.gui.follow, color);
        self.gui.hits.push((zone, Hit::Button(Button::Follow)));
        let zone = chip(c, &mut bx, r.y + 2, if per_track { "T PER TRACK" } else { "T PATTERN" }, false, color);
        self.gui.hits.push((zone, Hit::Button(Button::Mode)));
        let zone = chip(c, &mut bx, r.y + 2, &format!("SPD {speed}"), false, color);
        self.gui.hits.push((zone, Hit::Spd(track)));
        let zone = chip(c, &mut bx, r.y + 2, &format!("LEN {len}"), false, color);
        self.gui.hits.push((zone, Hit::Len(track)));
        if self.gui.tab != Tab::All {
            for (label, button) in [("ROT >>", Button::RotRight), ("<< ROT", Button::RotLeft)] {
                let zone = chip(c, &mut bx, r.y + 2, label, self.one_shot_lit(button), color);
                self.gui.hits.push((zone, Hit::Button(button)));
            }
        }
        if self.gui.tab == Tab::Roll {
            let zone = chip(c, &mut bx, r.y + 2, &format!("R ZOOM {}", self.gui.roll_zoom), false, color);
            self.gui.hits.push((zone, Hit::Button(Button::Zoom)));
            let select = self.gui.roll_select;
            for (label, button, on) in [("SELECT", Button::RollSelect, select), ("E DRAW", Button::RollDraw, !select)] {
                let zone = chip(c, &mut bx, r.y + 2, label, on, color);
                self.gui.hits.push((zone, Hit::Button(button)));
            }
        }
        let playhead = self.playhead(track, playing);
        self.draw_pages(c, r.x + 10, r.y + 24, r.w - 16, playhead);
        let body = Rect { x: r.x, y: r.y + 44, w: r.w, h: r.h - 44 };
        match self.gui.tab {
            Tab::Step => self.draw_seq_step(c, body, playhead),
            Tab::Roll => self.draw_seq_roll(c, body, playhead),
            Tab::All => self.draw_seq_all(c, body, playing),
        }
    }

    fn draw_seq_step(&mut self, c: &mut Canvas, r: Rect, playhead: i32) {
        let focus = self.gui.area == Area::Seq;
        let first = self.gui.page * PAGE;
        let (lx, ly, lw) = (r.x + 10, r.y + 6, r.w - 18);
        self.draw_lane(c, lx, ly, lw, 36, self.track, playhead, true);
        for i in (0..PAGE).step_by(16) {
            text(c, lane_x(lx, lw, i), ly + 40, &(first + i + 1).to_string(), col::dim());
        }
        // Detalle del paso bajo el cursor.
        let step = self.gui.step;
        let dy = ly + 62;
        let dh = r.y + r.h - 10 - dy;
        if dh < 60 {
            return;
        }
        let i = step % PAGE;
        let cx = lane_x(lx, lw, i) + (lane_w(lw, i) - 2) / 2;
        c.line(cx, ly + 40, cx, dy, if focus { col::acid() } else { col::mid() });
        // Una sola lista con los p-locks de toda la pista, agrupados por paso: el
        // del cursor se abre con el detalle y los demás quedan en una línea.
        let half = (r.w - 24) / 2;
        let panel = Rect { x: r.x + 8, y: dy, w: half, h: dh };
        let held = self.target == Target::Step(step);
        // La lista se lee en el visor; con el paso retenido, el contorno rojo.
        skin::screen(c, panel);
        if held || focus {
            skin::round_frame(c, panel, 2, if held { tok::alert() } else { tok::focus() });
        }
        c.rect(panel.x + 2, panel.y + 20, panel.w - 4, 1, glass(0.2));
        text(c, panel.x + 8, panel.y + 3, &format!("{} {}", t("tt.locks_in"), track_label(self.track)), if held { tok::alert() } else { glass(0.66) });
        // Botón como los demás: con su tecla adelante y recuadro.
        let label = format!("K {}", t("tt.plock"));
        let hw = text_w(&label) + 12;
        let hold = Rect { x: panel.x + panel.w - hw - 2, y: panel.y + 2, w: hw, h: 17 };
        skin::chip_label(c, hold, &label.to_lowercase(), held, tok::alert());

        const LINE: i32 = 20;
        let len = self.pat().track_len(self.track);
        let groups: Vec<usize> = (0..len).filter(|&s| s == step || self.trig(self.track, s).has_locks()).collect();
        let body = Rect { x: panel.x + 1, y: panel.y + 22, w: panel.w - 2, h: panel.h - 24 };
        // Alto de cada grupo y dónde queda el abierto, para que se vea entero.
        let open_h = (2 + self.lock_params(step).len().max(1) as i32) * LINE + 4;
        let height = |s: usize| if s == step { open_h } else { LINE };
        let (mut top, mut open) = (0, (0, 0));
        for &s in &groups {
            if s == step {
                open = (top, top + height(s));
            }
            top += height(s);
        }
        let auto = if open.1 > body.h { (open.1 - body.h).min(open.0) } else { 0 };
        self.gui.lock_max = (top - body.h).max(0);
        // Al cambiar de paso la lista se acomoda sola; con la rueda se corre a gusto.
        if (self.gui.lock_view.0, self.gui.lock_view.1) != (self.track, step) {
            self.gui.lock_view = (self.track, step, auto);
        }
        let scroll = self.gui.lock_view.2.clamp(0, self.gui.lock_max);
        self.gui.hits.push((panel, Hit::LockList));
        // El botón, encima de la lista: si no, el panel entero le gana el clic.
        self.gui.hits.push((hold, Hit::Hold));
        let chars = ((body.w - 112) / 8).max(1) as usize;
        let mut y = body.y - scroll;
        for &s in &groups {
            let h = height(s);
            // Lo que no entra entero en la lista no se dibuja.
            if y >= body.y && y + h <= body.y + body.h {
                self.draw_lock_group(c, Rect { x: body.x, y, w: body.w, h }, s, chars, held);
            }
            y += h;
        }
        // Una barra fina a la derecha cuando hay más de lo que entra.
        if self.gui.lock_max > 0 {
            let total = self.gui.lock_max + body.h;
            let (th, ty) = (body.h * body.h / total, body.h * scroll / total);
            c.rect(panel.x + panel.w - 5, body.y + ty, 3, th.max(8), glass(0.5));
        }
        self.draw_scene_panel(c, Rect { x: panel.x + half + 8, y: dy, w: r.w - 24 - half, h: dh });
    }

    /// Los p-locks de las scenes de la pista, agrupados por scene, y abajo el
    /// crossfader entre los botones A y B: A o B y después el número de
    /// scene la manda a ese extremo.
    fn draw_scene_panel(&mut self, c: &mut Canvas, panel: Rect) {
        const LINE: i32 = 20;
        let focus = self.gui.area == Area::Seq;
        let (track, sel) = (self.track, self.gui.scene);
        let held = self.target == Target::Scene(sel);
        let ink = tok::alert();
        let (scene_a, scene_b) = (self.part().scene_a as usize, self.part().scene_b as usize);
        skin::screen(c, panel);
        if held || focus {
            skin::round_frame(c, panel, 2, if held { ink } else { tok::focus() });
        }
        let arm = self.gui.scene_arm;
        match arm {
            Some(side) => text(c, panel.x + 8, panel.y + 3, &t("tt.scene_arm").replace("{side}", if side { "B" } else { "A" }), tok::lit()),
            None => text(c, panel.x + 8, panel.y + 3, &format!("SCENES IN {}", track_label(track)), if held { ink } else { glass(0.66) }),
        };
        let label = format!("S {}", t("tt.plock"));
        let hw = text_w(&label) + 12;
        let hold = Rect { x: panel.x + panel.w - hw - 2, y: panel.y + 2, w: hw, h: 17 };
        skin::chip_label(c, hold, &label.to_lowercase(), held, ink);
        self.gui.hits.push((hold, Hit::SceneHold));
        // Las 16 scenes: la elegida resaltada, y qué lado del crossfader es cada
        // una. Con A o B apretado, esperan el clic (marco ácido).
        let cw = (panel.w - 16) / SCENES as i32;
        for s in 0..SCENES {
            let cell = Rect { x: panel.x + 8 + s as i32 * cw, y: panel.y + 24, w: cw - 2, h: SCENE_CELL_H };
            let used = self.part().scenes[s][track].iter().any(|&v| v != NO_LOCK);
            // Un pad por scene: encendido el de la elegida, tenue el que tiene
            // algo. Con A o B apretado, todos esperan el clic (su contorno).
            let state = if s == sel { skin::Pad::Lit } else if used { skin::Pad::Dim } else { skin::Pad::Off };
            let on_pad = skin::pad(c, cell, hue::main(), state, false);
            if arm.is_some() {
                skin::round_frame(c, cell, 3, tok::focus());
            }
            let ty = cell.y + (cell.h - 16) / 2;
            text(c, cell.x + 3, ty, &(s + 1).to_string(), on_pad);
            let side = match (s == scene_a, s == scene_b) {
                (true, true) => "AB",
                (true, false) => "A",
                (false, true) => "B",
                _ => "",
            };
            text_r(c, cell.x + cell.w - 3, ty, side, if s == sel { on_pad } else { tok::lit() });
            self.gui.hits.push((cell, Hit::SceneNum(s)));
        }
        let groups: Vec<usize> = (0..SCENES).filter(|&s| s == sel || self.part().scenes[s][track].iter().any(|&v| v != NO_LOCK)).collect();
        // Abajo, el slider del crossfader para probar las scenes; arriba, la lista.
        const SLIDER: i32 = 66;
        let top_y = panel.y + 24 + SCENE_CELL_H + 4;
        let body = Rect { x: panel.x + 1, y: top_y, w: panel.w - 2, h: panel.h - (top_y - panel.y) - 2 - SLIDER };
        let open_h = (1 + self.scene_params(sel).len().max(1) as i32) * LINE + 4;
        let height = |s: usize| if s == sel { open_h } else { LINE };
        let (mut top, mut open) = (0, (0, 0));
        for &s in &groups {
            if s == sel {
                open = (top, top + height(s));
            }
            top += height(s);
        }
        let auto = if open.1 > body.h { (open.1 - body.h).min(open.0) } else { 0 };
        self.gui.scene_max = (top - body.h).max(0);
        if (self.gui.scene_view.0, self.gui.scene_view.1) != (track, sel) {
            self.gui.scene_view = (track, sel, auto);
        }
        let scroll = self.gui.scene_view.2.clamp(0, self.gui.scene_max);
        self.gui.hits.push((Rect { x: panel.x, y: body.y, w: panel.w, h: body.h }, Hit::SceneList));
        let mut y = body.y - scroll;
        for &s in &groups {
            let h = height(s);
            if y >= body.y && y + h <= body.y + body.h {
                self.draw_scene_group(c, Rect { x: body.x, y, w: body.w, h }, s, held);
            }
            y += h;
        }
        if self.gui.scene_max > 0 {
            let total = self.gui.scene_max + body.h;
            let (th, ty) = (body.h * body.h / total, body.h * scroll / total);
            c.rect(panel.x + panel.w - 5, body.y + ty, 3, th.max(8), glass(0.5));
        }
        // Abajo, sobre la cara: la forma del crossfade a la izquierda y el
        // slider a la derecha.
        let sy = body.y + body.h;
        skin::panel(c, Rect { x: panel.x + 2, y: sy, w: panel.w - 4, h: panel.y + panel.h - sy - 2 });
        let curve = self.part().xfade_curve;
        text(c, panel.x + 10, sy + 3, &format!("CURVE {}", XFADE_CURVES[curve as usize]), tok::label_dim());
        let bw = 34;
        for k in 0..XFADE_CURVES.len() {
            let b = Rect { x: panel.x + 10 + k as i32 * (bw + 4), y: sy + 24, w: bw, h: 36 };
            let on = k as u8 == curve;
            skin::key(c, b, on);
            // El icono es la curva misma: abajo A, arriba B.
            let (iw, ih) = (b.w - 10, b.h - 12);
            let mut last = None;
            for i in 0..iw {
                let w = crossfade_weight(k as u8, (i * 127 / (iw - 1)) as u8);
                let p = (b.x + 5 + i, b.y + 6 + ih - (w * ih as f32).round() as i32);
                if let Some((lx, ly)) = last {
                    c.line(lx, ly, p.0, p.1, if on { tok::lit() } else { tok::label() });
                }
                last = Some(p);
            }
            self.gui.hits.push((b, Hit::XfadeCurve(k as u8)));
        }
        // El slider, como el del microtiming: regla con marcas y una aguja
        // gruesa, entre los botones grandes A y B (arriba de cada uno, su scene).
        // El riel ocupa lo que dejan las curvas (hasta 256 de ancho).
        let (bw, bh) = (44, 42);
        let curves_end = panel.x + 10 + XFADE_CURVES.len() as i32 * 38;
        let b_btn = Rect { x: panel.x + panel.w - 10 - bw, y: sy + 20, w: bw, h: bh };
        let rail_w = (b_btn.x - 16 - (curves_end + 8 + bw + 16)).clamp(64, 256);
        let rail = Rect { x: b_btn.x - 16 - rail_w, y: sy + 34, w: rail_w, h: 1 };
        let a_btn = Rect { x: rail.x - 16 - bw, y: sy + 20, w: bw, h: bh };
        for (r, side, name, scene) in [(a_btn, false, "A", scene_a), (b_btn, true, "B", scene_b)] {
            let on = arm == Some(side);
            let dy = skin::key(c, r, on);
            text_big(c, r.cx() - 8, r.y + (r.h - 32) / 2 - 1 + dy, name, 2, if on { tok::lit() } else { tok::ink() });
            text_c(c, r.cx(), sy + 3, &format!("{name}{:02}", scene + 1), if on { tok::lit() } else { tok::label_dim() });
            self.gui.hits.push((r, Hit::SceneArm(side)));
        }
        let v = self.xfade() as i32;
        for i in 0..=32 {
            let x = rail.x + i * rail.w / 32;
            let h = if i % 8 == 0 { 18 } else { 8 };
            c.rect(x, rail.y - h / 2, 1, h, if i % 16 == 0 { tok::focus() } else { skin::mix(tok::panel(), tok::label(), 0.3) });
        }
        skin::slot(c, rail.x - 8, rail.y - 2, rail.w + 17, 4);
        for (i, label) in ["A", "1/2", "B"].into_iter().enumerate() {
            text_c(c, rail.x + i as i32 * rail.w / 2, sy + 46, label, tok::label_dim());
        }
        let held = matches!(self.gui.drag, Some(Drag::Xfade(..)));
        let tx = rail.x + v * rail.w / 127;
        skin::fader_cap(c, tx, rail.y, 15, 30, true, if held { tok::lit() } else { tok::ink() });
        self.gui.hits.push((Rect { x: rail.x - 10, y: sy + 14, w: rail.w + 20, h: SLIDER - 16 }, Hit::Xfade(rail.x, rail.w)));
    }

    /// Una scene de la lista: en una línea, o abierta con sus p-locks si es la elegida.
    fn draw_scene_group(&mut self, c: &mut Canvas, g: Rect, s: usize, held: bool) {
        let ink = tok::alert();
        let open = s == self.gui.scene;
        if open {
            c.rect(g.x + 2, g.y - 1, g.w - 4, 19, if held { skin::hot() } else { cursor_bg() });
            c.rect(g.x + 2, g.y - 1, 2, g.h - 2, ink);
        }
        text(c, g.x + 16, g.y, &format!("SCENE {:>2}", s + 1), if open { ink } else { glass(0.6) });
        let locks = self.part().scenes[s][self.track];
        let all = self.describe_locks(locks);
        // A la derecha, en qué extremo del crossfader está.
        let side = match (self.part().scene_a as usize == s, self.part().scene_b as usize == s) {
            (true, true) => "A B",
            (true, false) => "A",
            (false, true) => "B",
            _ => "",
        };
        text_r(c, g.x + g.w - 14, g.y, side, tok::lit());
        let chars = ((g.x + g.w - 14 - 32 - (g.x + 104) - 8) / 8).max(1) as usize;
        if !open {
            let line: String = all.iter().map(|(n, v)| format!("{n} {v}")).collect::<Vec<_>>().join(" · ").chars().take(chars).collect();
            text(c, g.x + 104, g.y, &line, glass(0.85));
        }
        self.gui.hits.push((Rect { x: g.x + 8, y: g.y - 1, w: g.w - 16, h: 19 }, Hit::SceneGroup(s)));
        if !open {
            return;
        }
        if all.is_empty() {
            text(c, g.x + 32, g.y + 20, &t("tt.no_locks").to_uppercase(), glass(0.4));
        }
        let params = self.scene_params(s);
        let chosen = self.selected_scene_lock();
        for (i, ((name, value), &p)) in all.iter().zip(&params).enumerate() {
            let y = g.y + 20 + i as i32 * 20;
            let row = Rect { x: g.x + 16, y: y - 1, w: g.w - 32, h: 19 };
            if chosen == Some(p as usize) {
                c.rect(row.x, row.y, row.w, row.h, skin::hot());
                c.rect(row.x, row.y, 2, row.h, ink);
                text_r(c, row.x + row.w - 8, y, &t("tt.lock_delete").to_uppercase(), ink);
            }
            text(c, g.x + 32, y, name, ink);
            text(c, g.x + 152, y, value, glass(0.85));
            self.gui.hits.push((row, Hit::SceneLock(p as usize)));
        }
    }

    /// Un paso de la lista de p-locks: en una línea, o abierto si es el del cursor.
    fn draw_lock_group(&mut self, c: &mut Canvas, g: Rect, s: usize, chars: usize, held: bool) {
        let click = Hit::LockStep(s);
        if s != self.gui.step {
            text(c, g.x + 16, g.y, &format!("STEP {:>3}", s + 1), glass(0.6));
            let all: Vec<String> = self.step_locks(s).into_iter().map(|(n, v)| format!("{n} {v}")).collect();
            let line: String = all.join(" · ").chars().take(chars).collect();
            text(c, g.x + 104, g.y, &line, glass(0.85));
            self.gui.hits.push((Rect { x: g.x + 8, y: g.y - 1, w: g.w - 16, h: 19 }, click));
            return;
        }
        let tint = if held { skin::hot() } else { cursor_bg() };
        let accent = if held { tok::alert() } else { tok::lit() };
        c.rect(g.x + 2, g.y - 1, g.w - 4, 19, tint);
        c.rect(g.x + 2, g.y - 1, 2, g.h - 2, accent);
        text(c, g.x + 16, g.y, &format!("STEP {}", s + 1), accent);
        let place = format!("PAGE {} · BAR {} · BEAT {}.{}", s / PAGE + 1, s / 16 + 1, s % 16 / 4 + 1, s % 4 + 1);
        text(c, g.x + 104, g.y, &place, glass(0.6));
        self.gui.hits.push((Rect { x: g.x + 8, y: g.y - 1, w: g.w - 16, h: 19 }, click));
        let trig = self.trig(self.track, s);
        text(c, g.x + 32, g.y + 20, "TRIG", glass(0.6));
        text(c, g.x + 152, g.y + 20, if trig.on { "ON" } else { "—" }, if trig.on { tok::lit() } else { glass(0.4) });
        let locks = self.step_locks(s);
        if locks.is_empty() {
            text(c, g.x + 32, g.y + 40, "P-LOCKS", glass(0.6));
            text(c, g.x + 152, g.y + 40, &t("tt.no_locks").to_uppercase(), glass(0.4));
        }
        let params = self.lock_params(s);
        let chosen = self.selected_lock();
        for (i, ((name, value), &p)) in locks.iter().zip(&params).enumerate() {
            let y = g.y + 40 + i as i32 * 20;
            let row = Rect { x: g.x + 16, y: y - 1, w: g.w - 32, h: 19 };
            if chosen == Some(p as usize) {
                // Elegido: se borra con ⌫ o supr.
                c.rect(row.x, row.y, row.w, row.h, skin::hot());
                c.rect(row.x, row.y, 2, row.h, tok::alert());
                text_r(c, row.x + row.w - 8, y, &t("tt.lock_delete").to_uppercase(), tok::alert());
            }
            text(c, g.x + 32, y, name, tok::alert());
            text(c, g.x + 152, y, value, glass(0.85));
            self.gui.hits.push((row, Hit::Lock(p as usize)));
        }
    }

    /// ROLL: filas = slices (audio) o notas (MIDI), columnas = pasos.
    fn draw_seq_roll(&mut self, c: &mut Canvas, r: Rect, playhead: i32) {
        let track = self.track;
        let (color, dark) = colors(track);
        let (p, rows) = self.roll_rows();
        let midi = is_midi(track);
        let base = self.part().tracks[track].params[p as usize];
        if self.gui.roll_track != track || !rows.contains(&self.gui.roll_row) {
            // Pista nueva: el cursor arranca en lo que dispara la pista.
            self.gui.roll_track = track;
            self.gui.roll_row = if rows.contains(&base) { base } else { rows[0] };
            self.gui.roll_top = usize::MAX;
        }
        let area = Rect { x: r.x + 52, y: r.y + 6, w: r.w - 52 - 12, h: r.h - 6 - 22 };
        if area.h < 24 {
            return;
        }
        let fit = (area.h / 12).max(1) as usize;
        let (shown, row_h) = if rows.len() <= fit { (rows.len(), (area.h / rows.len() as i32).min(22)) } else { (fit, 12) };
        let cursor_row = rows.iter().position(|&v| v == self.gui.roll_row).unwrap_or(0);
        let max_top = rows.len() - shown;
        let mut top = if self.gui.roll_top == usize::MAX { cursor_row.saturating_sub(shown / 2) } else { self.gui.roll_top };
        top = top.min(max_top);
        if cursor_row < top {
            top = cursor_row;
        } else if cursor_row >= top + shown {
            top = cursor_row + 1 - shown;
        }
        self.gui.roll_top = top;
        let zoom = self.gui.roll_zoom;
        let first_step = self.gui.page / zoom * zoom * PAGE;
        let cols = zoom * PAGE;
        let cell = area.w as f32 / cols as f32;
        let area = Rect { h: shown as i32 * row_h, ..area };
        self.gui.roll = RollGeo { area, cell, row_h, first_step, top };
        let length = self.pat().track_len(track);
        let col_x = |i: usize| area.x + (i as f32 * cell) as i32;

        let sounding = self.roll_sounding();
        for (ri, &value) in rows.iter().enumerate().skip(top).take(shown) {
            let y = area.y + (ri - top) as i32 * row_h;
            let live = sounding.contains(&value);
            let black = midi && [1, 3, 6, 8, 10].contains(&(value % 12));
            let cur = value == self.gui.roll_row;
            c.rect(area.x, y, area.w, row_h - 1, if live { skin::mix(dark, color, 0.4) } else if cur { cursor_bg() } else if black { off_bg() } else { col::panel2() });
            if row_h >= 12 {
                let name = match (midi, value) {
                    (true, v) => note_name(v),
                    (false, 0) => "—".to_string(),
                    (false, v) => format!("{v:>2}"),
                };
                let ty = y + (row_h - 1) / 2 - 8;
                text_r(c, area.x - 6, ty, &name, if live { col::bright() } else if cur { col::acid() } else if value == base { color } else { col::dim() });
            }
        }
        // Lo que suena fuera de la vista: una raya en ese borde.
        for ri in rows.iter().enumerate().filter(|(_, v)| sounding.contains(v)).map(|(ri, _)| ri) {
            if ri < top {
                c.rect(area.x - 44, area.y - 3, 38, 2, color);
            } else if ri >= top + shown {
                c.rect(area.x - 44, area.y + area.h + 1, 38, 2, color);
            }
        }
        // Rayas de tiempo: negras, compases y páginas.
        for i in (0..=cols).step_by(4) {
            let s = first_step + i;
            let shade = if s.is_multiple_of(PAGE) { col::mid() } else if s.is_multiple_of(16) { col::line() } else { col::dot() };
            c.rect(col_x(i), area.y, 1, area.h, shade);
        }
        if length > first_step && length < first_step + cols {
            let x = col_x(length - first_step);
            c.rect(x, area.y, area.w - (x - area.x), area.h, tok::groove());
            c.rect(x, area.y - 2, 1, area.h + 4, col::mid());
        }
        let cw = (cell as i32 - 1).max(2);
        let selected = if self.gui.roll_select { self.roll_selected() } else { Vec::new() };
        let moving = match self.gui.drag {
            Some(Drag::RollMove(_, by, true)) if by != (0, 0) => Some(by),
            _ => None,
        };
        for i in 0..cols {
            let s = first_step + i;
            let trig = self.trig(track, s);
            if !trig.on || s >= STEPS {
                continue;
            }
            let value = self.roll_value(p, s);
            let Some(ri) = rows.iter().position(|&v| v == value) else { continue };
            if ri < top || ri >= top + shown {
                // Fuera de la vista: una marca en el borde.
                let y = if ri < top { area.y - 3 } else { area.y + area.h + 1 };
                c.rect(col_x(i), y, cw, 2, dark);
                continue;
            }
            let y = area.y + (ri - top) as i32 * row_h;
            let chosen = selected.contains(&s);
            let lit = s < length && !self.silenced(track) && !(chosen && moving.is_some());
            c.rect(col_x(i) + 1, y, cw, row_h - 1, if lit { color } else { dark });
            if chosen && moving.is_none() {
                c.frame(col_x(i) + 1, y, cw, row_h - 1, col::bright());
            }
        }
        // Arrastrando, dónde van a caer las notas elegidas.
        if let Some((rows_by, steps_by)) = moving {
            for &s in &selected {
                let Some(ri) = self.roll_row_of(s) else { continue };
                let (ri, s) = ((ri as i32 + rows_by) as usize, (s as i32 + steps_by) as usize);
                if ri < top || ri >= top + shown || s < first_step || s >= first_step + cols {
                    continue;
                }
                let (x, y) = (col_x(s - first_step) + 1, area.y + (ri - top) as i32 * row_h);
                c.rect(x, y, cw, row_h - 1, color);
                c.frame(x, y, cw, row_h - 1, col::bright());
            }
        }
        // El recuadro que elige.
        if let Some(Drag::RollBox(a, b)) = self.gui.drag
            && a != b
        {
            let column = |s: usize| col_x(s.clamp(first_step, first_step + cols) - first_step);
            let line = |ri: usize| area.y + (ri.clamp(top, top + shown) - top) as i32 * row_h;
            let (x0, x1) = (column(a.1.min(b.1)), column(a.1.max(b.1) + 1));
            let (y0, y1) = (line(a.0.min(b.0)), line(a.0.max(b.0) + 1));
            c.frame(x0, y0, x1 - x0, y1 - y0, col::bright());
        }
        if playhead >= first_step as i32 && (playhead as usize) < first_step + cols {
            c.rect(col_x(playhead as usize - first_step), area.y - 2, 1, area.h + 4, col::bright());
        }
        let step = self.gui.step;
        if step >= first_step && step < first_step + cols && cursor_row >= top && cursor_row < top + shown {
            let y = area.y + (cursor_row - top) as i32 * row_h;
            let lit = self.gui.area == Area::Seq;
            c.frame(col_x(step - first_step), y - 1, cw + 2, row_h + 1, if lit { col::acid() } else { col::mid() });
        }
        for i in (0..cols).step_by(if zoom > 2 { 64 } else { 16 }) {
            text(c, col_x(i) + 2, area.y + area.h + 4, &(first_step + i + 1).to_string(), col::dim());
        }
        if !midi && rows.len() == 1 {
            text_c(c, area.x + area.w / 2, area.y + area.h + 22, t("tt.no_slices"), col::mid());
        }
        self.gui.hits.push((area, Hit::Roll));
    }

    fn draw_seq_all(&mut self, c: &mut Canvas, r: Rect, playing: bool) {
        // Si no entran todas con un alto legible, se ven las que rodean a la elegida.
        let rh = ((r.h - 8) / ALL_TRACKS as i32).clamp(16, 22);
        let fit = (((r.h - 8) / rh).max(1) as usize).min(ALL_TRACKS);
        let from = self.track.saturating_sub(fit / 2).min(ALL_TRACKS - fit);
        let lx = r.x + 124;
        let lw = (r.w - 124 - 112).max(PAGE as i32 * 4);
        let right = r.x + r.w - 12;
        let mut y = r.y + 2;
        for track in from..from + fit {
            if track == TRACKS && track > from {
                y += 4;
            }
            let name = self.track_name(track);
            let (on, sel) = (name.is_some(), track == self.track);
            let (color, _) = colors(track);
            if sel {
                skin::round_fill(c, Rect { x: r.x + 4, y: y - 1, w: r.w - 8, h: rh }, 3, tok::panel_hi());
                skin::round_frame(c, Rect { x: r.x + 4, y: y - 1, w: r.w - 8, h: rh }, 3, tok::focus());
            }
            let ty = y + (rh - 2) / 2 - 8;
            if on {
                c.rect(r.x + 8, y + 2, 2, rh - 6, color);
            }
            text(c, r.x + 14, ty, &track_label(track), if sel { tok::ink() } else if on { tok::label() } else { tok::off() });
            let shown: String = name.as_deref().unwrap_or("—").chars().take(9).collect();
            text_raw(c, r.x + 40, ty, &shown, if sel { tok::ink() } else if on { tok::label() } else { tok::off() });
            let playhead = self.playhead(track, playing);
            self.draw_lane(c, lx, y + 2, lw, rh - 6, track, playhead, false);
            // Largo y velocidad de la pista: la rueda del ratón los cambia.
            let p = self.pat();
            let speed = SPEEDS[(if p.per_track { p.tracks[track].speed } else { p.speed } as usize).min(SPEEDS.len() - 1)].0;
            let len = p.track_len(track);
            let shade = if self.silenced(track) { col::red() } else if sel { col::bright() } else { col::mid() };
            text_r(c, right - 48, ty, &len.to_string(), shade);
            text_r(c, right, ty, speed, shade);
            self.gui.hits.push((Rect { x: r.x + 4, y: y - 1, w: 116, h: rh }, Hit::Tile(track)));
            self.gui.hits.push((Rect { x: right - 88, y: y - 1, w: 44, h: rh }, Hit::Len(track)));
            self.gui.hits.push((Rect { x: right - 40, y: y - 1, w: 44, h: rh }, Hit::Spd(track)));
            y += rh;
        }
    }
}

/// Color de la marca del fin de la pista.
fn end_ink() -> u32 {
    hue::coral()
}

/// Huecos que hay antes del paso `i` de una fila: ninguno. Todos los pasos
/// van a la misma distancia, como las teclas del Octatrack; las negras y los
/// compases los marcan el recuadro y el número.
fn lane_gap(_i: usize) -> i32 {
    0
}

/// Dónde empieza el paso `i` de una fila de pasos de ancho `w`: los pasos se
/// reparten todo el ancho.
fn lane_x(x: i32, w: i32, i: usize) -> i32 {
    x + lane_gap(i) + i as i32 * (w - lane_gap(PAGE)) / PAGE as i32
}

/// Ancho del paso `i` (con sus 2 píxeles de separación).
fn lane_w(w: i32, i: usize) -> i32 {
    let room = w - lane_gap(PAGE);
    (i as i32 + 1) * room / PAGE as i32 - i as i32 * room / PAGE as i32
}

/// Dónde va la marca del fin cuando la pista termina antes del paso `i`: en
/// el medio de la separación con el paso anterior.
fn lane_end(x: i32, w: i32, i: usize) -> i32 {
    let i = i.max(1);
    (lane_x(x, w, i - 1) + lane_w(w, i - 1) - 2 + lane_x(x, w, i)) / 2
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use ratatui::crossterm::event::KeyEvent;

    pub(crate) fn ui() -> TeletrackUi {
        let (_rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        ui.gui.active = true;
        ui
    }

    pub(crate) fn key(ui: &mut TeletrackUi, code: KeyCode) {
        tele_ui::MachineUi::key(ui, KeyEvent::new(code, KeyModifiers::NONE));
    }

    /// Con el modificador de atajos de la plataforma.
    pub(crate) fn cmd(ui: &mut TeletrackUi, code: KeyCode) {
        tele_ui::MachineUi::key(ui, KeyEvent::new(code, tele_ui::COMMAND));
    }

    /// Con ⌥: las flechas ← → hacen lo de la zona en vez de cambiar de pista.
    fn alt(ui: &mut TeletrackUi, code: KeyCode) {
        tele_ui::MachineUi::key(ui, KeyEvent::new(code, KeyModifiers::ALT));
    }

    fn shift(ui: &mut TeletrackUi, code: KeyCode) {
        tele_ui::MachineUi::key(ui, KeyEvent::new(code, KeyModifiers::SHIFT));
    }

    /// Un WAV mono de 16 bits con `n` muestras, en una carpeta temporal propia.
    pub(crate) fn wav(name: &str, n: u32) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("teletrack-gui-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        let mut b = Vec::new();
        b.extend(b"RIFF");
        b.extend((36 + n * 2).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(44_100u32.to_le_bytes());
        b.extend(88_200u32.to_le_bytes());
        b.extend(2u16.to_le_bytes());
        b.extend(16u16.to_le_bytes());
        b.extend(b"data");
        b.extend((n * 2).to_le_bytes());
        b.extend(std::iter::repeat_n(0u8, n as usize * 2));
        std::fs::write(&path, b).unwrap();
        let _ = std::fs::remove_file(slices::sidecar_path(&path));
        path
    }

    #[test]
    fn zooming_next_to_an_edge_the_view_is_glued_to_keeps_it_there() {
        let mut g = Gui::default();
        // Entera, con el cursor cerca del principio: sigue empezando en 0.
        for _ in 0..6 {
            g.zoom(0.8, g.view_a + (g.view_b - g.view_a) * 0.03);
        }
        assert_eq!(g.view_a, 0.0);
        assert!((g.view_b - 0.8f32.powi(6)).abs() < 1e-5);
        // Lejos del borde, lo que queda en su lugar es lo que está bajo el cursor.
        let (at, k) = (g.view_a + (g.view_b - g.view_a) * 0.5, 0.5);
        g.zoom(0.8, at);
        assert!(g.view_a > 0.0 && ((at - g.view_a) / (g.view_b - g.view_a) - k).abs() < 1e-4);
        // Despegada, cerca de su borde izquierdo tampoco se pega a nada.
        let (a, at) = (g.view_a, g.view_a + (g.view_b - g.view_a) * 0.05);
        g.zoom(0.8, at);
        assert!(g.view_a > a);
        // Lo mismo con el final.
        g.set_view(0.0, 1.0);
        for _ in 0..6 {
            g.zoom(0.8, g.view_a + (g.view_b - g.view_a) * 0.97);
        }
        assert!((g.view_b - 1.0).abs() < 1e-6 && (g.view_a - (1.0 - 0.8f32.powi(6))).abs() < 1e-5);
        // Y al alejar no se mueve del borde.
        g.zoom(1.25, g.view_a + (g.view_b - g.view_a) * 0.9);
        assert!((g.view_b - 1.0).abs() < 1e-6);
    }

    #[test]
    fn peaks_follow_the_signal_and_never_panic() {
        let data: Vec<f32> = (0..1000).map(|i| if i < 500 { 0.5 } else { -0.25 }).collect();
        let peaks = |d: &[f32], w: usize| tele_dsp::Sample::from_mono("p", 48_000.0, d.to_vec()).peaks(0, d.len(), w);
        let p = peaks(&data, 10);
        assert_eq!(p.len(), 10);
        assert_eq!(p[0], (0.0, 0.5));
        assert_eq!(p[9], (-0.25, 0.0));
        // Más columnas que muestras, y sin muestras.
        assert_eq!(peaks(&[1.0, -1.0], 8).len(), 8);
        assert!(peaks(&[], 4).iter().all(|&c| c == (0.0, 0.0)));
    }

    #[test]
    fn new_tracks_have_no_sample_until_one_is_dropped() {
        let mut ui = ui();
        assert!((0..TRACKS).all(|t| ui.track_sample(t).is_none()));
        let (a, b, c) = (wav("a.wav", 64), wav("b.wav", 64), wav("c.wav", 64));
        ui.select_track(2);
        ui.gui_drop(&a);
        // Sólo la pista elegida lo recibe.
        let loaded: Vec<usize> = (0..TRACKS).filter(|&t| ui.track_sample(t).is_some()).collect();
        assert_eq!(loaded, vec![2]);
        // Los que llegan enseguida llenan las pistas que siguen.
        ui.gui_drop(&b);
        ui.gui_drop(&c);
        let loaded: Vec<usize> = (0..TRACKS).filter(|&t| ui.track_sample(t).is_some()).collect();
        assert_eq!(loaded, vec![2, 3, 4]);
    }

    #[test]
    fn a_burst_asks_before_replacing_loaded_tracks() {
        let mut ui = ui();
        let files: Vec<_> = (0..4).map(|i| wav(&format!("o{i}.wav"), 32)).collect();
        // La pista 2 ya tiene un sample.
        ui.select_track(1);
        ui.gui_drop(&files[0]);
        let before = Arc::as_ptr(ui.track_sample(1).unwrap());
        ui.gui.last_drop = None;
        // Dos archivos soltados sobre la pista 1: el segundo pisaría la 2.
        ui.select_track(0);
        ui.gui_drop(&files[1]);
        ui.gui_drop(&files[2]);
        assert_eq!(ui.gui.pending.len(), 1);
        assert_eq!(Arc::as_ptr(ui.track_sample(1).unwrap()), before, "no se pisa sin confirmar");
        // Cualquier tecla que no sea enter lo descarta.
        key(&mut ui, KeyCode::Esc);
        assert!(ui.gui.pending.is_empty());
        assert_eq!(Arc::as_ptr(ui.track_sample(1).unwrap()), before);
        // Con enter, se reemplaza.
        ui.gui.last_drop = None;
        ui.gui_drop(&files[1]);
        ui.gui_drop(&files[3]);
        key(&mut ui, KeyCode::Enter);
        assert_ne!(Arc::as_ptr(ui.track_sample(1).unwrap()), before);
        // Lo que no es .wav se rechaza con aviso; una pista MIDI no carga samples.
        ui.gui.last_drop = None;
        ui.gui_drop(Path::new("/tmp/notes.txt"));
        assert!(ui.message.contains("notes.txt"));
        let n = ui.pool_len();
        ui.select_track(TRACKS);
        ui.gui_drop(&files[2]);
        assert_eq!(ui.pool_len(), n);
    }

    #[test]
    fn holding_a_step_makes_the_knobs_write_p_locks() {
        let mut ui = ui();
        alt(&mut ui, KeyCode::Right);
        alt(&mut ui, KeyCode::Right);
        key(&mut ui, KeyCode::Char('k'));
        assert_eq!(ui.target, Target::Step(2));
        assert!(ui.trig(0, 2).on, "sostener un paso vacío le pone el trig");
        key(&mut ui, KeyCode::BackTab); // onda
        key(&mut ui, KeyCode::BackTab); // perillas
        alt(&mut ui, KeyCode::Right); // PTCH
        key(&mut ui, KeyCode::Up);
        assert_eq!(ui.trig(0, 2).locks[Param::Ptch as usize], 65);
        // La part no cambió.
        assert_eq!(ui.part().tracks[0].params[Param::Ptch as usize], 64);
        // Esc suelta el paso; ahora las perillas mueven la part.
        key(&mut ui, KeyCode::Esc);
        key(&mut ui, KeyCode::Up);
        assert_eq!(ui.part().tracks[0].params[Param::Ptch as usize], 65);
        assert_eq!(ui.step_locks(2).len(), 1);
    }

    #[test]
    fn clicking_steps_sets_selects_and_clears() {
        let mut ui = ui();
        let step = |ui: &mut TeletrackUi, track, s| {
            ui.gui.hits = vec![(Rect { x: 0, y: 0, w: 10, h: 10 }, Hit::Step(track, s))];
            ui.gui_mouse(MouseEvent { x: 1, y: 1, kind: MouseKind::Down, command: false, shift: false, alt: false });
        };
        step(&mut ui, 1, 5);
        assert!(ui.trig(1, 5).on && ui.track == 1 && ui.gui.step == 5);
        step(&mut ui, 1, 9);
        // Otro clic en un paso con trig lo quita, sin esperar a un segundo.
        step(&mut ui, 1, 5);
        assert!(!ui.trig(1, 5).on && ui.trig(1, 9).on && ui.gui.step == 5);
        // Con el modificador sólo se elige el paso.
        ui.gui.hits = vec![(Rect { x: 0, y: 0, w: 10, h: 10 }, Hit::Step(1, 9))];
        ui.gui_mouse(MouseEvent { x: 1, y: 1, kind: MouseKind::Down, command: true, shift: false, alt: false });
        assert!(ui.trig(1, 9).on && ui.gui.step == 9);
    }

    #[test]
    fn dragging_over_steps_sets_or_clears_all_of_them_like_the_first() {
        let mut ui = ui();
        // Una fila de pasos de 10 px: el paso s está en x = s * 10.
        let row = |ui: &mut TeletrackUi| ui.gui.hits = (0..16).map(|s| (Rect { x: s as i32 * 10, y: 0, w: 10, h: 10 }, Hit::Step(2, s))).collect();
        let mouse = |ui: &mut TeletrackUi, x, kind| ui.gui_mouse(MouseEvent { x, y: 1, kind, command: false, shift: false, alt: false });
        row(&mut ui);
        // Arrastrar desde un paso vacío enciende los que cruza, aunque el ratón salte alguno.
        mouse(&mut ui, 1, MouseKind::Down);
        mouse(&mut ui, 21, MouseKind::Move);
        mouse(&mut ui, 51, MouseKind::Move);
        mouse(&mut ui, 51, MouseKind::Up);
        assert!((0..=5).all(|s| ui.trig(2, s).on) && !ui.trig(2, 6).on);
        // Desde uno encendido, apaga los que cruza y no toca los de más allá.
        mouse(&mut ui, 31, MouseKind::Down);
        mouse(&mut ui, 11, MouseKind::Move);
        mouse(&mut ui, 11, MouseKind::Up);
        assert!(ui.trig(2, 0).on && (1..=3).all(|s| !ui.trig(2, s).on) && ui.trig(2, 4).on);
        // Soltar termina el trazo.
        mouse(&mut ui, 101, MouseKind::Move);
        assert!(!ui.trig(2, 10).on);
    }

    #[test]
    fn scenes_are_picked_plocked_and_sent_to_a_side_of_the_crossfader() {
        let mut ui = ui();
        let click = |ui: &mut TeletrackUi, hit: Hit| {
            ui.gui.hits = vec![(Rect { x: 0, y: 0, w: 10, h: 10 }, hit)];
            ui.gui_mouse(MouseEvent { x: 1, y: 1, kind: MouseKind::Down, command: false, shift: false, alt: false });
        };
        click(&mut ui, Hit::SceneNum(4));
        assert_eq!(ui.gui.scene, 4);
        // S pasa a escribir p-locks en esa scene; las perillas la modifican.
        key(&mut ui, KeyCode::Char('s'));
        assert_eq!(ui.target, Target::Scene(4));
        ui.edit(Param::Ptch, 7);
        assert!(ui.part().scenes[4][0][Param::Ptch as usize] != NO_LOCK);
        assert_eq!(ui.part().scenes[3][0][Param::Ptch as usize], NO_LOCK, "sólo en la elegida");
        // Elegir otra mientras se escribe sigue ahí; S suelta.
        click(&mut ui, Hit::SceneNum(6));
        assert_eq!(ui.target, Target::Scene(6));
        key(&mut ui, KeyCode::Char('s'));
        assert_eq!(ui.target, Target::Part);
        // A (o B) y después el número mandan la scene a ese extremo, y la eligen.
        let (a, b) = (ui.part().scene_a, ui.part().scene_b);
        click(&mut ui, Hit::SceneArm(false));
        assert_eq!(ui.gui.scene_arm, Some(false));
        assert_eq!((ui.part().scene_a, ui.part().scene_b), (a, b), "el botón solo no cambia nada");
        click(&mut ui, Hit::SceneNum(3));
        assert_eq!((ui.part().scene_a, ui.gui.scene, ui.gui.scene_arm), (3, 3, Some(false)), "el botón sigue apretado");
        click(&mut ui, Hit::SceneNum(4));
        assert_eq!((ui.part().scene_a, ui.gui.scene, ui.gui.scene_arm), (4, 4, Some(false)), "y se puede cambiar otra vez");
        click(&mut ui, Hit::SceneArm(true));
        click(&mut ui, Hit::SceneNum(6));
        assert_eq!((ui.part().scene_a, ui.part().scene_b, ui.gui.scene_arm), (4, 6, Some(true)));
        // Sin botón, el número sólo elige la scene para verla.
        click(&mut ui, Hit::SceneArm(true));
        click(&mut ui, Hit::SceneNum(9));
        assert_eq!((ui.part().scene_a, ui.part().scene_b, ui.gui.scene), (4, 6, 9));
        // El mismo botón otra vez, o esc, lo sueltan; el otro botón cambia de lado.
        click(&mut ui, Hit::SceneArm(false));
        click(&mut ui, Hit::SceneArm(false));
        assert_eq!(ui.gui.scene_arm, None);
        click(&mut ui, Hit::SceneArm(false));
        click(&mut ui, Hit::SceneArm(true));
        assert_eq!(ui.gui.scene_arm, Some(true));
        key(&mut ui, KeyCode::Esc);
        click(&mut ui, Hit::SceneNum(2));
        assert_eq!((ui.part().scene_a, ui.part().scene_b), (4, 6));
        // El slider de abajo mueve el crossfader, arrastrando y con la rueda.
        ui.gui.hits = vec![(Rect { x: 0, y: 0, w: 120, h: 10 }, Hit::Xfade(0, 106))];
        let at = |ui: &mut TeletrackUi, x, kind| ui.gui_mouse(MouseEvent { x, y: 1, kind, command: false, shift: false, alt: false });
        at(&mut ui, 106, MouseKind::Down);
        assert_eq!(ui.xfade(), 127);
        at(&mut ui, 0, MouseKind::Move);
        assert_eq!(ui.xfade(), 0);
        at(&mut ui, 53, MouseKind::Move);
        assert!((60..68).contains(&ui.xfade()), "{}", ui.xfade());
        at(&mut ui, 53, MouseKind::Up);
        at(&mut ui, 100, MouseKind::Move);
        assert!((60..68).contains(&ui.xfade()), "soltado, ya no sigue");
        // Los botones de forma cambian cómo se mezcla A con B.
        click(&mut ui, Hit::XfadeCurve(5));
        assert_eq!(ui.part().xfade_curve, 5);
        let at = |ui: &TeletrackUi, x| resolve(ui.part(), 0, &EMPTY_LOCKS, x, Param::Ptch);
        assert_eq!(at(&ui, 10), at(&ui, 0));
        click(&mut ui, Hit::XfadeCurve(0));
        // Un p-lock de scene elegido se borra con ⌫.
        click(&mut ui, Hit::SceneNum(4));
        click(&mut ui, Hit::SceneLock(Param::Ptch as usize));
        key(&mut ui, KeyCode::Backspace);
        assert_eq!(ui.part().scenes[4][0][Param::Ptch as usize], NO_LOCK);
    }

    #[test]
    fn the_knobs_follow_the_crossfader_through_the_scenes_a_and_b() {
        let mut ui = ui();
        let ptch = Param::Ptch as usize;
        ui.part_mut(0).scenes[0][0][ptch] = 40;
        ui.part_mut(0).scenes[1][0][ptch] = 100;
        ui.set_xfade(0);
        assert_eq!(ui.target_value(Param::Ptch), 40);
        ui.set_xfade(127);
        assert_eq!(ui.target_value(Param::Ptch), 100);
        ui.set_xfade(64);
        assert!((68..72).contains(&ui.target_value(Param::Ptch)), "{}", ui.target_value(Param::Ptch));
        // Con otra forma, el mismo punto del slider da otro valor.
        ui.set_xfade_curve(5);
        assert_eq!(ui.target_value(Param::Ptch), 100);
        // Lo que ninguna scene toca no se mueve, y al editar una scene se ve el valor de la part.
        assert_eq!(ui.target_value(Param::Fine), ui.part().tracks[0].params[Param::Fine as usize]);
        ui.target = Target::Scene(0);
        assert_eq!(ui.target_value(Param::Ptch), 40);
        ui.target = Target::Scene(5);
        assert_eq!(ui.target_value(Param::Ptch), ui.part().tracks[0].params[ptch]);
    }

    #[test]
    fn the_scene_locks_of_a_track_are_copied_and_pasted_over_those_of_another() {
        let mut ui = ui();
        let click = |ui: &mut TeletrackUi, hit: Hit| {
            ui.gui.hits = vec![(Rect { x: 0, y: 0, w: 10, h: 10 }, hit)];
            ui.gui_mouse(MouseEvent { x: 1, y: 1, kind: MouseKind::Down, command: false, shift: false, alt: false });
        };
        let cmd = |ui: &mut TeletrackUi, c| tele_ui::MachineUi::key(ui, KeyEvent::new(KeyCode::Char(c), tele_ui::COMMAND));
        let (ptch, strt, fine) = (Param::Ptch as usize, Param::Strt as usize, Param::Fine as usize);
        ui.part_mut(0).scenes[0][0][ptch] = 40;
        ui.part_mut(0).scenes[0][0][strt] = 12;
        ui.part_mut(0).scenes[0][3][fine] = 99;
        ui.part_mut(0).scenes[0][5][strt] = 7;
        ui.part_mut(0).scenes[8][3][fine] = 55;
        // Se copian los p-locks de la pista 1 en la scene 1...
        click(&mut ui, Hit::SceneNum(0));
        cmd(&mut ui, 'c');
        // ...y se pegan en la pista 4, elegida con un clic en su botón: lo que tenía ahí se pierde.
        let source = ui.part().scenes[0][0];
        click(&mut ui, Hit::Tile(3));
        cmd(&mut ui, 'v');
        assert!(ui.part().scenes[0][3] == source);
        assert_eq!(ui.part().scenes[0][3][fine], NO_LOCK);
        // Las demás pistas de la scene y la copiada siguen como estaban.
        assert!(ui.part().scenes[0][0] == source);
        assert_eq!(ui.part().scenes[0][5][strt], 7);
        // En otra scene de la misma pista: sólo esa pista cambia.
        click(&mut ui, Hit::SceneNum(8));
        cmd(&mut ui, 'v');
        assert!(ui.part().scenes[8][3] == source);
        assert!(ui.part().scenes[8][0].iter().all(|&v| v == NO_LOCK));
        // Los de una pista de audio no van en una MIDI.
        ui.select_track(TRACKS);
        cmd(&mut ui, 'v');
        assert!(ui.part().scenes[8][TRACKS].iter().all(|&v| v == NO_LOCK));
        // Con un paso tocado por último, el mismo atajo copia ese paso.
        ui.gui.hits = vec![(Rect { x: 0, y: 0, w: 10, h: 10 }, Hit::Step(0, 3))];
        ui.gui_mouse(MouseEvent { x: 1, y: 1, kind: MouseKind::Down, command: true, shift: false, alt: false });
        cmd(&mut ui, 'c');
        assert!(matches!(ui.gui.clip, Some(Clip::Trig(..))));
    }

    #[test]
    fn copy_takes_the_step_under_the_cursor_or_the_page_when_the_page_was_picked() {
        let mut ui = ui();
        let click = |ui: &mut TeletrackUi, hit: Hit| {
            ui.gui.hits = vec![(Rect { x: 0, y: 0, w: 10, h: 10 }, hit)];
            ui.gui_mouse(MouseEvent { x: 1, y: 1, kind: MouseKind::Down, command: true, shift: false, alt: false });
            ui.gui_mouse(MouseEvent { x: 1, y: 1, kind: MouseKind::Up, command: true, shift: false, alt: false });
        };
        let cmd = |ui: &mut TeletrackUi, c| tele_ui::MachineUi::key(ui, KeyEvent::new(KeyCode::Char(c), tele_ui::COMMAND));
        // Un trig con dos p-locks en el paso 3 de T1, y otro suelto en el 5.
        ui.set_trig(0, 2, true);
        ui.set_lock(0, 2, Param::Ptch, 70);
        ui.set_lock(0, 2, Param::Strt, 9);
        ui.set_trig(0, 4, true);
        let source = ui.trig(0, 2);
        // Elegido el paso (⌘+clic: sin tocar su trig), se copia él solo...
        click(&mut ui, Hit::Step(0, 2));
        cmd(&mut ui, 'c');
        assert!(ui.message.contains("2 p-locks"), "{}", ui.message);
        // ...y se pega sobre el elegido, también en otra pista: lo que tenía se pierde.
        ui.set_lock(3, 9, Param::Fine, 99);
        click(&mut ui, Hit::Step(3, 9));
        cmd(&mut ui, 'v');
        assert!(ui.trig(3, 9) == source && ui.trig(3, 9).locks[Param::Fine as usize] == NO_LOCK);
        assert!(!ui.trig(3, 4).on, "sólo ese paso");
        // En una pista MIDI no va: los p-locks son otros.
        click(&mut ui, Hit::Step(TRACKS, 1));
        cmd(&mut ui, 'v');
        assert!(!ui.trig(TRACKS, 1).on);
        // Elegida la página, se copia entera y se pega en la que se elija.
        ui.select_track(0);
        ui.set_length(0, 128);
        click(&mut ui, Hit::SeqPage(0));
        cmd(&mut ui, 'c');
        assert!(matches!(ui.gui.clip, Some(Clip::Page(_))));
        click(&mut ui, Hit::SeqPage(1));
        cmd(&mut ui, 'v');
        assert!(ui.trig(0, PAGE + 2) == source && ui.trig(0, PAGE + 4).on);
        // Y al volver a un paso, vuelve a ser el paso.
        click(&mut ui, Hit::Step(0, 4));
        cmd(&mut ui, 'c');
        assert!(matches!(ui.gui.clip, Some(Clip::Trig(..))));
    }

    #[test]
    fn undo_snapshots_see_every_kind_of_edit_and_restore_it() {
        use tele_ui::MachineUi;
        let mut ui = ui();
        let snap = ui.undo_snapshot().expect("teletrack se deshace");
        assert!(!ui.undo_changed(&*snap), "recién sacada, no hay cambios");
        // Un trig, un parámetro de la part, una scene y un mute: cada uno se ve.
        let edits: [&dyn Fn(&mut TeletrackUi); 5] = [
            &|u| u.set_trig(0, 3, true),
            &|u| u.set_param(0, Param::Ptch, 70),
            &|u| u.part_mut(0).scenes[2][0][Param::Fine as usize] = 90,
            &|u| u.toggle_mute(1),
            &|u| u.pat_mut(0).length = 32,
        ];
        for edit in edits {
            let mut ui = super::tests::ui();
            let snap = ui.undo_snapshot().unwrap();
            edit(&mut ui);
            assert!(ui.undo_changed(&*snap));
            ui.undo_restore(snap);
            let fresh = super::tests::ui();
            assert_eq!(ui.song, fresh.song);
            assert_eq!(ui.mutes, fresh.mutes);
        }
        // Lo que cambió a mitad de una foto y se vuelve a la foto, no cuesta de más.
        ui.set_trig(0, 3, true);
        assert!(ui.undo_cost(&*snap) > 0, "la foto guarda su copia del pattern");
        ui.undo_restore(snap);
        assert!(!ui.trig(0, 3).on);
    }

    #[test]
    fn length_reaches_eight_pages_and_the_cursor_follows() {
        let mut ui = ui();
        ui.set_length(0, 2000);
        assert_eq!(ui.pat().track_len(0), STEPS);
        assert_eq!(ui.pat().track_len(1), DEFAULT_LENGTH, "cada pista con su largo");
        ui.move_cursor(300);
        assert_eq!((ui.gui.step, ui.gui.page), (300, 4));
        key(&mut ui, KeyCode::Char(']'));
        assert_eq!((ui.gui.step, ui.gui.page), (364, 5));
        ui.set_length(0, 0);
        assert_eq!(ui.pat().track_len(0), 1);
        assert_eq!(ui.gui.step, PAGE - 1, "el cursor vuelve a la última página en uso");
    }

    #[test]
    fn doubling_copies_the_steps_and_pages_copy_and_paste() {
        let mut ui = ui();
        ui.set_trig(0, 3, true);
        // Con shift (una D sin shift es Bloq Mayús: la d de siempre).
        ui.gui_key(KeyEvent::new(KeyCode::Char('D'), KeyModifiers::SHIFT));
        assert_eq!(ui.pat().track_len(0), 32);
        assert!(ui.trig(0, 19).on);
        // Copiar la página 1 (elegida con `[`) y pegarla en la 2.
        ui.set_length(0, 128);
        key(&mut ui, KeyCode::Char('['));
        cmd(&mut ui, KeyCode::Char('c'));
        key(&mut ui, KeyCode::Char(']'));
        cmd(&mut ui, KeyCode::Char('v'));
        assert!(ui.trig(0, 64 + 3).on && ui.trig(0, 64 + 19).on);
    }

    #[test]
    fn scale_mode_switches_between_per_track_and_pattern() {
        let mut ui = ui();
        ui.set_length(0, 48);
        ui.set_speed(0, 1); // más rápido
        assert_eq!(ui.pat().track_ticks(0), 4);
        key(&mut ui, KeyCode::Char('t'));
        assert!(!ui.pat().per_track);
        assert_eq!((ui.pat().track_len(5), ui.pat().track_ticks(5)), (48, 4), "todas siguen a la elegida");
        key(&mut ui, KeyCode::Char('t'));
        assert!(ui.pat().per_track && ui.pat().length == 0);
        assert_eq!(ui.pat().tracks[5].length, 48);
    }

    #[test]
    fn slices_are_made_edited_and_saved_next_to_the_audio() {
        let mut ui = ui();
        let file = wav("sliced.wav", 44_100);
        ui.gui_drop(&file);
        let slot = ui.slot().unwrap();
        key(&mut ui, KeyCode::BackTab); // onda
        // El menú de rejillas se abre en 16: dos a la izquierda está la de 8.
        key(&mut ui, KeyCode::Char('g'));
        alt(&mut ui, KeyCode::Left);
        alt(&mut ui, KeyCode::Left);
        shift(&mut ui, KeyCode::Enter);
        assert_eq!(ui.slices(slot).len(), 8);
        // El archivo acompañante se guarda solo.
        assert_eq!(slices::load_sidecar(&file).len(), 8);
        // Elegir el tercero y hacerlo sonar en la pista.
        alt(&mut ui, KeyCode::Right);
        alt(&mut ui, KeyCode::Right);
        shift(&mut ui, KeyCode::Enter);
        assert_eq!(ui.part().tracks[0].params[Param::Slic as usize], 3);
        // Partirlo en dos y borrar uno.
        key(&mut ui, KeyCode::Char('a'));
        assert_eq!(ui.slices(slot).len(), 9);
        let mid = ui.slices(slot)[3].0;
        assert!((mid - 0.3125).abs() < 1e-4, "{mid}");
        key(&mut ui, KeyCode::Delete);
        assert_eq!(ui.slices(slot).len(), 8);
        assert_eq!(slices::load_sidecar(&file).len(), 8);
        // Mover el fin del elegido lo vuelve asimétrico.
        ui.gui.wave_rect = Rect { x: 0, y: 0, w: 1000, h: 50 };
        let before = ui.slices(slot)[ui.gui.slice];
        shift(&mut ui, KeyCode::Down);
        let after = ui.slices(slot)[ui.gui.slice];
        assert!(after.1 < before.1 && after.0 == before.0);
        // Otra máquina que carga el mismo archivo encuentra los slices.
        let mut other = ui_plain();
        let slot2 = other.load_wav(&file).unwrap();
        assert_eq!(other.slices(slot2).len(), 8);
    }

    fn ui_plain() -> TeletrackUi {
        ui()
    }

    #[test]
    fn dragging_a_shared_edge_moves_both_slices() {
        let mut ui = ui();
        let file = wav("edges.wav", 44_100);
        ui.gui_drop(&file);
        let slot = ui.slot().unwrap();
        ui.set_slices(slot, slices::grid(4));
        ui.gui.wave_rect = Rect { x: 0, y: 0, w: 1000, h: 50 };
        ui.gui.hits = vec![(ui.gui.wave_rect, Hit::Wave)];
        ui.gui.slice = 3;
        // Sin shift el borde entre el 1 y el 2 (x = 250) no se agarra.
        ui.gui_mouse(MouseEvent { x: 251, y: 10, kind: MouseKind::Down, command: false, shift: false, alt: false });
        ui.gui_mouse(MouseEvent { x: 300, y: 10, kind: MouseKind::Move, command: false, shift: false, alt: false });
        ui.gui_mouse(MouseEvent { x: 300, y: 10, kind: MouseKind::Up, command: false, shift: false, alt: false });
        assert_eq!(ui.slices(slot), slices::grid(4));
        // Con shift lo agarra y lo lleva a 300.
        ui.gui_mouse(MouseEvent { x: 251, y: 10, kind: MouseKind::Down, command: false, shift: true, alt: false });
        ui.gui_mouse(MouseEvent { x: 300, y: 10, kind: MouseKind::Move, command: false, shift: true, alt: false });
        ui.gui_mouse(MouseEvent { x: 300, y: 10, kind: MouseKind::Up, command: false, shift: true, alt: false });
        let s = ui.slices(slot);
        assert!((s[0].1 - 0.3).abs() < 1e-3 && (s[1].0 - 0.3).abs() < 1e-3, "{s:?}");
        // Dos clics seguidos en un slice no lo parten; con el modificador suena desde ahí, sin partir.
        ui.gui_mouse(MouseEvent { x: 600, y: 10, kind: MouseKind::Down, command: false, shift: false, alt: false });
        ui.gui_mouse(MouseEvent { x: 600, y: 10, kind: MouseKind::Up, command: false, shift: false, alt: false });
        ui.gui_mouse(MouseEvent { x: 600, y: 10, kind: MouseKind::Down, command: false, shift: false, alt: false });
        ui.gui_mouse(MouseEvent { x: 600, y: 10, kind: MouseKind::Up, command: false, shift: false, alt: false });
        assert_eq!(ui.slices(slot).len(), 4);
        ui.gui_mouse(MouseEvent { x: 600, y: 10, kind: MouseKind::Down, command: true, shift: false, alt: false });
        assert_eq!(ui.slices(slot).len(), 4);
    }

    #[test]
    fn shift_drag_puts_a_slice_edge_on_the_nearest_zero_crossing() {
        let mut ui = ui();
        let file = wav("zeros.wav", 44_100);
        ui.gui_drop(&file);
        let slot = ui.slot().unwrap();
        // Una senoidal de 100 cuadros por vuelta: cruza el cero cada 50.
        let data: Vec<f32> = (0..44_100).map(|i| (i as f32 * std::f32::consts::TAU / 100.0).sin() * 0.8).collect();
        ui.pool[slot].sample = Arc::new(tele_dsp::Sample::from_mono("sin", 44_100.0, data));
        ui.set_slices(slot, slices::grid(4));
        ui.gui.wave_rect = Rect { x: 0, y: 0, w: 1000, h: 50 };
        ui.gui.hits = vec![(ui.gui.wave_rect, Hit::Wave)];
        let drag = |ui: &mut TeletrackUi, from, to, shift| {
            ui.gui_mouse(MouseEvent { x: from, y: 10, kind: MouseKind::Down, command: false, shift, alt: false });
            ui.gui_mouse(MouseEvent { x: to, y: 10, kind: MouseKind::Move, command: false, shift, alt: false });
            ui.gui_mouse(MouseEvent { x: to, y: 10, kind: MouseKind::Up, command: false, shift, alt: false });
        };
        // Sin shift, el borde entre el 1 y el 2 no se mueve...
        drag(&mut ui, 251, 300, false);
        assert_eq!(ui.slices(slot), slices::grid(4));
        // ...con shift, llevado a x = 300 (cuadro 13230), cae en el cruce más cercano (13250), y los dos slices juntos.
        drag(&mut ui, 251, 300, true);
        let s = ui.slices(slot);
        let at = s[0].1 * 44_100.0;
        assert!((at - 13_250.0).abs() < 1.5 && s[0].1 == s[1].0, "{at}");
        // El fin de un slice suelto también.
        ui.set_slices(slot, vec![(0.1, 0.2, None)]);
        drag(&mut ui, 200, 300, true);
        let end = ui.slices(slot)[0].1 * 44_100.0;
        assert!((end - 13_250.0).abs() < 1.5, "{end}");
    }

    #[test]
    fn two_quick_clicks_on_the_bare_wave_add_a_slice_where_they_land() {
        let mut ui = ui();
        let file = wav("bare.wav", 44_100);
        ui.gui_drop(&file);
        let slot = ui.slot().unwrap();
        ui.gui.wave_rect = Rect { x: 0, y: 0, w: 1000, h: 50 };
        ui.gui.hits = vec![(ui.gui.wave_rect, Hit::Wave)];
        let click = |ui: &mut TeletrackUi, x| {
            ui.gui_mouse(MouseEvent { x, y: 10, kind: MouseKind::Down, command: false, shift: false, alt: false });
            ui.gui_mouse(MouseEvent { x, y: 10, kind: MouseKind::Up, command: false, shift: false, alt: false });
        };
        // Uno solo toca y no deja nada; con el modificador tampoco.
        click(&mut ui, 400);
        ui.gui_mouse(MouseEvent { x: 700, y: 10, kind: MouseKind::Down, command: true, shift: false, alt: false });
        assert!(ui.slices(slot).is_empty());
        // Dos seguidos parten el sample ahí.
        click(&mut ui, 400);
        assert_eq!(ui.slices(slot).len(), 2);
        assert!((ui.slices(slot)[0].1 - 0.4).abs() < 1e-2);
    }

    #[test]
    fn dragging_the_end_mark_sets_the_length_of_the_track() {
        let mut reg = teleplug::Registry::default();
        tele_fx::register(&mut reg);
        let (_rt, mut ui) = crate::new(Arc::new(reg));
        ui.gui.active = true;
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        ui.draw_gui(&mut c, 0, &host);
        assert_eq!(ui.pat().track_len(0), 16);
        let (zone, x, w) = ui.gui.hits.iter().find_map(|&(z, h)| if let Hit::End(0, x, w) = h { Some((z, x, w)) } else { None }).expect("la marca del fin");
        let (mx, my) = (zone.x + zone.w / 2, zone.y + zone.h / 2);
        // Los pasos ocupan todo el ancho, todos a la misma distancia.
        assert_eq!(lane_x(x, w, PAGE), x + w);
        assert!(((lane_x(x, w, 4) - lane_x(x, w, 3)) - (lane_x(x, w, 3) - lane_x(x, w, 2))).abs() <= 1);
        assert!(((lane_x(x, w, 16) - lane_x(x, w, 15)) - (lane_x(x, w, 3) - lane_x(x, w, 2))).abs() <= 1);
        // Se la agarra y se la suelta sobre el paso 25: la pista dura 24.
        ui.gui_mouse(MouseEvent { x: mx, y: my, kind: MouseKind::Down, command: false, shift: false, alt: false });
        ui.gui_mouse(MouseEvent { x: lane_x(x, w, 24) + 1, y: my, kind: MouseKind::Move, command: false, shift: false, alt: false });
        assert_eq!(ui.pat().track_len(0), 24);
        // Más allá del borde llega al fin de la página, y nunca baja de 1.
        ui.gui_mouse(MouseEvent { x: 5000, y: my, kind: MouseKind::Move, command: false, shift: false, alt: false });
        assert_eq!(ui.pat().track_len(0), PAGE);
        ui.gui_mouse(MouseEvent { x: 0, y: my, kind: MouseKind::Move, command: false, shift: false, alt: false });
        assert_eq!(ui.pat().track_len(0), 1);
        ui.gui_mouse(MouseEvent { x: 0, y: my, kind: MouseKind::Up, command: false, shift: false, alt: false });
        assert_eq!(ui.gui.drag, None);
        // No tocó ningún trig.
        assert!((0..PAGE).all(|s| !ui.trig(0, s).on));
    }

    #[test]
    fn the_square_on_a_track_mutes_it_without_selecting_it() {
        let mut reg = teleplug::Registry::default();
        tele_fx::register(&mut reg);
        let (_rt, mut ui) = crate::new(Arc::new(reg));
        ui.gui.active = true;
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        for track in [2, TRACKS + 5] {
            ui.draw_gui(&mut c, 0, &host);
            let z = ui.gui.hits.iter().rev().find(|(_, h)| *h == Hit::Mute(track)).expect("el cuadradito").0;
            ui.gui_mouse(MouseEvent { x: z.x + z.w / 2, y: z.y + z.h / 2, kind: MouseKind::Down, command: false, shift: false, alt: false });
            assert!(ui.mutes[track] && ui.track == 0);
            ui.gui_mouse(MouseEvent { x: z.x + z.w / 2, y: z.y + z.h / 2, kind: MouseKind::Down, command: false, shift: false, alt: false });
            assert!(!ui.mutes[track]);
        }
    }

    #[test]
    fn backspace_on_the_chosen_track_resets_it_after_asking_and_undo_brings_it_back() {
        use tele_ui::MachineUi;
        let mut reg = teleplug::Registry::default();
        tele_fx::register(&mut reg);
        let (_rt, mut ui) = crate::new(Arc::new(reg));
        ui.gui.active = true;
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let path = wav("reset.wav", 4800);
        ui.load_into(&path, 2);
        let tile_click = |ui: &mut TeletrackUi, c: &mut tele_gfx::Canvas, track: usize| {
            ui.draw_gui(c, 0, &host);
            let z = ui.gui.hits.iter().rev().find(|(_, h)| *h == Hit::Tile(track)).expect("el botón").0;
            ui.gui_mouse(MouseEvent { x: z.x + 8, y: z.y + 28, kind: MouseKind::Down, command: false, shift: false, alt: false });
            ui.gui_mouse(MouseEvent { x: z.x + 8, y: z.y + 28, kind: MouseKind::Up, command: false, shift: false, alt: false });
        };
        tile_click(&mut ui, &mut c, 2);
        ui.set_trig(2, 5, true);
        ui.set_absolute(Param::Ptch, 70);
        ui.part_mut(ui.part_index()).scenes[1][2][Param::Ptch as usize] = 40;
        let id = ui.pattern_index();
        let snap = ui.undo_snapshot().unwrap();
        // ⌫ pregunta; otra tecla deja todo como estaba.
        key(&mut ui, KeyCode::Backspace);
        assert_eq!(ui.gui.reset_confirm, Some(2));
        assert!(ui.captures_keys(), "mientras pregunta, las teclas son suyas");
        key(&mut ui, KeyCode::Char('x'));
        assert!(ui.gui.reset_confirm.is_none() && ui.track_sample(2).is_some());
        // Enter la resetea: sin sample, sin trigs, parámetros y scenes de fábrica.
        key(&mut ui, KeyCode::Backspace);
        key(&mut ui, KeyCode::Enter);
        assert!(ui.track_sample(2).is_none());
        assert!(!ui.pat_mut(id).tracks[2].trigs[5].on);
        assert_eq!(ui.part().tracks[2], ui.song.default_part.tracks[2]);
        assert_eq!(ui.part().scenes[1][2], EMPTY_LOCKS);
        // Se deshace.
        assert!(ui.undo_changed(snap.as_ref()));
        ui.undo_restore(snap);
        assert!(ui.track_sample(2).is_some() && ui.trig(2, 5).on);
        assert_eq!(ui.part().tracks[2].params[Param::Ptch as usize], 70);
        // Una MIDI: su secuencia y configuración.
        tile_click(&mut ui, &mut c, TRACKS + 1);
        ui.set_trig(TRACKS + 1, 3, true);
        key(&mut ui, KeyCode::Delete);
        key(&mut ui, KeyCode::Enter);
        assert!(!ui.trig(TRACKS + 1, 3).on);
        // Lejos de los botones de pista, ⌫ no resetea nada.
        ui.gui.area = Area::Seq;
        ui.gui.tile_focus = false;
        key(&mut ui, KeyCode::Backspace);
        assert!(ui.gui.reset_confirm.is_none());
    }

    #[test]
    fn the_input_button_picks_one_or_two_interface_inputs_even_without_a_sample() {
        let mut ui = tests::ui();
        tele_ui::MachineUi::input_channels(&mut ui, 4);
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        ui.select_track(6);
        let click = |ui: &mut TeletrackUi, c: &mut tele_gfx::Canvas, want: Hit| {
            ui.draw_gui(c, 0, &host);
            let z = ui.gui.hits.iter().rev().find(|(_, h)| *h == want).unwrap_or_else(|| panic!("{want:?}")).0;
            ui.gui_mouse(MouseEvent { x: z.x + z.w / 2, y: z.y + z.h / 2, kind: MouseKind::Down, command: false, shift: false, alt: false });
        };
        // La pista no tiene sample y el botón está igual.
        click(&mut ui, &mut c, Hit::Button(Button::Input));
        assert_eq!(ui.gui.wave_menu, Some(WaveMenu::Input(0)));
        click(&mut ui, &mut c, Hit::InputPick(2));
        assert_eq!(ui.track_inputs(6), (2, 0), "una: mono");
        click(&mut ui, &mut c, Hit::InputPick(3));
        assert_eq!(ui.track_inputs(6), (2, 3), "dos: estéreo, el menú sigue abierto");
        click(&mut ui, &mut c, Hit::InputPick(4));
        assert_eq!(ui.track_inputs(6), (3, 4), "una tercera reemplaza a la más vieja");
        click(&mut ui, &mut c, Hit::InputPick(3));
        assert_eq!(ui.track_inputs(6), (4, 0), "apagar una deja la otra");
        click(&mut ui, &mut c, Hit::InputPick(0));
        assert_eq!(ui.track_inputs(6), (0, 0), "— las saca");
        // Con el teclado: i abre, flechas y Enter, Esc cierra.
        key(&mut ui, KeyCode::Esc);
        assert!(ui.gui.wave_menu.is_none());
        ui.gui.area = Area::Wave;
        key(&mut ui, KeyCode::Char('i'));
        key(&mut ui, KeyCode::Right);
        key(&mut ui, KeyCode::Enter);
        assert_eq!(ui.track_inputs(6), (1, 0));
        // ⌘ en su cuadradito: solo, aunque la pista no tenga sample. Con el
        // menú todavía abierto, el clic lo cierra y también pone el solo.
        assert!(ui.gui.wave_menu.is_some());
        ui.draw_gui(&mut c, 0, &host);
        let z = ui.gui.hits.iter().rev().find(|(_, h)| *h == Hit::Mute(6)).expect("el cuadradito").0;
        ui.gui_mouse(MouseEvent { x: z.x + z.w / 2, y: z.y + z.h / 2, kind: MouseKind::Down, command: true, shift: false, alt: false });
        assert!(ui.solos[6] && !ui.silenced(6) && ui.silenced(0), "solo en una pista con sólo entrada");
        // INP está en la página AMP.
        assert!(AUDIO_PAGES[1].1.contains(&Param::InMx));
    }

    #[test]
    fn the_patch_bay_and_the_input_button_are_the_same_inputs_of_the_part_of_now() {
        use tele_ui::MachineUi;
        let mut ui = tests::ui();
        MachineUi::input_channels(&mut ui, 4);
        ui.select_track(6);
        ui.pick_input(3);
        ui.pick_input(4);
        assert_eq!((MachineUi::audio_ins(&ui).len(), MachineUi::audio_ins(&ui)[6]), (8, (3, 4)));
        MachineUi::set_audio_in(&mut ui, 6, 1, 2);
        // Una pista MIDI no tiene entrada de audio: no le cambia el canal.
        let midi = ui.track_inputs(8);
        MachineUi::set_audio_in(&mut ui, 8, 3, 4);
        assert_eq!((ui.track_inputs(6), ui.track_inputs(8)), ((1, 2), midi));
        assert_eq!(MachineUi::audio_ins_of(&ui), "PART 1");
        // Otra máquina por el segundo bus: tiene su nombre, y elegir una
        // entrada de la interfaz la reemplaza entera.
        MachineUi::input_machines(&mut ui, &["vst".into(), "telefemme".into()]);
        let bus = tele_core::BUS_CHANNEL as u8 + 3;
        MachineUi::set_audio_in(&mut ui, 6, bus, bus + 1);
        assert_eq!((ui.track_inputs(6), ui.machine_input(6)), ((bus, bus + 1), Some("telefemme")));
        ui.pick_input(2);
        assert_eq!((ui.track_inputs(6), ui.machine_input(6)), ((2, 0), None));
    }

    #[test]
    fn with_an_input_the_track_header_is_a_meter_of_what_comes_in() {
        let mut ui = tests::ui();
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let header = |ui: &mut TeletrackUi, c: &mut tele_gfx::Canvas, track: usize, at: f32| {
            ui.draw_gui(c, 0, &host);
            let z = ui.gui.hits.iter().rev().find(|(_, h)| *h == Hit::Tile(track)).unwrap().0;
            let x = z.x + 1 + ((z.w - 2) as f32 * at) as i32;
            c.px[(z.y + 12) as usize * c.w + x as usize]
        };
        // Sin entrada, la cabecera de una pista vacía es su hueco, apagado.
        assert_eq!(header(&mut ui, &mut c, 6, 0.1), tok::well());
        // Con entrada y un pico de -6 dB: encendida hasta el 87 %, verde y después amarilla.
        ui.set_inputs(6, 1, 0);
        ui.shared.input_peak[6].store(0.5f32.to_bits(), Ordering::Relaxed);
        assert_eq!(header(&mut ui, &mut c, 6, 0.1), col::meter()[0].0);
        // La escala: -6 dB enciende hasta el 87 %; -9,6 dB ya es amarillo y lo de más allá, apagado.
        let mut strip = tele_gfx::Canvas::new(100, 4);
        assert_eq!(meter_band(&mut strip, Rect { x: 0, y: 0, w: 100, h: 4 }, 0.5), 87);
        let at = |x: usize| strip.px[x];
        assert_eq!((at(50), at(80), at(90), at(98)), (col::meter()[0].0, col::meter()[1].0, col::meter()[1].1, col::meter()[2].1));
        std::thread::sleep(Duration::from_millis(400));
        // Sin señal, cae (la mitad cada 150 ms): a los 400 ms, unos -22 dB.
        assert_eq!(header(&mut ui, &mut c, 6, 0.7), col::meter()[0].1, "a los 400 ms ya bajó de -14 dB");
    }

    #[test]
    fn the_midi_switch_in_the_window_and_the_square_of_the_tile_are_the_same_one() {
        let mut ui = tests::ui();
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        ui.draw_gui(&mut c, 0, &host);
        let z = ui.gui.hits.iter().rev().find(|(_, h)| *h == Hit::Button(Button::MidiOut)).expect("la llave").0;
        let click = |x, y| MouseEvent { x, y, kind: MouseKind::Down, command: false, shift: false, alt: false };
        ui.gui_mouse(click(z.x + z.w / 2, z.y + z.h / 2));
        assert!(ui.midi_off, "la llave de la ventana cierra la salida MIDI");
        assert!((TRACKS..ALL_TRACKS).all(|t| ui.silenced(t)) && (0..TRACKS).all(|t| !ui.silenced(t)), "calla las MIDI, no las de audio");
        // El cuadradito violeta de la miniatura (lo dibuja el host) es la misma llave.
        use tele_ui::MachineUi;
        assert_eq!(ui.midi_muted(), Some(true));
        ui.set_midi_muted(false);
        assert!(!ui.midi_off && !ui.silenced(TRACKS));
    }

    #[test]
    fn a_click_on_the_empty_wave_of_an_audio_track_opens_the_samples() {
        let mut ui = tests::ui();
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        ui.select_track(6);
        ui.draw_gui(&mut c, 0, &host);
        let z = ui.gui.hits.iter().rev().find(|(_, h)| *h == Hit::EmptyWave).expect("la onda vacía").0;
        ui.gui_mouse(MouseEvent { x: z.x + z.w / 2, y: z.y + z.h / 2, kind: MouseKind::Down, command: false, shift: false, alt: false });
        assert_eq!(ui.gui.view, View::Browser);
    }

    #[test]
    fn enter_fires_retrig_and_shift_enter_does_what_the_area_does() {
        let mut ui = tests::ui();
        ui.gui.area = Area::Seq;
        let (track, step) = (ui.track, ui.gui.step);
        key(&mut ui, KeyCode::Enter);
        assert!(matches!(ui.gui.pressed, Some((Button::Retrig, _))), "se enciende el RETRIG");
        assert!(!ui.trig(track, step).on, "Enter solo no pone un trig");
        shift(&mut ui, KeyCode::Enter);
        assert!(ui.trig(track, step).on, "shift+Enter sí");
    }

    #[test]
    fn command_on_a_mute_square_makes_solo_groups() {
        let mut reg = teleplug::Registry::default();
        tele_fx::register(&mut reg);
        let (_rt, mut ui) = crate::new(Arc::new(reg));
        ui.gui.active = true;
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let click = |ui: &mut TeletrackUi, c: &mut tele_gfx::Canvas, track: usize, command: bool| {
            ui.draw_gui(c, 0, &host);
            let z = ui.gui.hits.iter().rev().find(|(_, h)| *h == Hit::Mute(track)).expect("el cuadradito").0;
            ui.gui_mouse(MouseEvent { x: z.x + z.w / 2, y: z.y + z.h / 2, kind: MouseKind::Down, command, shift: false, alt: false });
        };
        let heard = |ui: &TeletrackUi| (0..ALL_TRACKS).filter(|&t| !ui.silenced(t)).collect::<Vec<_>>();
        // La 4 tenía su mute y la 2 suena: ⌘ en la 2 la deja sola.
        click(&mut ui, &mut c, 4, false);
        click(&mut ui, &mut c, 2, true);
        assert_eq!(heard(&ui), vec![2]);
        // ⌘ en otra la suma al grupo, aunque tuviera mute; la 2 sigue.
        click(&mut ui, &mut c, 4, true);
        click(&mut ui, &mut c, TRACKS + 1, true);
        assert_eq!(heard(&ui), vec![2, 4, TRACKS + 1]);
        // Otra vez ⌘ la saca; sin ninguna en solo vuelven los mutes de antes.
        click(&mut ui, &mut c, 2, true);
        assert_eq!(heard(&ui), vec![4, TRACKS + 1]);
        click(&mut ui, &mut c, 4, true);
        click(&mut ui, &mut c, TRACKS + 1, true);
        assert_eq!(heard(&ui).len(), ALL_TRACKS - 1);
        assert!(ui.silenced(4) && ui.mutes == { let mut m = [false; ALL_TRACKS]; m[4] = true; m }, "el mute de la 4 sigue");
        // En modo solo, un clic simple en cualquier cuadradito sale del solo y desmutea todo.
        click(&mut ui, &mut c, 7, false);
        click(&mut ui, &mut c, 2, true);
        assert_eq!(heard(&ui), vec![2]);
        click(&mut ui, &mut c, 9, false);
        assert_eq!(heard(&ui).len(), ALL_TRACKS, "todas suenan");
        assert!(ui.solos.iter().all(|&s| !s) && ui.mutes.iter().all(|&m| !m));
    }

    #[test]
    fn the_two_times_of_the_delay_move_together_while_synced() {
        let mut reg = teleplug::Registry::default();
        tele_fx::register(&mut reg);
        let (_rt, mut ui) = crate::new(Arc::new(reg));
        let delay = ui.fx_entry(1).unwrap();
        let at = |id: &str| delay.params.iter().position(|p| p.id == id).unwrap();
        let (left, right, sync) = (Param::fx(1, at("time")), Param::fx(1, at("timer")), Param::fx(1, at("sync")));
        let value = |ui: &TeletrackUi, p: Param| ui.part().tracks[0].params[p as usize];
        // De fábrica van enlazados: se mueva la que se mueva, la otra la sigue.
        ui.set_absolute(left, 31);
        assert_eq!((value(&ui, left), value(&ui, right)), (31, 31));
        ui.set_absolute(right, 63);
        assert_eq!((value(&ui, left), value(&ui, right)), (63, 63));
        assert_eq!(ui.fmt_value(left, 63), "1/2");
        // Sin SYNC, cada una por su lado.
        ui.set_absolute(sync, 0);
        ui.set_absolute(right, 15);
        assert_eq!((value(&ui, left), value(&ui, right)), (63, 15));
        // Al volver a enlazar, la derecha toma el tiempo de la izquierda.
        ui.set_absolute(sync, 127);
        assert_eq!((value(&ui, left), value(&ui, right)), (63, 63));
        // Un p-lock en una es un p-lock en las dos.
        ui.target = Target::Step(4);
        ui.set_absolute(right, 7);
        let locks = ui.trig(0, 4).locks;
        assert_eq!((locks[left as usize], locks[right as usize]), (7, 7));
        assert_eq!((value(&ui, left), value(&ui, right)), (63, 63));
    }

    #[test]
    fn a_vst_goes_into_the_chain_from_the_menu_by_brand_and_survives_saving() {
        use tele_ui::MachineUi;
        let info = |name: &str, vendor: &str| tele_vst::PluginInfo { format: tele_vst::Format::Vst3, path: format!("/no/{name}.vst3").into(), uid: name.to_string(), name: name.to_string(), vendor: vendor.to_string(), instrument: false };
        tele_vst::shared::set_catalog(&[info("Zeta", "Brand B"), info("Alfa", "Brand A"), info("Beta", "Brand A")]);
        let mut reg = teleplug::Registry::default();
        tele_fx::register(&mut reg);
        let reg = Arc::new(reg);
        let (_rt, mut ui) = crate::new(Arc::clone(&reg));
        ui.gui.active = true;
        ui.page = 2;
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let draw = |ui: &mut TeletrackUi, c: &mut tele_gfx::Canvas| ui.draw_gui(c, 0, &host);
        let click = |ui: &mut TeletrackUi, want: Hit| {
            let z = ui.gui.hits.iter().rev().find(|(_, h)| *h == want).expect("está a la vista").0;
            ui.gui_mouse(MouseEvent { x: z.x + 2, y: z.y + 2, kind: MouseKind::Down, command: false, shift: false, alt: false });
            ui.gui_mouse(MouseEvent { x: z.x + 2, y: z.y + 2, kind: MouseKind::Up, command: false, shift: false, alt: false });
        };
        // + → «vst plugin…» → las marcas → los plugins de la primera.
        draw(&mut ui, &mut c);
        click(&mut ui, Hit::FxAdd);
        draw(&mut ui, &mut c);
        click(&mut ui, Hit::FxGo(FxLevel::Vendors));
        draw(&mut ui, &mut c);
        assert!(ui.gui.fx_menu.is_some() && ui.gui.fx_rows == 3, "volver y dos marcas");
        click(&mut ui, Hit::FxGo(FxLevel::Plugins(0)));
        draw(&mut ui, &mut c);
        assert_eq!(ui.gui.fx_rows, 3, "volver, Alfa y Beta");
        // Beta es el índice 2 del catálogo.
        click(&mut ui, Hit::FxVst(2));
        assert!(ui.gui.fx_menu.is_none());
        let plugin = ui.part().tracks[0].fx[2];
        let i = ui.vst_of(plugin).expect("es un VST");
        assert_eq!((ui.fx_entry(2).unwrap().name.as_str(), ui.gui.fx_node), ("Beta", 2));
        // Sin perillas asignadas no muestra ninguna; con una, ésa (aunque no sea la primera).
        assert!(ui.visible_params().is_empty());
        ui.vsts[i].knobs[4] = Some((7, "Cutoff".into()));
        ui.vsts[i].preset = "brillo".into();
        ui.set_param(0, Param::fx(2, 4), 99);
        assert_eq!(ui.visible_params(), [Param::fx(2, 4)]);
        draw(&mut ui, &mut c);
        assert!([Hit::VstOpen, Hit::VstAssign, Hit::VstSave, Hit::VstPreset].iter().all(|h| ui.gui.hits.iter().any(|(_, x)| x == h)));
        // Enter no lo cambia por otro efecto (abriría su ventana).
        ui.cycle_plugin(2);
        assert_eq!(ui.part().tracks[0].fx[2], plugin);
        // Guardar y abrir en otra: el VST vuelve con su perilla, su valor y su preset.
        let dir = std::env::temp_dir();
        let table = ui.save(&dir);
        let (_rt2, mut other) = crate::new(reg);
        other.load(&table, &dir).unwrap();
        let j = other.vst_of(other.part().tracks[0].fx[2]).expect("sigue siendo un VST");
        assert_eq!((other.vsts[j].info.name.as_str(), other.vsts[j].preset.as_str()), ("Beta", "brillo"));
        assert_eq!(other.vsts[j].knobs[4], Some((7, "Cutoff".to_string())));
        assert_eq!(other.part().tracks[0].params[Param::fx(2, 4) as usize], 99);
        // Abrir de nuevo no deja al del proyecto anterior en uso.
        other.load(&table, &dir).unwrap();
        let k = other.vst_of(other.part().tracks[0].fx[2]).unwrap();
        assert!(k != j && other.vst_files().len() == 1);
    }

    #[test]
    fn the_fx_page_is_a_chain_of_effects_to_add_pick_and_remove() {
        let mut reg = teleplug::Registry::default();
        tele_fx::register(&mut reg);
        let (_rt, mut ui) = crate::new(Arc::new(reg));
        ui.gui.active = true;
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let draw = |ui: &mut TeletrackUi, c: &mut tele_gfx::Canvas| ui.draw_gui(c, 0, &host);
        let click = |ui: &mut TeletrackUi, want: Hit| {
            let z = ui.gui.hits.iter().rev().find(|(_, h)| *h == want).expect("está a la vista").0;
            ui.gui_mouse(MouseEvent { x: z.x + 2, y: z.y + 2, kind: MouseKind::Down, command: false, shift: false, alt: false });
            ui.gui_mouse(MouseEvent { x: z.x + 2, y: z.y + 2, kind: MouseKind::Up, command: false, shift: false, alt: false });
        };
        let has = |ui: &TeletrackUi, f: fn(&Hit) -> bool| ui.gui.hits.iter().any(|(_, h)| f(h));
        // Una pista nueva: filtro → delay. En la página FX se ve la cadena y
        // el secuenciador sigue entero, con sus vistas.
        ui.page = 2;
        draw(&mut ui, &mut c);
        assert_eq!(ui.fx_chain(), [0, 1]);
        assert!(has(&ui, |h| matches!(h, Hit::Step(..))) && has(&ui, |h| matches!(h, Hit::SeqTab(_))));
        let (filter, delay) = (ui.part().tracks[0].fx[0], ui.part().tracks[0].fx[1]);
        // Elegir el segundo nodo muestra sus perillas.
        click(&mut ui, Hit::FxNode(1));
        assert_eq!(ui.visible_params()[0], Param::fx(1, 0));
        // "+" abre el menú; elegir un plugin lo agrega al final y lo elige.
        draw(&mut ui, &mut c);
        click(&mut ui, Hit::FxAdd);
        draw(&mut ui, &mut c);
        let reverb = ui.catalog.find("tele.reverb").unwrap();
        click(&mut ui, Hit::FxPick(reverb as usize));
        assert_eq!((ui.fx_chain(), ui.gui.fx_node), (vec![0, 1, 2], 2));
        assert_eq!(ui.part().tracks[0].fx[2], reverb);
        // Un p-lock y un valor en el tercero...
        ui.set_lock(0, 3, Param::fx(2, 1), 99);
        ui.set_param(0, Param::fx(2, 0), 77);
        // Su switch lo apaga; `o` con el foco en el nodo lo prende, y otra vez lo apaga.
        draw(&mut ui, &mut c);
        click(&mut ui, Hit::FxSwitch(2));
        assert_eq!(ui.part().tracks[0].fx_off, 0b100);
        ui.gui.fx_focus = true;
        tests::key(&mut ui, KeyCode::Char('o'));
        assert_eq!(ui.part().tracks[0].fx_off, 0);
        tests::key(&mut ui, KeyCode::Char('o'));
        assert!(ui.fx_is_off(2) && ui.message.contains("off"), "{}", ui.message);
        // ...siguen con él, apagado como estaba, cuando se quita el primero y la cadena se corre.
        draw(&mut ui, &mut c);
        click(&mut ui, Hit::FxRemove(0));
        let pt = ui.part().tracks[0];
        assert_eq!(pt.fx, [delay, reverb, NO_FX, NO_FX]);
        assert_eq!(pt.fx_off, 0b010);
        assert_ne!(filter, delay);
        assert_eq!(pt.params[Param::fx(1, 0) as usize], 77);
        let locks = ui.trig(0, 3).locks;
        assert_eq!((locks[Param::fx(1, 1) as usize], locks[Param::fx(2, 1) as usize]), (99, NO_LOCK));
        // Un clic en el nodo elegido (quedó el primero) abre el menú para cambiarlo.
        draw(&mut ui, &mut c);
        assert_eq!(ui.gui.fx_node, 0);
        click(&mut ui, Hit::FxNode(0));
        draw(&mut ui, &mut c);
        click(&mut ui, Hit::FxPick(filter as usize));
        assert_eq!(ui.part().tracks[0].fx, [filter, reverb, NO_FX, NO_FX]);
    }

    #[test]
    fn effects_are_dragged_to_another_place_of_the_chain_and_pasted_after_the_chosen_one() {
        let mut reg = teleplug::Registry::default();
        tele_fx::register(&mut reg);
        let (_rt, mut ui) = crate::new(Arc::new(reg));
        ui.gui.active = true;
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let draw = |ui: &mut TeletrackUi, c: &mut tele_gfx::Canvas| ui.draw_gui(c, 0, &host);
        let zone = |ui: &TeletrackUi, want: Hit| ui.gui.hits.iter().rev().find(|(_, h)| *h == want).expect("está a la vista").0;
        let mouse = |ui: &mut TeletrackUi, x: i32, y: i32, kind: MouseKind| ui.gui_mouse(MouseEvent { x, y, kind, command: false, shift: false, alt: false });
        // Filtro → delay → reverb. El delay con una perilla movida, un p-lock,
        // un lock de scene y un LFO que le mueve otra perilla.
        ui.page = 2;
        let reverb = ui.catalog.find("tele.reverb").unwrap();
        ui.add_fx(reverb).unwrap();
        let [filter, delay, ..] = ui.part().tracks[0].fx;
        ui.set_param(0, Param::fx(1, 3), 91);
        ui.set_lock(0, 5, Param::fx(1, 4), 33);
        ui.part_mut(0).scenes[2][0][Param::fx(1, 3) as usize] = 12;
        ui.set_param(0, Param::Lfo1Dest, lfo_dest(0, Param::fx(1, 4)));
        ui.set_param(0, Param::fx(2, 0), 70);
        draw(&mut ui, &mut c);
        // La reverb, arrastrada hasta antes del filtro, queda primera; todo lo demás se corre con lo suyo.
        let (from, first) = (zone(&ui, Hit::FxNode(2)), zone(&ui, Hit::FxNode(0)));
        mouse(&mut ui, from.x + 20, from.y + 30, MouseKind::Down);
        mouse(&mut ui, first.x + 10, from.y + 30, MouseKind::Move);
        draw(&mut ui, &mut c);
        mouse(&mut ui, first.x + 10, from.y + 30, MouseKind::Up);
        let pt = ui.part().tracks[0];
        assert_eq!(pt.fx, [reverb, filter, delay, NO_FX]);
        assert!(ui.gui.fx_menu.is_none(), "arrastrar no abre el menú");
        assert_eq!(ui.gui.fx_node, 0, "sigue elegido el que se movió");
        assert_eq!((pt.params[Param::fx(0, 0) as usize], pt.params[Param::fx(2, 3) as usize]), (70, 91));
        assert_eq!(ui.trig(0, 5).locks[Param::fx(2, 4) as usize], 33);
        assert_eq!(ui.trig(0, 5).locks[Param::fx(1, 4) as usize], NO_LOCK);
        assert_eq!(ui.part().scenes[2][0][Param::fx(2, 3) as usize], 12);
        assert_eq!(ui.part().scenes[2][0][Param::fx(1, 3) as usize], NO_LOCK);
        assert_eq!(lfo_target(0, pt.params[Param::Lfo1Dest as usize]), Some(Param::fx(2, 4)), "el LFO sigue a su perilla");
        // El delay (ahora tercero) al medio: soltado entre la reverb y el filtro.
        draw(&mut ui, &mut c);
        let (from, mid) = (zone(&ui, Hit::FxNode(2)), zone(&ui, Hit::FxNode(1)));
        mouse(&mut ui, from.x + 20, from.y + 30, MouseKind::Down);
        mouse(&mut ui, mid.x + 10, from.y + 30, MouseKind::Move);
        mouse(&mut ui, mid.x + 10, from.y + 30, MouseKind::Up);
        let pt = ui.part().tracks[0];
        assert_eq!(pt.fx, [reverb, delay, filter, NO_FX]);
        assert_eq!(pt.params[Param::fx(1, 3) as usize], 91);
        assert_eq!(ui.trig(0, 5).locks[Param::fx(1, 4) as usize], 33);
        // Un clic sin mover en el elegido abre el menú para cambiarlo; moverlo
        // apenas (menos que un arrastre) también es un clic.
        draw(&mut ui, &mut c);
        let z = zone(&ui, Hit::FxNode(1));
        mouse(&mut ui, z.x + 20, z.y + 30, MouseKind::Down);
        mouse(&mut ui, z.x + 23, z.y + 30, MouseKind::Move);
        mouse(&mut ui, z.x + 23, z.y + 30, MouseKind::Up);
        assert!(ui.gui.fx_menu.is_some());
        assert_eq!(ui.part().tracks[0].fx, [reverb, delay, filter, NO_FX]);
        ui.gui.fx_menu = None;
        // Copiado el delay, se pega después del elegido de otra cadena (el
        // primero de la pista 2): el que seguía se corre un lugar, con lo suyo.
        cmd(&mut ui, KeyCode::Char('c'));
        ui.select_track(1);
        ui.set_param(1, Param::fx(1, 3), 44);
        ui.set_lock(1, 2, Param::fx(1, 0), 9);
        draw(&mut ui, &mut c);
        let z = zone(&ui, Hit::FxNode(0));
        mouse(&mut ui, z.x + 20, z.y + 30, MouseKind::Down);
        mouse(&mut ui, z.x + 20, z.y + 30, MouseKind::Up);
        ui.gui.fx_menu = None;
        cmd(&mut ui, KeyCode::Char('v'));
        let pt = ui.part().tracks[1];
        assert_eq!(pt.fx, [filter, delay, delay, NO_FX]);
        assert_eq!((pt.params[Param::fx(1, 3) as usize], pt.params[Param::fx(2, 3) as usize]), (91, 44));
        assert_eq!(ui.trig(1, 2).locks[Param::fx(2, 0) as usize], 9);
        assert_eq!(ui.trig(1, 2).locks[Param::fx(1, 0) as usize], NO_LOCK);
        assert_eq!(ui.gui.fx_node, 1, "queda elegido el pegado");
        // Con el último elegido, va al final.
        ui.gui.fx_node = 2;
        cmd(&mut ui, KeyCode::Char('v'));
        assert_eq!(ui.part().tracks[1].fx, [filter, delay, delay, delay]);
    }

    #[test]
    fn an_effect_is_copied_and_pasted_as_one_more_in_another_chain() {
        let mut reg = teleplug::Registry::default();
        tele_fx::register(&mut reg);
        let (_rt, mut ui) = crate::new(Arc::new(reg));
        ui.gui.active = true;
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let draw = |ui: &mut TeletrackUi, c: &mut tele_gfx::Canvas| ui.draw_gui(c, 0, &host);
        let click = |ui: &mut TeletrackUi, want: Hit| {
            let z = ui.gui.hits.iter().rev().find(|(_, h)| *h == want).expect("está a la vista").0;
            ui.gui_mouse(MouseEvent { x: z.x + 2, y: z.y + 2, kind: MouseKind::Down, command: false, shift: false, alt: false });
        };
        // En la pista 1, el segundo efecto (el delay) con dos perillas movidas,
        // un p-lock y un lock de scene.
        ui.page = 2;
        draw(&mut ui, &mut c);
        click(&mut ui, Hit::FxNode(1));
        let delay = ui.part().tracks[0].fx[1];
        ui.set_param(0, Param::fx(1, 0), 91);
        ui.set_param(0, Param::fx(1, 3), 17);
        ui.set_lock(0, 3, Param::fx(1, 0), 5);
        cmd(&mut ui, KeyCode::Char('c'));
        assert!(ui.message.contains(&ui.fx_name(delay)), "{}", ui.message);
        // En la pista 3, aunque esté en otra página y con el foco en los pasos,
        // se pega como uno más: los dos que tenía siguen igual.
        ui.select_track(2);
        (ui.page, ui.gui.area) = (0, Area::Seq);
        let before = ui.part().tracks[2];
        cmd(&mut ui, KeyCode::Char('v'));
        let after = ui.part().tracks[2];
        assert_eq!(after.fx[..2], before.fx[..2]);
        assert_eq!(after.fx[2], delay);
        for slot in 0..2 {
            for n in 0..FX_PARAMS {
                assert_eq!(after.params[Param::fx(slot, n) as usize], before.params[Param::fx(slot, n) as usize]);
            }
        }
        let source = ui.part().tracks[0];
        for n in 0..FX_PARAMS {
            assert_eq!(after.params[Param::fx(2, n) as usize], source.params[Param::fx(1, n) as usize]);
        }
        assert_eq!((after.params[Param::fx(2, 0) as usize], after.params[Param::fx(2, 3) as usize]), (91, 17));
        assert_eq!(ui.trig(2, 3).locks[Param::fx(2, 0) as usize], NO_LOCK, "los p-locks no viajan");
        // Queda a la vista y elegido.
        assert_eq!((ui.fx_page(), ui.gui.area), (Some(2), Area::Knobs));
        // Otra vez: el cuarto y último lugar.
        cmd(&mut ui, KeyCode::Char('v'));
        assert_eq!(ui.part().tracks[2].fx[3], delay);
        // Con los cuatro ocupados no pega nada, no pisa nada y lo dice.
        let full = ui.part().tracks[2];
        cmd(&mut ui, KeyCode::Char('v'));
        assert!(ui.part().tracks[2] == full);
        assert!(ui.message.contains("T3") && ui.message.contains(&FX_SLOTS.to_string()), "{}", ui.message);
        draw(&mut ui, &mut c);
        // Una pista MIDI no tiene efectos.
        ui.select_track(TRACKS);
        let midi = ui.part().tracks[TRACKS];
        cmd(&mut ui, KeyCode::Char('v'));
        assert!(ui.part().tracks[TRACKS] == midi && ui.message.contains("M1"), "{}", ui.message);
        // Con el foco en los pasos, copiar sigue siendo la página: y es lo que se pega.
        ui.select_track(1);
        ui.gui.area = Area::Seq;
        ui.set_trig(1, 3, true);
        cmd(&mut ui, KeyCode::Char('c'));
        let chain = ui.part().tracks[1].fx;
        cmd(&mut ui, KeyCode::Char('v'));
        assert_eq!(ui.part().tracks[1].fx, chain);
    }

    #[test]
    fn backspace_on_the_chosen_effect_removes_it_after_asking() {
        let mut reg = teleplug::Registry::default();
        tele_fx::register(&mut reg);
        let (_rt, mut ui) = crate::new(Arc::new(reg));
        ui.gui.active = true;
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let draw = |ui: &mut TeletrackUi, c: &mut tele_gfx::Canvas| ui.draw_gui(c, 0, &host);
        let click = |ui: &mut TeletrackUi, want: Hit| {
            let z = ui.gui.hits.iter().rev().find(|(_, h)| *h == want).expect("está a la vista").0;
            ui.gui_mouse(MouseEvent { x: z.x + 2, y: z.y + 2, kind: MouseKind::Down, command: false, shift: false, alt: false });
        };
        ui.page = 2;
        draw(&mut ui, &mut c);
        let chain = ui.part().tracks[0].fx;
        let (filter, delay) = (chain[0], chain[1]);
        // Con el efecto elegido (un clic en su nodo), ⌫ pregunta y no quita nada todavía.
        click(&mut ui, Hit::FxNode(1));
        key(&mut ui, KeyCode::Backspace);
        assert_eq!(ui.gui.fx_confirm, Some(1));
        assert!(ui.gui.menu_open(), "la confirmación se queda con las teclas");
        assert_eq!(ui.part().tracks[0].fx, chain);
        draw(&mut ui, &mut c);
        // Cualquier otra tecla lo deja como estaba.
        key(&mut ui, KeyCode::Esc);
        assert!(ui.gui.fx_confirm.is_none());
        assert_eq!(ui.part().tracks[0].fx, chain);
        // Un clic también.
        key(&mut ui, KeyCode::Delete);
        assert_eq!(ui.gui.fx_confirm, Some(1));
        click(&mut ui, Hit::FxNode(1));
        ui.gui.fx_menu = None;
        assert!(ui.gui.fx_confirm.is_none());
        assert_eq!(ui.part().tracks[0].fx, chain);
        // Enter lo quita, y se deshace.
        let snap = tele_ui::MachineUi::undo_snapshot(&ui).unwrap();
        key(&mut ui, KeyCode::Backspace);
        key(&mut ui, KeyCode::Enter);
        assert_eq!(ui.part().tracks[0].fx, [filter, NO_FX, NO_FX, NO_FX]);
        assert!(ui.message.contains(&ui.fx_name(delay)), "{}", ui.message);
        tele_ui::MachineUi::undo_restore(&mut ui, snap);
        assert_eq!(ui.part().tracks[0].fx, chain);
        // Con el foco en una perilla, ⌫ sigue siendo volverla a su valor inicial.
        draw(&mut ui, &mut c);
        click(&mut ui, Hit::FxNode(1));
        ui.gui.fx_menu = None;
        let p = Param::fx(1, 0);
        let initial = ui.part().tracks[0].params[p as usize];
        alt(&mut ui, KeyCode::Right);
        assert_eq!(ui.param, 0, "la primera flecha baja del nodo a la perilla");
        key(&mut ui, KeyCode::Up);
        assert_ne!(ui.part().tracks[0].params[p as usize], initial);
        key(&mut ui, KeyCode::Backspace);
        assert!(ui.gui.fx_confirm.is_none());
        assert_eq!(ui.part().tracks[0].params[p as usize], initial);
        assert_eq!(ui.part().tracks[0].fx, chain);
        // Shift+flecha elige otro efecto y deja el foco en su nodo.
        ui.gui_key(KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT));
        key(&mut ui, KeyCode::Backspace);
        assert_eq!(ui.gui.fx_confirm, Some(0));
        key(&mut ui, KeyCode::Enter);
        assert_eq!(ui.part().tracks[0].fx, [delay, NO_FX, NO_FX, NO_FX]);
    }

    #[test]
    fn each_track_tile_has_a_level_slider_and_backspace_brings_it_back() {
        let mut ui = ui();
        let mut c = tele_gfx::Canvas::new(1400, 900);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let draw = |ui: &mut TeletrackUi, c: &mut tele_gfx::Canvas| ui.draw_gui(c, 0, &host);
        let zone = |ui: &TeletrackUi, want: Hit| ui.gui.hits.iter().rev().find(|(_, h)| *h == want).expect("está a la vista").0;
        let mouse = |ui: &mut TeletrackUi, x: i32, y: i32, kind: MouseKind| ui.gui_mouse(MouseEvent { x, y, kind, command: false, shift: false, alt: false });
        let (vol, vel) = (Param::Vol as usize, Param::Vel as usize);
        draw(&mut ui, &mut c);
        // El de la pista 3 está adentro de su caja, debajo de los pasos.
        let (z, tile) = (zone(&ui, Hit::Level(2)), zone(&ui, Hit::Tile(2)));
        assert!(z.x >= tile.x && z.x + z.w <= tile.x + tile.w && z.y + z.h <= tile.y + tile.h);
        // Un clic no hace saltar el nivel, y elige la pista; arrastrar lo mueve, todo el ancho es todo el recorrido.
        mouse(&mut ui, z.x + 5, z.y + 4, MouseKind::Down);
        assert_eq!((ui.part().tracks[2].params[vol], ui.track), (100, 2));
        mouse(&mut ui, z.x + 5 - z.w, z.y + 4, MouseKind::Move);
        assert_eq!(ui.part().tracks[2].params[vol], 0);
        mouse(&mut ui, z.x + 5 + z.w, z.y + 4, MouseKind::Move);
        assert_eq!(ui.part().tracks[2].params[vol], 127);
        mouse(&mut ui, z.x + 5 - z.w / 4, z.y + 4, MouseKind::Move);
        let v = ui.part().tracks[2].params[vol];
        assert!((60..=75).contains(&v), "{v}");
        mouse(&mut ui, z.x + 5 - z.w / 4, z.y + 4, MouseKind::Up);
        assert!(ui.message.contains("T3 VOL"), "{}", ui.message);
        // Las otras pistas siguen como estaban, y la rueda lo mueve de a 3.
        assert_eq!(ui.part().tracks[0].params[vol], 100);
        mouse(&mut ui, z.x + 5, z.y + 4, MouseKind::Wheel(1.0));
        assert_eq!(ui.part().tracks[2].params[vol], v + 3);
        // La rueda vale en toda la caja de la pista (también sobre el nombre y
        // el mute), y la pista pasa a ser la elegida.
        let tile = zone(&ui, Hit::Tile(5));
        mouse(&mut ui, tile.x + 10, tile.y + 25, MouseKind::Wheel(-1.0));
        mouse(&mut ui, tile.x + tile.w - 8, tile.y + 8, MouseKind::Wheel(-1.0));
        assert_eq!((ui.part().tracks[5].params[vol], ui.track), (94, 5));
        // Con la página AMP a la vista, el cursor queda en VOL: se la ve moverse con el deslizador.
        ui.page = ui.pages().iter().position(|p| p.0 == "AMP").unwrap();
        draw(&mut ui, &mut c);
        mouse(&mut ui, z.x + 5, z.y + 4, MouseKind::Wheel(1.0));
        assert_eq!((ui.track, ui.visible_params()[ui.param]), (2, Param::Vol));
        assert_eq!(ui.target_value(Param::Vol), v + 6);
        // Tocado el deslizador, ⌫ lo vuelve a 100 (y no pide resetear la pista).
        draw(&mut ui, &mut c);
        mouse(&mut ui, z.x + 5, z.y + 4, MouseKind::Down);
        mouse(&mut ui, z.x + 5, z.y + 4, MouseKind::Up);
        key(&mut ui, KeyCode::Backspace);
        assert_eq!(ui.part().tracks[2].params[vol], 100);
        assert!(ui.gui.reset_confirm.is_none());
        // En una MIDI mueve la velocidad, que no baja de 1.
        let z = zone(&ui, Hit::Level(TRACKS + 1));
        mouse(&mut ui, z.x + 5, z.y + 4, MouseKind::Down);
        mouse(&mut ui, z.x + 5 - z.w, z.y + 4, MouseKind::Move);
        assert_eq!(ui.part().tracks[TRACKS + 1].params[vel], 1);
        mouse(&mut ui, z.x + 5 - z.w, z.y + 4, MouseKind::Up);
        key(&mut ui, KeyCode::Delete);
        assert_eq!(ui.part().tracks[TRACKS + 1].params[vel], 100);
        // Con otra cosa tocada después, ⌫ vuelve a ser lo de esa zona.
        draw(&mut ui, &mut c);
        let tile = zone(&ui, Hit::Tile(2));
        mouse(&mut ui, tile.x + 10, tile.y + 25, MouseKind::Down);
        mouse(&mut ui, tile.x + 10, tile.y + 25, MouseKind::Up);
        key(&mut ui, KeyCode::Backspace);
        assert_eq!(ui.gui.reset_confirm, Some(2));
    }

    #[test]
    fn clicking_len_or_spd_opens_a_menu_to_pick_from() {
        let mut ui = ui();
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let draw = |ui: &mut TeletrackUi, c: &mut tele_gfx::Canvas| ui.draw_gui(c, 0, &host);
        let click = |ui: &mut TeletrackUi, want: Hit| {
            let z = ui.gui.hits.iter().rev().find(|(_, h)| *h == want).expect("está a la vista").0;
            ui.gui_mouse(MouseEvent { x: z.x + 2, y: z.y + 2, kind: MouseKind::Down, command: false, shift: false, alt: false });
        };
        let item = |name: &str| {
            let step = TeletrackUi::LEN_STEPS.iter().position(|l| l.0 == name);
            let preset = TeletrackUi::LEN_PRESETS.iter().position(|n| n.to_string() == name).map(|i| i + 4);
            Hit::Menu(step.or(preset).unwrap())
        };
        draw(&mut ui, &mut c);
        click(&mut ui, Hit::Len(0));
        draw(&mut ui, &mut c);
        // Un largo usual se elige y cierra; los ajustes finos lo dejan abierto.
        click(&mut ui, item("64"));
        assert!(ui.pat().track_len(0) == 64 && ui.gui.menu.is_none());
        draw(&mut ui, &mut c);
        click(&mut ui, Hit::Len(0));
        draw(&mut ui, &mut c);
        click(&mut ui, item("◀ 1"));
        click(&mut ui, item("◀ 1"));
        assert!(ui.pat().track_len(0) == 62 && ui.gui.menu.is_some());
        // Un clic afuera lo cierra sin hacer nada más.
        let trig = ui.trig(0, 0).on;
        click(&mut ui, Hit::Step(0, 0));
        assert!(ui.gui.menu.is_none() && ui.trig(0, 0).on == trig);
        // Velocidad: la tercera opción es 1/2.
        draw(&mut ui, &mut c);
        click(&mut ui, Hit::Spd(0));
        draw(&mut ui, &mut c);
        click(&mut ui, Hit::Menu(2));
        assert_eq!(ui.pat().track_ticks(0), 12);
    }

    #[test]
    fn double_click_on_an_audio_track_opens_the_sample_loader() {
        let mut ui = ui();
        let mut c = tele_gfx::Canvas::new(1200, 800);
        ui.draw_gui(&mut c, 0, &tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 });
        let zone = |ui: &TeletrackUi, t: usize| ui.gui.hits.iter().find(|(_, h)| matches!(h, Hit::Tile(k) if *k == t)).unwrap().0;
        let click = |ui: &mut TeletrackUi, z: Rect| {
            ui.gui_mouse(MouseEvent { x: z.x + 5, y: z.y + 5, kind: MouseKind::Down, command: false, shift: false, alt: false });
            ui.gui_mouse(MouseEvent { x: z.x + 5, y: z.y + 5, kind: MouseKind::Up, command: false, shift: false, alt: false });
        };
        // Un clic elige la pista; dos en pistas distintas, también.
        let (a, b, midi) = (zone(&ui, 1), zone(&ui, 2), zone(&ui, TRACKS));
        click(&mut ui, a);
        click(&mut ui, b);
        assert!(ui.track == 2 && ui.gui.view == View::Main);
        // En una pista MIDI no hay nada que cargar.
        click(&mut ui, midi);
        click(&mut ui, midi);
        assert!(ui.gui.view == View::Main);
        click(&mut ui, a);
        click(&mut ui, a);
        assert!(ui.track == 1 && ui.gui.view == View::Browser);
    }

    #[test]
    fn double_click_on_the_number_of_a_knob_lets_you_type_its_value() {
        let mut ui = ui();
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        ui.draw_gui(&mut c, 0, &host);
        let i = ui.visible_params().iter().position(|&q| q == Param::Ptch).unwrap();
        let z = ui.gui.hits.iter().rev().find(|(_, h)| *h == Hit::KnobValue(i)).unwrap().0;
        let click = |ui: &mut TeletrackUi| {
            ui.gui_mouse(MouseEvent { x: z.x + z.w / 2, y: z.y + 5, kind: MouseKind::Down, command: false, shift: false, alt: false });
            ui.gui_mouse(MouseEvent { x: z.x + z.w / 2, y: z.y + 5, kind: MouseKind::Up, command: false, shift: false, alt: false });
        };
        click(&mut ui);
        click(&mut ui);
        assert!(ui.gui.knob_edit.is_some(), "doble clic en la cifra: a escribir");
        assert!(tele_ui::MachineUi::captures_keys(&ui), "el composer no se queda con las teclas");
        for ch in "-7".chars() {
            key(&mut ui, KeyCode::Char(ch));
        }
        key(&mut ui, KeyCode::Enter);
        assert_eq!(ui.part().tracks[0].params[Param::Ptch as usize], 64 - 7);
        assert!(ui.gui.knob_edit.is_none());
        // Esc deja el valor como estaba; un clic afuera confirma.
        click(&mut ui);
        click(&mut ui);
        key(&mut ui, KeyCode::Char('3'));
        key(&mut ui, KeyCode::Esc);
        assert_eq!(ui.part().tracks[0].params[Param::Ptch as usize], 57);
        ui.draw_gui(&mut c, 0, &host);
        click(&mut ui);
        click(&mut ui);
        key(&mut ui, KeyCode::Char('5'));
        ui.gui_mouse(MouseEvent { x: 5, y: 790, kind: MouseKind::Down, command: false, shift: false, alt: false });
        assert_eq!(ui.part().tracks[0].params[Param::Ptch as usize], 69);
    }

    #[test]
    fn double_click_or_delete_puts_a_knob_back_to_its_default() {
        let mut ui = ui();
        let mut c = tele_gfx::Canvas::new(1200, 800);
        ui.draw_gui(&mut c, 0, &tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 });
        let zone = |ui: &TeletrackUi, p: Param| {
            let i = ui.visible_params().iter().position(|&q| q == p).unwrap();
            ui.gui.hits.iter().find(|(_, h)| matches!(h, Hit::Knob(k) if *k == i)).unwrap().0
        };
        let click = |ui: &mut TeletrackUi, x: i32, y: i32| {
            ui.gui_mouse(MouseEvent { x, y, kind: MouseKind::Down, command: false, shift: false, alt: false });
            ui.gui_mouse(MouseEvent { x, y, kind: MouseKind::Up, command: false, shift: false, alt: false });
        };
        let value = |ui: &TeletrackUi, p: Param| ui.part().tracks[0].params[p as usize];
        for (p, default) in [(Param::Ptch, 64), (Param::Rate, 128)] {
            ui.set_param(0, p, 70);
            let z = zone(&ui, p);
            click(&mut ui, z.x + z.w / 2, z.y + 40);
            assert_eq!(value(&ui, p), 70, "un clic solo no cambia nada");
            click(&mut ui, z.x + z.w / 2, z.y + 40);
            // Dos seguidos abren el menú de la perilla: su última fila la
            // vuelve al valor inicial.
            assert!(ui.gui.macro_menu.is_some() && value(&ui, p) == 70);
            ui.draw_gui(&mut c, 0, &tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 });
            let row = ui.gui.hits.iter().find(|(_, h)| *h == Hit::MacroPick(0)).unwrap().0;
            click(&mut ui, row.x + 20, row.y + 5);
            assert_eq!(value(&ui, p), default);
            assert!(ui.gui.macro_menu.is_none());
            // Con la tecla de borrar, lo mismo (la perilla quedó elegida).
            for code in [KeyCode::Backspace, KeyCode::Delete] {
                ui.set_param(0, p, 70);
                key(&mut ui, code);
                assert_eq!(value(&ui, p), default);
            }
        }
        // Una perilla de pocas opciones avanza una opción cada 24 px de arrastre.
        let z = zone(&ui, Param::Mode);
        let (x, y) = (z.x + z.w / 2, z.y + 40);
        ui.gui_mouse(MouseEvent { x, y, kind: MouseKind::Down, command: false, shift: false, alt: false });
        for (dx, mode) in [(20, 0), (30, 1), (47, 1), (50, 2), (100, 4), (400, 5), (60, 2)] {
            ui.gui_mouse(MouseEvent { x: x + dx, y, kind: MouseKind::Move, command: false, shift: false, alt: false });
            assert_eq!(value(&ui, Param::Mode), mode, "a {dx} px");
        }
        ui.gui_mouse(MouseEvent { x: x + 60, y, kind: MouseKind::Up, command: false, shift: false, alt: false });
        // Los dos dedos sobre una perilla la mueven lo mismo que arrastrarla:
        // un paso por píxel, y una opción cada 24 en las de pocas.
        ui.draw_gui(&mut c, 0, &tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 });
        ui.set_param(0, Param::Ptch, 70);
        let z = zone(&ui, Param::Ptch);
        for _ in 0..20 {
            assert!(ui.gui_scroll(z.x + z.w / 2, z.y + 40, 0.5));
        }
        assert_eq!(value(&ui, Param::Ptch), 80);
        let (z, before) = (zone(&ui, Param::Mode), value(&ui, Param::Mode));
        for _ in 0..24 {
            assert!(ui.gui_scroll(z.x + z.w / 2, z.y + 40, -1.0));
        }
        assert_eq!(value(&ui, Param::Mode), before - 1);
        assert!(!ui.gui_scroll(2, 2, 5.0), "fuera de una perilla no lo usa");
        // Dos clics en perillas distintas no son un doble clic.
        ui.set_param(0, Param::Ptch, 70);
        let (a, b) = (zone(&ui, Param::Rate), zone(&ui, Param::Ptch));
        click(&mut ui, a.x + a.w / 2, a.y + 40);
        click(&mut ui, b.x + b.w / 2, b.y + 40);
        assert_eq!(value(&ui, Param::Ptch), 70);
        // En un paso, borrar quita el lock y la part no se toca.
        ui.set_trig(0, 0, true);
        ui.target = Target::Step(0);
        ui.edit(Param::Ptch, 5);
        assert!(ui.is_locked(Param::Ptch));
        key(&mut ui, KeyCode::Backspace);
        assert!(!ui.is_locked(Param::Ptch));
        assert_eq!(value(&ui, Param::Ptch), 70);
    }

    #[test]
    fn the_title_bar_opens_the_pattern_sheet_and_the_menu_to_go_to_another() {
        let mut ui = ui();
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let mut frame = |ui: &mut TeletrackUi| ui.draw_gui(&mut c, 0, &host);
        let zone = |ui: &TeletrackUi, want: Hit| ui.gui.hits.iter().rev().find(|(_, h)| *h == want).map(|(z, _)| *z).expect("la zona");
        let click = |ui: &mut TeletrackUi, z: Rect| {
            ui.gui_mouse(MouseEvent { x: z.cx(), y: z.y + z.h / 2, kind: MouseKind::Down, command: false, shift: false, alt: false });
            ui.gui_mouse(MouseEvent { x: z.cx(), y: z.y + z.h / 2, kind: MouseKind::Up, command: false, shift: false, alt: false });
        };
        frame(&mut ui);
        // En la barra: la leyenda del pattern y, después, PREV, PATTERNS y NEXT.
        let legend = zone(&ui, Hit::Button(Button::Config));
        let buttons = [Button::Prev, Button::Patterns, Button::Next].map(|b| zone(&ui, Hit::Button(b)));
        assert!(legend.x + legend.w < buttons[0].x && buttons[0].x + buttons[0].w <= buttons[1].x && buttons[1].x + buttons[1].w <= buttons[2].x);
        assert_eq!(legend.w, text_w("A01") + 12, "el recuadro abraza la leyenda");

        // Un clic en «A01» abre su ficha, con llaves de botones.
        click(&mut ui, legend);
        assert!(ui.gui.pattern_cfg.is_some() && tele_ui::MachineUi::captures_keys(&ui));
        frame(&mut ui);
        let part = zone(&ui, Hit::Cfg(Cfg::Part(2)));
        click(&mut ui, part);
        assert_eq!(ui.song.pat(0).part, 2);
        let preset = zone(&ui, Hit::Cfg(Cfg::Length(32)));
        click(&mut ui, preset);
        let plus = zone(&ui, Hit::Cfg(Cfg::LengthStep(1)));
        click(&mut ui, plus);
        ui.gui_mouse(MouseEvent { x: plus.cx(), y: plus.y + 4, kind: MouseKind::Down, command: true, shift: false, alt: false });
        assert_eq!(ui.song.pat(0).length, 32 + 1 + 16, "un paso, y con ⌘ de a 16");
        ui.gui_mouse(MouseEvent { x: preset.cx(), y: preset.y + 4, kind: MouseKind::Wheel(-1.0), command: false, shift: false, alt: false });
        assert_eq!(ui.song.pat(0).length, 48, "la rueda sobre la fila");
        let now = zone(&ui, Hit::Cfg(Cfg::Change(CHANGE_NOW)));
        click(&mut ui, now);
        assert_eq!((ui.song.pat(0).change, ui.song.pat(0).start), (CHANGE_NOW, START_FIRST));
        // Con el teclado: ↑ ↓ eligen la fila y ← → su valor; el clic había dejado el foco en su fila.
        assert_eq!(ui.gui.pattern_cfg, Some(Cfg::Change(0).row()));
        key(&mut ui, KeyCode::Left);
        assert_eq!(ui.song.pat(0).change, CHANGE_BEAT);
        key(&mut ui, KeyCode::Up);
        assert_eq!(ui.gui.pattern_cfg, Some(Cfg::PerTrack(true).row()));
        key(&mut ui, KeyCode::Right);
        assert!(!ui.song.pat(0).per_track, "escala por pattern");
        key(&mut ui, KeyCode::Up);
        key(&mut ui, KeyCode::Left);
        assert_eq!(ui.song.pat(0).speed, DEFAULT_SPEED - 1);
        key(&mut ui, KeyCode::Char('1'));
        assert_eq!(ui.song.pat(0).part, 0);

        // El nombre: un clic en su campo (o r, o enter en su fila) deja escribirlo; las letras no son atajos.
        frame(&mut ui);
        let name = zone(&ui, Hit::Cfg(Cfg::Name));
        click(&mut ui, name);
        for ch in "qw intro".chars() {
            key(&mut ui, KeyCode::Char(ch));
        }
        frame(&mut ui);
        key(&mut ui, KeyCode::Enter);
        assert_eq!((ui.song.names[0].as_str(), ui.gui.patterns.rename.is_none(), ui.gui.pattern_cfg.is_some()), ("QW INTRO", true, true));
        // El nombre entra en el recuadro de la leyenda, y los botones siguen en su lugar.
        frame(&mut ui);
        assert_eq!(zone(&ui, Hit::Button(Button::Config)).w, text_w("A01 - QW INTRO") + 12);
        assert_eq!([Button::Prev, Button::Patterns, Button::Next].map(|b| zone(&ui, Hit::Button(b))), buttons);
        // Esc deja el nombre como estaba y la ficha abierta; un clic en otro control, también.
        key(&mut ui, KeyCode::Char('r'));
        key(&mut ui, KeyCode::Backspace);
        key(&mut ui, KeyCode::Esc);
        key(&mut ui, KeyCode::Char('r'));
        key(&mut ui, KeyCode::Char('x'));
        click(&mut ui, part);
        assert_eq!((ui.song.names[0].as_str(), ui.gui.patterns.rename.is_none(), ui.song.pat(0).part), ("QW INTRO", true, 2));
        // Esc la cierra; un clic afuera, también, sin hacer nada más.
        key(&mut ui, KeyCode::Esc);
        assert!(ui.gui.pattern_cfg.is_none() && !tele_ui::MachineUi::captures_keys(&ui));
        click(&mut ui, legend);
        frame(&mut ui);
        let track = ui.track;
        let tile = zone(&ui, Hit::Tile(5));
        click(&mut ui, tile);
        assert!(ui.gui.pattern_cfg.is_none() && ui.track == track);

        // El del medio abre la vista PATTERNS.
        click(&mut ui, buttons[1]);
        assert_eq!(ui.gui.view, View::Patterns);
    }

    #[test]
    fn tab_goes_to_the_patterns_and_comes_back() {
        let mut ui = ui();
        ui.shared.pattern.store(5, Ordering::Relaxed);
        let area = ui.gui.area;
        key(&mut ui, KeyCode::Tab);
        // Se abre con el cursor en el pattern que está puesto.
        assert_eq!((ui.gui.view, ui.gui.patterns.cursor), (View::Patterns, 5));
        key(&mut ui, KeyCode::Right);
        key(&mut ui, KeyCode::Tab);
        // Vuelve sin elegir otro pattern y a la zona en la que estaba.
        assert_eq!((ui.gui.view, ui.pattern_index(), ui.gui.area), (View::Main, 5, area));
        // Mientras se escribe un nombre, tab es del nombre: no se sale.
        key(&mut ui, KeyCode::Tab);
        key(&mut ui, KeyCode::Char('r'));
        key(&mut ui, KeyCode::Tab);
        assert!(ui.gui.view == View::Patterns && ui.gui.patterns.rename.is_some());
        key(&mut ui, KeyCode::Esc);
        key(&mut ui, KeyCode::Tab);
        assert_eq!(ui.gui.view, View::Main);
        // Las zonas quedaron en shift+tab.
        key(&mut ui, KeyCode::BackTab);
        assert!(ui.gui.view == View::Main && ui.gui.area != area);
        // La P quedó libre: ya no abre PATTERNS ni vuelve de ahí.
        key(&mut ui, KeyCode::Char('p'));
        assert_eq!(ui.gui.view, View::Main);
        key(&mut ui, KeyCode::Tab);
        key(&mut ui, KeyCode::Char('p'));
        assert_eq!(ui.gui.view, View::Patterns);
    }

    #[test]
    fn clear_frees_the_sample_slot_or_the_trigs_after_asking_and_grid_erases_the_slices() {
        let mut ui = ui();
        let file = wav("clear.wav", 44_100);
        ui.gui_drop(&file);
        let slot = ui.slot().unwrap();
        let track = ui.track;
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let mut frame = |ui: &mut TeletrackUi| ui.draw_gui(&mut c, 0, &host);
        let click = |ui: &mut TeletrackUi, want: Hit| {
            let z = ui.gui.hits.iter().rev().find(|(_, h)| *h == want).map(|(z, _)| *z).expect("la zona");
            ui.gui_mouse(MouseEvent { x: z.cx(), y: z.y + z.h / 2, kind: MouseKind::Down, command: false, shift: false, alt: false });
        };
        // Los slices se borran desde el menú GRID.
        ui.set_slices(slot, vec![(0.0, 0.5, None), (0.5, 1.0, None)]);
        frame(&mut ui);
        click(&mut ui, Hit::Button(Button::Grid));
        frame(&mut ui);
        if let Some(path) = std::env::var_os("TELE_GRID_PNG") {
            let mut shot = tele_gfx::Canvas::new(1200, 800);
            ui.draw_gui(&mut shot, 0, &host);
            shot.save_png(std::path::Path::new(&path)).unwrap();
        }
        click(&mut ui, Hit::GridClear);
        assert!(ui.pool[slot].slices.is_empty() && ui.gui.wave_menu.is_none());
        // CLEAR de la onda pregunta; cualquier otra tecla lo deja como estaba.
        frame(&mut ui);
        click(&mut ui, Hit::Button(Button::Clear));
        assert_eq!(ui.gui.clear_confirm, Some(Clear::Sample(track)));
        key(&mut ui, KeyCode::Esc);
        assert!(ui.gui.clear_confirm.is_none() && ui.slot().is_some());
        frame(&mut ui);
        click(&mut ui, Hit::Button(Button::Clear));
        key(&mut ui, KeyCode::Enter);
        assert!(ui.slot().is_none(), "el slot de la pista quedó libre");
        assert!(ui.rec_open(track), "y entonces se puede grabar");
        // CLEAR del secuenciador: todos los trigs de la pista, también preguntando.
        ui.set_trig(track, 3, true);
        ui.set_trig(track, 9, true);
        frame(&mut ui);
        click(&mut ui, Hit::Button(Button::ClearTrigs));
        assert_eq!(ui.gui.clear_confirm, Some(Clear::Trigs(track)));
        assert!(ui.trig(track, 3).on, "hasta confirmar no se borra nada");
        key(&mut ui, KeyCode::Enter);
        assert!(!ui.trig(track, 3).on && !ui.trig(track, 9).on);
    }

    #[test]
    fn a_sample_without_slices_loops_from_the_point_the_loop_button_sets() {
        let mut ui = ui();
        let file = wav("wholeloop.wav", 44_100);
        ui.gui_drop(&file);
        let slot = ui.slot().unwrap();
        ui.set_slices(slot, Vec::new());
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let mut frame = |ui: &mut TeletrackUi| ui.draw_gui(&mut c, 0, &host);
        let click = |ui: &mut TeletrackUi, want: Hit| {
            let z = ui.gui.hits.iter().rev().find(|(_, h)| *h == want).map(|(z, _)| *z).expect("la zona");
            ui.gui_mouse(MouseEvent { x: z.cx(), y: z.y + z.h / 2, kind: MouseKind::Down, command: false, shift: false, alt: false });
        };
        // Sin slices el botón abre igual: el loop es del sample entero.
        frame(&mut ui);
        click(&mut ui, Hit::Button(Button::Loop));
        assert!(matches!(ui.gui.wave_menu, Some(WaveMenu::Loop(_))), "{}", ui.message);
        frame(&mut ui);
        let half = (0..LOOP_OPTIONS).find(|&i| loop_option(i) == Some(0.5)).unwrap();
        click(&mut ui, Hit::LoopPick(half));
        assert_eq!(ui.pool[slot].whole_loop, Some(0.5));
        // El hilo de audio lo recibe: la voz llega al final y se queda en la segunda mitad.
        let table = ui.slice_table(slot);
        let span = span_of(Some(&table), 0, 0, LEN_ONE, LOOP_AUTO, false, None);
        assert_eq!((span.start, span.end, span.lap), (0.0, 1.0, Some((0.5, 1.0))));
        // Se guarda al lado del audio y se quita con OFF.
        assert_eq!(slices::load_sidecar_loop(&file), Some(0.5));
        frame(&mut ui);
        click(&mut ui, Hit::Button(Button::Loop));
        frame(&mut ui);
        click(&mut ui, Hit::LoopPick(0));
        assert_eq!((ui.pool[slot].whole_loop, slices::load_sidecar_loop(&file)), (None, None));
        // Con slices manda el de cada slice: el del sample entero no cuenta.
        ui.set_whole_loop(slot, Some(0.25));
        ui.set_slices(slot, vec![(0.0, 0.5, None), (0.5, 1.0, None)]);
        assert_eq!(span_of(Some(&ui.slice_table(slot)), 0, 0, LEN_ONE, LOOP_AUTO, false, None).lap, None);
    }

    #[test]
    fn save_take_names_the_unsaved_take_without_overwriting_a_file() {
        let mut ui = ui();
        let dir = std::env::temp_dir().join(format!("teletrack-savetake-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("rec-t3-1.wav");
        tele_dsp::sample::write_wav(&file, 48_000.0, 1, &[0.25; 4800]).unwrap();
        tele_dsp::sample::write_wav(&dir.join("taken.wav"), 48_000.0, 1, &[0.0; 16]).unwrap();
        ui.select_track(2);
        let slot = ui.load_wav(&file).unwrap();
        ui.assign(2, slot);
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        ui.draw_gui(&mut c, 0, &host);
        // Un sample cualquiera no tiene el botón; una toma sin guardar, sí.
        assert!(!ui.gui.hits.iter().any(|(_, h)| *h == Hit::Button(Button::SaveTake)));
        ui.pool[slot].fresh.set(true);
        ui.draw_gui(&mut c, 0, &host);
        let z = ui.gui.hits.iter().rev().find(|(_, h)| *h == Hit::Button(Button::SaveTake)).expect("SAVE TAKE").0;
        ui.gui_mouse(MouseEvent { x: z.cx(), y: z.y + 3, kind: MouseKind::Down, command: false, shift: false, alt: false });
        assert_eq!(ui.gui.take_name, Some((slot, "t3-take-01".to_string(), true)), "propone un nombre libre");
        // Lo primero que se escribe reemplaza al propuesto. Un nombre que ya existe no se pisa.
        for ch in "taken".chars() {
            key(&mut ui, KeyCode::Char(ch));
        }
        ui.draw_gui(&mut c, 0, &host);
        if let Some(path) = std::env::var_os("TELE_TAKE_PNG") {
            c.save_png(std::path::Path::new(&path)).unwrap();
        }
        key(&mut ui, KeyCode::Enter);
        assert!(ui.gui.take_name.is_some() && ui.pool[slot].fresh.get() && file.exists(), "sigue abierto: {}", ui.message);
        for ch in "2".chars() {
            key(&mut ui, KeyCode::Char(ch));
        }
        key(&mut ui, KeyCode::Enter);
        let saved = dir.join("taken2.wav");
        assert!(ui.gui.take_name.is_none() && saved.exists() && !file.exists());
        assert_eq!((ui.pool[slot].source.as_str(), ui.pool[slot].sample.name.as_str()), (saved.to_str().unwrap(), "taken2"));
        // Guardada, ya no se graba encima.
        assert!(!ui.pool[slot].fresh.get() && !ui.rec_open(2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_track_without_a_sample_and_a_midi_track_choose_their_recording_wait_and_input() {
        let mut ui = ui();
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let mut frame = |ui: &mut TeletrackUi| ui.draw_gui(&mut c, 0, &host);
        let click = |ui: &mut TeletrackUi, want: Hit| {
            let z = ui.gui.hits.iter().rev().find(|(_, h)| *h == want).map(|(z, _)| *z).expect("la zona");
            ui.gui_mouse(MouseEvent { x: z.cx(), y: z.y + z.h / 2, kind: MouseKind::Down, command: false, shift: false, alt: false });
        };
        let bar = QUANT_STEPS.iter().position(|&n| n == 16).unwrap() + 2;
        // Una pista de audio vacía: QUANT es la espera con que graba.
        ui.select_track(5);
        ui.free_sample(5);
        frame(&mut ui);
        click(&mut ui, Hit::Button(Button::Quant));
        frame(&mut ui);
        click(&mut ui, Hit::QuantPick(bar));
        assert_eq!((ui.rec_quant[5], ui.gui.wave_menu.clone()), (bar as u8, None));
        // Una pista MIDI: lo mismo, y INPUT elige el canal que escucha.
        ui.select_track(TRACKS + 1);
        frame(&mut ui);
        click(&mut ui, Hit::Button(Button::Quant));
        frame(&mut ui);
        click(&mut ui, Hit::QuantPick(bar));
        assert_eq!(ui.rec_quant[TRACKS + 1], bar as u8);
        frame(&mut ui);
        click(&mut ui, Hit::Button(Button::Input));
        frame(&mut ui);
        click(&mut ui, Hit::InputPick(3));
        assert_eq!(ui.track_inputs(TRACKS + 1), (3, 0));
        click(&mut ui, Hit::InputPick(crate::MIDI_IN_ALL as usize));
        assert_eq!(ui.track_inputs(TRACKS + 1), (crate::MIDI_IN_ALL, 0));
        click(&mut ui, Hit::InputPick(0));
        assert_eq!(ui.track_inputs(TRACKS + 1), (0, 0));
        // La llave THRU: encendida de entrada, con clic o con T; el menú sigue abierto.
        assert!(ui.track_thru(TRACKS + 1));
        click(&mut ui, Hit::InputThru);
        assert!(!ui.track_thru(TRACKS + 1) && ui.gui.wave_menu.is_some());
        key(&mut ui, KeyCode::Char('t'));
        assert!(ui.track_thru(TRACKS + 1) && ui.gui.wave_menu.is_some());
        if let Some(path) = std::env::var_os("TELE_THRU_PNG") {
            let mut c = tele_gfx::Canvas::new(1200, 800);
            ui.draw_gui(&mut c, 0, &tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 });
            c.save_png(std::path::Path::new(&path)).unwrap();
        }
        ui.set_thru(TRACKS + 1, false);
        // Las esperas, el canal y THRU se guardan con el proyecto.
        ui.set_inputs(TRACKS + 1, 7, 0);
        let dir = std::env::temp_dir();
        let table = tele_ui::MachineUi::save(&ui, &dir);
        let mut other = self::tests::ui();
        tele_ui::MachineUi::load(&mut other, &table, &dir).unwrap();
        assert_eq!((other.rec_quant[5], other.rec_quant[TRACKS + 1], other.rec_quant[0]), (bar as u8, bar as u8, QUANT_DIRECT));
        assert_eq!(other.track_inputs(TRACKS + 1), (7, 0));
        assert!(!other.track_thru(TRACKS + 1) && other.track_thru(TRACKS));
    }

    #[test]
    fn the_quant_menu_sets_the_wait_of_the_sample_and_the_sidecar_keeps_it() {
        let mut ui = ui();
        let file = wav("quant.wav", 44_100);
        ui.gui_drop(&file);
        let slot = ui.slot().unwrap();
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let mut frame = |ui: &mut TeletrackUi| ui.draw_gui(&mut c, 0, &host);
        let zone = |ui: &TeletrackUi, want: Hit| ui.gui.hits.iter().rev().find(|(_, h)| *h == want).map(|(z, _)| *z).expect("la zona");
        let click = |ui: &mut TeletrackUi, want: Hit| {
            let z = zone(ui, want);
            for kind in [MouseKind::Down, MouseKind::Up] {
                ui.gui_mouse(MouseEvent { x: z.cx(), y: z.y + z.h / 2, kind, command: false, shift: false, alt: false });
            }
        };
        frame(&mut ui);
        assert_eq!(ui.pool[slot].quant, QUANT_DIRECT);
        // El botón abre el menú con el cursor en la espera vigente; elegir "4" (un tiempo) lo cierra.
        click(&mut ui, Hit::Button(Button::Quant));
        frame(&mut ui);
        assert_eq!(ui.gui.wave_menu, Some(WaveMenu::Quant(0)));
        let beat = QUANT_STEPS.iter().position(|&n| n == 4).unwrap() + 2;
        click(&mut ui, Hit::QuantPick(beat));
        assert_eq!((ui.pool[slot].quant, ui.gui.wave_menu.clone()), (beat as u8, None));
        // Con el teclado: u abre, ← baja, enter elige.
        frame(&mut ui);
        ui.gui.area = Area::Wave;
        for code in [KeyCode::Char('u'), KeyCode::Left, KeyCode::Enter] {
            ui.gui_key(KeyEvent::from(code));
        }
        assert_eq!(ui.pool[slot].quant, beat as u8 - 1);
        // Al lado del audio queda escrito y vuelve al cargar el sample.
        assert_eq!(slices::load_sidecar_quant(&file), beat as u8 - 1);
        assert_eq!(quant_label(beat as u8), "4");
        assert_eq!((quant_label(QUANT_DIRECT), quant_label(QUANT_PATTERN)), ("FREE".to_string(), "PLEN".to_string()));
        for q in 0..QUANT_COUNT as u8 {
            assert_eq!(quant_from_file(quant_to_file(q)), q);
        }
    }

    #[test]
    fn the_wave_buttons_open_menus_for_the_grid_the_hits_and_the_tempo() {
        let mut ui = ui();
        ui.gui_drop(&wav("menus.wav", 44_100));
        let slot = ui.slot().unwrap();
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let mut frame = |ui: &mut TeletrackUi| ui.draw_gui(&mut c, 0, &host);
        let zone = |ui: &TeletrackUi, want: Hit| ui.gui.hits.iter().rev().find(|(_, h)| *h == want).map(|(z, _)| *z).expect("la zona");
        let mouse = |ui: &mut TeletrackUi, x: i32, y: i32, kind: MouseKind| ui.gui_mouse(MouseEvent { x, y, kind, command: false, shift: false, alt: false });
        let click = |ui: &mut TeletrackUi, want: Hit| {
            let z = zone(ui, want);
            mouse(ui, z.cx(), z.y + z.h / 2, MouseKind::Down);
            mouse(ui, z.cx(), z.y + z.h / 2, MouseKind::Up);
        };
        assert_eq!(GRIDS, [2, 3, 4, 5, 8, 12, 16, 24, 32, 48, 64]);

        // GRID: el clic abre el menú sin tocar los slices; elegir 12 los hace y lo cierra.
        frame(&mut ui);
        click(&mut ui, Hit::Button(Button::Grid));
        frame(&mut ui);
        assert_eq!(ui.gui.wave_menu, Some(WaveMenu::Grid(6)), "sin rejilla, el cursor arranca en 16");
        assert!(ui.slices(slot).is_empty() && tele_ui::MachineUi::captures_keys(&ui));
        click(&mut ui, Hit::GridPick(5));
        assert_eq!((ui.slices(slot).len(), ui.gui.grid_n, ui.gui.wave_menu.is_none()), (12, 12, true));
        // Con el teclado: g lo abre sobre la vigente, las flechas mueven y enter elige.
        ui.gui.area = Area::Wave;
        key(&mut ui, KeyCode::Char('g'));
        assert_eq!(ui.gui.wave_menu, Some(WaveMenu::Grid(5)));
        key(&mut ui, KeyCode::Down);
        key(&mut ui, KeyCode::Left);
        key(&mut ui, KeyCode::Up);
        assert_eq!(ui.gui.wave_menu, Some(WaveMenu::Grid(3)), "de 12 baja a 64, va a 48 y sube al 5 que tiene arriba");
        key(&mut ui, KeyCode::Enter);
        assert_eq!((ui.slices(slot).len(), ui.gui.wave_menu.is_none()), (5, true));

        // BPM: doblar, volver al adivinado y escribirlo.
        let guessed = ui.sample_bpm(slot);
        frame(&mut ui);
        click(&mut ui, Hit::Button(Button::Tempo));
        frame(&mut ui);
        assert!(matches!(ui.gui.wave_menu, Some(WaveMenu::Tempo(_))) && ui.pool[slot].tempo.is_none());
        click(&mut ui, Hit::TempoButton(1));
        let doubled = ui.sample_bpm(slot);
        // Los slices siguen al tempo: con el doble, cada borde a la mitad (y la rejilla ya no es pareja).
        let s = ui.slices(slot);
        assert!((s[0].1 - 0.2 * guessed / doubled).abs() < 1e-4 && s.last().unwrap().1 <= 0.5 + 1e-4 && ui.gui.grid_n == 0, "{s:?}");
        assert!(ui.pool[slot].tempo.is_some() && doubled != guessed, "{guessed} → {doubled}");
        assert!(matches!(&ui.gui.wave_menu, Some(WaveMenu::Tempo(f)) if f.bpm() as f32 == doubled), "el número sigue al botón");
        click(&mut ui, Hit::TempoButton(2));
        assert!(ui.pool[slot].tempo.is_none() && ui.sample_bpm(slot) == guessed);
        for c in "98.5".chars() {
            key(&mut ui, KeyCode::Char(c));
        }
        assert_eq!(ui.sample_bpm(slot), guessed, "hasta confirmar no cambia");
        key(&mut ui, KeyCode::Enter);
        assert_eq!((ui.sample_bpm(slot), ui.gui.wave_menu.is_none()), (98.5, true));
        // La rueda sobre el número lo mueve en el momento.
        frame(&mut ui);
        click(&mut ui, Hit::Button(Button::Tempo));
        frame(&mut ui);
        let number = zone(&ui, Hit::TempoNumber);
        mouse(&mut ui, number.cx(), number.y + 10, MouseKind::Wheel(1.0));
        assert_eq!(ui.sample_bpm(slot), 98.6);

        // Un clic en otro de los botones cambia de menú; afuera, lo cierra sin hacer nada más.
        click(&mut ui, Hit::Button(Button::Grid));
        assert!(matches!(ui.gui.wave_menu, Some(WaveMenu::Grid(_))));
        frame(&mut ui);
        let track = ui.track;
        click(&mut ui, Hit::Tile(3));
        assert!(ui.gui.wave_menu.is_none() && ui.track == track && !tele_ui::MachineUi::captures_keys(&ui));
    }

    #[test]
    fn shift_wheel_inside_a_slice_moves_it_sideways_and_resizes_it_up_and_down() {
        let mut ui = ui();
        let file = wav("wheel.wav", 44_100);
        ui.gui_drop(&file);
        let slot = ui.slot().unwrap();
        ui.set_slices(slot, vec![(0.1, 0.2, None), (0.5, 0.6, None)]);
        ui.gui.wave_rect = Rect { x: 0, y: 0, w: 1000, h: 50 };
        ui.gui.hits = vec![(ui.gui.wave_rect, Hit::Wave)];
        let wheel = |ui: &mut TeletrackUi, x, kind, command, shift| ui.gui_mouse(MouseEvent { x, y: 10, kind, command, shift, alt: false });
        let near = |a: slices::Slice, b: (f32, f32)| (a.0 - b.0).abs() < 1e-5 && (a.1 - b.1).abs() < 1e-5;
        // De costado lo corre: a la derecha 4 px (con ⌘, 1 px); a la izquierda, al revés. El otro no se toca.
        wheel(&mut ui, 550, MouseKind::HWheel(1.0), false, true);
        assert!(near(ui.slices(slot)[1], (0.504, 0.604)), "{:?}", ui.slices(slot));
        wheel(&mut ui, 550, MouseKind::HWheel(-1.0), true, true);
        assert!(near(ui.slices(slot)[1], (0.503, 0.603)) && ui.slices(slot)[0] == (0.1, 0.2, None) && ui.gui.slice == 1);
        // Contra el principio, se queda ahí con su largo.
        for _ in 0..40 {
            let (a, b, _) = ui.slices(slot)[0];
            wheel(&mut ui, ((a + b) * 500.0) as i32, MouseKind::HWheel(-1.0), false, true);
        }
        assert!(near(ui.slices(slot)[0], (0.0, 0.1)) && ui.gui.slice == 0, "{:?}", ui.slices(slot));
        // Para arriba lo agranda: el inicio y el fin a la vez,
        // en sentidos opuestos; para abajo lo achica.
        wheel(&mut ui, 550, MouseKind::Wheel(1.0), false, true);
        assert!(near(ui.slices(slot)[1], (0.499, 0.607)) && ui.gui.slice == 1, "{:?}", ui.slices(slot));
        wheel(&mut ui, 550, MouseKind::Wheel(-1.0), true, true);
        assert!(near(ui.slices(slot)[1], (0.5, 0.606)), "{:?}", ui.slices(slot));
        // No baja de un píxel (alrededor del centro) ni sale del sample.
        let mid = |ui: &TeletrackUi| { let (a, b, _) = ui.slices(slot)[1]; ((a + b) * 500.0) as i32 };
        for _ in 0..60 {
            let x = mid(&ui);
            wheel(&mut ui, x, MouseKind::Wheel(-1.0), false, true);
        }
        assert!(near(ui.slices(slot)[1], (0.5525, 0.5535)), "{:?}", ui.slices(slot));
        for _ in 0..200 {
            let x = mid(&ui);
            wheel(&mut ui, x, MouseKind::Wheel(1.0), false, true);
        }
        assert!(near(ui.slices(slot)[1], (0.0, 1.0)), "{:?}", ui.slices(slot));
        ui.set_slices(slot, vec![(0.1, 0.2, None), (0.503, 1.0, None)]);
        // Sin shift, la rueda sigue haciendo zoom y la de costado no hace nada.
        let view = ui.gui.view_b - ui.gui.view_a;
        wheel(&mut ui, 550, MouseKind::HWheel(1.0), false, false);
        assert!(near(ui.slices(slot)[1], (0.503, 1.0)));
        wheel(&mut ui, 550, MouseKind::Wheel(1.0), false, false);
        assert!(ui.gui.view_b - ui.gui.view_a < view && near(ui.slices(slot)[1], (0.503, 1.0)));
    }

    #[test]
    fn the_loop_of_a_slice_is_set_from_its_menu_or_on_the_wave() {
        let mut ui = ui();
        let file = wav("loop.wav", 44_100);
        ui.gui_drop(&file);
        let slot = ui.slot().unwrap();
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let mut frame = |ui: &mut TeletrackUi| ui.draw_gui(&mut c, 0, &host);
        let zone = |ui: &TeletrackUi, want: Hit| ui.gui.hits.iter().rev().find(|(_, h)| *h == want).map(|(z, _)| *z).expect("la zona");
        let mouse = |ui: &mut TeletrackUi, x: i32, y: i32, kind: MouseKind, command: bool, shift: bool| ui.gui_mouse(MouseEvent { x, y, kind, command, shift, alt: false });
        let click = |ui: &mut TeletrackUi, want: Hit, shift: bool| {
            let z = zone(ui, want);
            mouse(ui, z.cx(), z.y + z.h / 2, MouseKind::Down, false, shift);
            mouse(ui, z.cx(), z.y + z.h / 2, MouseKind::Up, false, shift);
        };
        let loops = |ui: &TeletrackUi| ui.slices(slot).iter().map(|s| s.2).collect::<Vec<_>>();
        // Sin slices el loop es del sample entero: el menú abre igual (y se cierra).
        frame(&mut ui);
        click(&mut ui, Hit::Button(Button::Loop), false);
        assert!(matches!(ui.gui.wave_menu, Some(WaveMenu::Loop(_))));
        ui.gui.wave_menu = None;
        // El menú es del slice elegido: 1/2 lo deja dando vueltas desde su mitad.
        ui.set_slices(slot, slices::grid(4));
        ui.gui.slice = 1;
        frame(&mut ui);
        click(&mut ui, Hit::Button(Button::Loop), false);
        frame(&mut ui);
        assert_eq!(ui.gui.wave_menu, Some(WaveMenu::Loop(0)), "sin loop, el cursor está en OFF");
        click(&mut ui, Hit::LoopPick(6), false);
        assert_eq!(loops(&ui), vec![None, Some(0.5), None, None]);
        assert!(ui.gui.wave_menu.is_none());
        // Con el teclado: o lo abre sobre el vigente, las flechas mueven y enter elige.
        ui.gui.area = Area::Wave;
        key(&mut ui, KeyCode::Char('o'));
        assert_eq!(ui.gui.wave_menu, Some(WaveMenu::Loop(6)));
        key(&mut ui, KeyCode::Up);
        key(&mut ui, KeyCode::Down);
        key(&mut ui, KeyCode::Right);
        key(&mut ui, KeyCode::Enter);
        assert_eq!(loops(&ui)[1], Some(0.625));
        // START: el slice entero; OFF lo quita. Con shift, a todos los slices.
        frame(&mut ui);
        click(&mut ui, Hit::Button(Button::Loop), false);
        frame(&mut ui);
        click(&mut ui, Hit::LoopPick(1), true);
        assert_eq!(loops(&ui), vec![Some(0.0); 4]);
        frame(&mut ui);
        click(&mut ui, Hit::Button(Button::Loop), false);
        frame(&mut ui);
        click(&mut ui, Hit::LoopPick(0), true);
        assert_eq!(loops(&ui), vec![None; 4]);

        // En la onda: shift+⌘+clic adentro de un slice pone el loop ahí.
        frame(&mut ui);
        let wave = ui.gui.wave_rect;
        let x_at = |f: f32| wave.x + (f * wave.w as f32) as i32;
        mouse(&mut ui, x_at(0.6), wave.y + 20, MouseKind::Down, true, true);
        mouse(&mut ui, x_at(0.6), wave.y + 20, MouseKind::Up, true, true);
        let at = loops(&ui)[2].expect("el slice 3 tiene loop");
        assert!((at - 0.4).abs() < 0.02 && ui.gui.slice == 2, "a 0,6 del sample, el 40 % del slice 3: {at}");
        // Shift+arrastrar su marca lo mueve.
        frame(&mut ui);
        mouse(&mut ui, x_at(0.6), wave.y + 20, MouseKind::Move, false, true);
        assert_eq!(ui.gui.hover, Some(Drag::SliceLoop(2)));
        mouse(&mut ui, x_at(0.6), wave.y + 20, MouseKind::Down, false, true);
        mouse(&mut ui, x_at(0.7), wave.y + 20, MouseKind::Move, false, true);
        mouse(&mut ui, x_at(0.7), wave.y + 20, MouseKind::Up, false, true);
        let at = loops(&ui)[2].unwrap();
        assert!((at - 0.8).abs() < 0.02, "{at}");
        // No sale de su slice.
        mouse(&mut ui, x_at(0.7), wave.y + 20, MouseKind::Down, false, true);
        mouse(&mut ui, x_at(0.9), wave.y + 20, MouseKind::Move, false, true);
        mouse(&mut ui, x_at(0.9), wave.y + 20, MouseKind::Up, false, true);
        assert_eq!(loops(&ui)[2], Some(slices::LOOP_LAST));
        // Shift+⌘+clic sobre la marca lo quita.
        frame(&mut ui);
        let x = ui.gui.x_of(slices::loop_start(&ui.slices(slot)[2]).unwrap());
        mouse(&mut ui, x, wave.y + 20, MouseKind::Down, true, true);
        assert_eq!(loops(&ui), vec![None; 4]);
        // El loop se guarda al lado del audio, con los slices.
        ui.set_slice_loop(slot, Some(0), Some(0.25));
        let saved = slices::load_sidecar(&file)[0].2.expect("guardado");
        assert!((saved - 0.25).abs() < 1e-3 && slices::loop_label(Some(saved)) == "1/4", "{saved}");
    }

    #[test]
    fn dragging_inside_a_slice_moves_it_whole() {
        let mut ui = ui();
        let file = wav("body.wav", 44_100);
        ui.gui_drop(&file);
        let slot = ui.slot().unwrap();
        ui.set_slices(slot, vec![(0.1, 0.2, None), (0.5, 0.6, None)]);
        ui.gui.wave_rect = Rect { x: 0, y: 0, w: 1000, h: 50 };
        ui.gui.hits = vec![(ui.gui.wave_rect, Hit::Wave)];
        // Un clic sin mover sólo elige.
        ui.gui_mouse(MouseEvent { x: 550, y: 10, kind: MouseKind::Down, command: false, shift: false, alt: false });
        ui.gui_mouse(MouseEvent { x: 551, y: 10, kind: MouseKind::Move, command: false, shift: false, alt: false });
        ui.gui_mouse(MouseEvent { x: 551, y: 10, kind: MouseKind::Up, command: false, shift: false, alt: false });
        assert_eq!(ui.gui.slice, 1);
        assert_eq!(ui.slices(slot), vec![(0.1, 0.2, None), (0.5, 0.6, None)]);
        // Sin shift, arrastrar desde adentro no lo mueve.
        ui.gui_mouse(MouseEvent { x: 550, y: 10, kind: MouseKind::Down, command: false, shift: false, alt: false });
        ui.gui_mouse(MouseEvent { x: 750, y: 10, kind: MouseKind::Move, command: false, shift: false, alt: false });
        ui.gui_mouse(MouseEvent { x: 750, y: 10, kind: MouseKind::Up, command: false, shift: false, alt: false });
        assert_eq!(ui.slices(slot), vec![(0.1, 0.2, None), (0.5, 0.6, None)]);
        // Con shift, arrastrado 200 px a la derecha conserva el largo; no se pasa del final.
        ui.gui_mouse(MouseEvent { x: 550, y: 10, kind: MouseKind::Down, command: false, shift: true, alt: false });
        ui.gui_mouse(MouseEvent { x: 750, y: 10, kind: MouseKind::Move, command: false, shift: true, alt: false });
        let s = ui.slices(slot)[1];
        assert!((s.0 - 0.7).abs() < 1e-3 && (s.1 - 0.8).abs() < 1e-3, "{s:?}");
        ui.gui_mouse(MouseEvent { x: 999, y: 10, kind: MouseKind::Move, command: false, shift: true, alt: false });
        ui.gui_mouse(MouseEvent { x: 999, y: 10, kind: MouseKind::Up, command: false, shift: true, alt: false });
        let s = ui.slices(slot)[1];
        assert!((s.0 - 0.9).abs() < 1e-3 && (s.1 - 1.0).abs() < 1e-3, "{s:?}");
        // Con un paso sostenido, el clic en un slice lo deja como p-lock del paso.
        ui.set_trig(0, 4, true);
        ui.move_cursor(4);
        ui.toggle_hold();
        ui.gui_mouse(MouseEvent { x: 150, y: 10, kind: MouseKind::Down, command: false, shift: false, alt: false });
        ui.gui_mouse(MouseEvent { x: 150, y: 10, kind: MouseKind::Up, command: false, shift: false, alt: false });
        assert_eq!(ui.trig(0, 4).locks[Param::Slic as usize], 1);
        assert_eq!(ui.part().tracks[0].params[Param::Slic as usize], 0, "la pista no cambia");
        ui.toggle_hold();
        // Llevado por delante del otro, queda primero y sigue elegido.
        ui.gui_mouse(MouseEvent { x: 950, y: 10, kind: MouseKind::Down, command: false, shift: true, alt: false });
        ui.gui_mouse(MouseEvent { x: 50, y: 10, kind: MouseKind::Move, command: false, shift: true, alt: false });
        ui.gui_mouse(MouseEvent { x: 50, y: 10, kind: MouseKind::Up, command: false, shift: true, alt: false });
        let s = ui.slices(slot);
        assert!(s[0].0 < 0.01 && (s[1].0 - 0.1).abs() < 1e-6, "{s:?}");
        assert_eq!(ui.gui.slice, 0);
        // El ratón cerca de un borde lo marca como agarrable, sólo con shift.
        ui.gui_mouse(MouseEvent { x: 202, y: 10, kind: MouseKind::Move, command: false, shift: false, alt: false });
        assert_eq!(ui.gui.hover, None);
        ui.gui_mouse(MouseEvent { x: 202, y: 10, kind: MouseKind::Move, command: false, shift: true, alt: false });
        assert_eq!(ui.gui.hover, Some(Drag::SliceEnd(1)));
    }

    #[test]
    fn a_point_of_the_wave_snaps_to_the_mark_of_the_quant_of_its_sample() {
        let mut ui = ui();
        // Ocho segundos a 120 BPM: 16 pasos son dos segundos, un cuarto del sample.
        let data = vec![0.1; 8 * 48_000];
        let sample = tele_dsp::Sample { name: "long".into(), sample_rate: 48_000.0, left: data.clone(), right: data, disk: None };
        let slot = ui.add_to_pool("builtin:long", sample).unwrap();
        ui.pool[slot].tempo = Some(120.0);
        let bar = QUANT_STEPS.iter().position(|&n| n == 16).unwrap() as u8 + 2;
        let beat = QUANT_STEPS.iter().position(|&n| n == 4).unwrap() as u8 + 2;
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        // FREE y PLEN: donde se clickeó.
        assert!(near(ui.quantized_point(slot, 0.0, 1.0, 0.3), 0.3));
        ui.pool[slot].quant = crate::model::QUANT_PATTERN;
        assert!(near(ui.quantized_point(slot, 0.0, 1.0, 0.3), 0.3));
        // 16 pasos: a la marca más cercana, y nunca a la del final.
        ui.pool[slot].quant = bar;
        assert!(near(ui.quantized_point(slot, 0.0, 1.0, 0.3), 0.25));
        assert!(near(ui.quantized_point(slot, 0.0, 1.0, 0.4), 0.5));
        assert!(near(ui.quantized_point(slot, 0.0, 1.0, 0.95), 0.75));
        // Las marcas se cuentan desde el inicio del slice.
        assert!(near(ui.quantized_point(slot, 0.1, 0.9, 0.3), 0.35));
        // Un slice más corto que la marca: su inicio.
        assert!(near(ui.quantized_point(slot, 0.5, 0.6, 0.58), 0.5));
        // 4 pasos: un 16avo del sample.
        ui.pool[slot].quant = beat;
        assert!(near(ui.quantized_point(slot, 0.0, 1.0, 0.3), 0.3125));
    }

    #[test]
    fn the_k_plock_button_holds_the_step_with_a_click() {
        let mut ui = ui();
        let mut c = tele_gfx::Canvas::new(1456, 900);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        ui.draw_gui(&mut c, 0, &host);
        let z = ui.gui.hits.iter().rev().find(|(_, h)| *h == Hit::Hold).expect("el botón").0;
        let click = |ui: &mut TeletrackUi| {
            ui.gui_mouse(MouseEvent { x: z.cx(), y: z.y + z.h / 2, kind: MouseKind::Down, command: false, shift: false, alt: false });
            ui.gui_mouse(MouseEvent { x: z.cx(), y: z.y + z.h / 2, kind: MouseKind::Up, command: false, shift: false, alt: false });
        };
        click(&mut ui);
        assert_eq!(ui.target, Target::Step(ui.gui.step), "un clic retiene el paso, como K");
        ui.draw_gui(&mut c, 0, &host);
        click(&mut ui);
        assert_eq!(ui.target, Target::Part, "otro lo suelta");
    }

    #[test]
    fn a_selected_plock_is_removed_with_backspace_or_delete() {
        let mut ui = ui();
        ui.set_trig(0, 4, true);
        ui.set_lock(0, 4, Param::Ptch, 70);
        ui.set_lock(0, 4, Param::Strt, 10);
        ui.set_lock(0, 4, Param::Len, 20);
        ui.set_lock(0, 9, Param::Ptch, 50);
        ui.move_cursor(4);
        // Sin nada elegido, borrar no toca los p-locks.
        key(&mut ui, KeyCode::Backspace);
        assert_eq!(ui.lock_params(4).len(), 3);
        // Clic en un p-lock lo elige; ⌫ lo borra y queda elegido el siguiente.
        ui.gui.hits = vec![(Rect { x: 0, y: 0, w: 100, h: 19 }, Hit::Lock(Param::Strt as usize)), (Rect { x: 0, y: 40, w: 100, h: 19 }, Hit::LockStep(9))];
        ui.gui_mouse(MouseEvent { x: 5, y: 5, kind: MouseKind::Down, command: false, shift: false, alt: false });
        key(&mut ui, KeyCode::Backspace);
        assert_eq!(ui.lock_params(4), vec![Param::Ptch, Param::Len]);
        assert!(ui.trig(0, 4).on, "el trig queda");
        key(&mut ui, KeyCode::Delete);
        assert_eq!(ui.lock_params(4), vec![Param::Ptch]);
        // Con uno elegido, ↑↓ cambian su valor sin pasar por las perillas.
        key(&mut ui, KeyCode::Up);
        shift(&mut ui, KeyCode::Up);
        assert_eq!(ui.trig(0, 4).locks[Param::Ptch as usize], 79);
        assert_eq!(ui.track, 0, "y no cambian de pista");
        ui.gui_mouse(MouseEvent { x: 5, y: 5, kind: MouseKind::Wheel(-1.0), command: true, shift: false, alt: false });
        assert_eq!(ui.gui.lock_sel, Some((0, 4, Param::Strt as usize)), "el lock ya no existe: la rueda no lo crea");
        assert_eq!(ui.trig(0, 4).locks[Param::Strt as usize], NO_LOCK);
        ui.move_lock_selection(0);
        // Con las teclas: ( / ) recorren los del paso.
        key(&mut ui, KeyCode::Char('('));
        key(&mut ui, KeyCode::Delete);
        assert!(ui.lock_params(4).is_empty());
        // Clic en la lista de la pista lleva al paso y elige su primer p-lock.
        ui.gui_mouse(MouseEvent { x: 5, y: 45, kind: MouseKind::Down, command: false, shift: false, alt: false });
        assert_eq!(ui.gui.step, 9);
        key(&mut ui, KeyCode::Backspace);
        assert!(!ui.trig(0, 9).has_locks());
        // Al mover el cursor la elección no sigue al otro paso.
        ui.set_lock(0, 9, Param::Ptch, 50);
        ui.set_lock(0, 10, Param::Ptch, 50);
        ui.move_lock_selection(0);
        key(&mut ui, KeyCode::Right);
        key(&mut ui, KeyCode::Backspace);
        assert!(ui.trig(0, 10).has_locks() && ui.trig(0, 9).has_locks());
    }

    #[test]
    fn the_piano_fills_its_box_from_side_to_side_and_down_to_the_bottom() {
        // El recuadro de la ventana más chica: 1168 × 110, con el renglón de datos arriba.
        let inner = Rect { x: 24, y: 135, w: 1168, h: 110 };
        let (piano, zone) = (Piano::fit(inner), Piano::fit(inner).zone());
        let (left, right) = (zone.x - inner.x, inner.x + inner.w - (zone.x + zone.w));
        let below = inner.y + inner.h - (zone.y + zone.h);
        assert_eq!((zone.y, below), (inner.y + PIANO_TOP, PIANO_PAD), "hasta casi el borde de abajo");
        assert!(left >= PIANO_PAD && (left - right).abs() <= 1 && left < PIANO_PAD + piano.white, "de lado a lado, centrado: {left} {right}");
        // Todas las teclas quedan adentro; las negras, más cortas y a caballo de dos blancas.
        let keys: Vec<(u8, Rect)> = piano.keys().collect();
        assert_eq!(keys.len(), PIANO_KEYS as usize);
        assert!(keys.iter().all(|(_, k)| k.x >= zone.x - k.w && k.x + k.w <= zone.x + zone.w + k.w && k.y == zone.y && k.h <= zone.h));
        let (c, cs, d) = (keys[0].1, keys[1].1, keys[2].1);
        assert!(cs.h < c.h && cs.x > c.x && cs.x < d.x && cs.x + cs.w > d.x, "{c:?} {cs:?} {d:?}");
        assert_eq!(cs.x + cs.w / 2, d.x - 1, "centrada en la raya entre las dos");
        // Cada punto del teclado es de una tecla, o de la raya entre dos blancas.
        assert_eq!(piano.note_at(zone.x, zone.y + zone.h - 1), Some(PIANO_FIRST as u8));
        assert_eq!(piano.note_at(zone.x + zone.w - 2, zone.y + zone.h - 1), Some((PIANO_FIRST + PIANO_KEYS - 1) as u8));
        assert_eq!(piano.note_at(cs.x + 1, zone.y + 2), Some(PIANO_FIRST as u8 + 1));
        assert_eq!(piano.note_at(zone.x, zone.y + zone.h), None);
        // El nombre de la nota va dentro de su tecla blanca, abajo...
        let (r, tag) = piano.label(PIANO_FIRST, text_w("C0")).expect("a la vista");
        assert!(!tag && r.x > c.x && r.x + r.w < c.x + c.w && r.y > cs.y + cs.h && r.y + r.h <= c.y + c.h, "{r:?} {c:?}");
        // ...y el de una negra, que es angosta, en una etiqueta colgada debajo de ella.
        let (r, tag) = piano.label(PIANO_FIRST + 1, text_w("C#0")).expect("a la vista");
        assert!(tag && r.y >= cs.y + cs.h && r.y + r.h <= zone.y + zone.h && (r.x + r.w / 2 - (cs.x + cs.w / 2)).abs() <= 1, "{r:?} {cs:?}");
        // La de la última tecla no se sale del teclado, y una nota fuera de la vista no tiene nombre.
        let last = PIANO_FIRST + PIANO_KEYS - 1;
        let (r, _) = Piano { white: 8, ..piano }.label(last, text_w("C6")).expect("a la vista");
        assert!(r.x + r.w <= Piano { white: 8, ..piano }.zone().x + Piano { white: 8, ..piano }.zone().w && r.y + r.h < zone.y + zone.h, "{r:?}");
        assert_eq!((piano.label(PIANO_FIRST - 1, 16), piano.label(last + 1, 16)), (None, None));
        // En una ventana muy ancha las teclas no se achatan: quedan centradas.
        let wide = Piano::fit(Rect { w: 3000, ..inner });
        assert_eq!(wide.white, wide.h / 2);
        assert_eq!(wide.zone().x - inner.x, inner.x + 3000 - (wide.zone().x + wide.zone().w));
        // Y en un recuadro mínimo sigue habiendo teclado.
        let tiny = Piano::fit(Rect { w: 100, h: 20, ..inner });
        assert!(tiny.white >= 6 && tiny.h >= 24);
    }

    #[test]
    fn a_midi_track_has_pages_for_the_note_the_arpeggio_the_ccs_and_the_channel() {
        let mut ui = ui();
        ui.select_track(TRACKS);
        ui.gui.area = Area::Knobs;
        let pages: Vec<(&str, usize)> = ui.pages().iter().map(|p| (p.0, p.1.len())).collect();
        assert_eq!(pages, [("NOTE", 8), ("ARP", 8), ("CC", 4), ("CHAN", 4), ("LFO", 21), ("TRIG", 2)]);
        // NOTE: las tres notas de más son distancias a la principal, y OFF
        // es no tenerla; TRAN y LEG van al final.
        assert_eq!(ui.visible_params()[3..], [Param::Not2, Param::Not3, Param::Not4, Param::Tran, Param::Leg]);
        assert_eq!((ui.fmt_value(Param::Not2, 64), ui.fmt_value(Param::Not2, 71), ui.fmt_value(Param::Tran, 52)), ("OFF".into(), "+7".into(), "-12".into()));
        assert_eq!((ui.fmt_value(Param::MLen, 12), ui.fmt_value(Param::MLen, 127)), ("2.00".into(), "∞".into()));
        // Una llave se da vuelta con enter.
        ui.param = 7;
        shift(&mut ui, KeyCode::Enter);
        assert_eq!(ui.target_value(Param::Leg), 1);
        shift(&mut ui, KeyCode::Enter);
        assert_eq!(ui.target_value(Param::Leg), 0);
        // ARP: velocidad en ticks con su figura, y la escala con tónica y tipo.
        ui.page = ARP_PAGE;
        assert!(ui.arp_page());
        assert_eq!((ui.fmt_value(Param::ArpSpd, 6), ui.fmt_value(Param::ArpSpd, 7)), ("6 · 1/16".into(), "7".into()));
        assert_eq!((ui.fmt_value(Param::Key, 0), ui.fmt_value(Param::Key, 2), ui.fmt_value(Param::Scal, 11)), ("OFF".into(), "C#".into(), "HIR".into()));
        assert_eq!(SCALES.map(|s| s.0), ["MAJ", "MIN", "DOR", "PHR", "LYD", "MIX", "LOC", "BLU", "PHD", "MEL", "OCT", "HIR"]);
        // CHAN: banco y programa como en el OT, de 0 a 127, y OFF de fábrica.
        ui.page = 3;
        assert_eq!(ui.visible_params(), [Param::Chan, Param::Bank, Param::Prog, Param::Sbnk]);
        assert_eq!((ui.fmt_value(Param::Prog, 0), ui.fmt_value(Param::Prog, 1), ui.fmt_value(Param::Bank, 128)), ("OFF".into(), "0".into(), "127".into()));
        // En las pistas de audio no hay página de arpegio.
        ui.page = ARP_PAGE;
        ui.select_track(0);
        assert!(!ui.arp_page());
    }

    #[test]
    fn the_lfo_page_has_a_column_for_each_lfo_and_draws_the_wave_of_the_track() {
        let mut ui = ui();
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let draw = |ui: &mut TeletrackUi, c: &mut tele_gfx::Canvas| ui.draw_gui(c, 0, &host);
        let mouse = |ui: &mut TeletrackUi, (x, y): (i32, i32), kind: MouseKind| ui.gui_mouse(MouseEvent { x, y, kind, command: false, shift: false, alt: false });
        let zone = |ui: &TeletrackUi, hit: Hit| ui.gui.hits.iter().rev().find(|(_, h)| *h == hit).expect("está a la vista").0;
        for track in [2, TRACKS + 2] {
            ui.select_track(track);
            ui.page = ui.pages().iter().position(|p| p.0 == "LFO").unwrap();
            assert!(ui.lfo_page() && ui.visible_params().len() == LFOS * LFO_FIELDS);
            // Los rótulos no llevan el número: cada LFO tiene su columna.
            assert_eq!([ui.label(Param::Lfo1Spd), ui.label(Param::Lfo3Dest), ui.label(Param::Lfo2Phase)], ["SPD", "DST", "PHS"]);
            let target = if track < TRACKS { Param::Vol } else { Param::Vel };
            assert_eq!(ui.fmt_value(Param::Lfo1Dest, 0), "—");
            assert_eq!(ui.fmt_value(Param::Lfo1Dest, lfo_dest(track, target)), ui.label(target));
            assert_eq!((ui.fmt_value(Param::Lfo2Wave, 7), ui.fmt_value(Param::Lfo2Wave, 13), ui.fmt_value(Param::Lfo3Mult, 4), ui.fmt_value(Param::Lfo3Trig, 3), ui.fmt_value(Param::Lfo1Phase, 32)), ("ISAW".into(), "T3".into(), "x16".into(), "ONE".into(), "90°".into()));
            draw(&mut ui, &mut c);
            // Cada lista y cada grupo de botones elige con un clic, en su LFO.
            for (n, wave, mult, trig) in [(0, 3, 2, 4), (2, 4, 6, 7)] {
                for (field, v) in [(LFO_WAVE, wave), (LFO_MULT, mult), (LFO_TRIG, trig)] {
                    let z = zone(&ui, Hit::Choice(lfo_index(n, field), v));
                    mouse(&mut ui, (z.cx(), z.y + z.h / 2), MouseKind::Down);
                    mouse(&mut ui, (z.cx(), z.y + z.h / 2), MouseKind::Up);
                    assert_eq!(ui.part().tracks[track].params[Param::lfo(n, field) as usize], v, "LFO {} campo {field}", n + 1);
                    draw(&mut ui, &mut c);
                }
            }
            assert_eq!(ui.part().tracks[track].params[Param::Lfo2Wave as usize], 0, "el otro LFO no se mueve");
            // Una onda dibujada (T3): el recuadro la dibuja con el ratón.
            // La lista sigue a la elegida: con T3 a la vista, se la puede volver a elegir.
            ui.param = lfo_index(1, LFO_WAVE);
            ui.set_absolute(Param::Lfo2Wave, LFO_DESIGN + 2);
            draw(&mut ui, &mut c);
            let z = zone(&ui, Hit::Choice(lfo_index(1, LFO_WAVE), LFO_DESIGN + 2));
            assert_eq!(ui.fmt_value(Param::Lfo2Wave, LFO_DESIGN + 2), "T3");
            mouse(&mut ui, (z.cx(), z.y + 1), MouseKind::Down);
            mouse(&mut ui, (z.cx(), z.y + 1), MouseKind::Up);
            draw(&mut ui, &mut c);
            let owner = track - track % TRACKS + 2;
            let b = ui.gui.lfo_boxes[1];
            // De abajo del todo a arriba del todo, de un lado al otro.
            mouse(&mut ui, (b.x + 1, b.y + b.h - 2), MouseKind::Down);
            mouse(&mut ui, (b.x + b.w - 2, b.y + 2), MouseKind::Move);
            mouse(&mut ui, (b.x + b.w - 2, b.y + 2), MouseKind::Up);
            let design = ui.part().tracks[owner].design;
            assert!(design[0] < -100 && design[LFO_STEPS - 1] > 100 && design.windows(2).all(|w| w[0] <= w[1]), "{design:?}");
            assert_eq!(ui.part().tracks[track].design, if owner == track { design } else { [0; LFO_STEPS] });
            // PHS corre la onda: con un cuarto de vuelta, el primer paso que se ve es el cuarto.
            let phase = lfo_index(1, LFO_PHASE);
            ui.param = phase;
            ui.set_absolute(Param::Lfo2Phase, 32);
            draw(&mut ui, &mut c);
            let b = ui.gui.lfo_boxes[1];
            mouse(&mut ui, (b.x + 2, b.y + b.h / 2 - 40), MouseKind::Down);
            mouse(&mut ui, (b.x + 2, b.y + b.h / 2 - 40), MouseKind::Up);
            assert!(ui.part().tracks[owner].design[4] > 50, "{:?}", ui.part().tracks[owner].design);
            // RAMP y CLEAR.
            let ramp = zone(&ui, Hit::LfoButton(1, 0));
            mouse(&mut ui, (ramp.cx(), ramp.y + 5), MouseKind::Down);
            mouse(&mut ui, (ramp.cx(), ramp.y + 5), MouseKind::Up);
            assert_eq!(ui.part().tracks[owner].design_interp, u16::MAX);
            draw(&mut ui, &mut c);
            let clear = zone(&ui, Hit::LfoButton(1, 1));
            mouse(&mut ui, (clear.cx(), clear.y + 5), MouseKind::Down);
            mouse(&mut ui, (clear.cx(), clear.y + 5), MouseKind::Up);
            assert_eq!((ui.part().tracks[owner].design, ui.part().tracks[owner].design_interp), ([0; LFO_STEPS], 0));
        }
    }

    #[test]
    fn the_wheel_scrolls_the_lfo_lists_without_choosing_anything() {
        let mut ui = ui();
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let draw = |ui: &mut TeletrackUi, c: &mut tele_gfx::Canvas| ui.draw_gui(c, 0, &host);
        let wheel = |ui: &mut TeletrackUi, (x, y): (i32, i32), lines: f32| ui.gui_mouse(MouseEvent { x, y, kind: MouseKind::Wheel(lines), command: false, shift: false, alt: false });
        let zone = |ui: &TeletrackUi, hit: Hit| ui.gui.hits.iter().rev().find(|(_, h)| *h == hit).map(|&(z, _)| z);
        ui.select_track(2);
        ui.page = ui.pages().iter().position(|p| p.0 == "LFO").unwrap();
        let (dest, wave) = (lfo_index(0, LFO_DEST), lfo_index(0, LFO_WAVE));
        draw(&mut ui, &mut c);
        let first = zone(&ui, Hit::Choice(dest, 0)).expect("la primera fila");
        // Hacia abajo, de a una fila: la lista corre y no se elige nada.
        let cursor = ui.param;
        for _ in 0..5 {
            wheel(&mut ui, (first.cx(), first.y + 5), -1.0);
            draw(&mut ui, &mut c);
        }
        assert!(zone(&ui, Hit::Choice(dest, 0)).is_none() && zone(&ui, Hit::Choice(dest, 5)).is_some());
        assert_eq!((ui.target_value(Param::Lfo1Dest), ui.param), (0, cursor));
        // Sigue hasta el final y ahí queda; la otra lista no se movió.
        for _ in 0..80 {
            wheel(&mut ui, (first.cx(), first.y + 5), -1.0);
            draw(&mut ui, &mut c);
        }
        assert!(zone(&ui, Hit::Choice(dest, LFO_TARGETS)).is_some() && zone(&ui, Hit::Choice(wave, 0)).is_some());
        // Y hacia arriba vuelve.
        wheel(&mut ui, (first.cx(), first.y + 5), 1.0);
        draw(&mut ui, &mut c);
        assert!(zone(&ui, Hit::Choice(dest, LFO_TARGETS - 4)).is_some());
        // Elegir con un clic no la mueve; cambiar el valor por otro lado la lleva a la elegida.
        let row = zone(&ui, Hit::Choice(dest, LFO_TARGETS - 2)).unwrap();
        let top = zone(&ui, Hit::Choice(dest, LFO_TARGETS - 4)).unwrap();
        ui.gui_mouse(MouseEvent { x: row.cx(), y: row.y + 5, kind: MouseKind::Down, command: false, shift: false, alt: false });
        ui.gui_mouse(MouseEvent { x: row.cx(), y: row.y + 5, kind: MouseKind::Up, command: false, shift: false, alt: false });
        draw(&mut ui, &mut c);
        assert_eq!(ui.target_value(Param::Lfo1Dest), LFO_TARGETS - 2);
        assert_eq!(zone(&ui, Hit::Choice(dest, LFO_TARGETS - 4)), Some(top));
        ui.set_absolute(Param::Lfo1Dest, 3);
        draw(&mut ui, &mut c);
        assert!(zone(&ui, Hit::Choice(dest, 3)).is_some() && zone(&ui, Hit::Choice(dest, LFO_TARGETS)).is_none());
    }

    #[test]
    fn the_trig_page_has_buttons_for_the_conditions_and_a_ruler_for_the_micro_timing() {
        let mut ui = ui();
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let draw = |ui: &mut TeletrackUi, c: &mut tele_gfx::Canvas| ui.draw_gui(c, 0, &host);
        let mouse = |ui: &mut TeletrackUi, (x, y): (i32, i32), kind| ui.gui_mouse(MouseEvent { x, y, kind, command: false, shift: false, alt: false });
        let zone = |ui: &TeletrackUi, hit: Hit| ui.gui.hits.iter().rev().find(|(_, h)| *h == hit).map(|&(z, _)| z);
        let click = |ui: &mut TeletrackUi, z: Rect| {
            mouse(ui, (z.cx(), z.y + z.h / 2), MouseKind::Down);
            mouse(ui, (z.cx(), z.y + z.h / 2), MouseKind::Up);
        };
        ui.select_track(2);
        // FINE ya no está acá: va junto al PTCH.
        let names: Vec<&str> = ui.pages().iter().map(|p| p.0).collect();
        assert!(ui.pages()[names.iter().position(|n| *n == "SRC").unwrap()].1.windows(2).any(|w| w == [Param::Ptch, Param::Fine]));
        ui.page = names.iter().position(|n| *n == "TRIG").unwrap();
        assert!(ui.trig_page() && ui.visible_params() == [Param::Cond, Param::Micr]);
        draw(&mut ui, &mut c);
        // Las especiales son botones; A:B se elige en dos pasos: CADA B y VUELTA A.
        assert_eq!(ui.gui.hits.iter().filter(|(_, h)| matches!(h, Hit::Choice(0, _))).count(), 9);
        assert_eq!(ui.gui.hits.iter().filter(|(_, h)| matches!(h, Hit::CondEvery(_))).count(), 7);
        assert!(!ui.gui.hits.iter().any(|(_, h)| matches!(h, Hit::CondLap(_))), "sin ciclo elegido no hay vuelta que elegir");
        for (code, name) in [(7, "1ST"), (3, "PRE")] {
            let z = zone(&ui, Hit::Choice(0, code)).unwrap_or_else(|| panic!("{name}"));
            click(&mut ui, z);
            assert_eq!(cond_name(ui.target_value(Param::Cond)), name);
        }
        let z = zone(&ui, Hit::CondEvery(8)).unwrap();
        click(&mut ui, z);
        assert_eq!(cond_name(ui.target_value(Param::Cond)), "1:8");
        draw(&mut ui, &mut c);
        assert_eq!(ui.gui.hits.iter().filter(|(_, h)| matches!(h, Hit::CondLap(_))).count(), 8);
        let z = zone(&ui, Hit::CondLap(6)).unwrap();
        click(&mut ui, z);
        assert_eq!(cond_name(ui.target_value(Param::Cond)), "6:8");
        // Cambiar el ciclo deja la vuelta si todavía cabe; si no, vuelve a la primera.
        draw(&mut ui, &mut c);
        let z = zone(&ui, Hit::CondEvery(7)).unwrap();
        click(&mut ui, z);
        assert_eq!(cond_name(ui.target_value(Param::Cond)), "6:7");
        draw(&mut ui, &mut c);
        let z = zone(&ui, Hit::CondEvery(4)).unwrap();
        click(&mut ui, z);
        assert_eq!(cond_name(ui.target_value(Param::Cond)), "1:4");
        draw(&mut ui, &mut c);
        assert_eq!(ui.gui.hits.iter().filter(|(_, h)| matches!(h, Hit::CondLap(_))).count(), 4, "sólo las vueltas del ciclo");
        // La perilla es sólo de probabilidad: arrastrar la recorre y ALWAYS la apaga.
        draw(&mut ui, &mut c);
        let knob = zone(&ui, Hit::CondProb).unwrap();
        mouse(&mut ui, (knob.cx(), knob.y + 40), MouseKind::Down);
        mouse(&mut ui, (knob.cx(), knob.y + 40 - 6 * 11), MouseKind::Move);
        mouse(&mut ui, (knob.cx(), knob.y + 40 - 6 * 11), MouseKind::Up);
        assert_eq!(cond_name(ui.target_value(Param::Cond)), "50%");
        mouse(&mut ui, (knob.cx(), knob.y + 40), MouseKind::Wheel(-1.0));
        assert_eq!(cond_name(ui.target_value(Param::Cond)), "41%");
        mouse(&mut ui, (knob.cx(), knob.y + 40), MouseKind::Down);
        mouse(&mut ui, (knob.cx(), knob.y + 40 + 6 * 40), MouseKind::Move);
        mouse(&mut ui, (knob.cx(), knob.y + 40), MouseKind::Up);
        assert_eq!(ui.target_value(Param::Cond), 0, "al tope de abajo, siempre");
        // Hay una regla para el microtiming: el centro es 0, a cada lado hasta un paso.
        draw(&mut ui, &mut c);
        let ruler = zone(&ui, Hit::MicroBox).unwrap();
        let (cx, half) = (ruler.x + ruler.w / 2, (ruler.w - 16) / 2);
        mouse(&mut ui, (cx + half / 2, (ruler.y + ruler.h / 2)), MouseKind::Down);
        assert_eq!(ui.target_value(Param::Micr), 64 + 12, "a mitad de camino, medio paso");
        mouse(&mut ui, (cx - half, (ruler.y + ruler.h / 2)), MouseKind::Move);
        mouse(&mut ui, (cx - half, (ruler.y + ruler.h / 2)), MouseKind::Up);
        assert_eq!(ui.target_value(Param::Micr), 64 - MICRO_MAX, "el borde queda en el máximo");
        mouse(&mut ui, (cx, (ruler.y + ruler.h / 2)), MouseKind::Down);
        mouse(&mut ui, (cx, (ruler.y + ruler.h / 2)), MouseKind::Up);
        assert_eq!(ui.target_value(Param::Micr), 64);
        // Con un paso tomado (K) escriben p-locks de ese trig.
        ui.gui.step = 3;
        ui.toggle_hold();
        draw(&mut ui, &mut c);
        let button = zone(&ui, Hit::Choice(0, 4)).unwrap();
        click(&mut ui, button);
        assert_eq!(ui.trig(2, 3).locks[Param::Cond as usize], 4);
        assert_eq!(ui.part().tracks[2].params[Param::Cond as usize], 0);
    }

    #[test]
    fn the_host_tile_has_buttons_for_tracks_patterns_and_the_crossfader() {
        use super::tile::tile_layout;
        let mut ui = ui();
        let body = Rect { x: 40, y: 100, w: 382, h: 186 };
        let l = tile_layout(body);
        let host = tele_ui::HostView { playing: true, tempo: 120.0, beat: 0.0 };
        let mut c = tele_gfx::Canvas::new(600, 400);
        let io = tele_ui::TileIo { color: audio_tint().0, level_in: 0.3, level_out: 0.6 };
        let mouse = |ui: &mut TeletrackUi, (x, y): (i32, i32), kind| ui.tile_click(body, MouseEvent { x, y, kind, command: false, shift: false, alt: false });
        let center = |r: Rect| (r.x + r.w / 2, r.y + r.h / 2);
        let press = |ui: &mut TeletrackUi, r: Rect| {
            let used = mouse(ui, center(r), MouseKind::Down);
            mouse(ui, center(r), MouseKind::Up);
            used
        };
        ui.draw_tile_body(&mut c, body, &host, &io);
        // Un clic en un botón elige la pista; con ⌘ la mutea sin elegirla.
        let held = |ui: &mut TeletrackUi, r: Rect, command: bool, shift: bool| {
            for kind in [MouseKind::Down, MouseKind::Up] {
                ui.tile_click(body, MouseEvent { x: r.x + r.w / 2, y: r.y + r.h / 2, kind, command, shift, alt: false });
            }
        };
        assert!(press(&mut ui, l.buttons[5]));
        assert_eq!(ui.track, 5);
        held(&mut ui, l.buttons[2], true, false);
        assert!(ui.mutes[2] && ui.track == 5, "mutea sin elegirla");
        held(&mut ui, l.buttons[2], true, false);
        assert!(!ui.mutes[2]);
        // MIDI pasa los ocho botones a las pistas MIDI (la misma posición) y vuelve.
        assert!(press(&mut ui, l.midi));
        assert_eq!(ui.track, TRACKS + 5);
        ui.draw_tile_body(&mut c, body, &host, &io);
        assert!(press(&mut ui, l.buttons[1]));
        assert_eq!(ui.track, TRACKS + 1);
        held(&mut ui, l.buttons[1], true, false);
        assert!(ui.mutes[TRACKS + 1], "también las MIDI");
        // Con Shift, la pone en solo.
        held(&mut ui, l.buttons[3], false, true);
        assert!(ui.solos[TRACKS + 3] && ui.silenced(TRACKS + 1) && !ui.silenced(TRACKS + 3));
        held(&mut ui, l.buttons[3], false, true);
        assert!(!ui.solos[TRACKS + 3]);
        assert!(press(&mut ui, l.midi));
        assert_eq!(ui.track, 1);
        // Pattern anterior y siguiente.
        assert_eq!(ui.pattern_index(), 0);
        assert!(press(&mut ui, l.next));
        assert_eq!(ui.shared.queued.load(Ordering::Relaxed), -1, "sin motor andando no hay nadie que la cambie");
        // El crossfader se arrastra de punta a punta.
        let x = l.xfade;
        assert!(mouse(&mut ui, (x.x + x.w / 2, x.y + 5), MouseKind::Down));
        assert!((60..68).contains(&ui.xfade()), "{}", ui.xfade());
        assert!(mouse(&mut ui, (x.x + x.w + 40, x.y + 5), MouseKind::Move));
        assert_eq!(ui.xfade(), 127);
        assert!(mouse(&mut ui, (x.x - 40, x.y + 5), MouseKind::Move));
        assert_eq!(ui.xfade(), 0);
        assert!(mouse(&mut ui, (x.x, x.y), MouseKind::Up));
        assert!(!mouse(&mut ui, (x.x + 50, x.y + 5), MouseKind::Move), "suelto, ya no sigue");
        // Lo demás (la pantalla) no es de la miniatura: el host abre la máquina.
        assert!(!mouse(&mut ui, center(l.screen), MouseKind::Down));
    }

    #[test]
    fn the_arp_sequence_is_drawn_with_the_mouse_or_typed_with_the_keys() {
        let mut ui = ui();
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let draw = |ui: &mut TeletrackUi, c: &mut tele_gfx::Canvas| ui.draw_gui(c, 0, &host);
        let seq = |ui: &TeletrackUi| (ui.part().tracks[TRACKS].arp, ui.part().tracks[TRACKS].arp_off);
        let mouse = |ui: &mut TeletrackUi, (x, y): (i32, i32), kind: MouseKind| ui.gui_mouse(MouseEvent { x, y, kind, command: false, shift: false, alt: false });
        ui.select_track(TRACKS);
        draw(&mut ui, &mut c);
        assert!(!ui.gui.hits.iter().any(|(_, h)| matches!(h, Hit::ArpCell(_))), "sólo en la página ARP");
        ui.page = ARP_PAGE;
        draw(&mut ui, &mut c);
        let g = ui.gui.arp_grid;
        assert!(g.cell >= 24 && g.px >= 3 && g.area.x + g.cell * ARP_STEPS as i32 <= 1200 - 16, "{:?} {} {}", g.area, g.cell, g.px);
        // Un punto del dibujo: el medio de la columna de un paso, a la altura de tantos semitonos.
        let at = |step: i32, offset: i32| (g.area.x + step * g.cell + g.cell / 2, g.area.y + (ARP_VIEW - offset) * g.px + 1);
        // Un trazo del primer paso al quinto, subiendo: los que cruza quedan sobre la línea.
        mouse(&mut ui, at(0, 0), MouseKind::Down);
        assert_eq!(ui.gui.area, Area::Arp);
        mouse(&mut ui, at(4, 8), MouseKind::Move);
        mouse(&mut ui, at(4, 8), MouseKind::Up);
        assert_eq!(seq(&ui).0[..6], [0, 2, 4, 6, 8, 0]);
        assert_eq!(ui.gui.drag, None);
        // Y hacia atrás, bajando, igual.
        mouse(&mut ui, at(7, -3), MouseKind::Down);
        mouse(&mut ui, at(5, -1), MouseKind::Move);
        mouse(&mut ui, at(5, -1), MouseKind::Up);
        assert_eq!(seq(&ui).0[5..9], [-1, -2, -3, 0]);
        // La rueda mueve de a un semitono, y llega más lejos de lo que se ve.
        mouse(&mut ui, at(4, 8), MouseKind::Down);
        mouse(&mut ui, at(4, 12), MouseKind::Move);
        mouse(&mut ui, at(4, 12), MouseKind::Up);
        for _ in 0..20 {
            mouse(&mut ui, at(4, 0), MouseKind::Wheel(1.0));
        }
        assert_eq!(seq(&ui).0[4], ARP_OFFSET);
        mouse(&mut ui, at(4, 0), MouseKind::Wheel(-1.0));
        assert_eq!(seq(&ui).0[4], ARP_OFFSET - 1);
        // La casilla de abajo apaga el paso (calla); dibujarle encima lo vuelve a encender.
        draw(&mut ui, &mut c);
        let switch = ui.gui.hits.iter().rev().find(|(_, h)| *h == Hit::ArpOn(2)).unwrap().0;
        mouse(&mut ui, (switch.x + 2, switch.y + 2), MouseKind::Down);
        mouse(&mut ui, (switch.x + 2, switch.y + 2), MouseKind::Up);
        assert_eq!(seq(&ui), ([0, 2, 4, 6, 23, -1, -2, -3, 0, 0, 0, 0, 0, 0, 0, 0], 0b100));
        mouse(&mut ui, at(2, 5), MouseKind::Down);
        mouse(&mut ui, at(2, 5), MouseKind::Up);
        assert_eq!((seq(&ui).0[2], seq(&ui).1), (5, 0));

        // Con las teclas: ←→ el paso, ↑↓ el semitono (shift, la octava), enter lo apaga.
        ui.gui.arp_step = 0;
        alt(&mut ui, KeyCode::Right);
        key(&mut ui, KeyCode::Up);
        shift(&mut ui, KeyCode::Down);
        shift(&mut ui, KeyCode::Enter);
        assert_eq!((ui.gui.arp_step, seq(&ui).0[1], seq(&ui).1), (1, -9, 0b10));
        // Borrar deja el paso como vino.
        key(&mut ui, KeyCode::Backspace);
        assert_eq!((seq(&ui).0[1], seq(&ui).1), (0, 0));
        // Shift ←→ gira lo que entra en el largo (LEN 8), con sus apagados.
        shift(&mut ui, KeyCode::Enter);
        shift(&mut ui, KeyCode::Right);
        assert_eq!(seq(&ui), ([-3, 0, 0, 5, 6, 23, -1, -2, 0, 0, 0, 0, 0, 0, 0, 0], 0b100));
        shift(&mut ui, KeyCode::Left);
        assert_eq!(seq(&ui), ([0, 0, 5, 6, 23, -1, -2, -3, 0, 0, 0, 0, 0, 0, 0, 0], 0b10));
        // Los botones hacen lo mismo, y LIMPIAR (o shift borrar) la deja de fábrica.
        draw(&mut ui, &mut c);
        let button = |ui: &TeletrackUi, b: u8| ui.gui.hits.iter().rev().find(|(_, h)| *h == Hit::ArpButton(b)).unwrap().0;
        let rotate = button(&ui, 0);
        mouse(&mut ui, (rotate.x + 2, rotate.y + 2), MouseKind::Down);
        assert_eq!(seq(&ui), ([0, 5, 6, 23, -1, -2, -3, 0, 0, 0, 0, 0, 0, 0, 0, 0], 0b1));
        let clear = button(&ui, 2);
        mouse(&mut ui, (clear.x + 2, clear.y + 2), MouseKind::Down);
        assert_eq!(seq(&ui), ([0; ARP_STEPS], 0));
        // Shift+tab pasa por la secuencia sólo en su página.
        ui.gui.area = Area::Knobs;
        key(&mut ui, KeyCode::BackTab);
        assert_eq!(ui.gui.area, Area::Arp);
        ui.page = 0;
        draw(&mut ui, &mut c);
        assert_eq!(ui.gui.area, Area::Knobs);
        key(&mut ui, KeyCode::BackTab);
        assert_eq!(ui.gui.area, Area::Seq);
    }

    #[test]
    fn clicking_the_piano_sets_the_track_note() {
        let mut ui = ui();
        ui.select_track(TRACKS);
        let piano = Piano { x: 100, y: 230, white: 12, h: 56 };
        ui.gui.piano = piano;
        ui.gui.hits = vec![(piano.zone(), Hit::Piano)];
        // Tercera blanca desde C0 (12): E0 = 16. Arriba, entre C y D, la negra C#0.
        assert_eq!(piano.note_at(100 + 2 * 12 + 5, 280), Some(16));
        assert_eq!(piano.note_at(100 + 12, 240), Some(13));
        assert_eq!(piano.note_at(100 + 12, 280), Some(14));
        ui.gui_mouse(MouseEvent { x: 100 + 2 * 12 + 5, y: 280, kind: MouseKind::Down, command: false, shift: false, alt: false });
        assert_eq!(ui.part().tracks[TRACKS].params[Param::Note as usize], 16);
        assert_eq!(ui.gui.drag, Some(Drag::Piano(16)));
        // Deslizar a otra tecla la toca; soltar deja elegida la última.
        ui.gui_mouse(MouseEvent { x: 100 + 12, y: 240, kind: MouseKind::Move, command: false, shift: false, alt: false });
        ui.gui_mouse(MouseEvent { x: 100 + 12, y: 240, kind: MouseKind::Up, command: false, shift: false, alt: false });
        assert_eq!(ui.part().tracks[TRACKS].params[Param::Note as usize], 13);
        assert_eq!(ui.gui.drag, None);
        // Con un paso sostenido, la nota va al paso.
        ui.set_trig(TRACKS, 4, true);
        ui.move_cursor(4);
        ui.toggle_hold();
        ui.gui_mouse(MouseEvent { x: 100 + 2 * 12 + 5, y: 280, kind: MouseKind::Down, command: false, shift: false, alt: false });
        ui.gui_mouse(MouseEvent { x: 100 + 2 * 12 + 5, y: 280, kind: MouseKind::Up, command: false, shift: false, alt: false });
        assert_eq!(ui.trig(TRACKS, 4).locks[Param::Note as usize], 16);
        assert_eq!(ui.part().tracks[TRACKS].params[Param::Note as usize], 13);
    }

    #[test]
    fn roll_places_slices_and_notes_as_trigs() {
        let mut ui = ui();
        let file = wav("roll.wav", 44_100);
        ui.gui_drop(&file);
        let slot = ui.slot().unwrap();
        ui.set_slices(slot, slices::grid(8));
        ui.roll_toggle(5, 2);
        let trig = ui.trig(0, 2);
        assert!(trig.on && trig.locks[Param::Slic as usize] == 5);
        // Otra vez en el mismo lugar lo quita; en otra fila lo mueve.
        ui.roll_toggle(3, 2);
        assert_eq!(ui.trig(0, 2).locks[Param::Slic as usize], 3);
        ui.roll_toggle(3, 2);
        assert!(!ui.trig(0, 2).on);
        // MIDI: las filas son notas.
        ui.select_track(TRACKS);
        ui.roll_toggle(72, 0);
        assert_eq!(ui.trig(TRACKS, 0).locks[Param::Note as usize], 72);
        let base = ui.part().tracks[TRACKS].params[Param::Note as usize];
        ui.roll_toggle(base, 4);
        assert!(ui.trig(TRACKS, 4).on && !ui.trig(TRACKS, 4).has_locks(), "la nota de la pista no necesita lock");
    }

    #[test]
    fn command_click_on_the_roll_plays_the_row_and_leaves_the_trigs_alone() {
        let mut ui = ui();
        ui.select_track(TRACKS);
        ui.roll_toggle(72, 0);
        let area = Rect { x: 100, y: 100, w: 640, h: 1280 };
        ui.gui.roll = RollGeo { area, cell: 10.0, row_h: 10, first_step: 0, top: 0 };
        ui.gui.hits = vec![(area, Hit::Roll)];
        // Filas de arriba hacia abajo desde 127: la tercera es la nota 125.
        let at = |ui: &mut TeletrackUi, x, y, kind| ui.gui_mouse(MouseEvent { x, y, kind, command: true, shift: false, alt: false });
        at(&mut ui, 135, 125, MouseKind::Down);
        assert_eq!(ui.gui.drag, Some(Drag::Listen(125)));
        assert!(!ui.trig(TRACKS, 3).on, "escuchar no pone un trig");
        // Arrastrar a otra fila la toca; soltar corta.
        at(&mut ui, 135, 145, MouseKind::Move);
        assert_eq!(ui.gui.drag, Some(Drag::Listen(123)));
        at(&mut ui, 135, 145, MouseKind::Up);
        assert_eq!(ui.gui.drag, None);
        // Sobre una nota puesta tampoco la quita.
        at(&mut ui, 105, 100 + (127 - 72) * 10 + 5, MouseKind::Down);
        at(&mut ui, 105, 100 + (127 - 72) * 10 + 5, MouseKind::Up);
        assert!(ui.trig(TRACKS, 0).on);
    }

    #[test]
    fn select_mode_on_the_roll_moves_and_deletes_many_notes_at_once() {
        let mut ui = ui();
        ui.select_track(TRACKS);
        (ui.gui.tab, ui.gui.area) = (Tab::Roll, Area::Seq);
        let vel = Param::Vel as usize;
        let id = ui.pattern_index();
        for (note, step) in [(120, 2), (118, 4), (110, 6), (119, 9)] {
            ui.roll_toggle(note, step);
        }
        ui.pat_mut(id).tracks[TRACKS].trigs[4].locks[vel] = 33;
        let area = Rect { x: 100, y: 100, w: 640, h: 1280 };
        ui.gui.roll = RollGeo { area, cell: 10.0, row_h: 10, first_step: 0, top: 0 };
        ui.gui.hits = vec![(area, Hit::Roll)];
        // El medio de la celda de una nota y un paso.
        let at = |ui: &mut TeletrackUi, note: i32, step: i32, kind, shift| ui.gui_mouse(MouseEvent { x: 105 + step * 10, y: 105 + (127 - note) * 10, kind, command: false, shift, alt: false });
        let notes = |ui: &TeletrackUi| (0..STEPS).filter(|&s| ui.trig(TRACKS, s).on).map(|s| (ui.roll_value(Param::Note, s), s)).collect::<Vec<_>>();
        key(&mut ui, KeyCode::Char('e'));
        assert!(ui.gui.roll_select);
        // El recuadro elige las que toca, y no pone ni saca nada.
        at(&mut ui, 122, 1, MouseKind::Down, false);
        at(&mut ui, 117, 5, MouseKind::Move, false);
        at(&mut ui, 117, 5, MouseKind::Up, false);
        assert_eq!((ui.roll_selected(), notes(&ui).len()), (vec![2, 4], 4));
        // Shift suma y saca.
        at(&mut ui, 110, 6, MouseKind::Down, true);
        at(&mut ui, 110, 6, MouseKind::Up, true);
        assert_eq!(ui.roll_selected(), [2, 4, 6]);
        at(&mut ui, 110, 6, MouseKind::Down, true);
        at(&mut ui, 110, 6, MouseKind::Up, true);
        // Se mueven juntas, con sus p-locks; nada cambia hasta soltar. La que
        // cae en un paso ocupado (el 6) reemplaza a la que estaba.
        at(&mut ui, 120, 2, MouseKind::Down, false);
        at(&mut ui, 117, 4, MouseKind::Move, false);
        assert_eq!(notes(&ui), [(120, 2), (118, 4), (110, 6), (119, 9)]);
        at(&mut ui, 117, 4, MouseKind::Up, false);
        assert_eq!(notes(&ui), [(117, 4), (115, 6), (119, 9)]);
        assert_eq!((ui.trig(TRACKS, 6).locks[vel], ui.roll_selected()), (33, vec![4, 6]));
        // En los bordes el grupo frena entero (16 pasos, nota más alta 127).
        at(&mut ui, 117, 4, MouseKind::Down, false);
        at(&mut ui, 127, 40, MouseKind::Move, false);
        at(&mut ui, 127, 40, MouseKind::Up, false);
        assert_eq!(notes(&ui), [(119, 9), (127, 13), (125, 15)]);
        // Esc suelta lo elegido (o el arrastre); borrar saca todas las elegidas.
        at(&mut ui, 127, 13, MouseKind::Down, false);
        at(&mut ui, 120, 10, MouseKind::Move, false);
        key(&mut ui, KeyCode::Esc);
        at(&mut ui, 120, 10, MouseKind::Up, false);
        assert_eq!((notes(&ui).len(), ui.roll_selected().len()), (3, 2));
        key(&mut ui, KeyCode::Backspace);
        assert_eq!(notes(&ui), [(119, 9)]);
        // De vuelta en DRAW, un clic pone y saca.
        key(&mut ui, KeyCode::Char('e'));
        at(&mut ui, 119, 9, MouseKind::Down, false);
        at(&mut ui, 119, 9, MouseKind::Up, false);
        assert!(notes(&ui).is_empty());
    }

    #[test]
    fn the_roll_lights_the_row_of_the_note_being_played_live() {
        let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        rt.prepare(48_000.0, 256);
        ui.gui.active = true;
        ui.select_track(TRACKS);
        ui.set_inputs(TRACKS, crate::MIDI_IN_ALL, 0);
        (ui.gui.tab, ui.gui.area) = (Tab::Roll, Area::Seq);
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let host = HostView { playing: false, tempo: 120.0, beat: 0.0 };
        // El fondo de la fila de una nota, en un paso vacío.
        let frame = |ui: &mut TeletrackUi, c: &mut tele_gfx::Canvas, note: usize| {
            ui.draw_gui(c, 0, &host);
            let g = ui.gui.roll;
            let y = g.area.y + (127 - note - g.top) as i32 * g.row_h + 3;
            c.px[y as usize * c.w + (g.area.x + 6) as usize]
        };
        let mut play = |msg| {
            let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
            let t = tele_core::Transport { sample_rate: 48_000.0, tempo: 120.0, playing: false, beat: 0.0, beats_per_frame: 0.0 };
            let mut out = tele_core::MidiBuffer::default();
            rt.process(&mut tele_core::ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[tele_core::MidiEvent { frame: 0, msg }], midi_out: &mut out });
        };
        let quiet = frame(&mut ui, &mut c, 62);
        play(tele_core::MidiMsg::note_on(0, 62, 100));
        assert_ne!(frame(&mut ui, &mut c, 62), quiet, "suena: su fila se enciende");
        if let Some(path) = std::env::var_os("TELE_LIVE_PNG") {
            c.save_png(std::path::Path::new(&path)).unwrap();
        }
        play(tele_core::MidiMsg::note_off(0, 62));
        std::thread::sleep(FLASH + Duration::from_millis(20));
        assert_eq!(frame(&mut ui, &mut c, 62), quiet, "al soltarla se apaga");
    }

    #[test]
    fn rotate_turns_the_trigs_around_inside_the_length_of_the_track() {
        let mut ui = ui();
        ui.select_track(TRACKS);
        ui.gui.area = Area::Seq;
        let id = ui.pattern_index();
        ui.roll_toggle(72, 15);
        ui.roll_toggle(65, 3);
        ui.set_trig(TRACKS, 20, true);
        ui.set_trig(0, 5, true);
        ui.pat_mut(id).tracks[TRACKS].trigs[15].locks[Param::Vel as usize] = 9;
        let on = |ui: &TeletrackUi, t: usize| (0..STEPS).filter(|&s| ui.trig(t, s).on).collect::<Vec<_>>();
        ui.press(Button::RotRight);
        // El 16 entra por el 1, con sus p-locks; lo de más allá del largo y las otras pistas no se tocan.
        assert_eq!((on(&ui, TRACKS), on(&ui, 0)), (vec![0, 4, 20], vec![5]));
        assert_eq!((ui.trig(TRACKS, 0).locks[Param::Note as usize], ui.trig(TRACKS, 0).locks[Param::Vel as usize]), (72, 9));
        let arrow = |ui: &mut TeletrackUi, code| tele_ui::MachineUi::key(ui, KeyEvent::new(code, KeyModifiers::ALT | KeyModifiers::SHIFT));
        arrow(&mut ui, KeyCode::Left);
        arrow(&mut ui, KeyCode::Left);
        assert_eq!(on(&ui, TRACKS), [2, 14, 20]);
        arrow(&mut ui, KeyCode::Right);
        assert_eq!((on(&ui, TRACKS), ui.pat().track_len(TRACKS)), (vec![3, 15, 20], 16));
        // Los botones están en STEP y en ROLL.
        let host = HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let mut c = tele_gfx::Canvas::new(1200, 800);
        for tab in [Tab::Step, Tab::Roll] {
            ui.gui.tab = tab;
            ui.gui.roll_select = true;
            ui.roll_choose(vec![3, 15]);
            ui.draw_gui(&mut c, 0, &host);
            assert!([Button::RotLeft, Button::RotRight].iter().all(|b| ui.gui.hits.iter().any(|(_, h)| *h == Hit::Button(*b))));
        }
        if let Some(path) = std::env::var_os("TELE_ROLL_PNG") {
            c.save_png(std::path::Path::new(&path)).unwrap();
        }
    }
}

#[cfg(test)]
mod progress_tests {
    use super::*;

    #[test]
    fn the_progress_bar_spans_the_window_green_then_red_and_blinking_past_75_percent() {
        let (_rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        ui.gui.active = true;
        let mut c = tele_gfx::Canvas::new(1200, 800);
        let y = 800 - 20 - PROGRESS_H;
        let at = |c: &tele_gfx::Canvas, x: usize| c.px[y as usize * c.w + x];
        let draw = |ui: &mut TeletrackUi, c: &mut tele_gfx::Canvas, progress: Option<f32>, beat: f64| {
            ui.shared.pattern_at.store(progress.map_or(crate::NOT_PLAYING, f32::to_bits), Ordering::Relaxed);
            ui.draw_gui(c, 0, &HostView { playing: progress.is_some(), tempo: 120.0, beat });
        };
        draw(&mut ui, &mut c, None, 0.0);
        assert_ne!(at(&c, 10), col::meter()[0].0, "detenido no hay barra");
        draw(&mut ui, &mut c, Some(0.5), 0.0);
        assert_eq!((at(&c, 10), at(&c, 590)), (col::meter()[0].0, col::meter()[0].0), "verde hasta la mitad");
        assert_ne!(at(&c, 610), col::meter()[0].0);
        if let Ok(dir) = std::env::var("PROGRESS_PNG") {
            c.save_png(&std::path::Path::new(&dir).join("green.png")).unwrap();
        }
        draw(&mut ui, &mut c, Some(0.8), 0.1);
        assert_eq!((at(&c, 10), at(&c, 950)), (col::red(), col::red()), "roja pasado el 75 %");
        if let Ok(dir) = std::env::var("PROGRESS_PNG") {
            c.save_png(&std::path::Path::new(&dir).join("red.png")).unwrap();
        }
        draw(&mut ui, &mut c, Some(0.8), 0.3);
        assert_ne!(at(&c, 10), col::red(), "y parpadea: medio tiempo apagada");
    }
}

#[cfg(test)]
mod one_shot_tests {
    use super::*;
    use tele_core::{MidiBuffer, ProcessContext, Transport};

    #[test]
    fn the_sixteen_patterns_of_the_title_bar_pick_one_and_a_double_click_on_the_current_retrigs() {
        let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        rt.prepare(48_000.0, 256);
        ui.gui.active = true;
        let mut c = tele_gfx::Canvas::new(1456, 900);
        let host = tele_ui::HostView { playing: false, tempo: 120.0, beat: 0.0 };
        let run = |rt: &mut Box<dyn tele_core::Machine>| {
            let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: false, beat: 0.0, beats_per_frame: 0.0 };
            let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
            let mut midi = MidiBuffer::default();
            rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
        };
        let zone = |ui: &TeletrackUi, n: usize| ui.gui.hits.iter().rev().find(|(_, h)| *h == Hit::TitlePattern(n)).map(|(z, _)| *z).expect("el botón");
        let click = |ui: &mut TeletrackUi, z: Rect| {
            ui.gui_mouse(MouseEvent { x: z.cx(), y: z.y + z.h / 2, kind: MouseKind::Down, command: false, shift: false, alt: false });
            ui.gui_mouse(MouseEvent { x: z.cx(), y: z.y + z.h / 2, kind: MouseKind::Up, command: false, shift: false, alt: false });
        };
        ui.draw_gui(&mut c, 0, &host);
        // Los 16, en fila, entre el >> y la llave del teclado; ya no hay RETRIG.
        let next = ui.gui.hits.iter().find(|(_, h)| *h == Hit::Button(Button::Next)).unwrap().0;
        let keys = ui.gui.hits.iter().find(|(_, h)| *h == Hit::Button(Button::Keys)).unwrap().0;
        assert!(next.x + next.w < zone(&ui, 0).x && zone(&ui, 15).x + zone(&ui, 15).w < keys.x);
        assert!((1..PATTERNS).all(|n| zone(&ui, n).x >= zone(&ui, n - 1).x + zone(&ui, n - 1).w));
        assert!(!ui.gui.hits.iter().any(|(_, h)| *h == Hit::Button(Button::Retrig)));
        // Un clic en el 3 lo elige.
        let z = zone(&ui, 2);
        click(&mut ui, z);
        run(&mut rt);
        assert_eq!(ui.pattern_index(), 2);
        assert!(ui.gui.pressed.is_none(), "un clic solo no es RETRIG");
        // Uno sobre el actual no hace nada; el segundo, RETRIG.
        ui.gui.title_click = None;
        ui.draw_gui(&mut c, 0, &host);
        let z = zone(&ui, 2);
        click(&mut ui, z);
        assert!(ui.gui.pressed.is_none());
        let z = zone(&ui, 2);
        click(&mut ui, z);
        assert!(matches!(ui.gui.pressed, Some((Button::Retrig, _))), "doble clic en el actual");
        assert_eq!(ui.pattern_index(), 2);
        // En una ventana angosta no entran: no se dibujan.
        let mut small = tele_gfx::Canvas::new(1000, 700);
        ui.draw_gui(&mut small, 0, &host);
        assert!(!ui.gui.hits.iter().any(|(_, h)| matches!(h, Hit::TitlePattern(_))));
    }

    #[test]
    fn one_shot_buttons_light_up_when_pressed_and_retrig_says_it_is_waiting() {
        let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        rt.prepare(48_000.0, 256);
        ui.gui.active = true;
        let mut beat = 0.0;
        let mut run = |blocks: usize| {
            for _ in 0..blocks {
                let bpf = 120.0 / 60.0 / 48_000.0;
                let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: true, beat, beats_per_frame: bpf };
                let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
                let mut midi = MidiBuffer::default();
                rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
                beat += bpf * 256.0;
            }
        };
        run(4);
        // RETRIG QUANT 16 pasos: apretado, se enciende y queda esperando.
        let q = QUANT_STEPS.iter().position(|&n| n == 16).unwrap() as u8 + 2;
        ui.set_retrig_quant(0, q);
        ui.press(Button::Retrig);
        assert!(ui.one_shot_lit(Button::Retrig), "recién apretado, encendido");
        run(4);
        assert!(ui.retrig_pending(), "esperando la marca");
        // Pasado el destello, titila: encendido la mitad del tiempo.
        ui.gui.pressed = None;
        let lit: Vec<bool> = (0..6).map(|_| {
            std::thread::sleep(Duration::from_millis(70));
            ui.one_shot_lit(Button::Retrig)
        }).collect();
        assert!(lit.contains(&true) && lit.contains(&false), "{lit:?}");
        // En la marca (un compás: 16 pasos = 2 s a 120) vuelve a empezar y deja de esperar.
        run(48_000 * 2 / 256 + 2);
        assert!(!ui.retrig_pending());
        assert!(!ui.one_shot_lit(Button::Retrig));
        // { } encienden el botón de su lado.
        tests::key(&mut ui, KeyCode::Char('}'));
        assert!(ui.one_shot_lit(Button::Next) && !ui.one_shot_lit(Button::Prev));
    }
}

#[cfg(test)]
mod tile_slice_tests {
    use super::*;
    use tele_core::{MidiBuffer, ProcessContext, Transport};

    #[test]
    fn an_effect_switched_off_lets_the_sound_go_past_and_keeps_no_tail() {
        let mut reg = teleplug::Registry::default();
        tele_fx::register(&mut reg);
        let (mut rt, mut ui) = crate::new(Arc::new(reg));
        tele_ui::MachineUi::audio_ready(&mut ui, 48_000.0, 256);
        rt.prepare(48_000.0, 256);
        ui.gui.active = true;
        // Un sample que suena: 0,1 s de onda cuadrada.
        let file = tests::wav("fx-switch.wav", 4_800);
        let mut bytes = std::fs::read(&file).unwrap();
        for (i, frame) in bytes[44..].as_chunks_mut::<2>().0.iter_mut().enumerate() {
            *frame = (if i / 50 % 2 == 0 { 8_000i16 } else { -8_000 }).to_le_bytes();
        }
        std::fs::write(&file, bytes).unwrap();
        ui.gui_drop(&file);
        let reverb = ui.catalog.find("tele.reverb").unwrap();
        ui.ensure_fx(ui.part_index());
        let slot = ui.add_fx(reverb).expect("hay lugar en la cadena");
        ui.set_param(0, Param::fx(slot, 0), 127);
        ui.set_param(0, Param::fx(slot, 2), 127);
        // Lo que se oye en `blocks` bloques (el pico).
        let mut run = |blocks: usize| {
            let mut peak = 0.0f32;
            for _ in 0..blocks {
                let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: false, beat: 0.0, beats_per_frame: 0.0 };
                let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
                let mut midi = MidiBuffer::default();
                rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
                peak = l.iter().chain(r.iter()).fold(peak, |p, x| p.max(x.abs()));
            }
            peak
        };
        // Prendido: el sample dura 0,1 s y la cola de la reverb sigue después.
        ui.fire_slice(0, 0);
        run(40);
        assert!(run(4) > 1e-5, "la reverb deja cola");
        // Apagado en plena cola: se corta en el acto.
        ui.set_fx_off(slot, true);
        run(1);
        assert_eq!(run(4), 0.0, "apagada no suena");
        // Apagado, el sample suena y no deja cola.
        ui.fire_slice(0, 0);
        assert!(run(10) > 1e-4, "el sample pasa de largo");
        run(30);
        assert_eq!(run(4), 0.0, "sin reverb no hay cola");
        // Al prenderlo no vuelve la cola de antes.
        ui.set_fx_off(slot, false);
        assert_eq!(run(4), 0.0, "vuelve vacío");
        ui.fire_slice(0, 0);
        run(40);
        assert!(run(4) > 1e-5, "y anda como antes");
    }

    #[test]
    fn the_trigger_buttons_of_a_surface_fire_the_slices_of_the_track_eight_at_a_time() {
        use tele_ui::{MachineUi, PadLight};
        let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        tele_ui::MachineUi::audio_ready(&mut ui, 48_000.0, 256);
        rt.prepare(48_000.0, 256);
        ui.gui.active = true;
        // Sin sample no hay nada que disparar.
        assert!(ui.surface_triggers(8).iter().all(|l| *l == PadLight::Off));
        let file = tests::wav("surface-slices.wav", 48_000);
        ui.gui_drop(&file);
        let slot = ui.slot().unwrap();
        // Sin slices, el primer botón es el sample entero.
        assert_eq!(ui.surface_triggers(8)[..2], [PadLight::On, PadLight::Off]);
        ui.set_slices(slot, slices::grid(12));
        assert!(ui.surface_triggers(8).iter().all(|l| *l == PadLight::On));
        let mut run = |blocks: usize| {
            for _ in 0..blocks {
                let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: false, beat: 0.0, beats_per_frame: 0.0 };
                let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
                let mut midi = MidiBuffer::default();
                rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
            }
        };
        ui.surface_trigger(2, 8);
        run(2);
        assert_eq!(ui.shared.playing_slice[0].load(Ordering::Relaxed), 3);
        assert_eq!(ui.surface_triggers(8)[1..4], [PadLight::On, PadLight::Playing, PadLight::On]);
        // La flecha pasa a los ocho siguientes: quedan cuatro.
        ui.surface_scroll(1, 0, 8, 5);
        assert_eq!(ui.surface_triggers(8)[3..5], [PadLight::On, PadLight::Off]);
        ui.surface_trigger(1, 8);
        run(2);
        assert_eq!(ui.shared.playing_slice[0].load(Ordering::Relaxed), 10);
        ui.surface_trigger(6, 8);
        run(2);
        assert_eq!(ui.shared.playing_slice[0].load(Ordering::Relaxed), 10, "ahí no hay slice");
        // No hay más páginas; y de vuelta a la primera.
        ui.surface_scroll(1, 0, 8, 5);
        assert_eq!(ui.gui.surface_slices, 1);
        ui.surface_stop();
        run(2);
        assert!(ui.playing_at(0).is_none());
        ui.surface_scroll(-1, 0, 8, 5);
        assert_eq!(ui.gui.surface_slices, 0);
    }

    #[test]
    fn a_surface_mixes_the_sixteen_tracks_without_choosing_them() {
        use tele_ui::MachineUi;
        let (_, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        ui.set_surface_level(5, 40);
        ui.set_surface_level(TRACKS + 1, 90);
        let levels = ui.surface_levels();
        assert_eq!((levels.len(), levels[5], levels[TRACKS + 1], ui.track), (ALL_TRACKS, 40, 90, 0));
        let tracks = &ui.part().tracks;
        assert_eq!((tracks[5].params[Param::Vol as usize], tracks[TRACKS + 1].params[Param::Vel as usize]), (40, 90));
    }

    #[test]
    fn the_pads_can_mute_the_sixteen_tracks() {
        use tele_ui::{MachineUi, PadLight};
        let (_rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        ui.surface_next_mode();
        ui.surface_next_mutes();
        assert_eq!((ui.surface_mode_on(), ui.surface_mutes_on()), (false, true));
        // Las ocho de audio arriba y las ocho MIDI debajo; el resto, nada.
        ui.surface_steps_pad(2, 0, 8, 5);
        ui.surface_steps_pad(1, 1, 8, 5);
        ui.surface_steps_pad(0, 2, 8, 5);
        let pads = ui.surface_steps(8, 5);
        assert_eq!((0..ALL_TRACKS).filter(|&t| ui.mutes[t]).collect::<Vec<_>>(), [2, 9]);
        assert_eq!([0, 2, 8, 9, 16].map(|i| (pads[i].color, pads[i].light)), [(7, PadLight::On), (1, PadLight::Dim), (8, PadLight::On), (1, PadLight::Dim), (0, PadLight::Off)]);
        ui.surface_steps_pad(2, 0, 8, 5);
        assert!(!ui.mutes[2]);
        // El mismo botón vuelve a lo que era; el otro lleva a los slices.
        ui.surface_next_mutes();
        assert!(ui.surface_mode_on());
        ui.surface_next_mode();
        ui.surface_next_mutes();
        ui.surface_next_mode();
        assert_eq!((ui.surface_mode_on(), ui.surface_mutes_on()), (true, false));
    }

    #[test]
    fn the_pads_can_fire_the_slices_and_go_from_track_to_track() {
        use tele_ui::{MachineUi, PadLight};
        let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        tele_ui::MachineUi::audio_ready(&mut ui, 48_000.0, 256);
        rt.prepare(48_000.0, 256);
        ui.gui.active = true;
        ui.gui_drop(&tests::wav("surface-slice-pads.wav", 48_000));
        let slot = ui.slot().unwrap();
        ui.set_slices(slot, slices::grid(40));
        assert!(!ui.surface_mode_on());
        ui.surface_next_mode();
        let pads = ui.surface_steps(8, 5);
        assert!(ui.surface_mode_on() && pads.len() == 40 && pads[..32].iter().all(|p| (p.color, p.light) == (7, PadLight::On)));
        assert_eq!((pads[32].light, pads[33].light), (PadLight::On, PadLight::Off));
        let mut run = || {
            for _ in 0..2 {
                let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: false, beat: 0.0, beats_per_frame: 0.0 };
                let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
                rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut MidiBuffer::default() });
            }
        };
        // Segunda fila, tercer pad: el slice 11. No toca la secuencia.
        let before = ui.trig(0, 10).on;
        ui.surface_steps_pad(2, 1, 8, 5);
        run();
        assert_eq!((ui.shared.playing_slice[0].load(Ordering::Relaxed), ui.trig(0, 10).on), (11, before));
        assert_eq!(ui.surface_steps(8, 5)[10].color, 4, "el que suena, en verde");
        // Más abajo, los ocho que faltan.
        ui.surface_steps_scroll(0, 1, 8, 5);
        ui.surface_steps_scroll(0, 1, 8, 5);
        assert_eq!(ui.surface_steps(8, 5).iter().take(32).filter(|p| p.light == PadLight::On).count(), 8);
        ui.surface_steps_pad(7, 0, 8, 5);
        run();
        assert_eq!(ui.shared.playing_slice[0].load(Ordering::Relaxed), 40);
        // La última fila elige la pista; en una sin sample no hay qué disparar.
        ui.surface_steps_pad(3, 4, 8, 5);
        assert_eq!(ui.track, 3);
        assert!(ui.surface_steps(8, 5)[..32].iter().all(|p| p.light == PadLight::Off));
        ui.surface_steps_pad(0, 0, 8, 5);
        ui.surface_next_mode();
        ui.surface_steps_pad(0, 0, 8, 5);
        assert!(ui.trig(3, 0).on, "y de vuelta, la secuencia");
    }

    #[test]
    fn with_a_side_pressed_the_trigger_buttons_pick_its_scene() {
        use tele_ui::{MachineUi, PadLight};
        let (_, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        assert_eq!(ui.surface_side(), None);
        ui.surface_next_side();
        assert_eq!((ui.surface_side(), ui.surface_triggers(8)[0]), (Some(false), PadLight::Playing));
        ui.surface_trigger(4, 8);
        assert_eq!((ui.scene_index(false), ui.scene_index(true), ui.surface_triggers(8)[4]), (4, 1, PadLight::Playing));
        // B, y la flecha: las scenes 9-16, sin correr los patterns.
        ui.surface_next_side();
        ui.surface_scroll(1, 0, 8, 5);
        ui.surface_trigger(3, 8);
        assert_eq!((ui.scene_index(false), ui.scene_index(true), ui.gui.surface_at), (4, 11, (0, 0)));
        ui.surface_scroll(1, 0, 8, 5);
        assert_eq!(ui.surface_triggers(8)[3], PadLight::Playing, "no hay más páginas");
        ui.surface_steps_scroll(-1, 0, 8, 5);
        ui.surface_trigger(0, 8);
        assert_eq!(ui.scene_index(true), 0);
        // Ninguno: vuelven los slices.
        ui.surface_next_side();
        assert_eq!((ui.surface_side(), ui.surface_triggers(8)[0]), (None, PadLight::Off));
    }

    #[test]
    fn with_the_detail_open_the_pads_show_and_edit_the_steps_of_the_chosen_track() {
        use tele_ui::{MachineUi, PadLight, SurfacePad};
        let (_, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        let id = ui.pattern_index();
        ui.pat_mut(id).per_track = false;
        ui.pat_mut(id).length = 128;
        ui.select_track(0);
        ui.set_lock(0, 1, Param::Vol, 5);
        let on = |color| SurfacePad { color, light: PadLight::On };
        ui.surface_steps_pad(0, 0, 8, 5);
        let pads = ui.surface_steps(8, 5);
        assert!(ui.trig(0, 0).on);
        assert_eq!((pads[0], pads[1], pads[2]), (on(7), on(2), SurfacePad::default()));
        // El mismo pad lo apaga; el que sólo tenía locks se enciende y los conserva.
        ui.surface_steps_pad(0, 0, 8, 5);
        ui.surface_steps_pad(1, 0, 8, 5);
        assert!(!ui.trig(0, 0).on && ui.trig(0, 1).on && ui.trig(0, 1).has_locks());
        // Otra pista, y de MIDI: su propia secuencia y su color.
        ui.select_track(TRACKS);
        assert_eq!(ui.surface_steps(8, 5)[1], SurfacePad::default());
        ui.surface_steps_pad(3, 1, 8, 5);
        assert!(ui.trig(TRACKS, 11).on);
        assert_eq!(ui.surface_steps(8, 5)[11], on(8));
        // La última fila y las flechas eligen el tramo, y la pantalla va con ellas.
        ui.surface_steps_pad(3, 4, 8, 5);
        ui.surface_steps_pad(0, 0, 8, 5);
        assert!(ui.trig(TRACKS, 96).on && ui.gui.page == 1);
        ui.surface_steps_scroll(0, -1, 8, 5);
        ui.surface_steps_pad(0, 0, 8, 5);
        assert!(ui.trig(TRACKS, 64).on);
        // Siguiendo lo que suena, el tramo es el que suena, con su paso marcado.
        ui.host_playing = true;
        ui.gui.follow = true;
        ui.shared.pos[TRACKS].store(34, Ordering::Relaxed);
        assert_eq!(ui.surface_steps(8, 5)[2], on(4));
        ui.surface_steps_pad(7, 3, 8, 5);
        assert!(ui.trig(TRACKS, 63).on && ui.gui.follow);
    }

    #[test]
    fn clicking_the_slice_that_sounds_stops_it_and_another_one_takes_over() {
        let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        tele_ui::MachineUi::audio_ready(&mut ui, 48_000.0, 256);
        rt.prepare(48_000.0, 256);
        ui.gui.active = true;
        let file = tests::wav("click-stop.wav", 48_000);
        ui.gui_drop(&file);
        let slot = ui.slot().unwrap();
        ui.set_slices(slot, slices::grid(4));
        ui.gui.wave_rect = Rect { x: 0, y: 0, w: 1000, h: 50 };
        ui.gui.hits = vec![(ui.gui.wave_rect, Hit::Wave)];
        let mut run = |blocks: usize| {
            for _ in 0..blocks {
                let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: false, beat: 0.0, beats_per_frame: 0.0 };
                let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
                let mut midi = MidiBuffer::default();
                rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
            }
        };
        let click = |ui: &mut TeletrackUi, x| {
            ui.gui_mouse(MouseEvent { x, y: 10, kind: MouseKind::Down, command: false, shift: false, alt: false });
            ui.gui_mouse(MouseEvent { x, y: 10, kind: MouseKind::Up, command: false, shift: false, alt: false });
        };
        click(&mut ui, 100);
        run(2);
        assert_eq!((ui.playing_at(0).is_some(), ui.shown_slice(0)), (true, 1));
        // Otro slice: sigue sonando, ahora ése.
        click(&mut ui, 600);
        run(2);
        assert_eq!((ui.playing_at(0).is_some(), ui.shown_slice(0)), (true, 3));
        // El mismo que suena: se corta.
        click(&mut ui, 600);
        run(8);
        assert!(ui.playing_at(0).is_none(), "el clic sobre el que suena lo detiene");
        // Y otro clic lo vuelve a tocar.
        click(&mut ui, 600);
        run(2);
        assert_eq!((ui.playing_at(0).is_some(), ui.shown_slice(0)), (true, 3));
        // Con LEN de varios slices, cuenta por dónde va la voz: disparado el 1
        // y ya en el 2, un clic en el 1 lo vuelve a empezar y uno en el 2 lo corta.
        click(&mut ui, 600);
        run(8);
        ui.set_absolute(Param::Len, LEN_ONE + 3);
        click(&mut ui, 100);
        run(60);
        let at = ui.playing_at(0).unwrap();
        assert!((0.25..0.5).contains(&at), "ya va por el slice 2: {at}");
        click(&mut ui, 100);
        run(2);
        assert!(ui.playing_at(0).is_some_and(|at| at < 0.25), "el 1 empieza de nuevo");
        run(60);
        click(&mut ui, 300);
        run(8);
        assert!(ui.playing_at(0).is_none(), "el clic donde va la voz la detiene");
    }

    #[test]
    fn option_click_on_a_step_fires_it_with_its_locks_and_leaves_it_as_it_was() {
        let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        tele_ui::MachineUi::audio_ready(&mut ui, 48_000.0, 256);
        rt.prepare(48_000.0, 256);
        ui.gui.active = true;
        let file = tests::wav("alt-step.wav", 48_000);
        ui.gui_drop(&file);
        let slot = ui.slot().unwrap();
        ui.set_slices(slot, slices::grid(8));
        // Corre unos bloques y devuelve el MIDI que salió.
        let mut run = |blocks: usize| {
            let mut out = Vec::new();
            for _ in 0..blocks {
                let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: false, beat: 0.0, beats_per_frame: 0.0 };
                let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
                let mut midi = MidiBuffer::default();
                rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
                out.extend(midi.as_slice().iter().map(|e| e.msg));
            }
            out
        };
        let mouse = |ui: &mut TeletrackUi, hit: Hit, kind| {
            ui.gui.hits = vec![(Rect { x: 0, y: 0, w: 10, h: 10 }, hit)];
            ui.gui_mouse(MouseEvent { x: 1, y: 1, kind, command: false, shift: false, alt: true });
        };
        // Un paso de audio con su slice: suena ése, y el trig no cambia.
        ui.set_trig(0, 4, true);
        ui.set_lock(0, 4, Param::Slic, 6);
        let before = ui.trig(0, 4);
        mouse(&mut ui, Hit::Step(0, 4), MouseKind::Down);
        mouse(&mut ui, Hit::Step(0, 4), MouseKind::Up);
        run(2);
        assert_eq!((ui.playing_at(0).is_some(), ui.shown_slice(0)), (true, 6));
        assert!(ui.trig(0, 4) == before && ui.gui.step == 4);
        // Un paso MIDI con su nota: suena mientras está apretado.
        ui.set_trig(TRACKS, 2, true);
        ui.set_lock(TRACKS, 2, Param::Note, 67);
        mouse(&mut ui, Hit::Step(TRACKS, 2), MouseKind::Down);
        let on = run(2);
        assert!(on.iter().any(|m| m.is_note_on() && m.bytes()[1] == 67), "{on:?}");
        mouse(&mut ui, Hit::Step(TRACKS, 2), MouseKind::Up);
        let off = run(2);
        assert!(off.iter().any(|m| !m.is_note_on() && matches!(m.kind(), 0x80 | 0x90) && m.bytes()[1] == 67), "{off:?}");
        assert!(ui.trig(TRACKS, 2).on);
    }

    #[test]
    fn the_tile_shows_the_slice_that_is_playing() {
        let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        tele_ui::MachineUi::audio_ready(&mut ui, 48_000.0, 256);
        rt.prepare(48_000.0, 256);
        ui.gui.active = true;
        let file = tests::wav("tile-slice.wav", 48_000);
        ui.gui_drop(&file);
        let slot = ui.slot().unwrap();
        ui.set_slices(slot, slices::grid(8));
        let mut run = |blocks: usize| {
            for _ in 0..blocks {
                let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: false, beat: 0.0, beats_per_frame: 0.0 };
                let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
                let mut midi = MidiBuffer::default();
                rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
            }
        };
        run(2);
        assert_eq!(ui.shown_slice(0), 0, "sin sonar: el SLIC de la pista");
        tests::key(&mut ui, KeyCode::Char('3'));
        run(2);
        assert_eq!(ui.shown_slice(0), 3, "el que suena");
        tests::key(&mut ui, KeyCode::Char('6'));
        run(2);
        assert_eq!(ui.shown_slice(0), 6);
    }
}

#[cfg(test)]
mod xfade_wheel_tests {
    use super::*;

    #[test]
    fn the_crossfader_wheel_goes_one_by_one_slowly_and_speeds_up_when_spun_fast() {
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        let mut w = XfadeWheel::default();
        // Despacio (una vuelta cada 300 ms): siempre de a 1.
        for i in 0..5 {
            assert_eq!(w.step(1.0, false, at(i * 300)), 1);
        }
        // Rápido (una cada 20 ms): va acelerando hasta 6.
        let steps: Vec<i32> = (0..8).map(|i| w.step(1.0, false, at(2_000 + i * 20))).collect();
        assert_eq!(steps[0], 1, "la primera vuelta de una tanda es fina");
        assert!(steps.windows(2).all(|p| p[1] >= p[0]), "{steps:?}");
        assert_eq!(*steps.last().unwrap(), 6, "{steps:?}");
        // Al cambiar de sentido vuelve a ser fina.
        assert_eq!(w.step(-1.0, false, at(2_180)), -1);
        // Con ⌘, de a 8; varias vueltas juntas cuentan todas.
        assert_eq!(w.step(1.0, true, at(5_000)), 8);
        assert_eq!(w.step(3.0, false, at(9_000)), 3);
    }
}

#[cfg(test)]
mod piano_tests {
    use super::*;
    use tele_core::{MidiBuffer, ProcessContext, Transport};

    #[test]
    fn the_piano_lights_the_notes_the_sequencer_plays_even_the_short_ones() {
        let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        rt.prepare(48_000.0, 256);
        ui.track = TRACKS;
        ui.set_trig(TRACKS, 0, true);
        ui.set_param(TRACKS, Param::Note, 60);
        ui.set_param(TRACKS, Param::MLen, 1);
        let mut run = |playing: bool, blocks: usize| {
            let bpf = if playing { 120.0 / 60.0 / 48_000.0 } else { 0.0 };
            let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing, beat: 0.0, beats_per_frame: bpf };
            let (mut l, mut r) = (vec![0.0; 256], vec![0.0; 256]);
            let mut midi = MidiBuffer::default();
            for _ in 0..blocks {
                midi.clear();
                rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
            }
        };
        run(false, 2);
        assert!(!ui.sounding_keys().iter().any(|&k| k), "detenido no suena nada");
        // La nota del paso 1 (muy corta: termina antes de que se dibuje) se
        // ve igual, un rato, y después se apaga.
        run(true, 20);
        assert!(ui.sounding_keys()[60]);
        std::thread::sleep(FLASH + Duration::from_millis(20));
        assert!(!ui.sounding_keys()[60], "ya terminó");
    }
    #[test]
    fn number_keys_play_notes_on_a_midi_track_and_the_letters_below_are_the_sharps_in_keys_mode() {
        use ratatui::crossterm::event::KeyEventKind as K;
        let (mut rt, mut ui) = crate::new(Arc::new(teleplug::Registry::default()));
        rt.prepare(48_000.0, 256);
        ui.gui.active = true;
        ui.track = TRACKS;
        let mut run = || {
            let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: false, beat: 0.0, beats_per_frame: 0.0 };
            let (mut l, mut r, mut midi) = (vec![0.0; 256], vec![0.0; 256], MidiBuffer::default());
            rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &[], midi_out: &mut midi });
        };
        let press = |ui: &mut TeletrackUi, c: char, kind: K| {
            tele_ui::MachineUi::key(ui, KeyEvent::new_with_kind(KeyCode::Char(c), KeyModifiers::NONE, kind));
        };
        let sounding = |ui: &TeletrackUi| -> Vec<u8> {
            (0..128u8).filter(|&n| ui.shared.sounding[0][n as usize / 64].load(Ordering::Relaxed) >> (n % 64) & 1 != 0).collect()
        };
        let base = ui.part().tracks[TRACKS].params[Param::Note as usize];
        // 1 = C3; otra tecla encima suena ella; al soltarla vuelve la que sigue apretada; soltar todo corta.
        press(&mut ui, '1', K::Press);
        run();
        assert_eq!(sounding(&ui), vec![48]);
        press(&mut ui, '0', K::Press);
        press(&mut ui, '0', K::Repeat);
        run();
        assert_eq!(sounding(&ui), vec![64], "0 = E4; mantenida no vuelve a disparar");
        press(&mut ui, '0', K::Release);
        run();
        assert_eq!(sounding(&ui), vec![48]);
        press(&mut ui, '1', K::Release);
        run();
        assert!(sounding(&ui).is_empty());
        assert_eq!(ui.part().tracks[TRACKS].params[Param::Note as usize], base, "la nota de la pista no cambia");
        // Sin el modo teclado, q es el pattern anterior; con Bloq Mayús (o KEYS), C#3.
        assert_eq!(key_note('q', false), None);
        tele_ui::MachineUi::key(&mut ui, KeyEvent::new_with_kind(KeyCode::CapsLock, KeyModifiers::NONE, K::Press));
        assert!(ui.gui.keys_mode);
        // Con Bloq Mayús la letra llega en mayúscula.
        press(&mut ui, 'Q', K::Press);
        run();
        assert_eq!(sounding(&ui), vec![49]);
        press(&mut ui, 'q', K::Release);
        run();
        assert!(sounding(&ui).is_empty());
        let sharps: Vec<u8> = "qwrtyio".chars().map(|c| key_note(c, true).unwrap()).collect();
        assert_eq!(sharps, vec![1, 3, 6, 8, 10, 13, 15]);
        assert_eq!((key_note('e', true), key_note('u', true), key_note('p', true)), (None, None, None));
    }

    #[test]
    fn number_keys_fire_the_slices_of_an_audio_track_like_a_click() {
        let mut ui = tests::ui();
        let file = tests::wav("keys.wav", 44_100);
        ui.gui_drop(&file);
        let slot = ui.slot().unwrap();
        ui.set_slices(slot, slices::grid(4));
        tests::key(&mut ui, KeyCode::Char('3'));
        assert_eq!(ui.gui.slice, 2);
        assert_eq!(ui.track, 0, "ya no elige la pista");
        tests::key(&mut ui, KeyCode::Char('5'));
        assert_eq!(ui.gui.slice, 2, "no hay slice 5");
        assert!(ui.message.contains('5'), "{}", ui.message);
        // Con un paso tomado, queda como su p-lock, como el clic.
        ui.set_trig(0, 4, true);
        ui.move_cursor(4);
        ui.toggle_hold();
        tests::key(&mut ui, KeyCode::Char('2'));
        assert_eq!(ui.trig(0, 4).locks[Param::Slic as usize], 2);
        ui.toggle_hold();
    }

    #[test]
    fn left_and_right_change_track_in_every_area_and_with_option_move_inside_it() {
        let mut ui = tests::ui();
        let key = |ui: &mut TeletrackUi, code: KeyCode| tele_ui::MachineUi::key(ui, KeyEvent::new(code, KeyModifiers::NONE));
        let alt = |ui: &mut TeletrackUi, code: KeyCode| tele_ui::MachineUi::key(ui, KeyEvent::new(code, KeyModifiers::ALT));
        for area in [Area::Seq, Area::Wave, Area::Knobs] {
            ui.gui.area = area;
            ui.select_track(2);
            key(&mut ui, KeyCode::Right);
            assert_eq!(ui.track, 3, "{area:?}: → es la pista siguiente");
            key(&mut ui, KeyCode::Left);
            key(&mut ui, KeyCode::Left);
            assert_eq!(ui.track, 1, "{area:?}: ← la anterior");
        }
        // De la última de audio se pasa a la primera MIDI, y en los bordes se queda.
        ui.select_track(TRACKS - 1);
        key(&mut ui, KeyCode::Right);
        assert_eq!(ui.track, TRACKS);
        ui.select_track(ALL_TRACKS - 1);
        key(&mut ui, KeyCode::Right);
        assert_eq!(ui.track, ALL_TRACKS - 1);
        ui.select_track(0);
        key(&mut ui, KeyCode::Left);
        assert_eq!(ui.track, 0);
        // Con ⌥, en las perillas: la siguiente, sin cambiar de pista.
        ui.gui.area = Area::Knobs;
        let param = ui.param;
        alt(&mut ui, KeyCode::Right);
        assert_eq!((ui.track, ui.param), (0, param + 1));
    }

    #[test]
    fn keys_mode_follows_the_caps_lock_light_and_the_chip_still_toggles_it() {
        let mut ui = tests::ui();
        let caps = |ui: &mut TeletrackUi, kind: KeyEventKind| tele_ui::MachineUi::tile_key(ui, KeyEvent::new_with_kind(KeyCode::CapsLock, KeyModifiers::NONE, kind));
        caps(&mut ui, KeyEventKind::Press);
        assert!(ui.gui.keys_mode);
        if cfg!(target_os = "macos") {
            // La ventana avisa cuando cambia la luz: prendida, apagada.
            caps(&mut ui, KeyEventKind::Press);
            assert!(ui.gui.keys_mode, "otra vez prendida: sigue prendido");
            caps(&mut ui, KeyEventKind::Release);
            assert!(!ui.gui.keys_mode, "apagada: apagado");
        } else {
            caps(&mut ui, KeyEventKind::Release);
            assert!(ui.gui.keys_mode, "soltar la tecla no cambia nada");
            caps(&mut ui, KeyEventKind::Press);
            assert!(!ui.gui.keys_mode);
        }
        // La llave KEYS lo prende y lo apaga igual.
        ui.press(Button::Keys);
        assert!(ui.gui.keys_mode);
        ui.press(Button::Keys);
        assert!(!ui.gui.keys_mode);
    }

    #[test]
    fn with_the_tile_chosen_the_numbers_mute_and_the_keys_mode_and_braces_work_as_in_the_window() {
        let mut ui = tests::ui();
        let file = tests::wav("tile.wav", 44_100);
        ui.gui_drop(&file);
        let slot = ui.slot().unwrap();
        ui.set_slices(slot, slices::grid(16));
        let tile = |ui: &mut TeletrackUi, code: KeyCode| tele_ui::MachineUi::tile_key(ui, KeyEvent::new(code, KeyModifiers::NONE));
        // En la miniatura, 1…8 mutean las pistas (las que muestran sus botones).
        assert!(tile(&mut ui, KeyCode::Char('4')));
        assert!(ui.mutes[3] && ui.gui.slice == 0, "mutea la pista 4, no toca el slice");
        assert!(tile(&mut ui, KeyCode::Char('4')));
        assert!(!ui.mutes[3]);
        ui.select_track(TRACKS);
        tile(&mut ui, KeyCode::Char('2'));
        assert!(ui.mutes[TRACKS + 1], "con MIDI, las MIDI");
        tile(&mut ui, KeyCode::Char('2'));
        ui.select_track(0);
        assert!(!tile(&mut ui, KeyCode::Char('q')), "sin el modo teclado, q no es de la máquina");
        assert!(tile(&mut ui, KeyCode::CapsLock));
        assert!(ui.gui.keys_mode);
        assert!(tile(&mut ui, KeyCode::Char('Q')));
        assert_eq!(ui.gui.slice, 10, "q es el 11");
        assert!(tile(&mut ui, KeyCode::Char('}')) && tile(&mut ui, KeyCode::Char('{')));
        // Lo demás queda para el composer (flechas, enter, borrar).
        assert!(!tile(&mut ui, KeyCode::Enter) && !tile(&mut ui, KeyCode::Left) && !tile(&mut ui, KeyCode::Delete));
    }

    #[test]
    fn in_keys_mode_the_row_from_q_to_p_fires_slices_11_to_20() {
        assert_eq!(key_slice('q', true), Some(11));
        assert_eq!(key_slice('p', true), Some(20));
        assert_eq!(key_slice('0', false), Some(10));
        assert_eq!(key_slice('q', false), None, "sin el modo, q sigue siendo su atajo");
        let mut ui = tests::ui();
        let file = tests::wav("row.wav", 44_100);
        ui.gui_drop(&file);
        let slot = ui.slot().unwrap();
        ui.set_slices(slot, slices::grid(16));
        ui.gui_key(KeyEvent::new(KeyCode::CapsLock, KeyModifiers::NONE));
        assert!(ui.gui.keys_mode);
        // Con Bloq Mayús llega en mayúscula.
        tests::key(&mut ui, KeyCode::Char('E'));
        assert_eq!(ui.gui.slice, 12, "e es el 13");
        tests::key(&mut ui, KeyCode::Char('y'));
        assert_eq!(ui.gui.slice, 15, "y es el 16");
        tests::key(&mut ui, KeyCode::Char('u'));
        assert_eq!(ui.gui.slice, 15, "no hay slice 17");
        assert!(ui.message.contains("17"), "{}", ui.message);
    }
}
