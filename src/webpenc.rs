//! Minimal libwebp animation encoder.  The C library is statically bundled
//! by `libwebp-sys2`, so the release binary stays self-contained.

use std::ffi::{c_int, CStr};
use std::mem;
use std::ptr;
use std::slice;

use libwebp_sys as webp;

use crate::generate::WebpMode;
use rayon::prelude::*;

fn error_text(enc: *mut webp::WebPAnimEncoder) -> String {
    unsafe {
        let p = webp::WebPAnimEncoderGetError(enc);
        if p.is_null() {
            "webp encoder error".to_string()
        } else {
            CStr::from_ptr(p).to_string_lossy().into_owned()
        }
    }
}

/// Encode RGBA frames.  `times_ms` are frame start timestamps and the final
/// duration is `total_ms - times_ms.last()`.
pub fn encode_webp(
    frames: &[Vec<u8>],
    width: u32,
    height: u32,
    times_ms: &[u32],
    total_ms: u32,
    loop_forever: bool,
    mode: WebpMode,
    quality: u8,
    verbose: bool,
) -> Result<Vec<u8>, String> {
    if frames.is_empty() || frames.len() != times_ms.len() {
        return Err("webp: frame/timestamp mismatch".into());
    }
    let w = width as c_int;
    let h = height as c_int;
    let _ = h;

    unsafe {
        let mut config: webp::WebPConfig = mem::zeroed();
        if webp::WebPConfigInit(&mut config) == 0 {
            return Err("webp: WebPConfigInit failed".into());
        }
        config.quality = match mode {
            WebpMode::Lossless => 40.0,
            WebpMode::Near => 40.0,
            WebpMode::Lossy => quality as f32,
        };
        config.method = match mode {
            WebpMode::Lossless => 2,
            WebpMode::Near => 2,
            WebpMode::Lossy => 4,
        };
        match mode {
            WebpMode::Lossless => {
                config.lossless = 1;
                config.exact = 1;
            }
            WebpMode::Near => {
                config.lossless = 1;
                config.exact = 1;
                config.near_lossless = quality.clamp(0, 100) as c_int;
            }
            WebpMode::Lossy => {
                config.lossless = 0;
                config.use_sharp_yuv = 1;
                config.alpha_quality = 100;
                config.alpha_compression = 1;
                config.alpha_filtering = 2;
            }
        }
        if webp::WebPValidateConfig(&config) == 0 {
            return Err(format!(
                "webp: invalid config mode={} quality={}",
                mode.name(),
                quality
            ));
        }

        let mut opts: webp::WebPAnimEncoderOptions = mem::zeroed();
        if webp::WebPAnimEncoderOptionsInit(&mut opts) == 0 {
            return Err("webp: WebPAnimEncoderOptionsInit failed".into());
        }
        opts.anim_params.loop_count = if loop_forever { 0 } else { 1 };
        opts.minimize_size = 0;
        opts.allow_mixed = 0;
        opts.kmin = 0;
        opts.kmax = 0;
        opts.verbose = if verbose { 1 } else { 0 };

        let enc = webp::WebPAnimEncoderNew(w, h, &opts);
        if enc.is_null() {
            return Err("webp: WebPAnimEncoderNew failed".into());
        }
        let mut result: Result<Vec<u8>, String> = Err("webp: no frames".into());
        let mut ok = true;
        for (frame, &t) in frames.iter().zip(times_ms.iter()) {
            if frame.len() != (width * height * 4) as usize {
                result = Err(format!(
                    "webp: frame size {} != {}",
                    frame.len(),
                    width * height * 4
                ));
                ok = false;
                break;
            }
            let mut pic: webp::WebPPicture = mem::zeroed();
            if webp::WebPPictureInit(&mut pic) == 0 {
                result = Err("webp: WebPPictureInit failed".into());
                ok = false;
                break;
            }
            pic.width = w;
            pic.height = h;
            pic.use_argb = 1;
            let imported =
                webp::WebPPictureImportRGBA(&mut pic, frame.as_ptr(), (width * 4) as c_int);
            if imported == 0 {
                webp::WebPPictureFree(&mut pic);
                result = Err("webp: WebPPictureImportRGBA failed".into());
                ok = false;
                break;
            }
            let added = webp::WebPAnimEncoderAdd(enc, &mut pic, t as c_int, &config);
            webp::WebPPictureFree(&mut pic);
            if added == 0 {
                result = Err(error_text(enc));
                ok = false;
                break;
            }
        }
        if ok {
            let final_added =
                webp::WebPAnimEncoderAdd(enc, ptr::null_mut(), total_ms as c_int, ptr::null());
            if final_added == 0 {
                result = Err(error_text(enc));
            } else {
                let mut data = webp::WebPData {
                    bytes: ptr::null(),
                    size: 0,
                };
                if webp::WebPAnimEncoderAssemble(enc, &mut data) == 0 {
                    result = Err(error_text(enc));
                } else {
                    let bytes = slice::from_raw_parts(data.bytes, data.size).to_vec();
                    webp::WebPDataClear(&mut data);
                    result = Ok(bytes);
                }
            }
        }
        webp::WebPAnimEncoderDelete(enc);
        result
    }
}

