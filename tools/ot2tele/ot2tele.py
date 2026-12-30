"""Convierte un proyecto de Octatrack en un proyecto de telecomposer/teletrack.

uso: ot2tele.py <carpeta del proyecto OT> <carpeta AUDIO> <carpeta de salida> [--dry]
     ot2tele.py <carpeta del proyecto OT> <carpeta AUDIO> --scenes-into <archivo .teleproj> [--dry]
No copia audio: el pool apunta a los archivos donde están. Los slices y el
tempo de cada sample van a un `.tele` al lado del audio.

Con --scenes-into no arma un proyecto nuevo: le agrega las scenes (y cuáles
van en A y B) a las parts de uno ya importado que todavía no tienen ninguna,
sin tocar nada más (ni los `.tele`). El original queda en `<archivo>.bak`."""
import sys, os, struct, math, collections
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import otlib

args = sys.argv[1:]
into = None
if '--scenes-into' in args:
    i = args.index('--scenes-into')
    into = args[i + 1]
    del args[i:i + 2]
dry = '--dry' in args
args = [a for a in args if not a.startswith('--')]
if len(args) != (2 if into else 3):
    sys.exit(__doc__)
proj, audio_dir = args[:2]
out_dir = None if into else args[2]
name = os.path.basename(out_dir.rstrip('/')) if out_dir else ''
report = collections.Counter()
notes = collections.defaultdict(list)
SPEED = {0: '2x', 1: '3/2', 2: '1x', 3: '3/4', 4: '1/2', 5: '1/4', 6: '1/8'}

P = otlib.project(os.path.join(proj, 'project.work'))
M = otlib.markers(os.path.join(proj, 'markers.work'))
d256 = open(os.path.join(proj, 'project.256'), 'rb').read()


def frames_of(path):
    """Frames de un WAV o AIFF, leyendo sólo sus cabeceras."""
    with open(path, 'rb') as f:
        head = f.read(12)
        big = head[:4] == b'FORM'
        size = os.path.getsize(path)
        ch = bits = n = None
        while f.tell() + 8 <= size:
            cid, ln = struct.unpack('>4sI' if big else '<4sI', f.read(8))
            at = f.tell()
            if cid == b'COMM':
                ch, n, bits = struct.unpack('>hIh', f.read(8))
                return n
            if cid == b'fmt ':
                d = f.read(16)
                ch, bits = struct.unpack('<H', d[2:4])[0], struct.unpack('<H', d[14:16])[0]
            if cid == b'data':
                return min(ln, size - at) // (ch * bits // 8)
            f.seek(at + ln + (ln & 1))
    raise ValueError(path)


def slot_markers(typ, slot):
    if typ == 'FLEX':
        m = M['flex'][slot - 1]
    elif slot <= 128:
        m = M['static'][slot - 1]
    else:
        r = d256[(slot - 129) * 0x448:(slot - 128) * 0x448]
        n = struct.unpack('>I', r[1092:1096])[0]
        return {'trim': struct.unpack('>II', r[300:308]), 'count': n, 'slices': [struct.unpack('>III', r[312 + i * 12:324 + i * 12]) for i in range(n)]}
    return {'trim': m['trim'], 'count': m['count'], 'slices': m['slices'][:m['count']]}


# --- pool: un lugar por archivo ---
pool, pool_of, files = [], {}, {}
# Un slot cuyo archivo ya no está no entra al pool: queda como un slot vacío.
for key in list(P['slots']):
    path = P['slots'][key]['PATH'].replace('\\', '/')
    if not os.path.exists(os.path.join(audio_dir, os.path.basename(path))):
        notes['slots sin su archivo (fuera del pool)'].append('%s %d %s' % (key[0], key[1], path))
        del P['slots'][key]
for key in sorted(P['slots'], key=lambda k: (k[0] != 'STATIC', k[1])):
    kv = P['slots'][key]
    path = kv['PATH'].replace('\\', '/')
    if path not in files:
        files[path] = {'index': len(pool), 'slots': [], 'slices': [], 'order': {}, 'tempo': None, 'frames': None}
        pool.append(path)
    f = files[path]
    f['slots'].append(key)
    pool_of[key] = f['index']
assert len(pool) <= 127, len(pool)

