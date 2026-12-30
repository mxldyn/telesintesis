#!/usr/bin/env python3
"""Arma los proyectos que se filman: `film-project.py DEMO CARPETA PROYECTO`.

Copia los de las capturas (`.demo/project`) y, si se pide, arma `hero.teleproj`, el del
video del inicio: dos teletracks con samples sintetizados acá mismo, 120 BPM,
en la menor. No usa audio de nadie."""
import math, random, re, shutil, struct, sys, wave
from pathlib import Path

demo, out = Path(sys.argv[1]), Path(sys.argv[2])
shutil.rmtree(out, ignore_errors=True)
shutil.copytree(demo, out)
for f in out.glob("*.teleproj"):
    # La salida de audio de la filmación, no la de esta máquina.
    text = re.sub(r'(?m)^patch_out = .*$', 'patch_out = "speakers"', f.read_text())
    # Y el principal más bajo, para que nada sature.
    f.write_text(re.sub(r'(\[composer\.main\]\nvolume = )\d+', r'\g<1>46', text))

if len(sys.argv) < 4 or sys.argv[3] != "hero.teleproj":
    sys.exit()

SR = 44100
TAU = 2 * math.pi
rng = random.Random(7)
samples = out / "hero"
samples.mkdir()


def save(name, data, peak=0.9):
    top = max(abs(x) for x in data) or 1
    # Los últimos 5 ms bajan a cero: sin clic.
    tail = int(SR * 0.005)
    n = len(data)
    data = [x / top * peak * min(1, (n - i) / tail) for i, x in enumerate(data)]
    with wave.open(str(samples / name), "w") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(b"".join(struct.pack("<h", int(x * 32767)) for x in data))


def lowpass(data, cutoff):
    """Dos polos; `cutoff` en Hz, fijo o una función del tiempo."""
    a = b = 0.0
    res = []
    for i, x in enumerate(data):
        k = 1 - math.exp(-TAU * (cutoff(i / SR) if callable(cutoff) else cutoff) / SR)
        a += k * (x - a)
        b += k * (a - b)
        res.append(b)
    return res


def highpass(data, cutoff):
    return [x - y for x, y in zip(data, lowpass(data, cutoff))]


def noise(seconds):
    return [rng.uniform(-1, 1) for _ in range(int(SR * seconds))]


def saw(freq, i):
    return 2 * ((freq * i / SR) % 1) - 1


def hz(note):
    return 440 * 2 ** ((note - 69) / 12)


def kick():
    phase, data = 0.0, []
    for i in range(int(SR * 0.42)):
        t = i / SR
        phase += TAU * (47 + 190 * math.exp(-t * 34)) / SR
        data.append(math.tanh(1.6 * math.sin(phase)) * math.exp(-t * 7.5) + 0.25 * math.exp(-t * 900))
    return data


def clap():
    body = highpass(noise(0.32), 900)
    return [x * ((math.exp(-(t % 0.011) * 260) if t < 0.033 else 0.9 * math.exp(-(t - 0.033) * 17))) for x, t in ((x, i / SR) for i, x in enumerate(body))]


def hat(decay, seconds):
    return [x * math.exp(-i / SR * decay) for i, x in enumerate(highpass(highpass(noise(seconds), 7000), 7000))]


def rim():
    return [(math.sin(TAU * 1720 * i / SR) + 0.6 * math.sin(TAU * 820 * i / SR)) * math.exp(-i / SR * 75) for i in range(int(SR * 0.09))]


def add(buf, at, sound, gain):
    for i, x in enumerate(sound):
        if at + i < len(buf):
            buf[at + i] += x * gain


K, C, H, O, R = kick(), clap(), hat(75, 0.08), hat(13, 0.26), rim()
save("kick.wav", K)
save("clap.wav", C, 0.7)
save("hat.wav", H, 0.5)
save("open hat.wav", O, 0.5)
save("rim.wav", R, 0.5)

# Dos compases de batería rota, para cortar en slices.
brk = [0.0] * (SR * 4)
for step, sound, gain in [(0, K, 0.9), (3, K, 0.6), (10, K, 0.8), (16, K, 0.9), (19, K, 0.5), (22, K, 0.7), (26, K, 0.8), (4, C, 0.6), (12, C, 0.6), (20, C, 0.6), (28, C, 0.6), (31, C, 0.3), (7, R, 0.4), (14, R, 0.4), (25, R, 0.4)]:
    add(brk, int(step * SR / 8), sound, gain)
for step in range(32):
    add(brk, int((step + (0.14 if step % 2 else 0)) * SR / 8), O if step % 8 == 6 else H, 0.32 if step % 2 == 0 else 0.18)
save("break.wav", brk, 0.8)

# Bajo: un la grave que los p-locks afinan.
f = hz(33)
bass = [math.tanh(1.3 * math.sin(TAU * f * i / SR) + 0.35 * saw(f, i)) * math.exp(-i / SR * 5) * min(1, i / 120) for i in range(int(SR * 0.45))]
save("bass.wav", lowpass(bass, lambda t: 220 + 1500 * math.exp(-t * 16)), 0.85)


