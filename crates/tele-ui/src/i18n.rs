//! Textos de la interfaz por idioma. Cada texto tiene una clave; si un idioma
//! no lo tiene, se usa el inglés. Los nombres de máquinas y las etiquetas
//! cortas de parámetros (FREQ, RESO…) no se traducen.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Es,
}

pub const LANGS: [(Lang, &str); 2] = [(Lang::En, "en"), (Lang::Es, "es")];

static CURRENT: AtomicU8 = AtomicU8::new(0);

pub fn set(lang: Lang) {
    CURRENT.store(lang as u8, Ordering::Relaxed);
}

/// Elige el idioma por código ("en", "es", "es_AR.UTF-8"…). Devuelve si lo conoce.
pub fn set_code(code: &str) -> bool {
    let code = code.to_ascii_lowercase();
    match LANGS.iter().find(|(_, c)| code.starts_with(c)) {
        Some((lang, _)) => {
            set(*lang);
            true
        }
        None => false,
    }
}

pub fn current() -> Lang {
    if CURRENT.load(Ordering::Relaxed) == 1 {
        Lang::Es
    } else {
        Lang::En
    }
}

/// Clave → [inglés, español]. Ordenada por clave.
const TABLE: &[(&str, [&str; 2])] = &[
    ("add_machine", ["add machine", "agregar máquina"]),
    ("apc.lock", ["APC40: the A-B slider stays on {id}", "APC40: el deslizador A-B queda en {id}"]),
    ("apc.unlock", ["APC40: the A-B slider follows the chosen machine", "APC40: el deslizador A-B sigue a la máquina elegida"]),
    ("back", ["esc back", "esc volver"]),
    (
        "ch.chain_hint",
        [
            "click a node to set it up · + adds an effect · × removes it",
            "clic en un nodo: configurarlo · + agrega un efecto · × lo quita",
        ],
    ),
    ("ch.channels", ["channels", "canales"]),
    ("ch.dest", ["output channel", "canal de salida"]),
    ("ch.external", ["external", "externa"]),
    (
        "ch.feeds",
        ["channels that reach the master", "canales que llegan al master"],
    ),
    ("ch.gain", ["gain", "ganancia"]),
    ("ch.in_level", ["input level", "nivel de entrada"]),
    ("ch.interface", ["interface", "interfaz"]),
    ("ch.machine", ["machine", "máquina"]),
    ("ch.main_out", ["interface output", "salida de la interfaz"]),
    ("ch.missing", ["not available", "no disponible"]),
    ("ch.name", ["name", "nombre"]),
    ("ch.name_hint", ["click to rename · enter confirms · empty: the input's name", "clic para renombrar · enter confirma · vacío: el nombre de la entrada"]),
    (
        "ch.no_input",
        [
            "no audio input interface open: pick one in config to use its inputs here",
            "no hay interfaz de entrada abierta: se elige en config para usar acá sus entradas",
        ],
    ),
    ("ch.no_plugin", ["this plugin is not installed", "este plugin no está instalado"]),
    ("ch.out_level", ["output level", "nivel de salida"]),
    ("ch.params", ["parameters", "parámetros"]),
    ("ch.peak", ["peak", "pico"]),
    (
        "ch.post_note",
        [
            "after the fader: it follows the channel's volume and pan",
            "después del fader: sigue al volumen y al pan del canal",
        ],
    ),
    (
        "ch.pre_note",
        [
            "before the fader: the channel's volume and pan don't change it",
            "antes del fader: el volumen y el pan del canal no lo cambian",
        ],
    ),
    ("ch.reset_db", ["double click: 0 db", "doble clic: 0 db"]),
    ("ch.reset_pan", ["double click: center", "doble clic: centro"]),
    ("ch.send_dest", ["send channel", "canal de envío"]),
    ("ch.send_level", ["send level", "nivel de envío"]),
    ("ch.source", ["input channel", "canal de entrada"]),
    ("ch.volume", ["volume", "volumen"]),
    ("channel", ["channel", "canal"]),
    ("config.buffer", ["buffer size (frames)", "tamaño del buffer (cuadros)"]),
    ("config.button", ["config", "config"]),
    ("config.clock_in", ["midi clock in", "midi clock de entrada"]),
    ("config.clock_out", ["midi clock out", "midi clock de salida"]),
    ("config.close", ["esc close", "esc cerrar"]),
    ("config.cue_level", ["cue level", "nivel de escucha (cue)"]),
    ("config.cue_out", ["cue output", "salida de escucha (cue)"]),
    ("config.default", ["system default", "la del sistema"]),
    ("config.error", ["could not open the audio", "no se pudo abrir el audio"]),
    ("config.follow", ["vst instruments: how each one follows the tuning", "instrumentos vst: cómo sigue cada uno la afinación"]),
    ("config.follow_hint", ["per note: exact, for plugins that read the tuning of each note (most ignore it)", "por nota: exacto, en los plugins que leen la afinación de cada nota (la mayoría no)"]),
    ("config.follow_hint2", ["bend: set the same range as the plugin's pitch bend (below 440, its range down; above, its range up)", "bend: poné el mismo rango que el pitch bend del plugin (bajo 440, el de bajar; arriba, el de subir)"]),
    ("config.follow_none", ["no vst instruments in this project", "este proyecto no tiene instrumentos vst"]),
    ("config.follow_note", ["per note", "por nota"]),
    ("config.follow_off", ["off", "no"]),
    ("config.global", ["saved for every project in", "se guarda para todos los proyectos en"]),
    (
        "config.hint",
        [
            "↑↓ ←→ move · enter choose · tab next tab · changes apply right away",
            "↑↓ ←→ mover · enter elegir · tab otra solapa · se aplica al momento",
        ],
    ),
    ("config.in_project", ["saved with the project", "se guarda con el proyecto"]),
    ("config.input", ["audio input", "entrada de audio"]),
    ("config.link_peers", ["others", "más"]),
    ("config.metro_level", ["metronome level", "nivel del metrónomo"]),
    ("config.metro_note", ["on / off: click button, top bar", "se prende con click, en la barra de arriba"]),
    ("config.metro_out", ["metronome output", "salida del metrónomo"]),
    ("config.missing", ["not available", "no disponible"]),
    ("config.no_ports", ["no midi ports", "no hay puertos midi"]),
    ("config.none", ["<none>", "<ninguna>"]),
    ("config.not_connected", ["not connected", "no conectado"]),
    ("config.output", ["audio output", "salida de audio"]),
    ("config.palette", ["color palette", "paleta de colores"]),
    ("config.rate", ["sample rate", "frecuencia de muestreo"]),
    ("config.sync", ["transport clock", "clock del transporte"]),
    ("config.sync_ext", ["ext: play, stop and tempo follow midi clock in", "ext: play, stop y tempo siguen al midi clock de entrada"]),
    ("config.sync_int", ["int: the composer keeps its own tempo", "int: el composer marca su propio tempo"]),
    ("config.sync_link", ["tempo, bar and play/stop shared over the network", "tempo, compás y play/stop compartidos por la red"]),
    ("config.tab_audio", ["audio", "audio"]),
    ("config.tab_look", ["look", "aspecto"]),
    ("config.tab_midi", ["midi", "midi"]),
    ("config.tab_plugins", ["plugins", "plugins"]),
    ("config.tab_project", ["project", "proyecto"]),
    ("config.title", ["settings", "configuración"]),
    ("config.tuning", ["tuning (a4)", "afinación (la 4)"]),
    ("config.tuning_standard", ["the standard one", "la estándar"]),
    ("config.vst", ["vst plugins", "plugins vst"]),
    ("desc.external", ["external gear", "equipo externo"]),
    (
        "desc.teledrumz",
        ["drum machine, synthesis and samples", "caja de ritmos, síntesis y samples"],
    ),
    (
        "desc.telefemme",
        ["4-operator fm synth", "sintetizador fm de 4 operadores"],
    ),
    (
        "desc.teletaur",
        ["monophonic analog bass", "bajo analógico monofónico"],
    ),
    ("desc.teletrack", ["8-track sampler", "sampler de 8 pistas"]),
    ("desc.vst", ["a vst instrument, played by midi", "un instrumento vst, tocado por midi"]),
    ("enter_open", ["enter: open", "enter: abrir"]),
    (
        "hint.canvas",
        [
            "arrows focus · enter open · drag move · del remove · cmd-d duplicate · cmd-z undo · cmd-; config · space play · - = tempo · f3 midi · cmd-s save",
            "flechas foco · enter abrir · arrastrar mover · supr quitar · cmd-d duplicar · cmd-z deshacer · cmd-; config · espacio play · f3 midi · cmd-s guardar",
        ],
    ),
    (
        "hint.detail",
        [
            "tab next node · ↑↓ choose · enter confirm · ←→ knob · ⌫ reset · pgup/pgdn volume · m mute · s solo · e add effect · esc back",
            "tab otro nodo · ↑↓ elegir · enter confirmar · ←→ perilla · ⌫ reiniciar · pgup/pgdn volumen · m mute · s solo · e agregar efecto · esc volver",
        ],
    ),
    (
        "hint.fx",
        [
            "tab next node · ←→ knob · ↑↓ turn (shift: faster) · ⌫ reset · enter change effect · x remove it · e add effect · esc back",
            "tab otro nodo · ←→ perilla · ↑↓ mover (shift: más rápido) · ⌫ reiniciar · enter cambiar efecto · x quitarlo · e agregar efecto · esc volver",
        ],
    ),
    (
        "hint.master",
        [
            "tab next node · ↑↓ choose · enter confirm (input: open the channel) · ←→ gain · ⌫ reset · pgup/pgdn volume · e add effect · esc back",
            "tab otro nodo · ↑↓ elegir · enter confirmar (entrada: abrir el canal) · ←→ ganancia · ⌫ reiniciar · pgup/pgdn volumen · e agregar efecto · esc volver",
        ],
    ),
    (
        "hint.mixer",
        [
            "←→ channel · ↑↓ volume · ⌫ 0 db · drag knobs or hold p/a/b + ←→ · s solo · click header: mute · ⋮ or enter: detail · esc canvas",
            "←→ canal · ↑↓ volumen · ⌫ 0 db · arrastrar perillas o p/a/b + ←→ · s solo · clic en cabecera: mute · ⋮ o enter: detalle · esc lienzo",
        ],
    ),
    ("hint.patch", ["drag from an output to an input · pull the plug out of an input to unplug · ⌫ over a jack clears it · shift-tab or esc: back", "arrastrá de una salida a una entrada · tirá de la ficha de una entrada para sacarla · ⌫ sobre un jack lo vacía · shift-tab o esc: volver"]),
    (
        "hint.send",
        [
            "tab next node · ↑↓ choose · enter confirm · ←→ level · f pre/post · ⌫ 0 db · m mute · s solo · e add effect · esc back",
            "tab otro nodo · ↑↓ elegir · enter confirmar · ←→ nivel · f pre/post · ⌫ 0 db · m mute · s solo · e agregar efecto · esc volver",
        ],
    ),
    ("hint.vst", ["open: the plugin's window · assign: touch a control there to bring it here (backspace removes the chosen knob) · save: store a preset · drag or ↑↓: turn · x: remove", "open: la ventana del plugin · assign: tocá un control ahí para traerlo acá (backspace quita la perilla elegida) · save: guarda un preset · arrastrar o ↑↓: girar · x: quitar"]),
    ("input", ["input", "entrada"]),
    ("midi.clock", ["clock", "clock"]),
    ("midi.full", ["no free midi port slots left", "no quedan lugares para puertos midi"]),
    ("midi.hint", ["↑↓ move · enter choose · ←→ tempo · esc close", "↑↓ mover · enter elegir · ←→ tempo · esc cerrar"]),
    ("midi.in", ["midi in", "midi in"]),
    ("midi.out", ["midi out", "midi out"]),
    ("midi.source", ["clock source", "fuente del clock"]),
    ("midi.sync_on", ["ext: the transport follows the midi clock in", "ext: el transporte sigue al midi clock de entrada"]),
    ("midi.sync_pick", ["ext: pick where the clock comes from in config", "ext: elegí en config de dónde viene el clock"]),
    ("midi.tempo", ["tempo", "tempo"]),
    (
        "no_add_yet",
        [
            "adding machines while running is not built yet",
            "agregar máquinas en caliente todavía no está hecho",
        ],
    ),
    ("none", ["none", "ninguno"]),
    ("open.button", ["open", "abrir"]),
    (
        "open.cancel",
        [
            "esc cancel · ↑↓ choose · ⌫ up · tab recent",
            "esc cancelar · ↑↓ elegir · ⌫ subir · tab recientes",
        ],
    ),
    ("open.confirm", ["enter  open", "enter  abrir"]),
    ("open.error", ["could not open", "no se pudo abrir"]),
    (
        "open.externals",
        [
            "external machines differ: restart to apply them",
            "las máquinas externas cambian: reiniciar para aplicarlas",
        ],
    ),
    (
        "open.found",
        ["projects nearby · ↑↓ choose", "proyectos cerca · ↑↓ elegir"],
    ),
    (
        "open.missing",
        ["there is no such file", "no existe ese archivo"],
    ),
    (
        "open.no_recent",
        [
            "no recent projects yet",
            "todavía no hay proyectos recientes",
        ],
    ),
    (
        "open.none",
        [
            "no projects in this folder",
            "no hay proyectos en esta carpeta",
        ],
    ),
    ("open.opened", ["opened", "abierto"]),
    ("open.recent", ["r  recent", "r  recientes"]),
    (
        "open.recent_title",
        ["recent projects", "proyectos recientes"],
    ),
    ("open.title", ["open project", "abrir proyecto"]),
    ("output", ["output", "salida"]),
    ("palette.contrast", ["high contrast", "alto contraste"]),
    ("palette.forest", ["forest", "bosque"]),
    ("palette.graphite", ["graphite", "grafito"]),
    ("palette.midnight", ["midnight", "medianoche"]),
    ("palette.mist", ["mist", "niebla"]),
    ("palette.mono", ["monochrome", "monocromo"]),
    ("palette.paper", ["paper", "papel"]),
    ("palette.petrol", ["petrol", "petróleo"]),
    ("palette.wine", ["wine", "vino"]),
    ("patch.apart", ["no longer sounds through main", "ya no suena por main"]),
    ("patch.idle", ["not in use: choose this interface in config to patch it", "sin usar: elegí esta interfaz en la configuración para cablearla"]),
    ("patch.left_only", ["left only (mono)", "sólo la izquierda (mono)"]),
    ("patch.loop", ["that machine already hears this one: it would feed back", "esa máquina ya escucha a ésta: se realimentaría"]),
    ("patch.main_pair", ["that pair is the main output's", "ese par es el de la salida principal"]),
    ("patch.right_only", ["right only (mono)", "sólo la derecha (mono)"]),
    ("patch.waiting", ["kept until this interface is back", "guardado hasta que vuelva esta interfaz"]),
    ("save.as_button", ["save as", "guardar como"]),
    ("save.button", ["save", "guardar"]),
    (
        "save.cancel",
        [
            "esc cancel · tab field · ↑↓ folders · ⌫ up",
            "esc cancelar · tab campo · ↑↓ carpetas · ⌫ subir",
        ],
    ),
    (
        "save.collect",
        [
            "copy samples into the project folder",
            "copiar los samples a la carpeta del proyecto",
        ],
    ),
    (
        "save.collect_hint",
        [
            "files used from elsewhere go to samples/ next to the project",
            "los archivos que están en otro lado van a samples/ junto al proyecto",
        ],
    ),
    ("save.confirm", ["enter  save", "enter  guardar"]),
    ("save.copied", ["samples copied", "samples copiados"]),
    ("save.error", ["could not save", "no se pudo guardar"]),
    (
        "save.folder_keys",
        [
            "folder name · enter create · esc cancel",
            "nombre de la carpeta · enter crear · esc cancelar",
        ],
    ),
    (
        "save.mkdir_error",
        ["could not create the folder", "no se pudo crear la carpeta"],
    ),
    ("save.new_folder", ["n  new folder", "n  nueva carpeta"]),
    (
        "save.overwrite",
        [
            "already exists: enter again to overwrite",
            "ya existe: enter otra vez para sobrescribir",
        ],
    ),
    ("save.saved", ["saved to", "guardado en"]),
    ("save.title", ["save project", "guardar proyecto"]),
    ("save.up", ["⌫  up", "⌫  subir"]),
    ("send", ["send", "envío"]),
    ("signal", ["signal path", "recorrido de la señal"]),
    ("surface.levels", ["top knobs: level of", "perillas de arriba: nivel de"]),
    ("ta.drive1", ["saturates", "satura antes"]),
    ("ta.drive2", ["before it", "del filtro"]),
    ("ta.envs", ["envelopes", "envolventes"]),
    ("ta.ext_up", ["it comes in through EXT in the mix: turn it up to hear it", "entra por EXT, en la mezcla: subilo para oírlo"]),
    ("ta.g.aenv", ["vol env", "env vol"]),
    ("ta.g.fenv", ["filter env", "env filtro"]),
    ("ta.glide.exp1", ["exp: fast, then slow,", "exp: rápido y después lento,"]),
    ("ta.glide.exp2", ["like a minimoog's glide", "como el glide de un minimoog"]),
    ("ta.glide.lcr1", ["lcr: always the same speed,", "lcr: siempre a igual velocidad,"]),
    ("ta.glide.lcr2", ["a far note takes longer", "una nota lejana tarda más"]),
    ("ta.glide.lct1", ["lct: always the same time,", "lct: siempre el mismo tiempo,"]),
    ("ta.glide.lct2", ["however far the note is", "por lejos que esté la nota"]),
    ("ta.hint.roll", ["click draws a note · drag moves it · drag its end stretches it · up to the next one: slide · double click deletes · a accent · k p-lock · v view", "clic dibuja una nota · arrastrar la mueve · arrastrar su final la estira · hasta tocar la siguiente: slide · doble clic la borra · a acento · k p-lock · v vista"]),
    ("ta.hint.step", ["arrows step · shift enter trig · a accent · s slide · k p-lock · [ ] page · { } pattern · tab patterns · l presets · v view", "flechas paso · shift enter trig · a acento · s slide · k p-lock · [ ] página · { } pattern · tab patterns · l presets · v vista"]),
    ("ta.input", ["input", "entrada"]),
    ("ta.input1", ["another machine", "otra máquina o"]),
    ("ta.input2", ["or the interface", "la interfaz"]),
    ("ta.lock_hint", ["with k plock on, turning a knob locks it", "con k plock, girar una perilla la fija acá"]),
    ("ta.locked", ["locked on step {n}", "lock en el paso {n}"]),
    ("ta.mix", ["mix", "mezcla"]),
    ("ta.no_note", ["this step has no note", "este paso no tiene nota"]),
    ("ta.o.each", ["each", "cada"]),
    ("ta.o.high", ["high", "aguda"]),
    ("ta.o.last", ["last", "última"]),
    ("ta.o.low", ["low", "grave"]),
    ("ta.o.reset", ["reset", "de cero"]),
    ("ta.o.sine", ["sine", "seno"]),
    ("ta.o.square", ["square", "cuadrada"]),
    ("ta.osc", ["oscillators", "osciladores"]),
    ("ta.out", ["output", "salida"]),
    ("ta.p.bndd", ["bend down", "bend abajo"]),
    ("ta.p.bndu", ["bend up", "bend arriba"]),
    ("ta.p.drv", ["satur", "satura"]),
    ("ta.p.glid", ["time", "tiempo"]),
    ("ta.p.gtyp", ["type", "tipo"]),
    ("ta.p.lkey", ["key trig", "con nota"]),
    ("ta.p.lpit", ["pitch", "tono"]),
    ("ta.p.lvc2", ["vco 2 only", "sólo vco 2"]),
    ("ta.p.nois", ["noise", "ruido"]),
    ("ta.p.pole", ["slope", "pendiente"]),
    ("ta.p.prio", ["priority", "prioridad"]),
    ("ta.p.rate", ["rate", "ritmo"]),
    ("ta.p.subo", ["sub oct", "octava sub"]),
    ("ta.p.subw", ["sub wave", "onda sub"]),
    ("ta.p.trig", ["trigger", "disparo"]),
    ("ta.p.wav1", ["wave 1", "onda 1"]),
    ("ta.p.wav2", ["wave 2", "onda 2"]),
    ("ta.p.wave", ["wave", "onda"]),
    ("ta.slide_hint", ["slide ties to the next note, with the glide", "slide liga con la nota que sigue, con el glide"]),
    ("ta.volume", ["volume", "volumen"]),
    ("ta.with_env", ["with the envelope", "con la envolvente"]),
    ("td.accent", ["accent", "acento"]),
    ("td.all", ["all 16", "las 16"]),
    ("td.all_hint", ["click places a trig", "clic pone un trig"]),
    ("td.ask_init", ["back to the plain model the sound of", "volver al modelo pelado el sonido de"]),
    ("td.ask_scene", ["clear the scene", "vaciar la scene"]),
    ("td.ask_sound", ["delete the sound", "borrar el sonido"]),
    ("td.base", ["base", "base"]),
    ("td.br1", ["space listens · enter loads", "espacio escucha · enter carga"]),
    ("td.br2", ["another pad changes where it goes", "otro pad cambia el destino"]),
    ("td.br3", ["or drop a file on a pad", "o soltá un archivo sobre un pad"]),
    ("td.change_many", ["{n} changes", "{n} cambios"]),
    ("td.change_one", ["1 change", "1 cambio"]),
    ("td.chrom", ["chromatic", "cromático"]),
    ("td.copied_scene", ["scene {n} copied", "scene {n} copiada"]),
    ("td.euclid", ["euclid", "euclidiano"]),
    ("td.fires", ["fires", "dispara"]),
    ("td.full", ["the pattern already has its 64 steps", "el pattern ya tiene sus 64 pasos"]),
    ("td.hint.all", ["click adds or removes a trig · drag up or down changes its vel · m mute · [ ] page · { } pattern · tab patterns · v view", "clic pone o saca un trig · arrastrar arriba o abajo cambia el vel · m mute · [ ] página · { } pattern · tab patterns · v vista"]),
    ("td.hint.arm", ["pick the scene for that side: click a pad · esc releases", "elegí la scene de ese lado: clic en un pad · esc suelta"]),
    ("td.hint.browser", ["type to search · arrows move · space listen · enter load · left up a folder · tab places · esc close", "escribir busca · flechas mueven · espacio escucha · enter carga · izquierda sube de carpeta · tab lugares · esc cierra"]),
    ("td.hint.patterns", ["arrows move · enter play it · n rename · {cmd} c, {cmd} v copy and paste with its kit · backspace clear · tab back", "flechas mueven · enter lo toca · n renombra · {cmd} c, {cmd} v copia y pega con su kit · retroceso vacía · tab vuelve"]),
    ("td.hint.scene", ["click a pad picks the scene · knobs are stored there · A or B and a pad sends it to that side · {cmd} c, {cmd} v copy · backspace clear · esc leave", "clic en un pad elige la scene · las perillas se guardan ahí · A o B y un pad la manda a ese lado · {cmd} c, {cmd} v copia · retroceso vacía · esc sale"]),
    ("td.hint.step", ["click a pad plays it · arrows pad · alt arrows step · k p-lock · m mute · s scene · l samples · [ ] page · { } pattern · v view", "clic en un pad suena · flechas pad · alt flechas paso · k p-lock · m mute · s scene · l samples · [ ] página · { } pattern · v vista"]),
    ("td.keys_off", ["keys off: 1 to 4 play the top row, letters are shortcuts", "teclado apagado: del 1 al 4 tocan la fila de arriba, las letras son atajos"]),
    ("td.keys_on", ["keys on: z x c v, a s d f, q w e r and 1 2 3 4 are the pads", "teclado prendido: z x c v, a s d f, q w e r y 1 2 3 4 son los pads"]),
    ("td.kit_copy", ["save a copy as...", "guardar una copia como..."]),
    ("td.kit_saved", ["kit saved:", "kit guardado:"]),
    ("td.kits_full", ["there is no free kit left in the project", "no queda ningún kit libre en el proyecto"]),
    ("td.knob_free", ["free knob: double-click one in the detail to put it here", "perilla libre: doble clic en una del detalle para ponerla acá"]),
    ("td.listen", ["listen", "escuchar"]),
    ("td.listen_synth", ["listen with the synth", "escuchar con la síntesis"]),
    ("td.load", ["load", "cargar"]),
    ("td.load_into", ["load into", "cargar en"]),
    ("td.lock_hint1", ["with k plock on, turning a knob", "con k plock puesto, girar una perilla"]),
    ("td.lock_hint2", ["above locks it on this step", "de arriba la fija en este paso"]),
    ("td.missing", ["the file is missing", "falta el archivo"]),
    ("td.no_sample", ["click to load a sample", "clic para cargar un sample"]),
    ("td.now", ["now", "ahora"]),
    ("td.now_hint1", ["«now» is what sounds with the fader", "«ahora» es lo que suena con el fader"]),
    ("td.now_hint2", ["where it is: {n}% of the way to B", "donde está: {n}% de camino a B"]),
    ("td.octave", ["octave", "octava"]),
    ("td.pad_hint.arm", ["pick its scene", "elegí su scene"]),
    ("td.pad_hint.chrom", [", . octave", ", . octava"]),
    ("td.pad_hint.mute", ["click mutes or frees", "clic calla o suelta"]),
    ("td.pad_hint.play", ["higher = louder", "arriba = más fuerte"]),
    ("td.pad_hint.scene", ["knobs are stored here", "las perillas se guardan acá"]),
    ("td.pad_hint.vel", ["how hard", "con qué fuerza"]),
    ("td.pads_mutes", ["surface pads: mutes", "pads de la superficie: mutes"]),
    ("td.pads_play", ["surface pads: sounds", "pads de la superficie: sonidos"]),
    ("td.pads_steps", ["right side of the surface: steps of the pad", "derecha de la superficie: los pasos del pad"]),
    ("td.pads_vel", ["right side of the surface: how hard they sound", "derecha de la superficie: con qué fuerza suenan"]),
    ("td.pasted_scene", ["pasted into scene {n}", "pegada en la scene {n}"]),
    ("td.places", ["places", "lugares"]),
    ("td.play", ["play", "tocar"]),
    ("td.pool_full", ["the project already has its 127 samples", "el proyecto ya tiene sus 127 samples"]),
    ("td.scene_hint1", ["turn a knob of any pad and", "girá una perilla de cualquier pad"]),
    ("td.scene_hint2", ["this scene keeps it", "y esta scene la guarda"]),
    ("td.sound", ["sound", "sonido"]),
    ("td.sound_factory", ["factory sounds cannot be deleted", "los sonidos de fábrica no se borran"]),
    ("td.sound_saved", ["sound saved:", "sonido guardado:"]),
    ("td.tile_scene", ["turn = store", "girar = guardar"]),
    ("td.unload", ["remove", "sacar"]),
    (
        "tempo.hint",
        ["enter set · esc cancel", "enter aplicar · esc cancelar"],
    ),
    (
        "tempo.hint_wheel",
        ["wheel ± · double click: type", "rueda ± · doble clic: escribir"],
    ),
    ("tempo.title", ["tempo", "tempo"]),
    ("tf.ask_clear", ["clear the steps of", "vaciar los pasos de"]),
    ("tf.ask_import", ["replace {n} patterns that have steps", "reemplazar {n} patterns que tienen pasos"]),
    ("tf.ask_init", ["start over the sound of", "empezar de cero el sonido de"]),
    ("tf.ask_keys", ["enter yes · any other key no", "enter sí · otra tecla no"]),
    ("tf.ask_pattern", ["clear pattern", "vaciar el pattern"]),
    ("tf.ask_preset", ["delete your preset", "borrar tu preset"]),
    ("tf.at_end", ["end", "final"]),
    ("tf.busy", ["the audio is not running: that change was not heard", "el audio no está andando: ese cambio no se escuchó"]),
    ("tf.change", ["change", "cambio"]),
    ("tf.chord_full", ["a step holds up to eight notes", "un paso lleva hasta ocho notas"]),
    ("tf.chosen", ["notes chosen", "notas elegidas"]),
    ("tf.chromatic", ["chromatic", "cromática"]),
    ("tf.clear", ["clear", "vaciar"]),
    ("tf.condition", ["condition", "condición"]),
    ("tf.copied_notes", ["notes copied", "notas copiadas"]),
    ("tf.copied_step", ["step copied", "paso copiado"]),
    ("tf.dn.brought", ["patterns imported: {n}", "patterns importados: {n}"]),
    ("tf.dn.damaged", ["the file is damaged", "el archivo está dañado"]),
    ("tf.dn.help", ["Open a Digitone or Digitone II file: a project or a sound saved with Elektron Transfer, or a SysEx dump (.syx). You can also drop it on this window.", "Abrí un archivo de un Digitone o un Digitone II: un proyecto o un sonido guardado con Elektron Transfer, o un volcado SysEx (.syx). También podés soltarlo en esta ventana."]),
    ("tf.dn.import", ["i  import digitone", "i  importar digitone"]),
    ("tf.dn.left_out", ["does not come across", "no pasa"]),
    ("tf.dn.miss.arp", ["arpeggiator", "arpegiador"]),
    ("tf.dn.miss.broken", ["damaged piece", "pedazo dañado"]),
    ("tf.dn.miss.change", ["CHNG rounded to the nearest one here", "CHNG, llevado al más cercano de acá"]),
    ("tf.dn.miss.chord", ["note beyond the eighth of a step", "nota después de la octava del paso"]),
    ("tf.dn.miss.condition", ["trig condition that telefemme does not have", "condición de trig que telefemme no tiene"]),
    ("tf.dn.miss.filter", ["{name} filter: it stays open", "filtro {name}: queda abierto"]),
    ("tf.dn.miss.lock", ["p-lock of a parameter that telefemme does not have", "p-lock de un parámetro que telefemme no tiene"]),
    ("tf.dn.miss.machine", ["{name} sound: its steps come with a plain FM sound", "sonido de {name}: sus pasos pasan con un sonido FM simple"]),
    ("tf.dn.miss.midi", ["MIDI track: its steps come with the level at 0", "pista MIDI: sus pasos pasan con el nivel en 0"]),
    ("tf.dn.miss.reset", ["RESET longer than 128 steps: tracks run free", "RESET de más de 128 pasos: las pistas corren sueltas"]),
    ("tf.dn.miss.sound_lock", ["sound lock without an FM sound in the pool", "sound lock sin un sonido FM en el pool"]),
    ("tf.dn.miss.two_conditions", ["step with FILL and a condition: FILL stays", "paso con FILL y una condición: queda FILL"]),
    ("tf.dn.not_one", ["that is not a Digitone file", "eso no es un archivo de un Digitone"]),
    ("tf.dn.nothing", ["there is nothing in it that telefemme can use", "no trae nada que telefemme pueda usar"]),
    ("tf.dn.open", ["open", "abierto"]),
    ("tf.dn.patterns", ["bring the patterns ({n})", "traer los patterns ({n})"]),
    ("tf.dn.put", ["a click puts the sound on track {track}", "un clic pone el sonido en la pista {track}"]),
    ("tf.dn.saved", ["new presets saved: {n}", "presets nuevos guardados: {n}"]),
    ("tf.dn.sounds", ["save the sounds as presets ({n})", "guardar los sonidos como presets ({n})"]),
    ("tf.dn.tempo", ["its tempo is {tempo}", "su tempo es {tempo}"]),
    ("tf.dn.to_all", ["It is a whole project: it replaces the 128 patterns of this telefemme.", "Es un proyecto entero: reemplaza los 128 patterns de esta telefemme."]),
    ("tf.dn.to_one", ["It goes into the pattern you are in, {pattern}.", "Va al pattern en el que estás, {pattern}."]),
    ("tf.dn.to_same", ["Each one goes to the place it had.", "Cada uno va al lugar que tenía."]),
    ("tf.double", ["double", "duplicar"]),
    ("tf.draw", ["draw", "dibujar"]),
    ("tf.edit", ["edit", "editar"]),
    ("tf.filter", ["filter", "filtro"]),
    ("tf.fold", ["only the scale", "sólo la escala"]),
    ("tf.full", ["it does not fit: a track has up to 128 steps", "no entra: una pista tiene hasta 128 pasos"]),
    ("tf.hint.import", ["arrows move · enter open · left up a folder · p bring the patterns · s save the sounds · esc back", "flechas mueven · enter abre · izquierda sube de carpeta · p trae los patterns · s guarda los sonidos · esc vuelve"]),
    ("tf.hint.name", ["type the name · enter save · esc leave it", "escribí el nombre · enter guarda · esc lo deja"]),
    ("tf.hint.patterns", ["arrows move · enter play it · n rename · {cmd} c, {cmd} v copy and paste · backspace clear · tab back", "flechas mueven · enter lo toca · n renombra · {cmd} c, {cmd} v copia y pega · retroceso vacía · tab vuelve"]),
    ("tf.hint.roll", ["click a note adds or removes · drag moves, its end stretches · alt copies · {cmd} click listens · arrows move the chosen · v view", "clic pone o saca una nota · arrastrar la mueve, su final la estira · alt copia · {cmd} clic escucha · flechas mueven lo elegido · v vista"]),
    ("tf.hint.step", ["arrows track · alt arrows step · shift enter trig · j lock trig · k p-lock · [ ] page · { } pattern · tab patterns · l presets · i import · v view", "flechas pista · alt flechas paso · shift enter trig · j lock trig · k p-lock · [ ] página · { } pattern · tab patterns · l presets · i importar · v vista"]),
    ("tf.keys", ["keys", "teclado"]),
    ("tf.keys_off", ["keys off: numbers play, letters are shortcuts", "teclado apagado: los números tocan, las letras son atajos"]),
    ("tf.keys_on", ["keys on: numbers are the white keys, q w r t y i o the black ones", "teclado encendido: los números son las blancas, q w r t y i o las negras"]),
    ("tf.len", ["length", "largo"]),
    ("tf.length", ["length", "largo"]),
    ("tf.macro_hint", ["assign in the detail", "asignala en el detalle"]),
    ("tf.no_dest", ["nothing", "nada"]),
    ("tf.no_locks", ["none on this step", "ninguno en este paso"]),
    ("tf.no_notes", ["no notes on this step", "este paso no tiene notas"]),
    ("tf.note", ["note", "nota"]),
    ("tf.per_track", ["per track", "por pista"]),
    ("tf.phase", ["phase", "fase"]),
    ("tf.preset_factory", ["factory presets cannot be deleted", "los presets de fábrica no se borran"]),
    ("tf.preset_name", ["the preset needs a name", "al preset le falta el nombre"]),
    ("tf.preset_nowhere", ["there is no folder to save presets in", "no hay carpeta donde guardar presets"]),
    ("tf.preset_saved", ["preset saved:", "preset guardado:"]),
    ("tf.quantize", ["quantize", "cuantizar"]),
    ("tf.record", ["record", "grabar"]),
    ("tf.rename", ["rename", "renombrar"]),
    ("tf.save", ["save", "guardar"]),
    ("tf.save_as", ["save this sound as...", "guardar este sonido como..."]),
    ("tf.select", ["select", "elegir"]),
    ("tf.sends", ["sends", "envíos"]),
    ("tf.shared", ["for the whole pattern", "de todo el pattern"]),
    ("tf.speed", ["speed", "velocidad"]),
    ("tf.step", ["step", "paso"]),
    ("tf.turn_a_knob", ["turn any knob to lock it here", "mové una perilla para fijarla acá"]),
    ("tf.voices", ["voices", "voces"]),
    ("tt.add_bank", ["b  add bank", "b  agregar banco"]),
    (
        "tt.arp_clear",
        ["clear", "limpiar"],
    ),
    (
        "tt.arp_seq",
        ["arp sequence", "secuencia del arpegio"],
    ),
    (
        "tt.audio_only",
        [
            "select an audio track to load a sample",
            "elegí una pista de audio para cargar un sample",
        ],
    ),
    ("tt.bank.again", ["shift+d again deletes bank {bank} (patterns, parts and name)", "shift+d otra vez elimina el banco {bank} (patterns, parts y nombre)"]),
    ("tt.bank.copied", ["bank {bank} copied", "banco {bank} copiado"]),
    ("tt.bank.copy_out", ["copy to samples/", "copiar a samples/"]),
    ("tt.bank.delete", ["D  delete bank", "D  eliminar banco"]),
    ("tt.bank.deleted", ["bank {bank} deleted, the ones below moved up ({cmd}+z brings it back)", "banco {bank} eliminado, los de abajo subieron ({cmd}+z lo trae de vuelta)"]),
    ("tt.bank.empty", ["bank {bank} is empty", "el banco {bank} está vacío"]),
    ("tt.bank.exported", ["bank {bank} exported to {dir}: {patterns} patterns, {samples} samples", "banco {bank} exportado en {dir}: {patterns} patterns, {samples} samples"]),
    ("tt.bank.help_in", ["Pick the folder of an exported bank (the one with a .telebank file). It goes to the bank under the cursor if it is empty, or else to the first empty one. Nothing of the project is replaced.", "Elegí la carpeta de un banco exportado (la que tiene un archivo .telebank). Va al banco del cursor si está vacío, o si no al primero vacío. No reemplaza nada del proyecto."]),
    ("tt.bank.help_out", ["Pick the folder: the bank under the cursor goes into a folder of its own, with its 16 patterns, its 4 parts and, if copied, its samples (with their slices) in samples/. Without copying, the file names the samples where they are.", "Elegí la carpeta: el banco del cursor queda en una carpeta propia, con sus 16 patterns, sus 4 parts y, si se copian, sus samples (con sus slices) en samples/. Sin copiarlos, el archivo nombra los samples donde están."]),
    ("tt.bank.imported", ["bank imported into {bank}: {patterns} patterns, {samples} samples", "banco importado en {bank}: {patterns} patterns, {samples} samples"]),
    ("tt.bank.moved", ["bank {from} moved to {to}", "el banco {from} pasó a {to}"]),
    ("tt.bank.no_room", ["there is no empty bank left", "no queda un banco vacío"]),
    ("tt.bank.open_in", ["I  import bank", "I  importar banco"]),
    ("tt.bank.open_out", ["E  export bank", "E  exportar banco"]),
    ("tt.bank.pasted", ["bank pasted in {bank}: {patterns} patterns, {samples} samples", "banco pegado en {bank}: {patterns} patterns, {samples} samples"]),
    ("tt.bank.pick", ["mark the folder of an exported bank", "marcá la carpeta de un banco exportado"]),
    ("tt.bank.pool_full", ["the pool has no room for the {n} samples of the bank", "en el pool no entran los {n} samples del banco"]),
    ("tt.bank.replace", ["bank {bank} is not empty: {cmd}+v again replaces it", "el banco {bank} no está vacío: {cmd}+v otra vez lo reemplaza"]),
    ("tt.bank.title", ["bank", "banco"]),
    ("tt.bpm_title", ["sample tempo", "tempo del sample"]),
    (
        "tt.br.empty",
        [
            "no folders or audio files (.wav, .aif) here",
            "acá no hay carpetas ni archivos de audio (.wav, .aif)",
        ],
    ),
    ("tt.br.found", ["{n} of {of}", "{n} de {of}"]),
    (
        "tt.br.listen",
        [
            "space or click: listen through cue",
            "espacio o clic: escuchar por cue",
        ],
    ),
    (
        "tt.br.load_into",
        [
            "enter or double click: load into",
            "enter o doble clic: cargar en",
        ],
    ),
    ("tt.br.no_match", ["no name has that", "ningún nombre tiene eso"]),
    ("tt.br.places", ["places", "lugares"]),
    ("tt.br.pool", ["project pool", "pool del proyecto"]),
    ("tt.br.preview", ["preview", "vista previa"]),
    ("tt.br.project", ["project", "proyecto"]),
    ("tt.br.search", ["search", "buscar"]),
    ("tt.br.search_hint", ["type to filter", "escribí para filtrar"]),
    (
        "tt.br.sidecar",
        [
            "slices are saved next to the audio",
            "los slices se guardan junto al audio",
        ],
    ),
    (
        "tt.br.too_big",
        [
            "too big to preview: enter loads it",
            "muy grande para la vista previa: enter lo carga",
        ],
    ),
    (
        "tt.cfg_hint",
        ["↑↓ row · ←→ value · r name · esc closes", "↑↓ fila · ←→ valor · r nombre · esc cierra"],
    ),
    (
        "tt.chain_full",
        ["the chain is full", "la cadena está llena"],
    ),
    ("tt.chg.bar", ["bar", "compás"]),
    ("tt.chg.beat", ["beat", "negra"]),
    ("tt.chg.end", ["end", "fin"]),
    ("tt.chg.jump", ["jump", "jump"]),
    ("tt.chg.now", ["now", "ya"]),
    ("tt.clear_sample_done", ["sample slot freed", "slot de sample liberado"]),
    ("tt.clear_sample_q", ["? its sample slot is freed (cmd+z undoes it)", "? se libera su slot de sample (cmd+z lo deshace)"]),
    ("tt.clear_trigs_done", ["trigs erased", "trigs borrados"]),
    ("tt.clear_trigs_q", ["? all its trigs in this pattern are erased (cmd+z undoes it)", "? se borran todos sus trigs en este pattern (cmd+z lo deshace)"]),
    (
        "tt.confirm_keys",
        [
            "enter replace · any other key keep",
            "enter reemplazar · otra tecla conservar",
        ],
    ),
    (
        "tt.confirm_replace",
        ["replace the sample in", "¿reemplazar el sample de"],
    ),
    ("tt.copied", ["{p} copied", "{p} copiado"]),
    ("tt.drop_here", ["drop a .wav or .aif here, or click to pick one", "soltá un .wav o .aif acá, o hacé clic para elegir uno"]),
    (
        "tt.empty_slot",
        [
            "empty effect slot · enter: load an effect",
            "lugar de efecto vacío · enter: cargar un efecto",
        ],
    ),
    (
        "tt.fx_chain",
        [
            "click: pick · click again: change · drag: move · light or o: on/off · × or ⌫: remove · {cmd}+c/v: copy/paste",
            "clic: elegir · otro clic: cambiar · arrastrar: mover · luz u o: prender/apagar · × o ⌫: quitar · {cmd}+c/v: copiar/pegar",
        ],
    ),
    ("tt.fx_copied", ["copied effect", "copiado el efecto"]),
    ("tt.fx_copy_none", ["no effect chosen to copy", "no hay un efecto elegido para copiar"]),
    (
        "tt.fx_full",
        [
            "could not paste {fx}: the {n} fx slots of {track} are taken",
            "no se pudo pegar {fx}: los {n} slots de fx de {track} están ocupados",
        ],
    ),
    (
        "tt.fx_none",
        [
            "no effects in the chain: add one with +",
            "la cadena no tiene efectos: agregá uno con +",
        ],
    ),
    (
        "tt.fx_paste_midi",
        [
            "could not paste {fx}: {track} is a midi track, it has no effects",
            "no se pudo pegar {fx}: {track} es una pista midi, no tiene efectos",
        ],
    ),
    ("tt.fx_pasted", ["pasted effect", "pegado el efecto"]),
    ("tt.fx_pick", ["effect", "efecto"]),
    (
        "tt.fx_remove_q",
        [
            "remove {fx} from {track}? (cmd+z undoes it) · enter remove · any other key keep",
            "¿quitar {fx} de {track}? (cmd+z lo deshace) · enter quitar · otra tecla conservar",
        ],
    ),
    ("tt.fx_removed", ["removed", "quitado"]),
    ("tt.fx_switched_off", ["off: the sound goes past it", "apagado: el sonido pasa de largo"]),
    ("tt.fx_switched_on", ["on", "prendido"]),
    ("tt.grid_clear", ["CLEAR SLICES", "BORRAR SLICES"]),
    ("tt.grid_cleared", ["slices erased", "slices borrados"]),
    (
        "tt.grid_title",
        ["grid · equal slices", "rejilla · slices iguales"],
    ),
    (
        "tt.hint.arp",
        [
            "draw with the mouse · ←→ track · ⌥←→ step · ↑↓ semitone (shift octave) · enter retrig · shift enter on/off · shift ←→ rotate · ⌫ zero · shift ⌫ clear · wheel ±1 · shift tab",
            "dibujar con el ratón · ←→ pista · ⌥←→ paso · ↑↓ semitono (shift octava) · enter retrig · shift enter sí/no · shift ←→ girar · ⌫ cero · shift ⌫ limpiar · rueda ±1 · shift tab",
        ],
    ),
    (
        "tt.hint.browser",
        [
            "type to search · ↑↓ move · → open folder · ← back · tab places · space listen through cue · enter load into the track · esc close",
            "escribir busca · ↑↓ mover · → abrir carpeta · ← volver · tab lugares · espacio escuchar por cue · enter cargar en la pista · esc cerrar",
        ],
    ),
    (
        "tt.hint.knobs",
        [
            "←→ track · ⌥←→ knob · ↑↓ value (shift ×8) · enter retrig · drag/wheel · pgup/pgdn page · ⌫ reset · 2×click: tile knob · 2×click the number to type it · tab patterns · shift tab next area · l load sample · esc back",
            "←→ pista · ⌥←→ perilla · ↑↓ valor (shift ×8) · enter retrig · arrastrar/rueda · pgup/pgdn pág. · ⌫ inicial · 2×clic: perilla de la miniatura · 2×clic en la cifra para escribirla · tab patterns · shift tab otra zona · l cargar sample · esc volver",
        ],
    ),
    (
        "tt.hint.ot",
        [
            "↑↓ move · → open folder · ← back · enter open (or import the marked project) · g go · c copy report · s samples · o system · v volumes · tab import/export · esc close",
            "↑↓ mover · → abrir carpeta · ← volver · enter abrir (o importar el proyecto marcado) · g hacerlo · c copiar informe · s samples · o sistema · v volúmenes · tab importar/exportar · esc cerrar",
        ],
    ),
    (
        "tt.hint.patterns",
        [
            "tab back · arrows move · enter play/queue · shift+enter add to chain · ⌫ drop last · shift+⌫ clear chain · x chain · 1-4 part · c change · f sheet · r name · shift+b whole bank · shift+r bank name · shift+i/e/d import/export/delete bank · {cmd}+c/v copy · esc",
            "tab volver · flechas · enter tocar/encolar · shift+enter a la cadena · ⌫ quitar último · shift+⌫ vaciar cadena · x cadena · 1-4 part · c cambio · f ficha · r nombre · shift+b banco entero · shift+r nombre del banco · shift+i/e/d importar/exportar/eliminar banco · {cmd}+c/v copiar · esc",
        ],
    ),
    (
        "tt.hint.roll",
        [
            "←→ track · ⌥←→ step · ↑↓ row · enter retrig · shift enter place/remove · click a cell · {cmd}+click hear it · e select · shift ⌥←→ rotate · r zoom · [ ] page · shift ←→ length · wheel scroll · v view · shift tab",
            "←→ pista · ⌥←→ paso · ↑↓ fila · enter retrig · shift enter poner/quitar · clic en una celda · {cmd}+clic la escucha · e elegir · shift ⌥←→ girar · r zoom · [ ] página · shift ←→ largo · rueda desplazar · v vista · shift tab",
        ],
    ),
    (
        "tt.hint.roll_select",
        [
            "drag a box to select · shift+click add/remove · drag a note to move them all · del delete · esc deselect · e draw · {cmd}+click hear it · shift ⌥←→ rotate · r zoom · v view",
            "arrastrar un recuadro elige · shift+clic suma/saca · arrastrar una nota mueve todas · supr borra · esc suelta · e dibujar · {cmd}+clic la escucha · shift ⌥←→ girar · r zoom · v vista",
        ],
    ),
    (
        "tt.hint.seq",
        [
            "←→ ↑↓ track · ⌥←→ step · enter retrig · shift enter trig · k plock · del clear · [ ] page · shift ←→ length · { } pattern · t scale · d ×2 · {cmd}+c/v step or page · v view",
            "←→ ↑↓ pista · ⌥←→ paso · enter retrig · shift enter trig · k plock · supr borrar · [ ] página · shift ←→ largo · { } pattern · t escala · d ×2 · {cmd}+c/v paso o pág. · v vista",
        ],
    ),
    (
        "tt.hint.wave",
        [
            "←→ track · ⌥←→ slice · ↑↓ zoom · shift ←→ start · shift ↑↓ end · g grid · o loop · u quant · b tempo · a split · del remove · enter retrig · shift enter use · click play from the start · {cmd}+click play from here · double-click add · shift+drag move · shift+scroll ←→ slide · shift+scroll ↑↓ length",
            "←→ pista · ⌥←→ slice · ↑↓ zoom · shift ←→ inicio · shift ↑↓ fin · g rejilla · o loop · u espera · b tempo · a partir · supr quitar · enter retrig · shift enter usar · clic toca desde el inicio · {cmd}+clic toca desde ahí · doble clic agrega · shift+arrastrar mover · shift+desplazar ←→ correr · shift+desplazar ↑↓ largo",
        ],
    ),
    ("tt.input_hint", ["one = mono · two = stereo · inp knob (amp) mixes", "una = mono · dos = estéreo · la perilla inp (amp) mezcla"]),
    ("tt.input_machine", ["now comes in:", "ahora entra:"]),
    ("tt.input_patch", ["same cables as in the patch bay (shift-tab)", "los mismos cables de la patchera (shift-tab)"]),
    ("tt.input_title", ["inputs mixed into", "entradas que se mezclan en"]),
    ("tt.keys_off", ["keys off: numbers play, letters are shortcuts", "teclado apagado: los números tocan, las letras son atajos"]),
    ("tt.keys_on", ["keys on: q to p fire slices 11-20 on audio, q w r t y i o are the sharps on midi", "teclado encendido: q a p disparan los slices 11-20 en audio, q w r t y i o son los sostenidos en midi"]),
    (
        "tt.lock_delete",
        ["↑↓ value · ⌫ delete", "↑↓ valor · ⌫ borrar"],
    ),
    ("tt.locks_in", ["p-locks in", "p-locks en"]),
    (
        "tt.loop_hint",
        [
            "loop from this point to the end of the slice",
            "loop desde ese punto hasta el fin del slice",
        ],
    ),
    (
        "tt.loop_hint2",
        [
            "shift+click: the same for every slice",
            "shift+clic: lo mismo en todos los slices",
        ],
    ),
    (
        "tt.loop_hint3",
        [
            "wave: shift+{cmd}+click sets it · shift+drag l",
            "onda: shift+{cmd}+clic lo pone · shift+arrastrar l",
        ],
    ),
    (
        "tt.loop_needs_slices",
        [
            "a loop belongs to a slice: slice the sample first (g grid)",
            "el loop es de un slice: primero hay que cortar el sample (g grid)",
        ],
    ),
    ("tt.loop_title", ["loop point", "punto de loop"]),
    ("tt.macro_free", ["free", "libre"]),
    ("tt.macro_pick", ["tile knob for {param}", "perilla de la miniatura para {param}"]),
    ("tt.macro_reset", ["back to its initial value", "volver al valor inicial"]),
    (
        "tt.max_slices",
        ["64 slices is the maximum", "64 slices es el máximo"],
    ),
    (
        "tt.menu_hint",
        ["click or enter picks · esc closes", "clic o enter elige · esc cierra"],
    ),
    ("tt.midi_input_hint", ["— none · thru: what comes in goes out live", "— ninguno · thru: lo que llega sale en vivo"]),
    ("tt.midi_input_title", ["MIDI CHANNEL HEARD BY", "CANAL MIDI QUE ESCUCHA"]),
    ("tt.moved", ["{n} samples were not where the project says and were found by name in a nearby folder: save to keep it that way", "{n} samples no estaban donde dice el proyecto y se encontraron por su nombre en una carpeta vecina: guardá para dejarlo así"]),
    ("tt.next_fx", ["next effect", "otro efecto"]),
    (
        "tt.no_empty",
        ["no track left for it", "no queda pista para él"],
    ),
    ("tt.no_inputs", ["no audio input open: pick one in config", "no hay entrada de audio abierta: elegila en config"]),
    ("tt.no_locks", ["none", "ninguno"]),
    ("tt.no_slice", ["no slice", "no hay slice"]),
    (
        "tt.no_slices",
        [
            "no slices yet: make them on the waveform (g grid)",
            "todavía no hay slices: se crean en la onda (g rejilla)",
        ],
    ),
    ("tt.notice.again", ["not empty: paste again to replace it", "no está vacío: pegá otra vez para reemplazarlo"]),
    ("tt.notice.copied", ["copied", "copiado"]),
    ("tt.notice.no_part", ["no part", "sin part"]),
    ("tt.notice.no_room", ["no room", "no entra"]),
    ("tt.notice.pasted", ["pasted", "pegado"]),
    (
        "tt.only_wav",
        ["only .wav and .aif files", "sólo archivos .wav y .aif"],
    ),
    ("tt.ot.copied", ["{n} samples copied", "{n} samples copiados"]),
    ("tt.ot.copied_log", ["report copied to the clipboard", "informe copiado al portapapeles"]),
    ("tt.ot.copy", ["c  copy report", "c  copiar informe"]),
    ("tt.ot.copy_in", ["copy into the project", "copiar al proyecto"]),
    ("tt.ot.copy_out", ["copy to AUDIO/", "copiar a AUDIO/"]),
    ("tt.ot.export", ["export", "exportar"]),
    ("tt.ot.export_as", ["export here as", "exportar acá como"]),
    ("tt.ot.exported", ["exported to {dir}: {patterns} patterns, {samples} samples", "exportado en {dir}: {patterns} patterns, {samples} samples"]),
    ("tt.ot.help_in", ["Pick the folder of an Octatrack project (the one with project.work). It replaces what this teletrack has: parts, patterns, scenes and the sample pool. Slices are saved next to each sample.", "Elegí la carpeta de un proyecto del Octatrack (la que tiene project.work). Reemplaza lo que tiene este teletrack: parts, patterns, scenes y el pool de samples. Los slices se guardan junto a cada sample."]),
    ("tt.ot.help_out", ["Pick the folder (an Octatrack set): the project goes into a folder of its own and, if copied, the samples into AUDIO/. Only the first 16 banks and 64 steps of each track go.", "Elegí la carpeta (un set del Octatrack): el proyecto queda en su propia carpeta y, si se copian, los samples en AUDIO/. Van los primeros 16 bancos y los 64 pasos de cada pista."]),
    ("tt.ot.import", ["import", "importar"]),
    ("tt.ot.imported", ["imported: {patterns} patterns, {samples} samples", "importado: {patterns} patterns, {samples} samples"]),
    ("tt.ot.keep", ["leave them where they are", "dejarlos donde están"]),
    ("tt.ot.kept", ["{n} samples keep the slices they already had in teletrack", "{n} samples conservan los slices que ya tenían en teletrack"]),
    ("tt.ot.missing", ["{n} samples are missing from disk", "{n} samples no están en el disco"]),
    ("tt.ot.no_file", ["{n} samples without a file (built-in or missing) stay out", "{n} samples sin archivo (de fábrica o que faltan) quedan afuera"]),
    ("tt.ot.open_in", ["i  import octatrack", "i  importar octatrack"]),
    ("tt.ot.open_out", ["e  export octatrack", "e  exportar octatrack"]),
    ("tt.ot.pick", ["mark the folder of an Octatrack project", "marcá la carpeta de un proyecto del Octatrack"]),
    ("tt.ot.samples", ["samples", "samples"]),
    ("tt.ot.save_first", ["save the project first: the samples are copied into its folder", "guardá primero el proyecto: los samples se copian a su carpeta"]),
    ("tt.ot.system", ["made for", "armado para"]),
    ("tt.ot.working_in", ["importing", "importando"]),
    ("tt.ot.working_out", ["exporting", "exportando"]),
    ("tt.pads_mutes", ["pads: mutes of the 16 tracks", "pads: mutes de las 16 pistas"]),
    ("tt.pads_slices", ["pads: slices of the track; bottom row, the tracks", "pads: slices de la pista; la fila de abajo, las pistas"]),
    ("tt.pads_steps", ["pads: the sequence", "pads: la secuencia"]),
    ("tt.page_copied", ["copied page", "copiada la página"]),
    (
        "tt.page_pasted",
        ["pasted into page", "pegado en la página"],
    ),
    ("tt.paste_none", ["nothing to paste: copy a pattern or a bank first", "no hay nada para pegar: copiá antes un pattern o un banco"]),
    ("tt.paste_pick", ["what was copied is a pattern: choose its place in the bank", "lo copiado es un pattern: elegí su lugar en el banco"]),
    ("tt.paste_pool_full", ["nothing pasted: the pool has no room for its {n} samples", "no se pegó: en el pool no entran sus {n} samples"]),
    ("tt.pasted", ["pasted in {p}", "pegado en {p}"]),
    ("tt.pasted_no_part", ["pasted in {p} without its part: the {n} of bank {bank} are in use", "pegado en {p} sin su part: las {n} del banco {bank} están en uso"]),
    ("tt.pasted_part", ["pasted in {p} with its part ({n})", "pegado en {p} con su part ({n})"]),
    ("tt.plock", ["plock", "plock"]),
    ("tt.pt.chain", ["chain", "cadena"]),
    ("tt.pt.chain_clear", ["clear chain", "vaciar cadena"]),
    (
        "tt.pt.chain_empty",
        [
            "shift+enter adds the pattern",
            "shift+enter agrega el pattern",
        ],
    ),
    (
        "tt.pt.chain_help",
        [
            "on plays the list in a loop · off ignores it",
            "on toca la lista en bucle · off la ignora",
        ],
    ),
    ("tt.pt.chain_sel", ["chain selection", "encadenar elegidos"]),
    (
        "tt.pt.chain_sel_hint",
        [
            "or shift+enter: plays them from the first",
            "o shift+enter: los toca desde el primero",
        ],
    ),
    ("tt.pt.change", ["change", "cambia"]),
    ("tt.pt.color", ["colour", "color"]),
    ("tt.pt.length", ["length", "largo"]),
    ("tt.pt.name", ["name", "nombre"]),
    ("tt.pt.per_pattern", ["per pattern", "por pattern"]),
    ("tt.pt.per_track", ["per track", "por pista"]),
    (
        "tt.pt.playing",
        [
            "green: playing · yellow: queued",
            "verde: suena · amarillo: en cola",
        ],
    ),
    ("tt.pt.save", ["save", "guardar"]),
    ("tt.pt.scale", ["scale", "escala"]),
    ("tt.pt.speed", ["speed", "velocidad"]),
    ("tt.pt.start", ["next starts", "el que sigue"]),
    (
        "tt.pt.stopped",
        [
            "enter: select · double-click too",
            "enter: elegir · doble clic también",
        ],
    ),
    ("tt.rec_busy", ["a take is already running", "ya hay una toma en curso"]),
    ("tt.rec_empty", ["nothing was recorded", "no se grabó nada"]),
    ("tt.rec_gaps", ["with gaps", "con huecos"]),
    ("tt.rec_has_sample", ["already has a sample: CLEAR frees the slot", "ya tiene un sample: CLEAR libera el slot"]),
    ("tt.rec_has_trigs", ["already has trigs: CLEAR in the sequencer erases them", "ya tiene trigs: CLEAR del secuenciador los borra"]),
    ("tt.rec_lost", ["the take was lost: the audio engine did not answer", "la toma se perdió: el motor de audio no contestó"]),
    ("tt.rec_no_input", ["choose its INPUT first", "primero elegile la entrada (INPUT)"]),
    ("tt.rec_no_midi_in", ["choose its MIDI INPUT channel first", "primero elegile el canal MIDI de entrada (INPUT)"]),
    ("tt.rec_notes", ["notes recorded", "notas grabadas"]),
    ("tt.rec_pool_full", ["the sample pool is full", "el pool de samples está lleno"]),
    ("tt.rec_quant_title", ["RECORDING STARTS AND ENDS ON (STEPS)", "LA GRABACIÓN EMPIEZA Y TERMINA CADA (PASOS)"]),
    ("tt.reset_audio", ["? its sample, trigs and settings are cleared (cmd+z undoes it)", "? se borran su sample, sus trigs y su configuración (cmd+z lo deshace)"]),
    ("tt.reset_done", ["reset", "reseteada"]),
    ("tt.reset_keys", ["enter reset · any other key keep", "enter resetear · otra tecla conservar"]),
    ("tt.reset_midi", ["? its sequence and settings are cleared (cmd+z undoes it)", "? se borran su secuencia y su configuración (cmd+z lo deshace)"]),
    ("tt.reset_q", ["reset", "¿resetear"]),
    ("tt.scene_arm", ["scene for {side}: click a number · {side} or esc releases", "scene para {side}: clic en un número · {side} o esc suelta"]),
    ("tt.scene_copied", ["copied from scene", "copiados de la scene"]),
    (
        "tt.scene_paste_kind",
        [
            "could not paste: the p-locks of an audio track do not fit a midi track, nor the other way round",
            "no se pudo pegar: los p-locks de una pista de audio no van en una midi, ni al revés",
        ],
    ),
    ("tt.scene_pasted", ["pasted into scene", "pegados en la scene"]),
    ("tt.sequencer", ["sequencer", "secuenciador"]),
    ("tt.start.first", ["step 1", "paso 1"]),
    ("tt.start.keep", ["position", "posición"]),
    ("tt.take_bad_name", ["write a name (without / or :)", "escribí un nombre (sin / ni :)"]),
    ("tt.take_exists", ["already exists: choose another name", "ya existe: elegí otro nombre"]),
    ("tt.take_hint", ["enter saves · esc cancels", "enter guarda · esc cancela"]),
    ("tt.take_saved", ["take saved", "toma guardada"]),
    ("tt.take_title", ["SAVE THE TAKE AS", "GUARDAR LA TOMA COMO"]),
    ("tt.tile_bank", ["bank", "banco"]),
    ("tt.tile_ptn", ["pattern of bank {bank}", "pattern del banco {bank}"]),
    ("tt.tile_scene", ["scene for side {side}", "scene para el lado {side}"]),
    ("tt.tile_trigs", ["trigs of {track}", "trigs de {track}"]),
    ("tt.trig_copied", ["copied step", "copiado el paso"]),
    (
        "tt.trig_paste_kind",
        [
            "a step of an audio track does not go into a midi one, nor the other way",
            "un paso de una pista de audio no va en una midi, ni al revés",
        ],
    ),
    ("tt.trig_pasted", ["pasted into step", "pegado en el paso"]),
    ("vst.assign_hint", ["no knobs yet: press assign and touch a control in the plugin's window", "todavía sin perillas: apretá assign y tocá un control en la ventana del plugin"]),
    ("vst.assigning", ["assigning: every control you touch in the plugin's window becomes a knob · click a knob and backspace removes it · assign again to finish", "asignando: cada control que toques en la ventana del plugin pasa a ser una perilla · clic en una perilla y backspace la quita · assign de nuevo para terminar"]),
    ("vst.bad_value", ["the plugin does not take that value", "el plugin no acepta ese valor"]),
    ("vst.effects", ["effects", "efectos"]),
    ("vst.empty", ["no plugins: config → rescan", "sin plugins: config → rescan"]),
    ("vst.failed", ["did not load", "no cargaron"]),
    ("vst.instruments", ["instruments", "instrumentos"]),
    ("vst.knobs_full", ["the panel is full: 12 knobs (remove one with backspace)", "el panel está lleno: 12 perillas (quitá una con backspace)"]),
    ("vst.menu", ["vst plugin…", "plugin vst…"]),
    ("vst.name_hint", ["name · enter saves (empty: preset_01) · esc cancels", "nombre · enter guarda (vacío: preset_01) · esc cancela"]),
    ("vst.never", ["never scanned: press rescan", "nunca se escaneó: apretá rescan"]),
    ("vst.no_folder", ["no custom folder chosen", "sin carpeta propia elegida"]),
    ("vst.no_presets", ["no presets saved", "sin presets guardados"]),
    ("vst.no_program", ["no preset with number", "no hay preset número"]),
    ("vst.no_vendor", ["(no brand)", "(sin marca)"]),
    ("vst.not_loaded", ["the plugin did not load", "el plugin no cargó"]),
    ("vst.save_first", ["save the project first: presets go in its folder", "guardá primero el proyecto: los presets van en su carpeta"]),
    ("vst.saved", ["preset saved", "preset guardado"]),
    ("vst.scanning", ["scanning…", "escaneando…"]),
    ("vst.side", ["{side}: what you set on a knob is its value on this side · backspace frees it", "{side}: lo que pongas en una perilla es lo que vale de este lado · backspace la suelta"]),
];

/// El texto de `key` en el idioma actual (o la clave misma si no existe).
pub fn t(key: &'static str) -> &'static str {
    text(current(), key)
}

/// El texto de `key` en un idioma dado (o la clave misma si no existe).
pub fn text(lang: Lang, key: &'static str) -> &'static str {
    match TABLE.binary_search_by_key(&key, |e| e.0) {
        Ok(i) => {
            let [en, other] = TABLE[i].1;
            if lang == Lang::Es && !other.is_empty() {
                other
            } else {
                en
            }
        }
        Err(_) => key,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_sorted_and_english_is_complete() {
        assert!(
            TABLE.windows(2).all(|w| w[0].0 < w[1].0),
            "TABLE tiene que estar ordenada por clave"
        );
        assert!(TABLE.iter().all(|e| !e.1[0].is_empty()));
    }

    #[test]
    fn falls_back_to_the_key_and_knows_locale_codes() {
        assert_eq!(t("no.such.key"), "no.such.key");
        assert!(set_code("es_AR.UTF-8") && current() == Lang::Es);
        assert_eq!(t("channel"), "canal");
        assert!(set_code("EN") && t("channel") == "channel");
        assert!(!set_code("xx"));
    }
}
