//! Archivos armados acá, con valores inventados: los de un aparato de verdad
//! no están en el repositorio. Para probar con los propios:
//! `DIGITONE=carpeta cargo test -p telefemme -- --ignored --nocapture digitone`.

use super::pack::build;
use super::*;

/// Un sonido del II con sus parámetros por número.
pub(crate) fn two(name: &str, set: &[(usize, u8, u8)]) -> Vec<u8> {
    let mut d = vec![0; 359];
    d[..4].copy_from_slice(&sound::MAGIC);
    d[7] = 2;
    d[12..12 + name.len()].copy_from_slice(name.as_bytes());
    for id in [1, 2, 3, 9, 10, 11, 29, 30, 31, 40, 66, 67, 68, 69, 76, 95] {
        d[28 + 2 * id] = 64;
    }
    for (id, v) in [(34, 3), (35, 3), (37, 63), (84, 127), (88, 127), (97, 1), (98, 1), (99, 63)] {
        d[28 + 2 * id] = v;
    }
    d[28 + 2 * 36 + 1] = 120;
    for &(id, v, fine) in set {
        (d[28 + 2 * id], d[28 + 2 * id + 1]) = (v, fine);
    }
    d[246] = 2;
    d[355..].copy_from_slice(&[0xBA, 0xCE, 0xF0, 0x0C]);
    d
}

fn one(name: &str, set: &[(usize, u8, u8)]) -> Vec<u8> {
    let mut d = vec![0; 302];
    d[..4].copy_from_slice(&sound::MAGIC);
    d[7] = 5;
    d[12..12 + name.len()].copy_from_slice(name.as_bytes());
    for id in [1, 2, 5, 6, 15, 16, 24, 53, 65, 73, 74, 75, 76] {
        d[28 + 2 * id] = 64;
    }
    // Filtro LP2 y la banda abierta.
    (d[28 + 2 * 50], d[28 + 2 * 59]) = (1, 127);
    for &(id, v, fine) in set {
        (d[28 + 2 * id], d[28 + 2 * id + 1]) = (v, fine);
    }
    d[188] = 2;
    d[298..].copy_from_slice(&[0xBA, 0xCE, 0xF0, 0x0C]);
    d
}

fn values(d: &[u8]) -> impl Fn(Param) -> u8 + use<> {
    let v = sound::parse(d).expect("un sonido").raw.values();
    move |p| v[p as usize]
}

/// Un pattern del II en blanco y las partes que se le cambian.
struct Two(Vec<u8>);

impl Two {
    fn new() -> Self {
        let mut d = vec![0; 89_088];
        d[3] = 3;
        for t in d[4..4 + 16 * 1_187].as_chunks_mut::<1_187>().0 {
            t[0x100..0x480].fill(255);
            t[0x480..0x483].copy_from_slice(&[60, 100, 14]);
            (t[0x48D], t[0x48F]) = (16, 2);
        }
        d[0x4A34..0x15AD4].fill(255);
        d[0x15AD4 + 0x12..0x15AD4 + 0x1B].copy_from_slice(&[0x38, 0x40, 0, 16, 0, 1, 0, 0, 2]);
        Self(d)
    }

    fn track(&mut self, t: usize) -> &mut [u8] {
        &mut self.0[4 + t * 1_187..][..1_187]
    }

    fn flag(&mut self, t: usize, step: usize, flags: u16) {
        self.track(t)[2 * step..2 * step + 2].copy_from_slice(&flags.to_be_bytes());
    }

    fn note(&mut self, slot: usize, n: [u8; 6]) {
        self.flag(n[0] as usize, n[1] as usize, 0x0381);
        self.0[0x4A34 + 6 * slot..][..6].copy_from_slice(&n);
    }

    fn lock(&mut self, slot: usize, id: u8, t: u8, step: usize, v: [u8; 2]) {
        let l = &mut self.0[0x10A34 + 258 * slot..][..258];
        l[..2].copy_from_slice(&[id, t]);
        l[2 + 2 * step..][..2].copy_from_slice(&v);
    }
}

