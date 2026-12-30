//! Puente entre los slots FX de teletrack y los plugins teleplug.
//!
//! teletrack guarda cada parámetro como 0..127 (como el OT). El catálogo
//! traduce eso a las unidades reales de cada plugin con tablas precalculadas,
//! así el hilo de audio no hace cuentas para convertir.

use crate::model::{FX_PARAMS, FX_SLOTS, FxDefaults, NO_FX};
use teleplug::{Instance, ParamInfo, Registry};

/// Cuántos parámetros de un plugin del registro se ven en teletrack (los VST
/// llegan a `FX_PARAMS`).
const NATIVE_PARAMS: usize = 9;

/// Lo que teletrack necesita saber de un plugin del registro.
pub struct FxEntry {
    pub id: String,
    pub name: String,
    /// Los primeros `FX_PARAMS` parámetros (la página principal).
    pub params: Vec<ParamInfo>,
    pub defaults: [u8; FX_PARAMS],
    /// `tables[n][v]` = valor real del parámetro `n` para el valor 0..127 `v`.
    pub tables: Box<[[f32; 128]; FX_PARAMS]>,
    /// Curva que lo describe, con sus parámetros ya resueltos a perillas.
    pub graph: Option<FxGraph>,
    /// Perillas enlazadas: (interruptor, las que se mueven juntas con él puesto).
    pub links: Vec<(usize, Vec<usize>)>,
    /// Es un VST puesto en una cadena (ver `crate::vst`): sus parámetros son
    /// las perillas que se le asignaron.
    pub vst: bool,
}

/// Curva de un efecto; cada dato es el número de perilla que lo da.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FxGraph {
    Filter { hp: Option<usize>, lp: Option<usize>, reso: Option<usize>, slope: Option<usize> },
}

impl FxEntry {
    pub fn plain(&self, n: usize, v: u8) -> f32 {
        self.tables[n][v.min(127) as usize]
    }

    /// Texto del valor. Un tiempo en pasos que no cae en una fracción con
    /// nombre se muestra en milisegundos, al `tempo` del momento.
    pub fn format(&self, n: usize, v: u8, tempo: f64) -> String {
        let Some(p) = self.params.get(n) else { return String::new() };
        let plain = self.plain(n, v);
        if p.unit == teleplug::Unit::Steps && p.snap_at(plain).is_none() {
            return format!("{:.0}ms", plain as f64 * 15_000.0 / tempo.max(1.0));
        }
        p.format(plain)
    }

    /// Con qué perillas va enlazada la `n` (ella incluida, primero la que
    /// manda), si su interruptor está puesto según `value_of`.
    pub fn linked(&self, n: usize, value_of: impl Fn(usize) -> u8) -> Option<&[usize]> {
        let (_, group) = self.links.iter().find(|(toggle, group)| (group.contains(&n) || *toggle == n) && self.plain(*toggle, value_of(*toggle)) >= 0.5)?;
        Some(group)
    }

    /// Valores de perilla en los que el parámetro `n` se pega a algo con nombre.
    pub fn snaps(&self, n: usize) -> Vec<u8> {
        self.params.get(n).map_or_else(Vec::new, |p| p.snaps.iter().map(|s| to_u8(p, s.value)).collect())
    }
}

pub fn to_u8(p: &ParamInfo, plain: f32) -> u8 {
    (p.to_norm(plain) * 127.0).round() as u8
}

/// Catálogo de plugins, en el mismo orden que el registro.
pub struct FxCatalog {
    pub entries: Vec<FxEntry>,
}

impl FxCatalog {
    pub fn new(reg: &Registry) -> Self {
        let entries = reg
            .iter()
            .map(|f| {
                let params: Vec<ParamInfo> = f.descriptor.params.iter().take(NATIVE_PARAMS).cloned().collect();
                let mut defaults = [0; FX_PARAMS];
                let mut tables = Box::new([[0.0; 128]; FX_PARAMS]);
                for (n, p) in params.iter().enumerate() {
                    defaults[n] = to_u8(p, p.default);
                    for (v, out) in tables[n].iter_mut().enumerate() {
                        *out = p.to_plain(v as f32 / 127.0);
                    }
                }
                let knob = |id: &Option<String>| id.as_ref().and_then(|id| params.iter().position(|p| &p.id == id));
                let graph = f.descriptor.graph.as_ref().map(|g| match g {
                    teleplug::Graph::Filter { hp, lp, reso, slope } => FxGraph::Filter { hp: knob(hp), lp: knob(lp), reso: knob(reso), slope: knob(slope) },
                });
                let at = |id: &String| params.iter().position(|p| &p.id == id);
                let links = f.descriptor.links.iter().filter_map(|l| Some((at(&l.toggle)?, l.params.iter().filter_map(at).collect()))).collect();
                FxEntry { id: f.descriptor.id.clone(), name: f.descriptor.name.clone(), params, defaults, tables, graph, links, vst: false }
            })
            .collect();
        Self { entries }
    }

    pub fn get(&self, plugin: u16) -> Option<&FxEntry> {
        if plugin == NO_FX { None } else { self.entries.get(plugin as usize) }
    }

    pub fn find(&self, id: &str) -> Option<u16> {
        // El último: los VST de un proyecto que se abre van después de los del anterior.
        self.entries.iter().rposition(|e| e.id == id).map(|i| i as u16)
    }

    /// Una pista nueva arranca con filtro → delay, si están en el registro.
    pub fn defaults(&self) -> FxDefaults {
        let slot = |id: &str| match self.find(id) {
            Some(i) => (i, self.entries[i as usize].defaults),
            None => (NO_FX, [0; FX_PARAMS]),
        };
        let mut slots = [(NO_FX, [0; FX_PARAMS]); FX_SLOTS];
        (slots[0], slots[1]) = (slot("tele.filter"), slot("tele.delay"));
        FxDefaults { slots }
    }
}

/// Instancia de un plugin en un slot, del lado del hilo de audio.
pub struct FxRt {
    pub instance: Box<dyn Instance>,
    pub tables: Box<[[f32; 128]; FX_PARAMS]>,
    pub nparams: usize,
    /// Último valor enviado de cada parámetro (`u8::MAX` = nunca).
    pub last: [u8; FX_PARAMS],
    /// El plugin reportó silencio: con entrada en silencio se puede saltear.
    pub silent: bool,
    /// Apagado en la cadena: ya se vació y no procesa.
    pub bypassed: bool,
}

impl FxRt {
    pub fn new(instance: Box<dyn Instance>, entry: &FxEntry) -> Self {
        Self {
            instance,
            tables: entry.tables.clone(),
            nparams: entry.params.len(),
            last: [u8::MAX; FX_PARAMS],
            silent: false,
            bypassed: false,
        }
    }
}
