use crate::{Descriptor, Instance, Plugin};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// Contador de fallas de un plugin, compartido con sus instancias.
pub type Faults = Arc<AtomicU32>;

type Create = dyn Fn(f32, usize, &Faults) -> Result<Box<dyn Instance>, String> + Send + Sync;

/// Un plugin disponible: su descriptor y cómo crear instancias.
pub struct Factory {
    pub descriptor: Descriptor,
    /// De dónde vino ("nativo" o la ruta del .wasm).
    pub origin: String,
    /// Veces que una instancia quedó en bypass por fallar (trap, se pasó del
    /// tiempo, devolvió NaN). Lo incrementan las instancias desde el hilo de audio.
    pub faults: Faults,
    create: Box<Create>,
}

impl Factory {
    pub fn new(
        descriptor: Descriptor,
        origin: impl Into<String>,
        create: impl Fn(f32, usize, &Faults) -> Result<Box<dyn Instance>, String> + Send + Sync + 'static,
    ) -> Self {
        Self { descriptor, origin: origin.into(), faults: Faults::default(), create: Box::new(create) }
    }

    pub fn fault_count(&self) -> u32 {
        self.faults.load(Ordering::Relaxed)
    }

    /// Plugin nativo (compilado dentro del host).
    pub fn native<P: Plugin>() -> Self {
        Self::new(P::descriptor(), "nativo", |sr, mb, _| Ok(Box::new(P::new(sr, mb)) as Box<dyn Instance>))
    }

    /// Crea una instancia (fuera del hilo de audio: puede reservar memoria).
    pub fn instantiate(&self, sample_rate: f32, max_block: usize) -> Result<Box<dyn Instance>, String> {
        (self.create)(sample_rate, max_block, &self.faults)
    }
}

/// Plugins disponibles en la sesión. El índice de cada uno es estable
/// mientras dure la sesión (los proyectos guardan el `id`, no el índice).
#[derive(Default, Clone)]
pub struct Registry {
    plugins: Vec<Arc<Factory>>,
}

impl Registry {
    /// Agrega un plugin; si el `id` ya existe, gana el primero y devuelve error.
    pub fn add(&mut self, f: Factory) -> Result<usize, String> {
        f.descriptor.validate()?;
        if self.find(&f.descriptor.id).is_some() {
            return Err(format!("{}: id repetido (de {})", f.descriptor.id, f.origin));
        }
        self.plugins.push(Arc::new(f));
        Ok(self.plugins.len() - 1)
    }

    pub fn add_native<P: Plugin>(&mut self) -> Result<usize, String> {
        self.add(Factory::native::<P>())
    }

    pub fn find(&self, id: &str) -> Option<usize> {
        self.plugins.iter().position(|f| f.descriptor.id == id)
    }

    pub fn get(&self, index: usize) -> Option<&Arc<Factory>> {
        self.plugins.get(index)
    }

    pub fn len(&self) -> usize {
        self.plugins.len()
    }

    pub fn is_empty(&self) -> bool {
        self.plugins.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Arc<Factory>> {
        self.plugins.iter()
    }
}