for path, f in files.items():
    real = os.path.join(audio_dir, os.path.basename(path))
    f['real'] = real
    if not os.path.exists(real):
        notes['archivos que faltan'].append(path)
        continue
    f['frames'] = frames_of(real)
    for key in f['slots']:
        kv, m = P['slots'][key], slot_markers(*key)
        if 'quant' not in f and kv.get('TRIGQUANTIZATION', '').lstrip('-').isdigit():
            # Espera de los disparos a mano: -1 = FREE, 0 = el pattern, n = el n-ésimo largo en pasos.
            q = int(kv['TRIGQUANTIZATION'])
            f['quant'] = None if q < 0 or q > 16 else 0 if q == 0 else [1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256][q - 1]
        if f['tempo'] is None:
            if 'BPMx24' in kv:
                f['tempo'] = int(kv['BPMx24']) / 24
            elif 'TRIM_BARSx100' in kv and m['trim'][1] > m['trim'][0]:
                f['tempo'] = int(kv['TRIM_BARSx100']) / 100 * 4 * 60 * 44100 / (m['trim'][1] - m['trim'][0])
        sl = [(a, b) for a, b, _ in m['slices']]
        if sl and not f['slices']:
            f['slices'] = sl
        elif sl and sl != f['slices']:
            notes['slices distintos en dos slots del mismo archivo (queda el primero)'].append('%s slot %d' % (path, key[1]))
    # teletrack ordena los slices por su inicio: el índice del OT → el suyo.
    valid = [(a, b, i) for i, (a, b) in enumerate(f['slices']) if min(b, f['frames']) > a]
    valid.sort(key=lambda s: s[0] / f['frames'])
    f['order'] = {i: k for k, (_, _, i) in enumerate(valid)}
    f['sorted'] = [(a, min(b, f['frames'])) for a, b, _ in valid]


def clamp(v, lo, hi):
    return max(lo, min(hi, int(round(v))))


def pitch(v):
    semis = (v - 64) * 12 / 64
    whole = math.floor(semis + 0.5)
    return clamp(64 + whole, 40, 88), clamp(64 + (semis - whole) * 100, 14, 114)


def volume(level, amp, gain):
    """Nivel de pista + VOL de AMP (±12 dB supuestos) + ganancia del slot (0,5 dB por paso)."""
    db = (amp - 64) / 63 * 12 + (gain - 48) * 0.5
    return clamp(50 * level / 108 * 10 ** (db / 20), 0, 127)


def slice_of(key, strt):
    """Slice de teletrack (1..) para el STRT del OT en ese slot, o None."""
    f = files[P['slots'][key]['PATH'].replace('\\', '/')]
    if not f['order']:
        return None
    k = f['order'].get(min(strt >> 1, len(f['slices']) - 1))
    return None if k is None else k + 1


# --- LFOs ---
# El destino (PMTR) del OT es la posición del parámetro en sus páginas (la
# misma de los p-locks); el de teletrack, un número en la lista de la pista.
A_DEST = {'ptch': 1, 'fine': 2, 'strt': 3, 'len': 4, 'rate': 5, 'atk': 6, 'hold': 7, 'dec': 8, 'sus': 9, 'rel': 10, 'vol': 11, 'pan': 12}
M_DEST = {'note': 1, 'vel': 2, 'mlen': 3, 'not2': 4, 'not3': 5, 'not4': 6, 'tran': 7, 'cc1v': 8, 'cc2v': 9, 'arp_spd': 10, 'arp_rnge': 11, 'arp_nlen': 12}
OT_AUDIO = {0: 'ptch', 1: 'strt', 2: 'len', 3: 'rate', 12: 'atk', 13: 'hold', 14: 'dec', 15: 'vol', 16: 'pan'}
OT_MIDI = {0: 'note', 1: 'vel', 2: 'mlen', 3: 'not2', 4: 'not3', 5: 'not4', 12: 'tran', 15: 'arp_spd', 16: 'arp_rnge', 17: 'arp_nlen'}
OT_LFO = {6: 0, 9: 1, 7: 2, 10: 3}  # SPD1, DEP1, SPD2, DEP2
# Parámetro de teletrack (su lugar en el plugin) para cada uno del efecto del OT.
FX_PARAM = {4: {0: 0, 1: 1, 2: 2}, 8: {0: 0, 1: 3, 5: 4}, 20: {0: 0, 5: 2}, 21: {0: 0, 5: 2}, 22: {0: 0, 4: 1, 5: 2}}