def chord(notes, seconds, env, cutoff):
    data = []
    for i in range(int(SR * seconds)):
        x = sum(saw(hz(n) * d, i + 137 * j) for j, n in enumerate(notes) for d in (0.996, 1.0, 1.0045))
        data.append(x / len(notes) / 3 * env(i / SR))
    return lowpass(data, cutoff)


# La menor con novena: el golpe y el colchón (cuatro segundos: dos compases).
save("chord.wav", chord([57, 60, 64, 67, 71], 0.5, lambda t: math.exp(-t * 7) * min(1, t * 400), lambda t: 500 + 3200 * math.exp(-t * 11)), 0.7)
save("pad.wav", chord([45, 57, 60, 64, 71], 4.0, lambda t: min(1, t / 0.9) * min(1, (4 - t) / 0.5), lambda t: 480 + 420 * math.sin(math.pi * t / 4)), 0.6)
pluck = [(math.sin(TAU * hz(69) * i / SR + 2.2 * math.exp(-i / SR * 20) * math.sin(TAU * hz(69) * 2 * i / SR))) * math.exp(-i / SR * 9) * min(1, i / 60) for i in range(int(SR * 0.45))]
save("pluck.wav", pluck, 0.6)


def channel(ch, **k):
    lines = ["[[composer.channels]]", f"ch = {ch}"]
    lines += [f'{a} = "{b}"' if isinstance(b, str) else f"{a} = {b}" for a, b in k.items()]
    return "\n".join(lines + (['send_a_to = "ch 15"', 'send_b_to = "ch 16"'] if ch < 15 else []))


def machine(name, tracks, scenes=()):
    """`tracks`: (sample, params, {paso: locks})."""
    text = [f"[{name}]", 'last_pattern = "A01"', "version = 7", "pool = [" + ", ".join(f'"hero/{s}.wav"' for s, _, _ in tracks) + "]"]
    text += [f"[[{name}.parts]]", "part = 1", "scene_a = 1", "scene_b = 2"]
    for i, (_, params, _) in enumerate(tracks):
        text += [f"[[{name}.parts.tracks]]", f"track = {i + 1}", f"[{name}.parts.tracks.params]", f"smpl = {i}"] + [f"{k} = {v}" for k, v in params.items()]
    for scene, track, locks in scenes:
        text += [f"[[{name}.parts.scenes]]", f"scene = {scene}", f"track = {track}", "locks = { " + ", ".join(f"{k} = {v}" for k, v in locks.items()) + " }"]
    text += [f"[[{name}.patterns]]", "pattern = 1", "part = 1", "length = 16"]
    for i, (_, _, trigs) in enumerate(tracks):
        for step, locks in sorted(trigs.items()):
            text += [f"[[{name}.patterns.trigs]]", f"track = {i + 1}", f"step = {step}"]
            if locks:
                text.append("locks = { " + ", ".join(f"{k} = {v}" for k, v in locks.items()) + " }")
    return "\n".join(text)


on = lambda *steps: {s: {} for s in steps}
tuned = lambda notes: {s: ({"ptch": 64 + n} if n else {}) for s, n in notes.items()}
drums = machine("teletrack", [
    ("kick", {}, on(1, 5, 9, 13)),
    ("clap", {"vol": 90}, on(5, 13)),
    ("hat", {"vol": 80}, on(1, 2, 4, 6, 8, 9, 10, 12, 14, 16)),
    ("open hat", {"vol": 72}, on(3, 7, 11, 15)),
    ("rim", {"vol": 70, "pan": 84}, on(4, 7, 12)),
    ("break", {"vol": 70}, {}),
])
synths = machine("teletrack-2", [
    ("bass", {}, tuned({1: 0, 3: 0, 4: 12, 7: 0, 9: 3, 11: 3, 12: 10, 15: 7})),
    ("chord", {"vol": 84}, tuned({4: 0, 7: 0, 12: 0})),
    ("pluck", {"vol": 74, "pan": 44}, tuned({1: 0, 4: 7, 6: 10, 9: 3, 11: 12, 14: 7, 16: 3})),
    ("pad", {"vol": 80}, on(1)),
], [(2, 1, {"ptch": 76}), (2, 3, {"ptch": 76, "vol": 100})])
fx = lambda name: f'[[composer.channels.fx]]\nplugin = "tele.{name}"\n[composer.channels.fx.params]\nmix = 100.0\nwet = 1.0'
(out / "hero.teleproj").write_text("\n\n".join([
    '[composer]\nmachines = ["teletrack", "teletrack-2"]\npatch_out = "speakers"\ntempo = 120.0\nroutes = []\nexternal = []',
    channel(1, input="teletrack", volume=84, send_a=14),
    channel(2, input="teletrack-2", volume=70, send_a=46, send_b=30),
    *[channel(n, volume=70) for n in range(3, 6)],
    *[channel(n) for n in range(6, 15)],
    channel(15, name="REVERB") + "\n" + fx("reverb"),
    channel(16, name="DELAY", send_a_to="ch 15") + "\n" + fx("delay"),
    "[composer.main]\nvolume = 42",
    drums, synths,
]) + "\n")
