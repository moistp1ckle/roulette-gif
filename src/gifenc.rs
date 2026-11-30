//! Minimal GIF89a writer with parallel LZW and transparent delta frames.
use std::time::Instant;

use crate::assets::TRANSPARENT;
use crate::lzw::LzwEncoder;
use rayon::prelude::*;

#[derive(Clone)]
struct Delta {
    x: u16,
    y: u16,
    w: u16,
    h: u16,
    data: Vec<u8>,
    changed: usize,
}

struct EncodedFrame {
    delta: Delta,
    delay_cs: u16,
    lzw: Vec<u8>,
    local: Option<(Vec<u8>, u8)>,
    transparent: u8,
    min_code: u8,
}

pub struct EncodeStats {
    pub frames: usize,
    pub duration_ms: u32,
    pub bytes: usize,
    pub raw_delta_bytes: usize,
    pub bbox_px: usize,
    pub lzw_bytes: usize,
    pub changed_px: usize,
    pub diff_ns: u128,
    pub lzw_ns: u128,
    pub container_ns: u128,
}

fn make_delta(cur: &[u8], prev: &[u8], w: usize, h: usize) -> Option<Delta> {
    let mut xmin = w;
    let mut xmax = 0usize;
    let mut ymin = h;
    let mut ymax = 0usize;
    for y in 0..h {
        let row = y * w;
        let a = &cur[row..row + w];
        let b = &prev[row..row + w];
        if a == b {
            continue;
        }
        ymin = ymin.min(y);
        ymax = y;
        // Find the horizontal extent of this row.
        let mut lo = 0;
        while lo < w && a[lo] == b[lo] {
            lo += 1;
        }
        let mut hi = w - 1;
        while hi > lo && a[hi] == b[hi] {
            hi -= 1;
        }
        xmin = xmin.min(lo);
        xmax = xmax.max(hi);
    }
    if ymin > ymax {
        return None;
    }
    let dw = xmax - xmin + 1;
    let dh = ymax - ymin + 1;
    let mut data = vec![TRANSPARENT; dw * dh];
    let mut changed = 0usize;
    for y in 0..dh {
        let sy = ymin + y;
        let srow = sy * w;
        let drow = y * dw;
        for x in 0..dw {
            let sx = xmin + x;
            let v = cur[srow + sx];
            if v != prev[srow + sx] {
                data[drow + x] = v;
                changed += 1;
            }
        }
    }
    Some(Delta {
        x: xmin as u16,
        y: ymin as u16,
        w: dw as u16,
        h: dh as u16,
        data,
        changed,
    })
}

/// Build a small per-frame local colour table when it saves LZW code width.
/// Unchanged pixels use the final local index as transparency.  Frames that
/// genuinely use more than 127 colours keep the global 256-colour table.
fn localize(data: &[u8], palette: &[u8]) -> (Vec<u8>, Option<(Vec<u8>, u8)>, u8, u8) {
    let mut map = [u8::MAX; 256];
    let mut colors = Vec::new();
    for &v in data {
        if v == TRANSPARENT || map[v as usize] != u8::MAX {
            continue;
        }
        map[v as usize] = colors.len() as u8;
        colors.push(v);
    }
    let needed = colors.len() + 1;
    if needed > 16 || colors.is_empty() {
        return (data.to_vec(), None, TRANSPARENT, 8);
    }
    let mut size = 4usize;
    while size < needed {
        size *= 2;
    }
    let log2 = size.trailing_zeros() as u8;
    let bits = log2 - 1;
    let transparent = (size - 1) as u8;
    let mut local = vec![0u8; size * 3];
    for (i, &global) in colors.iter().enumerate() {
        let o = global as usize * 3;
        local[i * 3..i * 3 + 3].copy_from_slice(&palette[o..o + 3]);
    }
    let mut out = data.to_vec();
    for v in &mut out {
        *v = if *v == TRANSPARENT {
            transparent
        } else {
            map[*v as usize]
        };
    }
    (out, Some((local, bits)), transparent, log2.max(2))
}

fn write_sub_blocks(out: &mut Vec<u8>, data: &[u8]) {
    let mut rest = data;
    while !rest.is_empty() {
        let n = rest.len().min(255);
        out.push(n as u8);
        out.extend_from_slice(&rest[..n]);
        rest = &rest[n..];
    }
    out.push(0);
}