def lfo_dest(pmtr, midi, fx):
    """(destino de teletrack, es el tono) o None si no hay equivalente."""
    if pmtr in OT_LFO:
        return (12 if midi else 44) + 1 + OT_LFO[pmtr], False
    if midi:
        k = OT_MIDI.get(pmtr)
        return (M_DEST[k], False) if k else None
    if pmtr in OT_AUDIO:
        return A_DEST[OT_AUDIO[pmtr]], pmtr == 0
    if 18 <= pmtr < 30:
        slot = (pmtr - 18) // 6
        n = FX_PARAM.get(fx[slot], {}).get((pmtr - 18) % 6)
        return None if n is None else (13 + slot * 8 + n, False)
    return None


def lfos(values, setup1, setup2, midi, fx, where):
    """Parámetros de los tres LFO, sólo de los que tienen profundidad."""
    out = {}
    for n in range(3):
        spd, dep, pmtr, wave, mult, trig = values[n], values[3 + n], setup1[n], setup1[3 + n], setup2[n], setup2[3 + n]
        if not dep:
            continue
        d = lfo_dest(pmtr, midi, fx)
        if d is None:
            notes['LFOs con un destino sin equivalente (no se importan)'].append('%s LFO%d destino %d' % (where, n + 1, pmtr))
            continue
        # En el OT el tono va de -12 a +12 en 127 pasos; en teletrack, de -24 a +24.
        k = 'lfo%d_' % (n + 1)
        out.update({k + 'spd': spd, k + 'dep': clamp(dep * 0.5, 1, 127) if d[1] else dep, k + 'dest': d[0], k + 'wave': min(wave, 18), k + 'mult': min(mult, 6), k + 'trig': min(trig, 7)})
        report['LFOs importados'] += 1
    return out


def lfo_locks(L, base, locks):
    """P-locks de velocidad y profundidad de los LFO que se importaron."""
    for i, k in ((6, 'lfo1_spd'), (7, 'lfo2_spd'), (8, 'lfo3_spd'), (9, 'lfo1_dep'), (10, 'lfo2_dep'), (11, 'lfo3_dep')):
        if L[i] != 255 and k[:5] + 'dest' in base:
            locks[k] = L[i]


def design(raw, at, t):
    """La onda dibujada de la pista: valores con signo y pasos en rampa."""
    vals = [max(-127, b - 256 if b > 127 else b) for b in raw[at + t * 16:at + t * 16 + 16]]
    m = raw[at + 128 + t * 2] << 8 | raw[at + 129 + t * 2]
    while vals and vals[-1] == 0:
        vals.pop()
    return vals, [i + 1 for i in range(16) if m >> i & 1]


def fx_params(f1, v1, f2, v2):
    """Parámetros de los efectos de teletrack que imitan a los del OT: el
    filtro (FX1) y el delay o la reverb (FX2); los demás no tienen."""
    out = {}
    if f1 == 4:
        out.update(fx1_hp=v1[0], fx1_lp=min(127, v1[0] + v1[1]), fx1_reso=v1[2])
    if f2 == 8:
        tm = clamp(((v2[0] + 1) / 8 - 0.125) / 15.875 * 127, 0, 127)
        out.update(fx2_time=tm, fx2_fb=min(v2[1], 127), fx2_mix=clamp(v2[5] * v2[2] / 127, 0, 127))
    elif f2 in (20, 21, 22):
        out.update(fx2_size=v2[0], fx2_mix=v2[5])
        if f2 == 22:
            out['fx2_damp'] = 127 - v2[4]
    return out


