#!/usr/bin/env python3
"""Sintetiza los samples del proyecto de demostración de las capturas:
`demo-samples.py CARPETA`. No usa audio de nadie: todo sale de acá."""
import math, random, struct, sys, wave
from pathlib import Path

SR = 44100
out = Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)
random.seed(3)


def save(name, data):
    with wave.open(str(out / name), "w") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(b"".join(struct.pack("<h", int(max(-1, min(1, x)) * 30000)) for x in data))


def kick(n=int(SR * 0.45)):
    phase, data = 0.0, []
    for i in range(n):
        t = i / SR
        phase += 2 * math.pi * (45 + 160 * math.exp(-t * 28)) / SR
        data.append(math.sin(phase) * math.exp(-t * 7))
    return data


def snare(n=int(SR * 0.3)):
    return [random.uniform(-1, 1) * 0.7 * math.exp(-i / SR * 18) + math.sin(2 * math.pi * 190 * i / SR) * 0.5 * math.exp(-i / SR * 25) for i in range(n)]


def hat(n=int(SR * 0.09)):
    return [random.uniform(-1, 1) * math.exp(-i / SR * 60) * 0.6 for i in range(n)]


def clap(n=int(SR * 0.25)):
    return [random.uniform(-1, 1) * 0.7 * (math.exp(-((i / SR) % 0.012) * 300) if i / SR < 0.04 else math.exp(-(i / SR - 0.04) * 22)) for i in range(n)]


def mix(buf, at, sound, gain=1.0):
    for i, x in enumerate(sound):
        if at + i < len(buf):
            buf[at + i] += x * gain


save("kick.wav", kick())
save("snare.wav", snare())
save("hat.wav", hat())
save("clap.wav", clap())

# Una línea de bajo de dos compases a 120 BPM.
bass = []
for note in [36, 36, 48, 36, 39, 39, 51, 43] * 2:
    f = 440 * 2 ** ((note - 69) / 12)
    for i in range(int(SR * 0.25)):
        t = i / SR
        bass.append((2 * ((f * t) % 1) - 1) * 0.5 * math.exp(-t * 6) + 0.3 * math.sin(2 * math.pi * f * t) * math.exp(-t * 4))
save("bassline.wav", bass)

# Un break de dos compases, para cortar en slices.
brk = [0.0] * (SR * 4)
k, s, h = kick(), snare(), hat()
for step in range(16):
    at = int(step * SR * 0.25)
    if step % 4 == 0 or step in (6, 11):
        mix(brk, at, k, 0.9)
    if step % 8 == 4:
        mix(brk, at, s, 0.8)
    mix(brk, at, h, 0.5)
    mix(brk, at + int(SR * 0.125), h, 0.3)
save("break.wav", brk)

pad = [(math.sin(2 * math.pi * 110 * i / SR) + math.sin(2 * math.pi * 164.8 * i / SR) + math.sin(2 * math.pi * 220.5 * i / SR)) / 3 * min(1, i / SR) * min(1, (SR * 4 - i) / SR) for i in range(SR * 4)]
save("pad.wav", pad)