pub fn encode_gif(
    frames: &[Vec<u8>],
    delays_cs: &[u16],
    width: u16,
    height: u16,
    palette: &[u8],
    loop_forever: bool,
) -> Result<(Vec<u8>, EncodeStats), String> {
    assert_eq!(frames.len(), delays_cs.len());
    assert_eq!(palette.len(), 256 * 3);
    let w = width as usize;
    let h = height as usize;
    if frames.is_empty() {
        return Err("no frames to encode".into());
    }
    for f in frames {
        if f.len() != w * h {
            return Err("frame size mismatch".into());
        }
    }

    let diff_start = Instant::now();
    let deltas: Vec<Option<Delta>> = (0..frames.len())
        .into_par_iter()
        .map(|i| {
            if i == 0 {
                Some(Delta {
                    x: 0,
                    y: 0,
                    w: width,
                    h: height,
                    data: frames[0].clone(),
                    changed: (width as usize) * (height as usize),
                })
            } else {
                make_delta(&frames[i], &frames[i - 1], w, h)
            }
        })
        .collect();
    let diff_ns = diff_start.elapsed().as_nanos();

    // Keep one emitted frame per timeline entry so the trace stays frame-exact.
    // No-change entries become a 1x1 transparent delta instead of being merged.
    let mut merged: Vec<(Delta, u16)> = Vec::with_capacity(frames.len());
    for (i, d) in deltas.into_iter().enumerate() {
        match d {
            Some(delta) => merged.push((delta, delays_cs[i])),
            None => merged.push((
                Delta {
                    x: 0,
                    y: 0,
                    w: 1,
                    h: 1,
                    data: vec![TRANSPARENT],
                    changed: 0,
                },
                delays_cs[i],
            )),
        }
    }

    let lzw_start = Instant::now();
    let encoded: Vec<Result<EncodedFrame, String>> = merged
        .into_par_iter()
        .map_init(LzwEncoder::new, |enc, (delta, delay_cs)| {
            let (data, local, transparent, min_code) = localize(&delta.data, palette);
            let mut lzw = Vec::with_capacity(data.len() / 3 + 64);
            enc.encode_into(&data, min_code, &mut lzw);
            Ok(EncodedFrame {
                delta,
                delay_cs,
                lzw,
                local,
                transparent,
                min_code,
            })
        })
        .collect();
    let mut encoded = encoded.into_iter().collect::<Result<Vec<_>, _>>()?;
    let lzw_ns = lzw_start.elapsed().as_nanos();

    let container_start = Instant::now();
    let mut out = Vec::with_capacity(1024 * 1024);
    out.extend_from_slice(b"GIF89a");
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&height.to_le_bytes());
    out.push(0xF7); // global table, 256 entries
    out.push(0); // background index
    out.push(0); // aspect
    out.extend_from_slice(palette);

    if loop_forever {
        out.extend_from_slice(&[
            0x21, 0xFF, 0x0B, b'N', b'E', b'T', b'S', b'C', b'A', b'P', b'E', b'2', b'.', b'0',
            0x03, 0x01, 0x00, 0x00, 0x00,
        ]);
    }

    let mut duration_cs = 0u32;
    let mut raw_delta_bytes = 0usize;
    let mut bbox_px = 0usize;
    let mut lzw_bytes = 0usize;
    let mut changed_px = 0usize;
    for f in encoded.iter_mut() {
        raw_delta_bytes += f.delta.data.len();
        bbox_px += f.delta.w as usize * f.delta.h as usize;
        changed_px += f.delta.changed;
        lzw_bytes += f.lzw.len();
        duration_cs += f.delay_cs as u32;
        out.extend_from_slice(&[0x21, 0xF9, 0x04, 0x05]);
        out.extend_from_slice(&f.delay_cs.to_le_bytes());
        out.push(f.transparent);
        out.push(0);

        out.push(0x2C);
        out.extend_from_slice(&f.delta.x.to_le_bytes());
        out.extend_from_slice(&f.delta.y.to_le_bytes());
        out.extend_from_slice(&f.delta.w.to_le_bytes());
        out.extend_from_slice(&f.delta.h.to_le_bytes());
        let flags = match &f.local {
            Some((_, bits)) => 0x80 | bits,
            None => 0,
        };
        out.push(flags); // local table flag / not interlaced
        if let Some((table, _)) = &f.local {
            out.extend_from_slice(table);
        }
        out.push(f.min_code);
        write_sub_blocks(&mut out, &f.lzw);
    }
    out.push(0x3B);

    let container_ns = container_start.elapsed().as_nanos();
    let bytes = out.len();
    Ok((
        out,
        EncodeStats {
            frames: encoded.len(),
            duration_ms: duration_cs * 10,
            bytes,
            raw_delta_bytes,
            bbox_px,
            lzw_bytes,
            changed_px,
            diff_ns,
            lzw_ns,
            container_ns,
        },
    ))
}