def audio_track(u, t):
    """(params, fx, contexto) de la pista de audio t de la part u; None si no se puede tocar."""
    m = u['machine'][t]
    ctx = {'machine': m, 'key': None}
    params, fx = {}, {}
    if m > 1:
        report['pistas thru/neighbor/pickup (sin sample: no se importan)'] += 1
        return None, None, ctx
    typ = 'STATIC' if m == 0 else 'FLEX'
    key = (typ, u['slots'][t][m] + 1)
    mp, ms = u['machine_params'][t][m], u['machine_setup'][t][m]
    amp, level = u['values'][t][1], u['volumes'][t][0]
    ctx.update(key=key if key in P['slots'] else None, typ=typ, slic=ms[1] == 1, strt=mp[1], level=level, amp=amp[3], tstr=ms[4], loop=ms[0])
    if ctx['key']:
        params.update(track_sample(ctx, ctx['key'], mp[1]))
    params['ptch'], params['fine'] = pitch(mp[0])
    params['rate'] = clamp(64 + (mp[3] - 64) * 64 / 63, 0, 128)
    params['atk'] = amp[0]
    if amp[2] == 127:
        params['hold'] = 127  # sin release, la nota no se apaga nunca
    else:
        params['hold'], params['dec'], params['sus'] = amp[1], amp[2], 0
    params['pan'] = amp[4]
    # efectos: lo que hay parecido
    f1, f2 = u['fx1'][t], u['fx2'][t]
    params.update(fx_params(f1, u['values'][t][2], f2, u['values'][t][3]))
    if f1 != 4:
        fx['fx1'] = 'none'
        report['FX1 sin equivalente (queda vacío)'] += f1 != 0
    if f2 in (20, 21, 22):
        fx['fx2'] = 'tele.reverb'
    elif f2 != 8:
        fx['fx2'] = 'none'
        report['FX2 sin equivalente (queda vacío)'] += f2 != 0
    ctx.update(fx=(f1, f2), fx_values=(u['values'][t][2], u['values'][t][3]))
    params.update(lfos(u['values'][t][0], u['setup'][t][0], u['setup'][t][4], False, (f1, f2), 'part %d T%d' % (u['id'] + 1, t + 1)))
    return params, fx, ctx


def track_sample(ctx, key, strt):
    """Lo que depende del sample que suena: slot, slice, modo, loop y volumen."""
    kv = P['slots'][key]
    f = files[kv['PATH'].replace('\\', '/')]
    out = {'smpl': pool_of[key]}
    sl = slice_of(key, strt) if ctx['slic'] else None
    out['slic'], out['strt'] = (sl, 0) if sl else (0, strt)
    if not sl and slot_markers(*key)['trim'][0] > 0:
        report['pistas sin slices con el inicio recortado (trim) en el OT: suenan desde el principio'] += 1
    ts = int(kv.get('TSMODE', 0)) if ctx['tstr'] == 1 else ctx['tstr']
    out['mode'] = {2: 3, 3: 2}.get(ts, 0)  # NORM → TONE, BEAT → BEAT
    lp = {0: 0, 1: int(kv.get('LOOPMODE', 0)), 2: 1, 3: 2}.get(ctx['loop'], 0)
    out['loop'], out['dir'] = (1 if lp else 0), (2 if lp == 2 else 0)
    out['vol'] = volume(ctx['level'], ctx['amp'], int(kv.get('GAIN', 48)))
    return out


def midi_track(u, t):
    v, s = u['midi_values'][t], u['midi_setup'][t]
    note, arp = v[0], v[2]
    off = lambda x: 0 if x >= 128 else x + 1
    p = {'chan': min(s[0][0], 16), 'bank': off(s[0][1]), 'prog': off(s[0][2]), 'sbnk': off(s[0][4]),
         'note': note[0], 'vel': max(1, note[1]), 'mlen': clamp(note[2], 1, 127),
         'not2': note[3], 'not3': note[4], 'not4': note[5],
         'tran': arp[0], 'leg': 1 if arp[1] else 0, 'arp': 1 if arp[2] else 0,
         'arp_spd': clamp(arp[3] + 1, 1, 96), 'arp_rnge': clamp(arp[4] + 1, 1, 8), 'arp_nlen': clamp(arp[5], 1, 127),
         'arp_len': clamp(s[2][2] + 1, 1, 16), 'cc1n': 0, 'cc2n': 0}
    if arp[2]:
        p['arp_mode'] = arp[2] - 1
    key = s[2][5]
    if key:
        p['key'], p['scale'] = (key - 1) // 12 + 1, (key - 1) % 12
    n = p['arp_len']
    seq = u['arp_seq'][t][:n]
    mutes = u['arp_mutes'][t]
    mask = mutes[0] << 8 | mutes[1]
    arp_off = [i + 1 for i in range(n) if not mask >> i & 1]
    p.update(lfos(v[1], s[1], s[5], True, (0, 0), 'part %d M%d' % (u['id'] + 1, t + 1)))
    return p, (seq if any(seq) else []), arp_off


