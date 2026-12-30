#!/usr/bin/env python3
"""Pasa a los `.tele` de los samples de un proyecto de teletrack la espera de
disparo a mano (TRIGQUANTIZATION de cada slot del proyecto de Octatrack).

uso: ot2quant.py <carpeta del proyecto OT> <archivo .teleproj> [--dry]

El valor del OT: -1 (o 255) = DIRECT, 0 = PAT.LEN, 1.. = 1, 2, 3, 4, 6, 8, 12,
16, 24, 32, 48, 64, 96, 128, 192, 256 pasos. En el `.tele` se guarda `quant`:
ausente = FREE, 0 = el pattern, n = pasos. Si un archivo está en varios slots
con esperas distintas, gana el primero (como el tempo). Lo que el `.tele` ya
tiene (slices, tempo) no se toca."""
import os, re, sys

STEPS = [1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256]


def ot_to_file(v):
    """None = FREE, 0 = el pattern, n = pasos."""
    if v in (-1, 255):
        return None
    if v == 0:
        return 0
    return STEPS[v - 1]


def frames_of(path):
    sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
    import struct
    with open(path, 'rb') as f:
        big = f.read(12)[:4] == b'FORM'
        size = os.path.getsize(path)
        f.seek(12)
        ch = bits = None
        while f.tell() + 8 <= size:
            cid, ln = struct.unpack('>4sI' if big else '<4sI', f.read(8))
            at = f.tell()
            if cid == b'COMM':
                return struct.unpack('>hIh', f.read(8))[1]
            if cid == b'fmt ':
                d = f.read(16)
                ch, bits = struct.unpack('<H', d[2:4])[0], struct.unpack('<H', d[14:16])[0]
            if cid == b'data':
                return min(ln, size - at) // (ch * bits // 8)
            f.seek(at + ln + (ln & 1))
    raise ValueError(path)


def main():
    args = [a for a in sys.argv[1:] if not a.startswith('--')]
    dry = '--dry' in sys.argv
    if len(args) != 2:
        sys.exit(__doc__)
    ot_dir, proj = args
    text = open(os.path.join(ot_dir, 'project.work'), 'rb').read().decode('latin-1')
    quant = {}
    for m in re.finditer(r'\[SAMPLE\](.*?)\[/SAMPLE\]', text, re.S):
        kv = dict(l.split('=', 1) for l in m.group(1).strip().splitlines() if '=' in l)
        path, q = kv.get('PATH', ''), kv.get('TRIGQUANTIZATION', '')
        name = os.path.basename(path.replace('\\', '/'))
        if name and q.lstrip('-').isdigit():
            quant.setdefault(name, int(q))
    pool = re.search(r'^pool = (\[.*\])$', open(proj).read(), re.M)
    files = eval(pool.group(1))
    done = {'free': 0, 'set': 0, 'kept': 0, 'missing': 0}
    for audio in files:
        q = quant.get(os.path.basename(audio))
        if q is None:
            done['missing'] += 1
            continue
        want = ot_to_file(q)
        if want is None:
            done['free'] += 1
            continue
        side = audio + '.tele'
        if os.path.exists(side):
            old = open(side).read()
            if re.search(r'^quant = ', old, re.M):
                done['kept'] += 1
                continue
            if not old.endswith('\n'):
                old += '\n'
            new = old + 'quant = %d\n' % want
        else:
            new = '# ot2tele\nversion = 1\nframes = %d\nquant = %d\n' % (frames_of(audio), want)
        done['set'] += 1
        if not dry:
            open(side, 'w').write(new)
    print(len(files), 'samples;', done)


main()