fn kit(name: &str, sounds: &[Vec<u8>]) -> Vec<u8> {
    let mut d = vec![0; 10_752];
    d[8..8 + name.len()].copy_from_slice(name.as_bytes());
    for t in 0..16 {
        d[0x1C + 2 * t] = 90;
        let blank = two("", &[]);
        d[60 + 359 * t..][..359].copy_from_slice(sounds.get(t).unwrap_or(&blank));
    }
    (d[5_824], d[5_826], d[5_848]) = (23, 1, 127);
    d
}

fn project(patterns: &[(usize, Two, Vec<u8>)], pool: &[Vec<u8>]) -> Vec<u8> {
    let mut d = vec![0; 12_889_604];
    for p in 0..128 {
        let (a, b) = match patterns.iter().find(|x| x.0 == p) {
            Some((_, a, b)) => (a.0.clone(), b.clone()),
            None => (Two::new().0, kit("KIT 1", &[])),
        };
        d[0x200 + p * 89_088..][..89_088].copy_from_slice(&a);
        d[0xAE_0200 + p * 10_752..][..10_752].copy_from_slice(&b);
    }
    for (i, s) in pool.iter().enumerate() {
        d[0xC3_0200 + 10_756 + 359 * i..][..359].copy_from_slice(s);
    }
    d
}

/// Un proyecto chico, como sale de Transfer.
pub(crate) fn sample_project() -> Vec<u8> {
    let mut p = Two::new();
    p.note(0, [0, 0, 36, 255, 255, 0]);
    p.note(1, [0, 4, 48, 90, 30, (-5i8) as u8]);
    // Un hueco en la lista no la corta.
    p.note(3, [0, 4, 55, 90, 30, 0]);
    p.flag(0, 6, 0x0800);
    p.lock(0, 74, 0, 6, [50, 0]);
    p.lock(1, 74, 0, 4, [20, 0]);
    p.lock(2, 34, 0, 4, [2, 0]);
    let t = p.track(0);
    (t[0x100 + 4], t[0x180], t[0x200 + 6], t[0x400]) = (0x0C, 0, 40, 1);
    let sounds = [two("BASS", &[(46, 70, 0), (74, 100, 0)])];
    let pool = [two("PAD", &[(74, 30, 0)]), two("LEAD", &[(46, 70, 0), (74, 90, 0)])];
    build::zip(&[("manifest.json", b"{}".to_vec()), ("dir/project", build::container(&project(&[(17, p, kit("SONG", &sounds))], &pool), true))], true)
}

#[test]
fn a_project_brings_its_patterns_to_their_places_with_kit_locks_and_sounds() {
    let got = read(&sample_project()).unwrap();
    assert_eq!((got.model, got.whole, got.tempo), (Gen::Two, true, Some(120.0)));
    assert_eq!(got.patterns.len(), 1, "los que están como nacen no se traen");
    assert_eq!(got.sounds.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["PAD", "LEAD", "BASS"]);
    let (id, p) = &got.patterns[0];
    assert_eq!((*id, p.name.as_str(), p.length, p.per_track, p.speed), (17, "SONG", 16, false, DEFAULT_SPEED));
    let t = &p.tracks[0];
    assert_eq!((t.name.as_str(), t.level, t.values[Param::LevA as usize], t.values[Param::Len as usize]), ("BASS", 90, 70, 8));
    // Paso 1: el sonido LEAD, sólo en lo que cambia, y fuera de FILL.
    assert_eq!(t.trigs[0].notes()[0], NoteEv::new(36));
    assert_eq!((t.trigs[0].locks[Param::Freq as usize], t.trigs[0].locks[Param::LevA as usize], t.trigs[0].locks[Param::Cond as usize]), (90, NO_LOCK, COND_NOT_FILL));
    // Paso 5: acorde, microtiming, condición 2:3, filtro y una relación que acá no hay.
    let s = &t.trigs[4];
    assert_eq!(s.notes().iter().map(|n| (n.note, n.vel, n.micro)).collect::<Vec<_>>(), [(48, 90, -5), (55, 90, 0)]);
    assert_eq!(len_steps(s.notes()[0].len), Some(2.0));
    assert_eq!(cond_label(s.locks[Param::Cond as usize]), "2:3");
    let c = |p: Param| synth_value(t, s, p);
    assert_eq!(c(Param::Freq), 20);
    assert_eq!(RATIO_C[c(Param::RatC) as usize] + (c(Param::OfsC) as f32 - 64.0) / 64.0, 0.75);
    assert_eq!((t.trigs[6].kind, t.trigs[6].locks[Param::Freq as usize], t.trigs[6].locks[Param::Prob as usize]), (TrigKind::Lock, 50, 40));
    // El eco: TIME 24, que es una corchea con puntillo.
    assert_eq!((delay_steps(p.sends[Send::DelTime as usize]), p.sends[Send::DelPing as usize], p.sends[Send::RevDamp as usize]), (3.0, 127, 0));
    assert_eq!(got.misses, Misses::default());
}