def midi_locks(L):
    out = {}
    for i, k in ((0, 'note'), (1, 'vel'), (3, 'not2'), (4, 'not3'), (5, 'not4'), (12, 'tran')):
        if L[i] != 255:
            out[k] = max(1, L[i]) if k == 'vel' else L[i]
    if L[2] != 255: out['mlen'] = clamp(L[2], 1, 127)
    if L[13] != 255: out['leg'] = 1 if L[13] else 0
    if L[14] != 255:
        out['arp'] = 1 if L[14] else 0
        if L[14]: out['arp_mode'] = L[14] - 1
    if L[15] != 255: out['arp_spd'] = clamp(L[15] + 1, 1, 96)
    if L[16] != 255: out['arp_rnge'] = clamp(L[16] + 1, 1, 8)
    if L[17] != 255: out['arp_nlen'] = clamp(L[17], 1, 127)
    if any(x != 255 for x in L[18:30]):
        report['locks MIDI de CC/pitch bend (no se importan)'] += 1
    return out


def audio_locks(L, ctx, base):
    """Locks de un trig de audio; None si el trig no tiene qué tocar."""
    out = {}
    slot_lock = L[30] if ctx['machine'] == 0 else L[31]
    key = ctx['key']
    if slot_lock != 255:
        k = (ctx['typ'], slot_lock + 1)
        key = k if k in P['slots'] else None
        if key is None:
            report['trigs con lock a un slot vacío (se saltean)'] += 1
    if key is None:
        return None
    strt = L[1] if L[1] != 255 else ctx['strt']
    if key != ctx['key'] or L[1] != 255 or L[15] != 255:
        c = dict(ctx)
        if L[15] != 255: c['amp'] = L[15]
        s = track_sample(c, key, strt)
        for k, v in s.items():
            if base.get(k) != v:
                out[k] = v
    if L[0] != 255:
        out['ptch'], out['fine'] = pitch(L[0])
    if L[3] != 255: out['rate'] = clamp(64 + (L[3] - 64) * 64 / 63, 0, 128)
    if L[12] != 255: out['atk'] = L[12]
    if L[16] != 255: out['pan'] = L[16]
    lfo_locks(L, base, out)
    if any(x != 255 for x in L[18:30]):
        report['locks de audio de FX (no se importan)'] += 1
    return out


def scene_locks(L, ctx, base):
    """Locks de teletrack para lo que la scene del OT fija en una pista de
    audio. Lo que no tiene equivalente se cuenta y se deja."""
    out = {}
    if L[0] != 255:
        out['ptch'], out['fine'] = pitch(L[0])
    if L[1] != 255:
        sl = slice_of(ctx['key'], L[1]) if ctx['slic'] and ctx['key'] else None
        if ctx['slic']:
            # Un slice no se funde: en teletrack el crossfader no lo mueve.
            report['scenes con STRT sobre slices (no se importan)'] += sl is None
            if sl: out['slic'] = sl
        else:
            out['strt'] = L[1]
    if L[3] != 255: out['rate'] = clamp(64 + (L[3] - 64) * 64 / 63, 0, 128)
    lfo_locks(L, base, out)
    if L[12] != 255: out['atk'] = L[12]
    if L[13] != 255 and base.get('hold') != 127: out['hold'] = L[13]
    if L[14] != 255:
        if L[14] == 127: out['hold'] = 127
        elif base.get('hold') != 127: out['dec'] = L[14]
        else: report['scenes con REL en pistas sin release (no se importan)'] += 1
    if L[16] != 255: out['pan'] = L[16]
    # VOL y XVOL: el volumen de teletrack junta nivel, VOL y ganancia.
    if (L[15] != 255 or L[17] != 255) and ctx['key']:
        gain = int(P['slots'][ctx['key']].get('GAIN', 48))
        vol = volume(ctx['level'], L[15] if L[15] != 255 else ctx['amp'], gain)
        out['vol'] = 0 if L[17] == 0 else vol
    # FX: los valores del OT con los de la scene encima, traducidos; quedan
    # los que cambian.
    if any(x != 255 for x in L[18:30]):
        (f1, f2), (v1, v2) = ctx['fx'], ctx['fx_values']
        nv1 = [L[18 + i] if L[18 + i] != 255 else v1[i] for i in range(6)]
        nv2 = [L[24 + i] if L[24 + i] != 255 else v2[i] for i in range(6)]
        was, now = fx_params(f1, v1, f2, v2), fx_params(f1, nv1, f2, nv2)
        changed = {k: v for k, v in now.items() if was.get(k) != v}
        out.update(changed)
        lost = (any(L[18 + i] != 255 for i in range(6)) and f1 != 4) or (any(L[24 + i] != 255 for i in range(6)) and f2 not in (8, 20, 21, 22))
        report['scenes con locks de un FX sin equivalente (no se importan)'] += lost
    if any(L[i] != 255 for i in (2, 4, 5)):
        report['scenes con LEN o RTRG/RTIM (no se importan)'] += 1
    return out


