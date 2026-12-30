"""Lector de los archivos de un proyecto de Octatrack (bancos, slots, marcadores)."""
import os, re, struct

PATTERN_SIZE = 36588
AUDIO_TRACK = 2338
MIDI_TRACK = 2233
PART_SIZE = 6331
PATTERNS_AT = 22
PARTS_AT = PATTERNS_AT + 16 * PATTERN_SIZE
MASK_STEP = [56, 48, 40, 32, 24, 16, 8, 0]


def steps_of(mask):
    out = []
    for i, b in enumerate(mask):
        for bit in range(8):
            if b >> bit & 1:
                out.append(MASK_STEP[i] + bit)
    return sorted(out)


def timing(pair):
    """(microtiming en 1/384, repeticiones, condición)."""
    a, b = pair
    micro = (a & 31) << 1 | b >> 7
    if micro >= 32:
        micro -= 64
    return micro, a >> 5, b & 127


def audio_track(d):
    assert d[:4] == b'TRAC', d[:4]
    t = {'id': d[8]}
    m = d[9:89]
    t['trigger'] = steps_of(m[0:8])
    t['trigless'] = steps_of(m[8:16])
    t['plock'] = steps_of(m[16:24])
    t['oneshot'] = steps_of(m[24:32])
    t['recorder'] = m[32:64]
    t['swing'] = steps_of(m[64:72])
    t['slide'] = steps_of(m[72:80])
    t['len'], t['scale'] = d[89], d[90]
    t['swing_amount'] = d[91]
    t['settings'] = tuple(d[92:97])
    t['plocks'] = [d[98 + i * 32:98 + (i + 1) * 32] for i in range(64)]
    t['unknown3'] = d[2146:2210]
    t['timing'] = [timing(d[2210 + i * 2:2212 + i * 2]) for i in range(64)]
    return t


def midi_track(d):
    assert d[:4] == b'MTRA', d[:4]
    t = {'id': d[8]}
    m = d[9:49]
    t['trigger'] = steps_of(m[0:8])
    t['trigless'] = steps_of(m[8:16])
    t['plock'] = steps_of(m[16:24])
    t['swing'] = steps_of(m[24:32])
    t['unknown_mask'] = steps_of(m[32:40])
    t['len'], t['scale'] = d[49], d[50]
    t['swing_amount'] = d[51]
    t['settings'] = tuple(d[52:57])
    t['plocks'] = [d[57 + i * 32:57 + (i + 1) * 32] for i in range(64)]
    t['timing'] = [timing(d[2105 + i * 2:2107 + i * 2]) for i in range(64)]
    return t


def pattern(d):
    assert d[:8] == b'PTRN\0\0\0\0', d[:8]
    p = {'audio': [audio_track(d[8 + i * AUDIO_TRACK:8 + (i + 1) * AUDIO_TRACK]) for i in range(8)]}
    at = 8 + 8 * AUDIO_TRACK
    p['midi'] = [midi_track(d[at + i * MIDI_TRACK:at + (i + 1) * MIDI_TRACK]) for i in range(8)]
    tail = d[at + 8 * MIDI_TRACK:]
    assert len(tail) == 12
    (p['pt_len_mult'], p['pt_len'], p['pt_scale'], p['len'], p['scale'], p['scale_mode'],
     p['chain_pattern'], p['chain_project'], p['unknown'], p['part'], p['tempo1'], p['tempo2']) = tail
    return p