fn synth_value(t: &Track, s: &Trig, p: Param) -> u8 {
    crate::synth::resolve(&t.values, &s.locks, p)
}

#[test]
fn what_does_not_come_across_is_counted_with_its_place() {
    let mut p = Two::new();
    for n in 0..9 {
        p.note(n, [0, 2, 40 + n as u8, 255, 255, 0]);
    }
    p.note(9, [1, 0, 60, 255, 255, 0]);
    p.note(10, [2, 0, 60, 255, 255, 0]);
    // Menos en la vuelta 1:3; y una condición a la vez que FILL.
    p.track(0)[0x102] = 0x0B;
    (p.track(1)[0x100], p.track(1)[0x180]) = (4, 1);
    let (mut wave, mut midi, mut comb) = (two("WAVE", &[]), two("M", &[]), two("COMB", &[]));
    (wave[244], midi[244], comb[245], comb[331]) = (1, 4, 3, 1);
    let mut d = build::message(0x15, 0x50, 2, &[p.0, kit("", &[comb, wave, midi])].concat());
    d.extend([0xF0, 0x41, 0xF7]);
    let got = read(&d).unwrap();
    assert!(!got.whole);
    let m = |x| got.misses.count(&x);
    assert_eq!([m(Miss::Chord), m(Miss::Condition), m(Miss::TwoConditions)], [1, 1, 1]);
    assert_eq!([m(Miss::Machine("WAVETONE")), m(Miss::Midi), m(Miss::Filter("COMB-")), m(Miss::Arp)], [1, 1, 1, 1]);
    let pat = &got.patterns[0].1;
    assert_eq!((got.patterns[0].0, pat.tracks[2].level, pat.tracks[2].trigs[0].count), (2, 0, 1));
    assert_eq!(pat.tracks[1].trigs[0].locks[Param::Cond as usize], COND_FILL);
    assert!(got.misses.lines().iter().any(|l| l.contains("a03 t1 · 3")), "{:?}", got.misses.lines());
}

