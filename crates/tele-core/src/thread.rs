//! Prioridad de los hilos: el audio y el MIDI antes que la ventana, y los
//! trabajos pesados de fondo (estirar, leer samples) después de todo.
//!
//! El callback de audio ya corre en el hilo de tiempo real de CoreAudio. Lo
//! que hace falta es poner a su altura los hilos propios que tienen que
//! cumplir horarios (el que manda el MIDI) y bajar los que no.

/// Pone el hilo que la llama en tiempo real: el sistema lo atiende antes que
/// a la ventana y a cualquier otro programa, como al de audio. Para hilos que
/// trabajan poco y a menudo (`busy` de cada `period`, en microsegundos).
/// `false` si el sistema no lo permitió (o no es macOS).
pub fn realtime(period_us: u32, busy_us: u32) -> bool {
    #[cfg(target_os = "macos")]
    {
        mac::realtime(period_us, busy_us)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (period_us, busy_us);
        false
    }
}

/// Baja el hilo que la llama a segundo plano: corre cuando sobra procesador.
pub fn background() {
    #[cfg(target_os = "macos")]
    mac::background();
}

#[cfg(target_os = "macos")]
mod mac {
    #[repr(C)]
    struct TimeConstraint {
        period: u32,
        computation: u32,
        constraint: u32,
        preemptible: i32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct Timebase {
        numer: u32,
        denom: u32,
    }

    unsafe extern "C" {
        fn pthread_self() -> usize;
        fn pthread_mach_thread_np(thread: usize) -> u32;
        fn thread_policy_set(thread: u32, flavor: u32, policy: *const TimeConstraint, count: u32) -> i32;
        fn mach_timebase_info(info: *mut Timebase) -> i32;
        fn pthread_set_qos_class_self_np(qos: u32, relative: i32) -> i32;
    }

    const THREAD_TIME_CONSTRAINT_POLICY: u32 = 2;
    const QOS_CLASS_UTILITY: u32 = 0x11;

    pub fn realtime(period_us: u32, busy_us: u32) -> bool {
        let mut tb = Timebase::default();
        // SAFETY: llamadas del sistema con punteros a estructuras propias.
        unsafe {
            if mach_timebase_info(&mut tb) != 0 || tb.numer == 0 {
                return false;
            }
            let ticks = |us: u32| (us as u64 * 1_000 * tb.denom as u64 / tb.numer as u64) as u32;
            let policy = TimeConstraint {
                period: ticks(period_us),
                computation: ticks(busy_us.max(50)),
                constraint: ticks((busy_us * 4).clamp(busy_us.max(50), period_us.max(busy_us))),
                preemptible: 1,
            };
            let count = (size_of::<TimeConstraint>() / size_of::<u32>()) as u32;
            thread_policy_set(pthread_mach_thread_np(pthread_self()), THREAD_TIME_CONSTRAINT_POLICY, &policy, count) == 0
        }
    }

    pub fn background() {
        // SAFETY: sólo cambia la clase del hilo que llama.
        unsafe {
            pthread_set_qos_class_self_np(QOS_CLASS_UTILITY, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_thread_can_be_made_realtime_and_another_background() {
        let rt = std::thread::spawn(|| super::realtime(1_000, 100)).join().unwrap();
        assert_eq!(rt, cfg!(target_os = "macos"));
        std::thread::spawn(super::background).join().unwrap();
    }
}