def part(d):
    assert d[:4] == b'PART', d[:4]
    o = {'id': d[8], 'fx1': list(d[9:17]), 'fx2': list(d[17:25]), 'scene_a': d[25], 'scene_b': d[26]}
    o['volumes'] = [tuple(d[27 + i * 2:29 + i * 2]) for i in range(8)]
    o['machine'] = list(d[43:51])
    # 5 máquinas × 6 valores por pista: static, flex, thru, neighbor, pickup.
    o['machine_params'] = [[d[51 + t * 30 + m * 6:51 + t * 30 + m * 6 + 6] for m in range(5)] for t in range(8)]
    # lfo, amp, fx1, fx2.
    o['values'] = [[d[291 + t * 24 + g * 6:291 + t * 24 + g * 6 + 6] for g in range(4)] for t in range(8)]
    o['machine_setup'] = [[d[483 + t * 30 + m * 6:483 + t * 30 + m * 6 + 6] for m in range(5)] for t in range(8)]
    o['slots'] = [tuple(d[723 + t * 5:728 + t * 5]) for t in range(8)]
    # lfo setup 1, amp, fx1, fx2, lfo setup 2.
    o['setup'] = [[d[763 + t * 30 + g * 6:763 + t * 30 + g * 6 + 6] for g in range(5)] for t in range(8)]
    # midi, lfo, arp, ctrl1, ctrl2 (+2 sin uso).
    o['midi_values'] = [[d[1003 + t * 32 + g * 6:1003 + t * 32 + g * 6 + 6] for g in range(5)] for t in range(8)]
    # note, lfo1, arp, ctrl1, ctrl2, lfo2.
    o['midi_setup'] = [[d[1259 + t * 36 + g * 6:1259 + t * 36 + g * 6 + 6] for g in range(6)] for t in range(8)]
    o['recorder'] = d[1547:1643]
    o['scenes'] = d[1643:5739]
    # 16 scenes × 8 pistas de audio × 32 bytes, en el orden de los p-locks
    # (PLAYBACK, LFO, AMP, FX1, FX2); 255 = sin lock. En el AMP, el sexto es
    # el XVOL (MIN/MAX), que sólo tienen las scenes.
    o['scene_locks'] = [[d[1643 + s * 256 + t * 32:1643 + s * 256 + (t + 1) * 32] for t in range(8)] for s in range(16)]
    o['scene_xlv'] = d[5739:5899]
    o['midi_lfo_design'] = [d[6043 + t * 16:6059 + t * 16] for t in range(8)]
    o['arp_mutes'] = [d[6187 + t * 2:6189 + t * 2] for t in range(8)]
    o['arp_seq'] = [[b - 256 if b > 127 else b for b in d[6203 + t * 16:6219 + t * 16]] for t in range(8)]
    return o


def bank(path):
    d = open(path, 'rb').read()
    assert len(d) == 636113 and d[:16] == b'FORM\0\0\0\0DPS1BANK', path
    b = {'version': d[21]}
    b['patterns'] = [pattern(d[PATTERNS_AT + i * PATTERN_SIZE:PATTERNS_AT + (i + 1) * PATTERN_SIZE]) for i in range(16)]
    b['unsaved'] = [part(d[PARTS_AT + i * PART_SIZE:PARTS_AT + (i + 1) * PART_SIZE]) for i in range(4)]
    b['saved'] = [part(d[PARTS_AT + (4 + i) * PART_SIZE:PARTS_AT + (5 + i) * PART_SIZE]) for i in range(4)]
    tail = d[PARTS_AT + 8 * PART_SIZE:]
    assert len(tail) == 35
    b['parts_saved'] = list(tail[0:4])
    b['parts_edited'] = tail[4]
    b['part_names'] = [tail[5 + i * 7:12 + i * 7].split(b'\0')[0].decode('latin-1') for i in range(4)]
    return b


def project(path):
    text = open(path, 'rb').read().decode('latin-1').replace('\r', '')
    out = {'settings': {}, 'states': {}, 'slots': {}}
    for name in ('SETTINGS', 'STATES'):
        m = re.search(r'\[%s\]\n(.*?)\[/%s\]' % (name, name), text, re.S)
        for line in m.group(1).strip().split('\n'):
            if '=' in line:
                k, v = line.split('=', 1)
                out[name.lower()].setdefault(k, v)
    for b in re.findall(r'\[SAMPLE\]\n(.*?)\[/SAMPLE\]', text, re.S):
        kv = dict(l.split('=', 1) for l in b.strip().split('\n') if '=' in l)
        if kv.get('PATH'):
            out['slots'][(kv['TYPE'], int(kv['SLOT']))] = kv
    return out


def slot_markers(d):
    trim_start, trim_end, loop = struct.unpack('>III', d[:12])
    count = struct.unpack('>I', d[780:784])[0]
    slices = [struct.unpack('>III', d[12 + i * 12:24 + i * 12]) for i in range(64)]
    return {'trim': (trim_start, trim_end), 'loop': loop, 'count': count, 'slices': slices}


def markers(path):
    d = open(path, 'rb').read()
    assert d[:16] == b'FORM\0\0\0\0DPS1SAMP', d[:16]
    body = d[22:]
    flex = [slot_markers(body[i * 784:(i + 1) * 784]) for i in range(136)]
    static = [slot_markers(body[(136 + i) * 784:(137 + i) * 784]) for i in range(128)]
    return {'flex': flex, 'static': static}