#[test]
fn the_same_sound_reads_the_same_from_both_generations() {
    // Nivel de A, filtro LP4, seno a FREQ, las relaciones y el centro de MIX.
    let a = one("X", &[(18, 3, 0), (19, 16, 0), (20, 0, 159), (21, 50, 0), (30, 61, 0), (50, 3, 0), (51, 80, 0), (7, 51, 0), (15, 90, 0), (13, 1, 0), (74, 70, 0), (60, 5, 0), (71, 63, 0), (70, 1, 0)]);
    let mut b = two("X", &[(34, 3, 0), (35, 16, 0), (36, 0, 159), (37, 50, 0), (46, 61, 0), (74, 80, 0), (13, 74, 0), (29, 90, 0), (25, 1, 0), (67, 70, 0), (87, 5, 0)]);
    b[245] = 1;
    assert_eq!(sound::parse(&a).unwrap().gene, Gen::One);
    let (va, vb) = (values(&a), values(&b));
    for p in ALL_PARAMS {
        assert_eq!(va(p), vb(p), "{p:?}");
    }
    assert_eq!((va(Param::Filt), va(Param::LevA), lfo_target(0, va(Param::Dst1))), (1, 61, Some(Param::Freq)));
    // 79 = 4·19 + 3; y 4,25 es 4 más 0,25, más los 6/64 que ya tenía.
    assert_eq!((RATIO_B[va(Param::RatB1) as usize], RATIO_B[va(Param::RatB2) as usize]), (2.0, 1.0));
    assert_eq!((RATIO_A[va(Param::RatA) as usize], va(Param::OfsA)), (4.0, 64 + 16 + 6));
}

#[test]
fn octaves_modes_and_old_filters_land_where_they_mean_the_same() {
    let mut d = two("X", &[(97, 0, 0), (99, 64, 0), (82, 100, 0)]);
    d[251] = -60i8 as u8;
    let v = values(&d);
    assert_eq!((v(Param::Oct), v(Param::Tune), v(Param::Mode), v(Param::Port), v(Param::Fkey)), (0, TUNE_MAX - 12, 1, 1, 127));
    for (kind, filt, ty, freq) in [(0, 0, 0, 127), (1, 0, 0, 70), (2, 0, 127, 70), (3, 1, 0, 70)] {
        let v = values(&one("X", &[(50, kind, 0), (51, 70, 0)]));
        assert_eq!((v(Param::Filt), v(Param::Type), v(Param::Freq)), (filt, ty, freq), "TYPE {kind}");
    }
}

#[test]
fn a_pattern_of_the_first_digitone_reads_its_chords_and_its_conditions() {
    let mut d = vec![0; 18_432];
    d[3] = 11;
    for t in d[4..4 + 8 * 976].as_chunks_mut::<976>().0 {
        t[0x80..0x100].fill(255);
        t[0x140..0x180].fill(255);
        t[0x180..0x380].iter_mut().step_by(8).for_each(|n| *n = 255);
        t[0x380..0x3C0].fill(255);
        t[0x3C2..0x3C5].copy_from_slice(&[60, 100, 14]);
        (t[0x3CC], t[0x3CD]) = (32, 2);
    }
    d[0x1E84..0x4724].fill(255);
    d[0x4724 + 0x12..0x4724 + 0x1B].copy_from_slice(&[0x3C, 0, 0, 1, 0, 16, 0, 1, 2]);
    let t = &mut d[4..4 + 976];
    (t[1], t[3], t[5]) = (1, 1, 2);
    t[0x180..0x183].copy_from_slice(&[48, 7, (-12i8) as u8]);
    (t[0x140], t[0x141]) = (31, 6);
    // Un p-lock de FREQ, con el número del primero, en el paso 3.
    d[0x1E84..0x1E86].copy_from_slice(&[51, 0]);
    d[0x1E86 + 4..0x1E86 + 6].copy_from_slice(&[33, 0]);
    d[4 + 4 * 976 + 1] = 1;
    let mut k = vec![0; 2_560];
    for i in 0..4 {
        k[0x1C + 302 * i..][..302].copy_from_slice(&one("KEYS", &[(51, 70, 0)]));
    }
    // El menú VOICE: dos voces propias, una de más para el unísono.
    k[0x7F9..0x7FC].copy_from_slice(&[2, 1, 75]);
    let got = read(&build::message(0x0D, 0x50, 0, &[d, k].concat())).unwrap();
    let p = &got.patterns[0].1;
    let t = &p.tracks[0];
    let v = |p: Param| t.values[p as usize];
    assert_eq!((v(Param::Vcs), v(Param::Uni), v(Param::Sprd), p.tracks[1].values[Param::Vcs as usize]), (2, 1, 75, 0));
    assert_eq!((p.per_track, p.length, CHANGES[p.change as usize], t.length, got.tempo), (true, 0, 16, 32, Some(128.0)));
    assert_eq!(t.trigs[0].notes().iter().map(|n| n.note).collect::<Vec<_>>(), [48, 55, 36]);
    assert_eq!(cond_label(t.trigs[0].locks[Param::Cond as usize]), "2:2");
    assert_eq!((t.trigs[1].notes()[0], t.trigs[1].locks[Param::Prob as usize]), (NoteEv::FOLLOW, 19));
    assert_eq!((t.trigs[2].kind, t.trigs[2].locks[Param::Freq as usize]), (TrigKind::Lock, 33));
    assert_eq!((p.tracks[4].level, p.tracks[4].trigs[0].kind, got.misses.count(&Miss::Midi)), (0, TrigKind::Note, 1));
}

