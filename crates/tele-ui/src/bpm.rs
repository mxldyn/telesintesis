//! Un tempo que se edita en una ventanita: el número en grande, la rueda que
//! lo mueve (despacio de a décimas, rápido de a BPM enteros) y, con doble clic
//! o tecleando, se escribe. Lo usan el tempo del proyecto y el de cada sample
//! de teletrack; cada uno dibuja su ventanita alrededor.

use ratatui::crossterm::event::KeyCode;
use std::time::{Duration, Instant};
use tele_gfx::Canvas;
use tele_gfx::skin::{self, tok};
use tele_gfx::widgets::{Rect, text_big};

/// Cifras antes y después del punto.
const WHOLE: usize = 3;
const DECIMALS: usize = 1;
/// Dos clics más juntos que esto son un doble clic.
const DOUBLE_CLICK: Duration = Duration::from_millis(500);
/// Una pausa de la rueda más larga que esto (en segundos) corta el gesto: lo
/// que sigue vuelve a arrancar despacio.
const WHEEL_GAP: f32 = 0.3;

/// Cuánto mueve cada línea de rueda, en décimas de BPM, según la velocidad
/// (líneas por segundo): despacio, de a décimas; rodando, de a medio BPM;
/// rápido, de a BPM enteros.
fn wheel_step(speed: f32) -> i32 {
    match speed {
        s if s < 7.0 => 1,
        s if s < 18.0 => 5,
        _ => 10,
    }
}

/// Dónde cayó un clic.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spot {
    /// El botón que abrió la ventanita.
    Opener,
    /// El número grande.
    Number,
}

/// Lo que pide una tecla.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    /// La ventanita sigue abierta.
    Stay,
    /// Cerrar sin cambiar nada.
    Cancel,
    /// Cerrar; si se había escrito un número, es el tempo que queda (ya
    /// dentro del rango).
    Confirm(Option<f64>),
}

/// El número mientras se escribe.
#[derive(Clone, PartialEq, Debug)]
struct Edit {
    text: String,
    /// Todo seleccionado: lo primero que se escribe lo reemplaza.
    selected: bool,
    /// Última vez que se tocó, para el parpadeo del cursor.
    since: Instant,
}

impl Edit {
    /// Una cifra o el separador decimal (punto o coma). Lo que no entra en
    /// `000.0` se ignora.
    fn push(&mut self, c: char) {
        let c = if c == ',' { '.' } else { c };
        if !c.is_ascii_digit() && c != '.' {
            return;
        }
        if self.selected {
            self.text.clear();
            self.selected = false;
        }
        let fits = match (c, self.text.split_once('.')) {
            ('.', point) => point.is_none(),
            (_, Some((_, decimals))) => decimals.len() < DECIMALS,
            (_, None) => self.text.len() < WHOLE,
        };
        if fits {
            self.text.push(c);
        }
    }

    fn backspace(&mut self) {
        if self.selected {
            self.text.clear();
            self.selected = false;
        } else {
            self.text.pop();
        }
    }

