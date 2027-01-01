//! Lo que envuelve a los datos de un Digitone: el zip y el contenedor de los
//! archivos de Transfer y los mensajes SysEx. Todo sale de un archivo ajeno:
//! nada de acá confía en los largos que dice, y lo que no cierra se descarta.

use std::io::Read;

/// Lo más que puede ocupar algo descomprimido: un proyecto del Digitone II
/// son 13 MB.
const MAX: usize = 64 << 20;
const MAGIC: [u8; 4] = [0xAC, 0x11, 0xD3, 0x03];
const HEADER: usize = 0x1F;
const TRAILER: usize = 12;

fn be32(d: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?) as usize)
}

fn le(d: &[u8], at: usize, n: usize) -> Option<usize> {
    Some(d.get(at..at + n)?.iter().rev().fold(0, |a, &b| a << 8 | b as usize))
}

/// Un objeto suelto: lo que había en un mensaje o en un contenedor.
pub(crate) enum Packed {
    File(Vec<u8>),
    Message { product: u8, kind: u8, number: u8, data: Vec<u8> },
}

/// Lo que trae un archivo, y cuántos pedazos estaban rotos.
pub(crate) fn open(d: &[u8]) -> (Vec<Packed>, usize) {
    if d.starts_with(b"PK\x03\x04") {
        let mut bad = 0;
        let files = unzip(d).into_iter().filter(|f| f.starts_with(&MAGIC)).filter_map(|f| {
            let body = container(&f);
            bad += body.is_none() as usize;
            body.map(Packed::File)
        });
        return (files.collect(), bad);
    }
    if d.starts_with(&MAGIC) {
        return container(d).map_or((Vec::new(), 1), |b| (vec![Packed::File(b)], 0));
    }
    messages(d)
}

/// Los archivos de un zip, guardados o comprimidos con deflate.
fn unzip(d: &[u8]) -> Vec<Vec<u8>> {
    // El índice está al final; detrás sólo puede haber un comentario.
    let from = d.len().saturating_sub(22 + 0xFFFF);
    let Some(end) = d[from..].windows(4).rposition(|w| w == b"PK\x05\x06").map(|i| from + i) else { return Vec::new() };
    let (Some(count), Some(mut at)) = (le(d, end + 10, 2), le(d, end + 16, 4)) else { return Vec::new() };
    let mut out = Vec::new();
    for _ in 0..count {
        if d.get(at..at + 4) != Some(b"PK\x01\x02") {
            break;
        }
        let entry = || -> Option<Vec<u8>> {
            let (method, size, local) = (le(d, at + 10, 2)?, le(d, at + 20, 4)?, le(d, at + 42, 4)?);
            let start = local + 30 + le(d, local + 26, 2)? + le(d, local + 28, 2)?;
            let data = d.get(start..start.checked_add(size)?)?;
            match method {
                0 => Some(data.to_vec()),
                8 => {
                    let mut file = Vec::new();
                    flate2::read::DeflateDecoder::new(data).take(MAX as u64).read_to_end(&mut file).ok()?;
                    Some(file)
                }
                _ => None,
            }
        };
        out.extend(entry());
        let Some(extra) = (28..=32).step_by(2).map(|k| le(d, at + k, 2)).sum::<Option<usize>>() else { break };
        at += 46 + extra;
    }
    out
}

/// El cuerpo de un contenedor, si su suma coincide.
fn container(d: &[u8]) -> Option<Vec<u8>> {
    let end = d.len().checked_sub(TRAILER).filter(|&e| e >= HEADER)?;
    let body = &d[HEADER..end];
    if checksum(body) as usize != be32(d, end)? {
        return None;
    }
    let size = be32(d, 0x19)?;
    if size > MAX {
        return None;
    }
    if d[0x1D] == 0 {
        return Some(body.to_vec());
    }
    // Una cadena de bloques: cada uno puede copiar de los anteriores.
    let (mut out, mut at) = (Vec::with_capacity(size), 0);
    loop {
        let n = be32(body, at)?;
        at += 4;
        if n == 0 {
            break;
        }
        lz4(body.get(at..at.checked_add(n)?)?, &mut out, size)?;
        at += n;
    }
    (out.len() == size).then_some(out)
}

/// El CRC-32 de siempre, salvo que empieza en cero y no en todos unos: por
/// eso no sirve el de flate2.
fn checksum(d: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut t = [0; 256];
        let mut i = 0;
        while i < 256 {
            let (mut c, mut k) = (i as u32, 0);
            while k < 8 {
                c = (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg());
                k += 1;
            }
            t[i] = c;
            i += 1;
        }
        t
    };
    !d.iter().fold(0, |c, &b| (c >> 8) ^ TABLE[(c as u8 ^ b) as usize])
}