#[test]
fn lengths_and_conditions_go_through_their_whole_list() {
    for (b, steps) in [(0, 0.125), (14, 1.0), (30, 2.0), (46, 4.0), (62, 8.0), (78, 16.0), (94, 32.0), (110, 64.0), (126, 128.0)] {
        assert_eq!(len_steps(pattern::length(b)), Some(steps), "{b}");
    }
    assert_eq!(pattern::length(127), LEN_INF);
    let names: Vec<String> = (0..=255).filter_map(pattern::condition).map(cond_label).collect();
    assert_eq!(names[..12], ["PRE", "!PRE", "NEI", "!NEI", "1ST", "!1ST", "LST", "!LST", "1:2", "2:2", "1:3", "2:3"]);
    assert_eq!((names.len(), names.last().unwrap().as_str()), (8 + 35, "8:8"));
}

#[test]
fn a_loose_sound_opens_and_what_is_not_from_a_digitone_says_so() {
    let body = [vec![0, 0, 0, 2, 0], two("LEAD", &[])].concat();
    let got = read(&build::container(&body, false)).unwrap();
    assert_eq!((got.sounds.len(), got.sounds[0].name.as_str(), got.patterns.len()), (1, "LEAD", 0));
    assert_eq!(read(b"hola"), Err("tf.dn.not_one"));
    let mut broken = build::container(&body, true);
    broken[60] ^= 4;
    assert_eq!(read(&broken), Err("tf.dn.damaged"));
    let mut wave = two("W", &[]);
    wave[244] = 1;
    assert_eq!(read(&build::message(0x15, 0x53, 0, &wave)), Err("tf.dn.nothing"));
}

#[test]
fn bytes_out_of_range_never_panic() {
    let mut seed = 1u32;
    let mut noise = |n: usize| -> Vec<u8> {
        (0..n)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 24) as u8
            })
            .collect()
    };
    for (product, size, kit, n, at, len) in [(0x15, 89_088, 10_752, 16, 60, 359), (0x0D, 18_432, 2_560, 4, 0x1C, 302)] {
        for _ in 0..3 {
            let mut d = noise(size + kit);
            d[..4].copy_from_slice(&[0, 0, 0, 3]);
            for i in 0..n {
                let s = &mut d[size + at + i * len..][..len];
                s[..4].copy_from_slice(&sound::MAGIC);
                s[len - 4..].copy_from_slice(&[0xBA, 0xCE, 0xF0, 0x0C]);
            }
            let got = read(&build::message(product, 0x50, 0, &d)).unwrap();
            for t in &got.patterns[0].1.tracks {
                let ok = |v: &Values, none: bool| ALL_PARAMS.iter().all(|&p| v[p as usize] <= p.max() || none && v[p as usize] == NO_LOCK);
                assert!(ok(&t.values, false) && t.trigs.iter().all(|s| ok(&s.locks, true)));
                assert!(t.trigs.iter().flat_map(|s| s.notes()).all(|e| e.len == NO_LOCK || e.len <= LEN_INF));
            }
        }
    }
}