def part_scenes(u, bases, where):
    """(scene_a, scene_b, [(scene, pista, locks)]) de una part del OT."""
    out = []
    for s in range(16):
        for t in range(8):
            L = u['scene_locks'][s][t]
            if all(x == 255 for x in L):
                continue
            params, ctx = bases[t]
            if params is None:
                report['scenes en pistas thru/neighbor/pickup (no se importan)'] += 1
                continue
            locks = scene_locks(L, ctx, params)
            if locks:
                out.append((s + 1, t + 1, locks))
                report['scene-pistas importadas'] += 1
    if any(x != 255 for x in u['scene_xlv']):
        notes['scenes con XLV, LEVEL o XDIR (no se importan)'].append(where)
    # 255 = sin elegir: como en una part nueva.
    a = u['scene_a'] + 1 if u['scene_a'] < 16 else 1
    b = u['scene_b'] + 1 if u['scene_b'] < 16 else 2
    return a, b, out


def timing_locks(tm, locks):
    micro, repeats, cond = tm
    if micro: locks['micro'] = clamp(64 + micro, 41, 87)
    if cond: locks['cond'] = min(cond, 64)
    if repeats: report['trigs con repeticiones (no se importan)'] += 1


# --- bancos ---
parts_out, patterns_out = [], []
for bn in range(1, 17):
    b = otlib.bank(os.path.join(proj, 'bank%02d.work' % bn))
    raw = open(os.path.join(proj, 'bank%02d.work' % bn), 'rb').read()
    used_parts = set()
    bases, midi_base = {}, {}
    for pi in range(4):
        u = b['unsaved'][pi]
        tracks, base = [], {}
        for t in range(8):
            params, fx, ctx = audio_track(u, t)
            base[t] = (params, ctx)
            part_at = otlib.PARTS_AT + pi * otlib.PART_SIZE
            wave, ramp = design(raw, part_at + 5899, t)
            if params is not None or wave:
                tracks.append({'track': t + 1, 'fx': fx or {}, 'params': params or {}, 'lfo_design': wave, 'lfo_ramp': ramp})
                report['ondas de LFO dibujadas'] += bool(wave)
        midi_base[pi] = {}
        for t in range(8):
            p, seq, arp_off = midi_track(u, t)
            midi_base[pi][t] = p
            wave, ramp = design(raw, part_at + 6043, t)
            report['ondas de LFO dibujadas'] += bool(wave)
            tracks.append({'track': 9 + t, 'fx': {}, 'params': p, 'arp': seq, 'arp_off': arp_off, 'lfo_design': wave, 'lfo_ramp': ramp})
        bases[pi] = base
        sa, sb, scenes = part_scenes(u, base, 'banco %d part %d' % (bn, pi + 1))
        parts_out.append({'bank': bn, 'part': pi + 1, 'name': b['part_names'][pi], 'tracks': tracks, 'scene_a': sa, 'scene_b': sb, 'scenes': scenes})
    for pn, p in enumerate(b['patterns']):
        pi = p['part']
        trigs, tracks = [], []
        per_track = p['scale_mode'] == 1
        for t in range(16):
            tr = p['audio'][t] if t < 8 else p['midi'][t - 8]
            length, speed = (tr['len'], tr['scale']) if per_track else (p['len'], p['scale'])
            if per_track and (length != 16 or speed != 2):
                tracks.append({'track': t + 1, 'length': length, 'speed': SPEED.get(speed, '1x')})
            steps = sorted(set(tr['trigger']) | set(tr['trigless']) | set(tr['plock']))
            for s in steps:
                if s >= length:
                    report['trigs más allá del largo de la pista (no suenan en el OT; se saltean)'] += 1
                    continue
                on = s in tr['trigger']
                L = tr['plocks'][s]
                if t < 8:
                    params, ctx = bases[pi][t]
                    if params is None:
                        report['trigs en pistas thru/neighbor/pickup (se saltean)'] += 1
                        continue
                    locks = audio_locks(L, ctx, params)
                    if locks is None:
                        report['trigs sobre un slot sin sample (buffers de grabación y vacíos; se saltean)'] += 1
                        continue
                    if any(tr['recorder']):
                        report['pistas-pattern con trigs de grabación (no se importan)'] += s == steps[0]
                else:
                    locks = midi_locks(L)
                    lfo_locks(L, midi_base[pi][t - 8], locks)
                    if not on:
                        report['trigs MIDI sin nota (sólo locks; se saltean)'] += 1
                        continue
                timing_locks(tr['timing'][s], locks)
                if not on and not locks:
                    continue
                report['trigs de audio' if t < 8 else 'trigs MIDI'] += on
                report['trigs de sólo locks (audio)'] += not on
                trigs.append({'track': t + 1, 'step': s + 1, 'on': on, 'locks': locks})
            if tr['swing_amount'] and tr['swing']:
                pass
        if not trigs:
            continue
        used_parts.add(pi)
        pat = {'bank': bn, 'pattern': pn + 1, 'part': pi + 1, 'per_track': per_track, 'tracks': tracks, 'trigs': trigs}
        if per_track:
            inf = p['pt_len_mult'] == 255
            pat['length'] = 0 if inf else p['pt_len']
            pat['speed'] = SPEED.get(p['pt_scale'], '1x')
            pat['change'] = 'bar'
        else:
            pat['length'], pat['speed'] = p['len'], SPEED.get(p['scale'], '1x')
        patterns_out.append(pat)
        report['patterns'] += 1
    notes['parts'].append('%d: %s' % (bn, ' '.join(b['part_names'][i] or '-' for i in sorted(used_parts) or [0])))