/// Un bloque LZ4, a continuación de lo que ya hay en `out`.
fn lz4(src: &[u8], out: &mut Vec<u8>, max: usize) -> Option<()> {
    let mut at = 0;
    let mut next = || {
        let b = src.get(at).copied();
        at += 1;
        b
    };
    loop {
        let token = next()?;
        let long = |n: u8, next: &mut dyn FnMut() -> Option<u8>| -> Option<usize> {
            let mut total = n as usize;
            while total >= 15 {
                let b = next()?;
                total += b as usize;
                if b < 255 {
                    break;
                }
            }
            Some(total)
        };
        for _ in 0..long(token >> 4, &mut next)? {
            out.push(next()?);
        }
        // El último tramo son sólo literales.
        let Some(low) = next() else { return (out.len() <= max).then_some(()) };
        let back = low as usize | (next()? as usize) << 8;
        let n = long(token & 15, &mut next)? + 4;
        let from = out.len().checked_sub(back).filter(|_| back > 0)?;
        if out.len() + n > max {
            return None;
        }
        // De a uno: una copia puede leer lo que ella misma escribe.
        for i in from..from + n {
            out.push(out[i]);
        }
    }
}

/// Los mensajes de un Digitone en un volcado, salteando los de otros aparatos.
fn messages(d: &[u8]) -> (Vec<Packed>, usize) {
    let (mut out, mut bad) = (Vec::new(), 0);
    for m in d.split(|&b| b == 0xF0).skip(1) {
        let Some(m) = m.split(|&b| b == 0xF7).next() else { continue };
        // 00 20 3C (Elektron), aparato, canal, qué es, 01 01, número.
        if !m.starts_with(&[0x00, 0x20, 0x3C]) || m.len() < 14 || !matches!(m[3], 0x0D | 0x15) || !(0x50..=0x53).contains(&m[5]) {
            continue;
        }
        let packed = &m[9..m.len() - 4];
        let sum = packed.iter().map(|&b| b as usize).sum::<usize>() & 0x3FFF;
        if sum != (m[m.len() - 4] as usize) << 7 | m[m.len() - 3] as usize {
            bad += 1;
            continue;
        }
        // Cada ocho bytes, el primero lleva los bits altos de los otros siete.
        let data = packed.chunks(8).flat_map(|c| c[1..].iter().enumerate().map(|(i, b)| b | (c[0] << (i + 1)) & 0x80)).collect();
        out.push(Packed::Message { product: m[3], kind: m[5], number: m[8], data });
    }
    (out, bad)
}

/// Lo inverso, para armar los archivos de las pruebas: los datos son
/// inventados, no los de un aparato.
#[cfg(test)]
pub(crate) mod build {
    pub fn container(body: &[u8], packed: bool) -> Vec<u8> {
        let mut d = super::MAGIC.to_vec();
        d.resize(0x19, 0);
        d.extend((body.len() as u32).to_be_bytes());
        d.extend([packed as u8, 12]);
        if packed {
            for part in body.chunks(32_768) {
                let block = lz4(part);
                d.extend((block.len() as u32).to_be_bytes());
                d.extend(block);
            }
            d.extend([0; 4]);
        } else {
            d.extend(body);
        }
        let sum = super::checksum(&d[super::HEADER..]);
        d.extend(sum.to_be_bytes());
        d.extend([0, 0, 0, 0, 0xAA, 0xA1, 0xDA, 0xAA]);
        d
    }

    /// Repeticiones de un byte como copias, y el resto literal.
    fn lz4(d: &[u8]) -> Vec<u8> {
        let (mut out, mut lit, mut i) = (Vec::new(), 0, 0);
        let long = |out: &mut Vec<u8>, n: usize| {
            if n >= 15 {
                out.extend(std::iter::repeat_n(255, (n - 15) / 255));
                out.push(((n - 15) % 255) as u8);
            }
        };
        while i < d.len() {
            let run = d[i..].iter().take_while(|&&b| b == d[i]).count();
            if run < 8 {
                i += run;
                continue;
            }
            // Un literal para empezar y el resto copiado de un byte atrás.
            let (n, copy) = (i + 1 - lit, run - 1);
            out.push((n.min(15) << 4 | (copy - 4).min(15)) as u8);
            long(&mut out, n);
            out.extend(&d[lit..=i]);
            out.extend([1, 0]);
            long(&mut out, copy - 4);
            i += run;
            lit = i;
        }
        let n = d.len() - lit;
        out.push((n.min(15) << 4) as u8);
        long(&mut out, n);
        out.extend(&d[lit..]);
        out
    }