/// Con archivos de verdad: cuenta lo que se lee de cada uno.
#[test]
#[ignore = "usa los archivos de la carpeta DIGITONE"]
fn digitone_files_of_a_folder() {
    let mut dirs = vec![std::path::PathBuf::from(std::env::var("DIGITONE").expect("DIGITONE=carpeta"))];
    while let Some(dir) = dirs.pop() {
        for path in std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()) {
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x))) {
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                match read(&std::fs::read(&path).unwrap()) {
                    Ok(i) => {
                        let trigs = i.patterns.iter().flat_map(|p| &p.1.tracks).flat_map(|t| &t.trigs).filter(|t| t.kind != TrigKind::Off).count();
                        println!("{name}: {:?}, {} patterns, {trigs} trigs, {} sonidos, {:?}", i.model, i.patterns.len(), i.sounds.len(), i.misses.lines());
                        let track = i.patterns.iter().flat_map(|p| p.1.tracks.iter().map(move |t| (p, t))).find(|(_, t)| !t.is_silent());
                        if let Some(((_, p), t)) = track {
                            let trig = t.trigs.iter().find(|t| t.kind != TrigKind::Off).unwrap();
                            println!("    «{}» {} pasos a {}, pista {} a {}: {:?}", p.name.as_str(), p.length, SPEEDS[p.speed as usize].0, t.length, SPEEDS[t.speed as usize].0, trig.notes());
                        }
                        levels(&i.sounds);
                    }
                    Err(e) => println!("{name}: {e}"),
                }
            }
        }
    }
}

/// Cuánto suena cada uno con nuestro motor: los mudos y los que saturan.
fn levels(sounds: &[Preset]) {
    use crate::synth::{BlockCtx, CONTROL, Lfo, Mix, NoteOn, Voice};
    let mut peaks: Vec<(f32, &str)> = sounds
        .iter()
        .map(|p| {
            let mut v = Voice::default();
            v.start(&NoteOn::new(0, 60, 0.8, 24_000), &p.values, &EMPTY_LOCKS, &[Lfo::new(5); LFOS], None, 48_000.0);
            let mut peak = 0.0f32;
            for _ in 0..48_000 / CONTROL {
                let mut mix = Mix::SILENT;
                v.render(&mut mix, CONTROL, &BlockCtx { tempo: 120.0, level: 1.0, a4: 440.0 });
                peak = mix.main[0].iter().fold(peak, |a, x| a.max(x.abs()));
            }
            (peak, p.name.as_str())
        })
        .collect();
    peaks.sort_by(|a, b| a.0.total_cmp(&b.0));
    if let (true, Some(top)) = (peaks.len() > 20, peaks.last()) {
        println!("    pico: medio {:.2}, mayor {top:?}; casi mudos: {:?}", peaks[peaks.len() / 2].0, peaks.iter().filter(|p| p.0 < 0.02).collect::<Vec<_>>());
    }
}