    /// Lo escrito, como número (sin recortar al rango).
    fn typed(&self) -> Option<f64> {
        self.text.trim_end_matches('.').parse().ok()
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct BpmField {
    /// El tempo que se ve y que mueve la rueda, en décimas de BPM.
    tenths: i32,
    /// Entre qué tempos se mueve.
    range: (f64, f64),
    /// Lo que se está escribiendo, si se entró a escribir.
    edit: Option<Edit>,
    /// Último paso de rueda: cuándo, si fue hacia arriba y a qué velocidad
    /// venía (líneas por segundo).
    wheel: Option<(Instant, bool, f32)>,
    /// Último clic suelto, para reconocer el doble.
    last_click: Option<(Instant, Spot)>,
}

impl BpmField {
    /// Se abre con un clic en su botón (cuenta como el primero de un doble
    /// clic).
    pub fn new(bpm: f64, range: (f64, f64), now: Instant) -> Self {
        Self { tenths: (bpm * 10.0).round() as i32, range, edit: None, wheel: None, last_click: Some((now, Spot::Opener)) }
    }

    /// El tempo, sin contar lo que se esté escribiendo.
    pub fn bpm(&self) -> f64 {
        self.tenths as f64 / 10.0
    }

    /// Lo cambia desde afuera (un botón de doblar, por ejemplo) y deja de escribir.
    pub fn set(&mut self, bpm: f64) {
        self.tenths = (bpm.clamp(self.range.0, self.range.1) * 10.0).round() as i32;
        self.edit = None;
    }

    pub fn range(&self) -> (f64, f64) {
        self.range
    }

    /// El número a la vista: lo que se está escribiendo o el tempo.
    pub fn shown(&self) -> String {
        match &self.edit {
            Some(e) => e.text.clone(),
            None => format!("{:.1}", self.bpm()),
        }
    }

    /// Se está escribiendo el número.
    pub fn typing(&self) -> bool {
        self.edit.is_some()
    }

    /// Lo escrito se sale del rango (al confirmar se recorta).
    pub fn out_of_range(&self) -> bool {
        self.edit.as_ref().and_then(Edit::typed).is_some_and(|v| v < self.range.0 || v > self.range.1)
    }

    /// El tempo que queda al confirmar: lo escrito, dentro del rango. Sin
    /// nada escrito no cambia.
    fn value(&self) -> Option<f64> {
        self.edit.as_ref().and_then(Edit::typed).map(|v| v.clamp(self.range.0, self.range.1))
    }

    /// Lo que se escribe; si todavía no se había entrado, entra con el tempo
    /// seleccionado.
    fn editing(&mut self, now: Instant) -> &mut Edit {
        let text = self.shown();
        let e = self.edit.get_or_insert(Edit { text, selected: true, since: now });
        e.since = now;
        e
    }

    /// Un clic en el número (o en el botón que abrió). El segundo seguido
    /// entra a escribir con todo seleccionado; uno suelto, mientras se
    /// escribe, deja el cursor al final. Devuelve si fue doble.
    pub fn click(&mut self, spot: Spot, now: Instant) -> bool {
        let double = self.last_click.is_some_and(|(at, last)| last == spot && now.duration_since(at) < DOUBLE_CLICK);
        self.last_click = (!double).then_some((now, spot));
        if double {
            self.editing(now).selected = true;
        } else if self.edit.is_some() {
            self.editing(now).selected = false;
        }
        double
    }

    /// La rueda mueve el tempo, y deja de escribir. El paso depende de la
    /// velocidad del gesto ([`wheel_step`]) y cada paso cae en un múltiplo
    /// suyo, así que rodando rápido se llega a BPM enteros. Una pausa o un
    /// cambio de sentido vuelven a las décimas, para corregir si uno se pasó;
    /// con `fine` va siempre de a décimas. Devuelve el tempo nuevo, si cambió.
    pub fn wheel(&mut self, lines: f32, fine: bool, now: Instant) -> Option<f64> {
        let up = lines > 0.0;
        let speed = match self.wheel {
            Some((at, was_up, speed)) if was_up == up && now.duration_since(at).as_secs_f32() < WHEEL_GAP => {
                let dt = now.duration_since(at).as_secs_f32().max(1.0 / 120.0);
                (speed + lines.abs() / dt) / 2.0
            }
            _ => 0.0,
        };
        self.wheel = Some((now, up, speed));
        self.edit = None;
        let step = if fine { 1 } else { wheel_step(speed) };
        let n = (lines.abs().round() as i32).max(1);
        let next = if up { (self.tenths.div_euclid(step) + n) * step } else { ((self.tenths - 1).div_euclid(step) - (n - 1)) * step };
        let next = next.clamp((self.range.0 * 10.0).round() as i32, (self.range.1 * 10.0).round() as i32);
        (next != self.tenths).then(|| {
            self.tenths = next;
            next as f64 / 10.0
        })
    }

    /// Una tecla con la ventanita abierta. Las de escribir entran a escribir.
    pub fn key(&mut self, code: KeyCode, now: Instant) -> Key {
        match code {
            KeyCode::Esc => return Key::Cancel,
            KeyCode::Enter => return Key::Confirm(self.value()),
            KeyCode::Backspace | KeyCode::Delete => self.editing(now).backspace(),
            // Una flecha suelta la selección para seguir escribiendo al final.
            KeyCode::Left | KeyCode::Right | KeyCode::Home | KeyCode::End => self.editing(now).selected = false,
            KeyCode::Char(c) if c.is_ascii_digit() || c == '.' || c == ',' => self.editing(now).push(c),
            _ => {}
        }
        Key::Stay
    }

    /// Ancho del lugar del número (el más largo es `300.0`) con la fuente
    /// agrandada `scale` veces.
    pub fn width(scale: i32) -> i32 {
        (WHOLE + 1 + DECIMALS) as i32 * 8 * scale
    }

    /// Dibuja el número en su lugar (desde `x`, de ancho [`Self::width`]),
    /// alineado a la derecha, encendido en su visor (que sobresale unos
    /// píxeles alrededor, con lugar para el cursor): con el fondo de lo
    /// elegido si se va a reemplazar entero y, mientras se escribe, con el
    /// cursor parpadeando al final.
    pub fn draw(&self, c: &mut Canvas, x: i32, y: i32, scale: i32) {
        let shown = self.shown();
        let tw = shown.chars().count() as i32 * 8 * scale;
        let tx = x + Self::width(scale) - tw;
        let (top, tall) = (y + scale * 3 / 2, 14 * scale);
        let glass = Rect { x: x - 6, y: y - 2, w: Self::width(scale) + 17, h: 16 * scale + 4 };
        skin::screen(c, glass);
        if self.edit.is_some() {
            skin::round_frame(c, glass, 2, tok::focus());
        }
        let selected = self.edit.as_ref().is_some_and(|e| e.selected);
        if selected {
            c.rect(tx - 2, top, tw + 4, tall, skin::cur());
        }
        // El halo de las cifras encendidas.
        for (ox, oy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            text_big(c, tx + ox, y + oy, &shown, scale, skin::mix(if selected { skin::cur() } else { tok::screen() }, tok::lit(), 0.22));
        }
        text_big(c, tx, y, &shown, scale, tok::lit());
        if self.edit.as_ref().is_some_and(|e| e.since.elapsed().as_millis() / 500 % 2 == 0) {
            c.rect(x + Self::width(scale) + 5, top, 3, tall, tok::lit());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RANGE: (f64, f64) = (20.0, 300.0);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// El campo recién abierto, después de teclear `keys`.
    fn typed(start: f64, keys: &str) -> BpmField {
        let now = Instant::now();
        let mut d = BpmField::new(start, RANGE, now);
        d.editing(now);
        keys.chars().for_each(|c| d.editing(now).push(c));
        d
    }

    #[test]
    fn typing_replaces_the_tempo_and_keeps_one_decimal() {
        // Entra con el tempo seleccionado: confirmar sin tocar no lo cambia.
        assert_eq!((typed(120.0, "").edit.unwrap().selected, typed(120.0, "").value()), (true, Some(120.0)));
        assert_eq!(typed(120.0, "111.1").value(), Some(111.1));
        // La coma también es separador; un segundo separador y lo que sobra se ignoran.
        assert_eq!(typed(120.0, "98,76.5").shown(), "98.7");
        assert_eq!(typed(120.0, "1234").shown(), "123");
        assert_eq!(typed(120.0, "x9a0").value(), Some(90.0));
        assert_eq!(typed(120.0, "140.").value(), Some(140.0));
    }

    #[test]
    fn backspace_clears_the_selection_then_edits_the_end() {
        let now = Instant::now();
        let mut d = typed(126.5, "");
        d.editing(now).backspace();
        assert_eq!((d.shown().as_str(), d.value()), ("", None));
        let mut d = typed(126.5, "133.3");
        d.editing(now).backspace();
        d.editing(now).backspace();
        d.editing(now).push('.');
        d.editing(now).push('7');
        assert_eq!(d.value(), Some(133.7));
        // Sin selección (una flecha la suelta) se sigue desde el final.
        let mut d = typed(126.5, "");
        assert_eq!(d.key(KeyCode::Right, now), Key::Stay);
        d.key(KeyCode::Backspace, now);
        d.key(KeyCode::Char('2'), now);
        assert_eq!(d.value(), Some(126.2));
    }

    #[test]
    fn the_value_stays_inside_the_range_and_says_when_it_was_cut() {
        assert_eq!(typed(120.0, "5").value(), Some(RANGE.0));
        assert_eq!(typed(120.0, "999.9").value(), Some(RANGE.1));
        assert!(typed(120.0, "5").out_of_range() && !typed(120.0, "50").out_of_range());
        assert_eq!(typed(120.0, ".").value(), None);
        // Cada uno con su rango: el de un sample llega más lejos.
        let now = Instant::now();
        let mut d = BpmField::new(120.0, (20.0, 400.0), now);
        "380".chars().for_each(|c| _ = d.key(KeyCode::Char(c), now));
        assert_eq!(d.key(KeyCode::Enter, now), Key::Confirm(Some(380.0)));
        // Y desde afuera también se recorta.
        d.set(900.0);
        assert_eq!((d.bpm(), d.typing()), (400.0, false));
    }

    #[test]
    fn enter_confirms_what_was_typed_and_escape_leaves_it() {
        let now = Instant::now();
        let mut d = BpmField::new(121.5, RANGE, now);
        // Sin escribir nada, confirmar no cambia el tempo.
        assert_eq!(d.clone().key(KeyCode::Enter, now), Key::Confirm(None));
        assert_eq!(d.key(KeyCode::Char('9'), now), Key::Stay);
        assert_eq!(d.key(KeyCode::Char('0'), now), Key::Stay);
        assert!(d.typing() && d.bpm() == 121.5, "hasta confirmar, el tempo no cambia");
        assert_eq!(d.clone().key(KeyCode::Esc, now), Key::Cancel);
        assert_eq!(d.key(KeyCode::Enter, now), Key::Confirm(Some(90.0)));
    }

    #[test]
    fn a_slow_wheel_moves_by_tenths() {
        let t0 = Instant::now();
        let mut d = BpmField::new(121.5, RANGE, t0);
        // Muesca por muesca, con pausas: siempre una décima.
        assert_eq!(d.wheel(1.0, false, t0), Some(121.6));
        assert_eq!(d.wheel(1.0, false, t0 + ms(400)), Some(121.7));
        assert_eq!(d.wheel(-1.0, false, t0 + ms(800)), Some(121.6));
        // Sin pausa pero despacio (5 por segundo), también.
        assert_eq!(d.wheel(-1.0, false, t0 + ms(1000)), Some(121.5));
        assert_eq!(d.wheel(-1.0, false, t0 + ms(1200)), Some(121.4));
        assert_eq!(d.wheel(-1.0, false, t0 + ms(1400)), Some(121.3));
    }

    #[test]
    fn a_fast_wheel_speeds_up_and_lands_on_whole_bpm() {
        let t0 = Instant::now();
        let mut d = BpmField::new(121.5, RANGE, t0);
        // 50 muescas por segundo: arranca fino y enseguida va de a BPM enteros.
        let seen: Vec<f64> = (0..6).filter_map(|i| d.wheel(1.0, false, t0 + ms(20 * i))).collect();
        assert_eq!(seen, [121.6, 122.0, 123.0, 124.0, 125.0, 126.0]);
        // Rodando a ritmo medio (10 por segundo), de a medio BPM.
        let t1 = t0 + ms(2000);
        let mut d = BpmField::new(121.4, RANGE, t1);
        let seen: Vec<f64> = (0..5).filter_map(|i| d.wheel(-1.0, false, t1 + ms(100 * i))).collect();
        assert_eq!(seen, [121.3, 121.2, 121.0, 120.5, 120.0]);
    }

    #[test]
    fn turning_back_or_holding_command_is_fine_again() {
        let t0 = Instant::now();
        let mut d = BpmField::new(120.0, RANGE, t0);
        for i in 0..6 {
            d.wheel(1.0, false, t0 + ms(20 * i));
        }
        assert_eq!(d.tenths, 1250);
        // Se pasó: al volver, de a décimas aunque siga rápido al principio.
        assert_eq!(d.wheel(-1.0, false, t0 + ms(120)), Some(124.9));
        // Con el modificador, décimas a cualquier velocidad.
        let seen: Vec<f64> = (0..5).filter_map(|i| d.wheel(-1.0, true, t0 + ms(130 + 10 * i))).collect();
        assert_eq!(seen, [124.8, 124.7, 124.6, 124.5, 124.4]);
        // Varias líneas en un solo evento cuentan todas.
        assert_eq!(d.wheel(3.0, false, t0 + ms(1000)), Some(124.7));
    }

    #[test]
    fn the_wheel_stops_at_the_ends_and_leaves_typing() {
        let t0 = Instant::now();
        let mut d = BpmField::new(299.9, RANGE, t0);
        d.editing(t0).push('7');
        assert_eq!(d.wheel(1.0, false, t0), Some(300.0));
        assert_eq!((d.wheel(1.0, false, t0 + ms(500)), d.typing()), (None, false));
        let mut d = BpmField::new(20.4, RANGE, t0);
        for i in 0..8 {
            d.wheel(-1.0, false, t0 + ms(10 * i));
        }
        assert_eq!(d.tenths, 200);
    }

    #[test]
    fn a_double_click_selects_the_number_to_type_over_it() {
        let t0 = Instant::now();
        let mut d = BpmField::new(121.5, RANGE, t0 - ms(2000));
        // Un clic suelto no entra a escribir; el segundo seguido, sí.
        assert!(!d.click(Spot::Number, t0) && !d.typing());
        assert!(d.click(Spot::Number, t0 + ms(200)));
        assert_eq!(d.edit.as_ref().map(|e| (e.text.as_str(), e.selected)), Some(("121.5", true)));
        d.editing(t0).push('9');
        assert_eq!(d.shown(), "9");
        // Escribiendo, un clic deja el cursor al final y otro doble vuelve a seleccionar.
        assert!(!d.click(Spot::Number, t0 + ms(3000)) && !d.editing(t0).selected);
        assert!(d.click(Spot::Number, t0 + ms(3100)) && d.editing(t0).selected);
        // Dos clics lentos no son un doble.
        let mut d = BpmField::new(121.5, RANGE, t0 - ms(2000));
        assert!(!d.click(Spot::Number, t0) && !d.click(Spot::Number, t0 + ms(900)));
        // El clic que abre cuenta: otro enseguida en el mismo botón entra a escribir.
        let mut d = BpmField::new(121.5, RANGE, t0);
        assert!(!d.clone().click(Spot::Number, t0 + ms(100)));
        assert!(d.click(Spot::Opener, t0 + ms(100)));
    }
}