# --- salida ---
def tv(v):
    if isinstance(v, bool): return 'true' if v else 'false'
    if isinstance(v, (int, float)): return str(v)
    if isinstance(v, list): return '[' + ', '.join(tv(x) for x in v) + ']'
    if isinstance(v, dict): return '{ ' + ', '.join('%s = %s' % (k, tv(x)) for k, x in sorted(v.items())) + ' }'
    return '"' + str(v).replace('\\', '\\\\').replace('"', '\\"') + '"'

o = ['# Importado de un proyecto de Octatrack con ot2tele.py', '', '[teletrack]', 'version = 5', 'banks = 16', 'pool = [']
o += ['    %s,' % tv(p) for p in pool] + [']']
mutes = [i + 1 for i in range(8) if int(P['states'].get('TRACK_MUTE_MASK', 0)) >> i & 1] + [i + 9 for i in range(8) if int(P['states'].get('MIDI_TRACK_MUTE_MASK', 0)) >> i & 1]
if mutes: o.append('mutes = %s' % tv(mutes))
def scene_lines(part):
    lines = []
    for s, t, locks in part['scenes']:
        lines += ['', '[[teletrack.parts.scenes]]', 'scene = %d' % s, 'track = %d' % t, 'locks = %s' % tv(locks)]
    return lines