/// TOCAR: lo que suena una pista importada con una lista de notas, para medir
/// contra el aparato. `PROJ`, `PAT`, `TRK` (desde 0), `EV` («ms b0 b1 b2» por
/// renglón), `SECS`, `OUT` (crudo, estéreo) y `SET` («clave=valor,…»).
#[test]
#[ignore = "para medir contra un Digitone"]
fn render_a_track_of_a_project() {
    use tele_core::{MidiBuffer, MidiEvent, MidiMsg, ProcessContext, Transport};
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let (pat, trk): (usize, usize) = (env("PAT").parse().unwrap(), env("TRK").parse().unwrap());
    let import = read(&std::fs::read(env("PROJ")).unwrap()).unwrap();
    let p = import.patterns.iter().find(|p| p.0 == pat).unwrap().1.clone();
    for job in env("JOBS").split(';').filter(|j| !j.is_empty()) {
        // «salida:eventos:clave=valor,…»
        let mut f = job.split(':');
        let (out, ev, set) = (f.next().unwrap(), f.next().unwrap(), f.next().unwrap_or(""));
        let (mut rt, mut ui) = crate::new();
        rt.prepare(48_000.0, 512);
        ui.put_pattern(0, p.clone());
        ui.select_track(trk);
        for kv in set.split(',').filter(|s| !s.is_empty()) {
            let (k, v) = kv.split_once('=').unwrap();
            if let Some(s) = ALL_SENDS.into_iter().find(|s| s.key() == k) {
                ui.set_send(s, v.parse().unwrap());
                continue;
            }
            if k == "level_of_track" {
                ui.set_level(trk, v.parse().unwrap());
                continue;
            }
            if k == "fx" {
                // El bloque de efectos de un kit, en hexadecimal.
                let mut kit = vec![0; 0x4D4];
                kit.extend((0..v.len() / 2).map(|i| u8::from_str_radix(&v[2 * i..2 * i + 2], 16).unwrap()));
                let all = super::pattern::sends(Gen::One, &kit).unwrap();
                println!("VALORES fx {}", ALL_SENDS.iter().map(|s| format!("{}={}", s.key(), all[*s as usize])).collect::<Vec<_>>().join(" "));
                ALL_SENDS.iter().for_each(|&s| ui.set_send(s, all[s as usize] as i32));
                continue;
            }
            let p = *ALL_PARAMS.iter().find(|p| p.key() == k).unwrap_or_else(|| panic!("{k}"));
            ui.set_param(trk, p, v.parse().unwrap());
        }
        if set.is_empty() {
            let v = p.tracks[trk].values;
            println!("VALORES {}", ALL_PARAMS.iter().map(|p| format!("{}={}", p.key(), p.show(v[*p as usize]))).collect::<Vec<_>>().join(" "));
        }
        let events: Vec<(usize, MidiMsg)> = std::fs::read_to_string(ev)
            .unwrap()
            .lines()
            .map(|l| {
                let w: Vec<&str> = l.split_whitespace().collect();
                let b = |i: usize| u8::from_str_radix(w[i], 16).unwrap();
                ((w[0].parse::<f64>().unwrap() * 48.0) as usize, MidiMsg::new(&[b(1), b(2), b(3)]).unwrap())
            })
            .collect();
        let total = (env("SECS").parse::<f64>().unwrap() * 48_000.0) as usize;
        let (mut raw, mut at) = (Vec::new(), 0);
        while at < total {
            let (mut l, mut r) = ([0.0; 512], [0.0; 512]);
            let midi: Vec<MidiEvent> = events.iter().filter(|e| (at..at + 512).contains(&e.0)).map(|e| MidiEvent { frame: (e.0 - at) as u32, msg: e.1 }).collect();
            let t = Transport { sample_rate: 48_000.0, tempo: env("TEMPO").parse().unwrap_or(120.0), playing: false, beat: 0.0, beats_per_frame: 0.0 };
            rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &midi, midi_out: &mut MidiBuffer::default() });
            raw.extend(l.iter().zip(&r).flat_map(|(a, b)| [*a, *b]).flat_map(f32::to_le_bytes));
            at += 512;
        }
        std::fs::write(out, raw).unwrap();
    }
}

