#!/usr/bin/env python3
"""Hace que un WAV dé la vuelta: `loop-wav.py ARCHIVO`. Le saca el primer
segundo y lo funde con el último de lo que queda, recortado a segundos
enteros. Imprime cuántos quedaron."""
import array, sys, wave

path = sys.argv[1]
with wave.open(path) as w:
    params, rate, ch = w.getparams(), w.getframerate(), w.getnchannels()
    data = array.array("h", w.readframes(w.getnframes()))
one = rate * ch
seconds = len(data) // one - 1
pre, body = data[:one], data[one:one * (seconds + 1)]
at = len(body) - one
for i in range(one):
    t = (i // ch) / rate
    body[at + i] = int(body[at + i] * (1 - t) + pre[i] * t)
with wave.open(path, "wb") as w:
    w.setparams(params)
    w.writeframes(body.tobytes())
print(seconds)