def inject(path):
    """Agrega las scenes a las parts de un .teleproj que no tienen ninguna."""
    lines = open(path).read().split('\n')
    want = {(p['bank'], p['part']): p for p in parts_out}
    heads = [i for i, l in enumerate(lines) if l.strip() == '[[teletrack.parts]]']
    done = collections.Counter()
    for h in reversed(heads):
        end = h + 1
        while end < len(lines):
            l = lines[end].strip()
            if l.startswith('[') and not (l.startswith('[teletrack.parts.') or l.startswith('[[teletrack.parts.')):
                break
            end += 1
        block = lines[h:end]
        keys = {}
        for l in block[1:]:
            if l.startswith('['):
                break
            if ' = ' in l:
                k, v = l.split(' = ', 1)
                keys[k.strip()] = v.strip()
        part = want.get((int(keys.get('bank', 1)), int(keys['part'])))
        if part is None or not part['scenes']:
            continue
        if any(l.strip() == '[[teletrack.parts.scenes]]' for l in block):
            done['parts que ya tenían scenes (no se tocan)'] += 1
            continue
        for i in range(h + 1, end):
            if lines[i].startswith('['):
                break
            if lines[i].startswith('scene_a = '): lines[i] = 'scene_a = %d' % part['scene_a']
            if lines[i].startswith('scene_b = '): lines[i] = 'scene_b = %d' % part['scene_b']
        while end > h and not lines[end - 1].strip():
            end -= 1
        lines[end:end] = scene_lines(part)
        done['parts con scenes agregadas'] += 1
        done['scene-pistas agregadas'] += len(part['scenes'])
    for k, v in sorted(done.items()): print('%6d  %s' % (v, k))
    if not dry:
        import shutil
        shutil.copyfile(path, path + '.bak')
        open(path, 'w').write('\n'.join(lines))


if into:
    for k, v in sorted(report.items()):
        if 'scene' in k: print('%6d  %s' % (v, k))
    for k, v in notes.items():
        if 'scene' in k: print(k + ':', '; '.join(v))
    inject(into)
    sys.exit(0)

for part in parts_out:
    o += ['', '[[teletrack.parts]]', 'bank = %d' % part['bank'], 'part = %d' % part['part'], 'scene_a = %d' % part['scene_a'], 'scene_b = %d' % part['scene_b']]
    for tr in part['tracks']:
        o += ['', '[[teletrack.parts.tracks]]', 'track = %d' % tr['track']]
        o += ['%s = %s' % (k, tv(v)) for k, v in sorted(tr['fx'].items())]
        if tr.get('arp'): o.append('arp = %s' % tv(tr['arp']))
        if tr.get('arp_off'): o.append('arp_off = %s' % tv(tr['arp_off']))
        if tr.get('lfo_design'): o.append('lfo_design = %s' % tv(tr['lfo_design']))
        if tr.get('lfo_ramp'): o.append('lfo_ramp = %s' % tv(tr['lfo_ramp']))
        o.append('params = %s' % tv(tr['params']))
    o += scene_lines(part)
for pat in patterns_out:
    o += ['', '[[teletrack.patterns]]'] + ['%s = %s' % (k, tv(pat[k])) for k in ('bank', 'pattern', 'part', 'length', 'speed', 'per_track', 'change') if k in pat]
    o.append('tracks = [%s]' % ', '.join(tv(t) for t in pat['tracks']))
    o.append('trigs = [')
    for tg in pat['trigs']:
        d = {'track': tg['track'], 'step': tg['step']}
        if not tg['on']: d['on'] = False
        if tg['locks']: d['locks'] = tg['locks']
        o.append('    ' + tv(d) + ',')
    o.append(']')

sidecars = 0
for path, f in files.items():
    if f['frames'] and (f.get('sorted') or f['tempo'] or f.get('quant') is not None):
        sidecars += 1
        if not dry:
            side = f['real'] + '.tele'
            assert not os.path.exists(side) or open(side).read().startswith('# ot2tele'), side
            text = '# ot2tele\nversion = 1\nframes = %d\nslices = %s\n' % (f['frames'], tv([[a, b] for a, b in f['sorted']]))
            if f['tempo']: text += 'tempo = %.4f\n' % f['tempo']
            if f.get('quant') is not None: text += 'quant = %d\n' % f['quant']
            open(side, 'w').write(text)
if not dry:
    os.makedirs(out_dir, exist_ok=True)
    open(os.path.join(out_dir, name + '.teleproj'), 'w').write('\n'.join(o) + '\n')
print('pool', len(pool), 'archivos; sidecars', sidecars, '; parts', len(parts_out))
for k, v in sorted(report.items()): print('%6d  %s' % (v, k))
for k, v in notes.items(): print(k + ':', '; '.join(v))