/// Una nota de cada sonido de una lista, con sus efectos y sin ellos. `LIST`:
/// «salida pattern pista nota velocity ms» por renglón; `SET` y `SECS`, como arriba.
#[test]
#[ignore = "para medir contra un Digitone"]
fn render_many_sounds_of_a_project() {
    use tele_core::{MidiBuffer, MidiEvent, MidiMsg, ProcessContext, Transport};
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let import = read(&std::fs::read(env("PROJ")).unwrap()).unwrap();
    let total = (env("SECS").parse::<f64>().unwrap() * 48_000.0) as usize;
    for l in std::fs::read_to_string(env("LIST")).unwrap().lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        let n = |i: usize| w[i].parse::<usize>().unwrap();
        let (trk, note, vel, off) = (n(2), n(3) as u8, n(4) as u8, n(5) * 48);
        let p = &import.patterns.iter().find(|p| p.0 == n(1)).unwrap().1;
        let (mut rt, mut ui) = crate::new();
        rt.prepare(48_000.0, 512);
        ui.put_pattern(0, Arc::clone(p));
        for kv in env("SET").split(',').chain(w.get(6).into_iter().flat_map(|s| s.split(','))).filter(|s| !s.is_empty()) {
            let (k, v) = kv.split_once('=').unwrap();
            let v: u8 = v.parse().unwrap();
            match (ALL_SENDS.into_iter().find(|s| s.key() == k), ALL_PARAMS.iter().find(|p| p.key() == k)) {
                (Some(s), _) => ui.set_send(s, v as i32),
                (_, Some(&p)) => ui.set_param(trk, p, v),
                _ => ui.set_level(trk, v as i32),
            }
        }
        let (mut raw, mut at) = (Vec::new(), 0);
        while at < total {
            let (mut l, mut r) = ([0.0; 512], [0.0; 512]);
            let midi: Vec<MidiEvent> = [(0, MidiMsg::note_on(trk as u8, note, vel)), (off, MidiMsg::note_off(trk as u8, note))]
                .into_iter().filter(|e| (at..at + 512).contains(&e.0)).map(|e| MidiEvent { frame: (e.0 - at) as u32, msg: e.1 }).collect();
            let t = Transport { sample_rate: 48_000.0, tempo: 120.0, playing: false, beat: 0.0, beats_per_frame: 0.0 };
            rt.process(&mut ProcessContext { audio_in: tele_core::AudioIn::NONE, transport: &t, out_l: &mut l, out_r: &mut r, midi_in: &midi, midi_out: &mut MidiBuffer::default() });
            raw.extend(l.iter().zip(&r).flat_map(|(a, b)| [*a, *b]).flat_map(f32::to_le_bytes));
            at += 512;
        }
        std::fs::write(w[0], raw).unwrap();
    }
}

/// Lo que hay en los patterns de un proyecto (`PROJ`) cuyo nombre o número
/// contenga `FIND`: tempo, efectos, valores y trigs.
#[test]
#[ignore = "para medir contra un Digitone"]
fn list_the_patterns_of_a_project() {
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let import = read(&std::fs::read(env("PROJ")).unwrap()).unwrap();
    println!("tempo {:?}", import.tempo);
    for (id, p) in &import.patterns {
        let who = format!("{} «{}»", pattern_name(*id), p.name.as_str());
        println!("{who} {id}: largo {} vel {} por pista {}", p.length, SPEEDS[p.speed as usize].0, p.per_track);
        if env("FIND").is_empty() || !who.contains(&env("FIND")) {
            continue;
        }
        println!("  fx {}", ALL_SENDS.iter().map(|s| format!("{}={}", s.key(), p.sends[*s as usize])).collect::<Vec<_>>().join(" "));
        for (k, t) in p.tracks.iter().enumerate().take(4) {
            println!("  T{} «{}» nivel {} largo {}: {}", k + 1, t.name.as_str(), t.level, t.length, ALL_PARAMS.iter().map(|p| format!("{}={}", p.key(), t.values[*p as usize])).collect::<Vec<_>>().join(" "));
            for (s, trig) in t.trigs.iter().enumerate().filter(|t| t.1.kind != TrigKind::Off) {
                let locks: Vec<_> = ALL_PARAMS.iter().filter(|p| trig.locks[**p as usize] != NO_LOCK).map(|p| format!("{}={}", p.key(), trig.locks[*p as usize])).collect();
                println!("    {} {:?} {:?} {}", s + 1, trig.kind, trig.notes(), locks.join(" "));
            }
        }
    }
}