fn extract_anmf(file: &[u8]) -> Result<Vec<u8>, String> {
    if file.len() < 12 || &file[0..4] != b"RIFF" || &file[8..12] != b"WEBP" {
        return Err("webp segment is not RIFF/WEBP".into());
    }
    let mut out = Vec::new();
    let mut i = 12usize;
    while i + 8 <= file.len() {
        let tag = &file[i..i + 4];
        let size =
            u32::from_le_bytes([file[i + 4], file[i + 5], file[i + 6], file[i + 7]]) as usize;
        let start = i;
        i += 8;
        if i + size > file.len() {
            return Err("webp segment truncated".into());
        }
        if tag == b"ANMF" {
            out.extend_from_slice(&file[start..i + size + (size & 1)]);
        }
        i += size + (size & 1);
    }
    if out.is_empty() {
        Err("webp segment has no ANMF chunks".into())
    } else {
        Ok(out)
    }
}

fn build_animation(anmf: &[u8], width: u32, height: u32, loop_forever: bool) -> Vec<u8> {
    let mut body = Vec::with_capacity(anmf.len() + 64);
    body.extend_from_slice(b"WEBP");
    // VP8X: alpha + animation.
    body.extend_from_slice(b"VP8X");
    body.extend_from_slice(&(10u32).to_le_bytes());
    body.push(0x12);
    body.extend_from_slice(&[0, 0, 0]);
    let w = width.saturating_sub(1).to_le_bytes();
    let h = height.saturating_sub(1).to_le_bytes();
    body.extend_from_slice(&[w[0], w[1], w[2]]);
    body.extend_from_slice(&[h[0], h[1], h[2]]);
    // ANIM: transparent background, loop count.
    body.extend_from_slice(b"ANIM");
    body.extend_from_slice(&(6u32).to_le_bytes());
    body.extend_from_slice(&0u32.to_le_bytes());
    body.extend_from_slice(&(if loop_forever { 0u16 } else { 1u16 }).to_le_bytes());
    body.extend_from_slice(anmf);
    let mut out = Vec::with_capacity(body.len() + 8);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((body.len()) as u32).to_le_bytes());
    out.extend_from_slice(&body);
    out
}

/// Encode the animation in parallel segments, then concatenate the ANMF
/// chunks. Each segment starts on a fresh key frame, which makes the
/// concatenation independent while keeping inter-frame compression.
pub fn encode_webp_segmented(
    frames: &[Vec<u8>],
    width: u32,
    height: u32,
    times_ms: &[u32],
    total_ms: u32,
    loop_forever: bool,
    mode: WebpMode,
    quality: u8,
    segments: usize,
    verbose: bool,
) -> Result<Vec<u8>, String> {
    if frames.is_empty() || frames.len() != times_ms.len() {
        return Err("webp: frame/timestamp mismatch".into());
    }
    let segments = segments.clamp(1, frames.len());
    let chunk = (frames.len() + segments - 1) / segments;
    let ranges: Vec<(usize, usize)> = (0..frames.len())
        .step_by(chunk)
        .map(|s| (s, (s + chunk).min(frames.len())))
        .collect();
    let results: Vec<Result<Vec<u8>, String>> = ranges
        .par_iter()
        .map(|&(start, end)| {
            let local_times: Vec<u32> = times_ms[start..end]
                .iter()
                .map(|&t| t - times_ms[start])
                .collect();
            let segment_total = if end < frames.len() {
                times_ms[end] - times_ms[start]
            } else {
                total_ms - times_ms[start]
            };
            let (seg_mode, seg_q) = if end == frames.len() {
                (WebpMode::Lossless, 40)
            } else {
                (mode, quality)
            };
            encode_webp(
                &frames[start..end],
                width,
                height,
                &local_times,
                segment_total,
                loop_forever,
                seg_mode,
                seg_q,
                false,
            )
            .and_then(|bytes| extract_anmf(&bytes))
        })
        .collect();
    let mut anmf = Vec::new();
    for r in results {
        anmf.extend_from_slice(&r?);
    }
    let out = build_animation(&anmf, width, height, loop_forever);
    if verbose {
        eprintln!(
            "[webp] segmented mode={} q={} segments={} frames={} bytes={}",
            mode.name(),
            quality,
            ranges.len(),
            frames.len(),
            out.len()
        );
    }
    Ok(out)
}