    pub fn zip(files: &[(&str, Vec<u8>)], deflate: bool) -> Vec<u8> {
        use std::io::Write;
        let (mut d, mut index) = (Vec::new(), Vec::new());
        for (name, file) in files {
            let data = if deflate {
                let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
                e.write_all(file).unwrap();
                e.finish().unwrap()
            } else {
                file.clone()
            };
            let mut head = vec![20, 0, 0, 0, if deflate { 8 } else { 0 }, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            head.extend((data.len() as u32).to_le_bytes());
            head.extend((file.len() as u32).to_le_bytes());
            head.extend([name.len() as u8, 0, 0, 0]);
            index.extend(b"PK\x01\x02\x14\x00");
            index.extend(&head);
            index.extend([0; 10]);
            index.extend((d.len() as u32).to_le_bytes());
            index.extend(name.as_bytes());
            d.extend(b"PK\x03\x04");
            d.extend(head);
            d.extend(name.as_bytes());
            d.extend(data);
        }
        let at = d.len() as u32;
        d.extend(&index);
        d.extend(b"PK\x05\x06\0\0\0\0");
        d.extend([files.len() as u8, 0, files.len() as u8, 0]);
        d.extend((index.len() as u32).to_le_bytes());
        d.extend(at.to_le_bytes());
        d.extend([0, 0]);
        d
    }

    pub fn message(product: u8, kind: u8, number: u8, data: &[u8]) -> Vec<u8> {
        let mut packed = Vec::new();
        for c in data.chunks(7) {
            packed.push(c.iter().enumerate().fold(0, |a, (i, b)| a | (b & 0x80) >> (i + 1)));
            packed.extend(c.iter().map(|b| b & 0x7F));
        }
        let sum = packed.iter().map(|&b| b as usize).sum::<usize>() & 0x3FFF;
        let mut m = vec![0xF0, 0x00, 0x20, 0x3C, product, 0, kind, 1, 1, number];
        let n = packed.len() + 5;
        m.extend(packed);
        m.extend([(sum >> 7) as u8, (sum & 127) as u8, (n >> 7 & 127) as u8, (n & 127) as u8, 0xF7]);
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checksum_starts_at_zero_like_the_one_of_the_device() {
        // Comparada con la de proyectos guardados por un Digitone con OS 1.42.
        assert_eq!(checksum(b"123456789"), 0xD202_D277);
    }

    fn file(d: &[u8]) -> Vec<u8> {
        match open(d).0.pop() {
            Some(Packed::File(f)) => f,
            _ => panic!("no es un archivo"),
        }
    }

    fn body() -> Vec<u8> {
        (0..100_000usize).map(|i| if i % 1000 < 400 { 7 } else { (i * 31 % 251) as u8 }).collect()
    }

    #[test]
    fn a_container_opens_raw_or_compressed_alone_or_in_a_zip() {
        for packed in [false, true] {
            let c = build::container(&body(), packed);
            assert!(!packed || c.len() < 80_000, "no comprimió nada: {}", c.len());
            assert_eq!(file(&c), body());
            for deflate in [false, true] {
                let z = build::zip(&[("manifest.json", b"{}".to_vec()), ("project", c.clone())], deflate);
                assert_eq!(file(&z), body());
            }
        }
    }

    #[test]
    fn a_damaged_file_is_told_and_never_panics() {
        let c = build::container(&body(), true);
        let mut broken = c.clone();
        broken[5000] ^= 1;
        assert!(matches!(open(&broken), (v, 1) if v.is_empty()));
        // Cortado en cualquier lado, o con basura en cualquier byte del principio.
        let z = build::zip(&[("project", build::container(&body()[..3000], true))], true);
        for i in 0..z.len() {
            open(&z[..i]);
            let mut bad = z.clone();
            bad[i] = bad[i].wrapping_add(0x55);
            open(&bad);
        }
        for i in 0..400 {
            let mut out = Vec::new();
            let noise: Vec<u8> = (0..200u32).map(|k| (k.wrapping_mul(2_654_435_761).wrapping_add(i * 7919) >> 11) as u8).collect();
            let _ = lz4(&noise, &mut out, 10_000);
            assert!(out.len() <= 10_000 + 200 * 255);
        }
    }

    #[test]
    fn a_dump_gives_its_messages_and_skips_the_others() {
        let data: Vec<u8> = (0..359).map(|i| (i * 37) as u8).collect();
        let mut d = vec![0xF0, 0x7E, 0x00, 0xF7];
        d.extend(build::message(0x15, 0x53, 9, &data));
        let mut bad = build::message(0x0D, 0x53, 3, &data);
        bad[20] ^= 1;
        d.extend(bad);
        let (got, broken) = open(&d);
        assert_eq!((got.len(), broken), (1, 1));
        assert!(matches!(&got[0], Packed::Message { product: 0x15, kind: 0x53, number: 9, data: x } if *x == data));
    }
}
