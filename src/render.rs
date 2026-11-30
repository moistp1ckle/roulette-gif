use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use rayon::prelude::*;

use crate::anim::SpinPlan;
use crate::assets::{Assets, Sprite, TRANSPARENT};
use crate::wheel::{PocketColor, TAU};

// Must match bake::RADIAL_STEP_PX (400 px assets).
const WHEEL_RADIAL_STEP_PX: f64 = 0.25;

#[derive(Default)]
pub struct RenderTimers {
    pub wheel_ns: AtomicU64,
    pub dynamic_ns: AtomicU64,
}

struct PopSprite {
    x0: usize,
    y0: usize,
    w: usize,
    h: usize,
    data: Vec<u8>,
}

pub struct Renderer<'a> {
    pub assets: &'a Assets,
    pub plan: SpinPlan,
    /// 0 = update the wheel every frame.  Otherwise quantise its rotation to
    /// this many milliseconds (used at 50 fps).
    pub wheel_step_ms: f64,
    pub frame_ms: f64,
    pub timers: Option<Arc<RenderTimers>>,
}

#[inline]
fn wrap_rad(x: f64) -> f64 {
    (x + std::f64::consts::PI).rem_euclid(TAU) - std::f64::consts::PI
}

#[cfg(feature = "bake")]
#[inline]
pub fn wrap_rad_public(x: f64) -> f64 {
    wrap_rad(x)
}

#[inline(always)]
fn palette_color(pal: &[u8], idx: u8) -> [u8; 3] {
    let o = idx as usize * 3;
    [pal[o], pal[o + 1], pal[o + 2]]
}

#[inline(always)]
fn lut_idx(lut: &[u8], r: u8, g: u8, b: u8) -> u8 {
    lut[(((r as usize) >> 2) << 12) | (((g as usize) >> 2) << 6) | ((b as usize) >> 2)]
}

#[inline(always)]
fn blend_rgba(
    frame: &mut [u8],
    pal: &[u8],
    lut: &[u8],
    pos: usize,
    sr: u8,
    sg: u8,
    sb: u8,
    sa: u8,
) {
    if sa == 0 {
        return;
    }
    if sa == 255 {
        frame[pos] = lut_idx(lut, sr, sg, sb);
        return;
    }
    let d = palette_color(pal, frame[pos]);
    let a = sa as u32;
    let ia = 255 - a;
    let r = ((d[0] as u32 * ia + sr as u32 * a) / 255) as u8;
    let g = ((d[1] as u32 * ia + sg as u32 * a) / 255) as u8;
    let b = ((d[2] as u32 * ia + sb as u32 * a) / 255) as u8;
    frame[pos] = lut_idx(lut, r, g, b);
}

#[inline]
fn bilinear_sample(spr: &Sprite, x: f64, y: f64) -> (u8, u8, u8, u8) {
    let w = spr.w;
    let h = spr.h;
    let x = x.clamp(0.0, (w - 1) as f64);
    let y = y.clamp(0.0, (h - 1) as f64);
    let x0 = x.floor() as usize;
    let y0 = y.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = x - x0 as f64;
    let fy = y - y0 as f64;
    let i00 = (y0 * w + x0) * 4;
    let i10 = (y0 * w + x1) * 4;
    let i01 = (y1 * w + x0) * 4;
    let i11 = (y1 * w + x1) * 4;
    let d = spr.data;
    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;
    let a00 = d[i00 + 3] as f64;
    let a10 = d[i10 + 3] as f64;
    let a01 = d[i01 + 3] as f64;
    let a11 = d[i11 + 3] as f64;
    let asum = a00 * w00 + a10 * w10 + a01 * w01 + a11 * w11;
    if asum <= 0.001 {
        return (0, 0, 0, 0);
    }
    let r = (d[i00] as f64 * a00 * w00
        + d[i10] as f64 * a10 * w10
        + d[i01] as f64 * a01 * w01
        + d[i11] as f64 * a11 * w11)
        / asum;
    let g = (d[i00 + 1] as f64 * a00 * w00
        + d[i10 + 1] as f64 * a10 * w10
        + d[i01 + 1] as f64 * a01 * w01
        + d[i11 + 1] as f64 * a11 * w11)
        / asum;
    let b = (d[i00 + 2] as f64 * a00 * w00
        + d[i10 + 2] as f64 * a10 * w10
        + d[i01 + 2] as f64 * a01 * w01
        + d[i11 + 2] as f64 * a11 * w11)
        / asum;
    (r as u8, g as u8, b as u8, asum as u8)
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn blend_float_px(buf: &mut [f32], pos: usize, r: f32, g: f32, b: f32, sa: f32) {
    if sa <= 0.0 {
        return;
    }
    let o = pos * 4;
    let da = buf[o + 3] / 255.0;
    let a = sa / 255.0;
    let out_a = a + da * (1.0 - a);
    if out_a <= 1e-6 {
        return;
    }
    buf[o] = (r * a + buf[o] * da * (1.0 - a)) / out_a;
    buf[o + 1] = (g * a + buf[o + 1] * da * (1.0 - a)) / out_a;
    buf[o + 2] = (b * a + buf[o + 2] * da * (1.0 - a)) / out_a;
    buf[o + 3] = out_a * 255.0;
}

#[allow(clippy::too_many_arguments)]
fn draw_sprite_float(
    buf: &mut [f32],
    width: usize,
    height: usize,
    spr: &Sprite,
    cx: f64,
    cy: f64,
    scale: f64,
    alpha_mul: f64,
) {
    if scale <= 0.001 || spr.w == 0 || alpha_mul <= 0.001 {
        return;
    }
    let dw = spr.w as f64 * scale;
    let dh = spr.h as f64 * scale;
    let x0 = cx - dw * 0.5;
    let y0 = cy - dh * 0.5;
    let ix0 = (x0.floor() as i64).max(0);
    let iy0 = (y0.floor() as i64).max(0);
    let ix1 = ((x0 + dw).ceil() as i64).min(width as i64);
    let iy1 = ((y0 + dh).ceil() as i64).min(height as i64);
    if ix1 <= ix0 || iy1 <= iy0 {
        return;
    }
    for py in iy0..iy1 {
        for px in ix0..ix1 {
            let sx = (px as f64 + 0.5 - x0) / scale - 0.5;
            let sy = (py as f64 + 0.5 - y0) / scale - 0.5;
            let (r, g, b, a) = bilinear_sample(spr, sx, sy);
            if a == 0 {
                continue;
            }
            let a = a as f64 * alpha_mul;
            blend_float_px(
                buf,
                py as usize * width + px as usize,
                r as f32,
                g as f32,
                b as f32,
                a as f32,
            );
        }
    }
}

fn draw_sprite(
    frame: &mut [u8],
    width: usize,
    height: usize,
    pal: &[u8],
    lut: &[u8],
    spr: &Sprite,
    cx: f64,
    cy: f64,
    scale: f64,
    alpha_mul: f64,
) {
    if scale <= 0.001 || spr.w == 0 || alpha_mul <= 0.001 {
        return;
    }
    let dw = spr.w as f64 * scale;
    let dh = spr.h as f64 * scale;
    let x0 = cx - dw * 0.5;
    let y0 = cy - dh * 0.5;
    let ix0 = x0.floor() as i64;
    let iy0 = y0.floor() as i64;
    let ix1 = (x0 + dw).ceil() as i64;
    let iy1 = (y0 + dh).ceil() as i64;
    let ix0 = ix0.max(0);
    let iy0 = iy0.max(0);
    let ix1 = ix1.min(width as i64);
    let iy1 = iy1.min(height as i64);
    if ix1 <= ix0 || iy1 <= iy0 {
        return;
    }
    for py in iy0..iy1 {
        for px in ix0..ix1 {
            let sx = (px as f64 + 0.5 - x0) / scale - 0.5;
            let sy = (py as f64 + 0.5 - y0) / scale - 0.5;
            let (r, g, b, a) = bilinear_sample(spr, sx, sy);
            if a == 0 {
                continue;
            }
            let a = (a as f64 * alpha_mul).round().clamp(0.0, 255.0) as u8;
            blend_rgba(
                frame,
                pal,
                lut,
                py as usize * width + px as usize,
                r,
                g,
                b,
                a,
            );
        }
    }
}

/// Four-tap box sample for flat wheel regions.  There is deliberately no
/// nearest-neighbour path anywhere in the renderer: even the flat cone and
/// pocket beds are filtered, so a rotating texel never snaps between tones.
fn draw_rgba_palette(frame: &mut [u8], width: usize, pal: &[u8], lut: &[u8], spr: &PopSprite) {
    for y in 0..spr.h {
        for x in 0..spr.w {
            let o = (y * spr.w + x) * 4;
            let a = spr.data[o + 3];
            if a == 0 {
                continue;
            }
            let pos = (spr.y0 + y) * width + spr.x0 + x;
            if a == 255 {
                frame[pos] = lut_idx(lut, spr.data[o], spr.data[o + 1], spr.data[o + 2]);
            } else {
                blend_rgba(
                    frame,
                    pal,
                    lut,
                    pos,
                    spr.data[o],
                    spr.data[o + 1],
                    spr.data[o + 2],
                    a,
                );
            }
        }
    }
}

fn draw_rgba_float(buf: &mut [f32], width: usize, spr: &PopSprite) {
    for y in 0..spr.h {
        for x in 0..spr.w {
            let o = (y * spr.w + x) * 4;
            let a = spr.data[o + 3] as f32;
            if a <= 0.0 {
                continue;
            }
            blend_float_px(
                buf,
                (spr.y0 + y) * width + spr.x0 + x,
                spr.data[o] as f32,
                spr.data[o + 1] as f32,
                spr.data[o + 2] as f32,
                a,
            );
        }
    }
}

#[inline]
fn sample_wheel_4x4(tex: &[u8], tw: usize, sx: f32, sy: f32) -> (u8, u8, u8) {
    let max = (tw - 2) as f32;
    let x0 = sx.clamp(0.0, max).floor() as usize;
    let y0 = sy.clamp(0.0, max).floor() as usize;
    let stride = tw * 3;
    let o = (y0 * tw + x0) * 3;
    let base = tex.as_ptr();
    let mut r = 0u32;
    let mut g = 0u32;
    let mut b = 0u32;
    unsafe {
        for row in 0..2 {
            let p = base.add(o + row * stride);
            for col in 0..2 {
                let q = p.add(col * 3);
                r += *q as u32;
                g += *q.add(1) as u32;
                b += *q.add(2) as u32;
            }
        }
    }
    ((r / 4) as u8, (g / 4) as u8, (b / 4) as u8)
}

/// Sixteen-tap sample on colour edges, digit strokes and the hub.
#[inline]
fn sample_wheel_4x16(tex: &[u8], tw: usize, sx: f32, sy: f32) -> (u8, u8, u8) {
    let max = (tw - 4) as f32;
    let x0 = sx.clamp(0.0, max).floor() as usize;
    let y0 = sy.clamp(0.0, (tw - 4) as f32).floor() as usize;
    let stride = tw * 3;
    let o = (y0 * tw + x0) * 3;
    let base = tex.as_ptr();
    let mut r = 0u32;
    let mut g = 0u32;
    let mut b = 0u32;
    unsafe {
        for row in 0..4 {
            let p = base.add(o + row * stride);
            for col in 0..4 {
                let q = p.add(col * 3);
                r += *q as u32;
                g += *q.add(1) as u32;
                b += *q.add(2) as u32;
            }
        }
    }
    ((r / 16) as u8, (g / 16) as u8, (b / 16) as u8)
}

#[inline]
pub fn pocket_zone_colors(c: PocketColor) -> ((f32, f32, f32), (f32, f32, f32)) {
    match c {
        PocketColor::Red => ((229.0, 36.0, 59.0), (195.0, 31.0, 50.0)),
        PocketColor::Black => ((39.0, 39.0, 53.0), (33.0, 33.0, 45.0)),
        PocketColor::Green => ((25.0, 180.0, 90.0), (21.0, 153.0, 76.0)),
    }
}

// Hover-style reveal geometry.  The inner edge is pinned to the cone line;
// only the outer radius and the angular width grow.
pub const POP_INNER_R: f64 = 106.0;
pub const POP_REST_OUTER_R: f64 = 170.0;
pub const POP_FINAL_OUTER_R: f64 = 182.0;
pub const POP_WIDTH_SCALE: f64 = 1.28;
pub const POP_DIGIT_SCALE: f64 = 1.25;
pub const POP_SHADOW_OFFSET: f64 = 3.0;
pub const POP_GOLD: (f32, f32, f32) = (245.0, 197.0, 66.0);

/// Returns (outer radius, angular-width multiplier, digit scale) for the
/// eased pop value `q`.  `q` briefly exceeds 1 for the ease-out-back
/// overshoot (about 1.20 at the peak), then settles at exactly 1.
#[inline]
pub fn pop_shape(q: f64) -> (f64, f64, f64) {
    let q = q.max(0.0);
    (
        POP_REST_OUTER_R + (POP_FINAL_OUTER_R - POP_REST_OUTER_R) * q,
        1.0 + (POP_WIDTH_SCALE - 1.0) * q,
        1.0 + (POP_DIGIT_SCALE - 1.0) * q,
    )
}

#[inline]
fn edge_cover(dist: f64) -> f64 {
    (dist + 0.5).clamp(0.0, 1.0)
}

impl<'a> Renderer<'a> {
    pub fn new(assets: &'a Assets, plan: SpinPlan) -> Self {
        Self {
            assets,
            plan,
            wheel_step_ms: 0.0,
            frame_ms: 40.0,
            timers: None,
        }
    }

    pub fn with_wheel_step(mut self, ms: f64) -> Self {
        self.wheel_step_ms = ms;
        self
    }

    pub fn with_frame_ms(mut self, ms: f64) -> Self {
        self.frame_ms = ms;
        self
    }

    pub fn with_timers(mut self, timers: Arc<RenderTimers>) -> Self {
        self.timers = Some(timers);
        self
    }

    pub fn render_all(&self, times: &[u32]) -> Vec<Vec<u8>> {
        let n = self.assets.geo.width as usize * self.assets.geo.height as usize;
        let stop = self.plan.wheel_stop_ms;
        let plain = if stop >= 0.0 {
            let mut b = vec![0u8; n];
            self.render_wheel_into(stop, &mut b);
            Some(b)
        } else {
            None
        };
        let revealed = {
            let rt = self.plan.settle_ms as f64 + 900.0;
            let mut b = vec![0u8; n];
            self.render_wheel_into(rt, &mut b);
            Some(b)
        };
        let mut frames: Vec<Vec<u8>> = (0..times.len()).map(|_| vec![0u8; n]).collect();
        frames.par_iter_mut().enumerate().for_each(|(i, buf)| {
            let t = times[i] as f64;
            let pop = self.plan.reveal_progress(t);
            if pop >= 0.999 {
                if let Some(base) = &revealed {
                    buf.copy_from_slice(base);
                    self.render_dynamic_into(t, buf);
                    return;
                }
            }
            if let Some(base) = &plain {
                if t >= stop - 0.5 && pop <= 0.0001 {
                    buf.copy_from_slice(base);
                    self.render_dynamic_into(t, buf);
                    return;
                }
            }
            self.render_into(t, buf);
        });
        frames
    }

    #[cfg(feature = "bake")]
    pub fn render_frame(&self, t_ms: f64) -> Vec<u8> {
        let n = self.assets.geo.width as usize * self.assets.geo.height as usize;
        let mut buf = vec![0u8; n];
        self.render_into(t_ms, &mut buf);
        buf
    }

    pub fn render_into(&self, t_ms: f64, buf: &mut [u8]) {
        self.render_wheel_into(t_ms, buf);
        self.render_dynamic_into(t_ms, buf);
    }

    /// Final-state still: unquantised float RGB with 8-bit alpha.  It shares
    /// the wheel selection and sprite art with the GIF path but never maps a
    /// colour through the GIF palette or LUT.
    pub fn render_rgba_at(&self, t_ms: f64) -> Vec<u8> {
        let a = self.assets;
        let g = &a.geo;
        let width = g.width as usize;
        let height = g.height as usize;
        let mut buf = vec![0.0f32; width * height * 4];
        for i in 0..width * height {
            let idx = a.background[i];
            if idx == TRANSPARENT {
                continue;
            }
            let c = palette_color(a.palette, idx);
            let o = i * 4;
            buf[o] = c[0] as f32;
            buf[o + 1] = c[1] as f32;
            buf[o + 2] = c[2] as f32;
            buf[o + 3] = 255.0;
        }

        let reveal_t = (t_ms - self.plan.settle_ms as f64).max(0.0) / 1000.0;
        let wheel_hd = if self.plan.layout == crate::wheel::Layout::American {
            a.wheel_american_hd4
        } else {
            a.wheel_european_hd4
        };
        let wheel_edge = if self.plan.layout == crate::wheel::Layout::American {
            a.wheel_edge_american
        } else {
            a.wheel_edge_european
        };
        let pocket_mask = if self.plan.layout == crate::wheel::Layout::American {
            a.pocket_mask_american
        } else {
            a.pocket_mask_european
        };
        let dim = self.plan.dim_progress(t_ms);
        let slot = TAU / self.plan.layout.pockets().len() as f64;
        let wheel_time = if self.wheel_step_ms > 0.0 {
            let step = self.wheel_step_ms;
            ((t_ms / step).floor() * step).min(self.plan.hold_end_ms_public())
        } else {
            t_ms
        };
        let wheel_angle = self.plan.wheel_angle_at(wheel_time);
        let rot_sin = wheel_angle.sin();
        let rot_cos = wheel_angle.cos();
        let hd_w = (g.width * 4) as usize;
        let hd_c4 = (g.width * 2) as f64;
        let angle_steps = g.angle_steps as i64;
        let angle_mask = g.angle_steps - 1;
        let angle_bits = g.angle_steps.trailing_zeros();
        let widx = ((wheel_angle / TAU * angle_steps as f64).round() as i64).rem_euclid(angle_steps)
            as u32;
        let off = (angle_steps as u32 - widx) & angle_mask;
        let pos = &a.wheel_pos;
        let base = &a.wheel_base;
        let cov = &a.wheel_cov;

        for i in 0..pos.len() {
            let p = pos[i] as usize;
            let b = base[i];
            let idx = (b & !angle_mask) + ((b + off) & angle_mask);
            let x = (p % width) as f64 + 0.5;
            let y = (p / width) as f64 + 0.5;
            let dx = x - g.cx as f64;
            let dy = y - g.cy as f64;
            let r_px = (idx >> angle_bits) as f64 * WHEEL_RADIAL_STEP_PX;
            let edge = (wheel_edge[(idx >> 3) as usize] >> (idx & 7)) & 1 == 1;
            let tx = dx * rot_cos + dy * rot_sin;
            let ty = -dx * rot_sin + dy * rot_cos;
            let (mut r, mut gg, mut bb) = if edge || r_px >= g.pocket_inner_r as f64 {
                let sx = (hd_c4 + tx * 4.0 - 1.5) as f32;
                let sy = (hd_c4 + ty * 4.0 - 1.5) as f32;
                sample_wheel_4x16(wheel_hd, hd_w, sx, sy)
            } else {
                let sx = (hd_c4 + tx * 4.0) as f32;
                let sy = (hd_c4 + ty * 4.0) as f32;
                sample_wheel_4x4(wheel_hd, hd_w, sx, sy)
            };
            if dim > 0.0 {
                let body = (pocket_mask[(idx >> 3) as usize] >> (idx & 7)) & 1 == 1;
                if body {
                    let winner =
                        wrap_rad(ty.atan2(tx) - self.plan.target_angle).abs() <= slot * 0.5;
                    if !winner {
                        let f = 1.0 - 0.18 * dim as f32;
                        r = (r as f32 * f).round() as u8;
                        gg = (gg as f32 * f).round() as u8;
                        bb = (bb as f32 * f).round() as u8;
                    }
                }
            }
            let alpha = cov[i] as f32;
            blend_float_px(&mut buf, p, r as f32, gg as f32, bb as f32, alpha);
        }

        for o in &a.overlay {
            let rgba = o.rgba;
            blend_float_px(
                &mut buf,
                o.pos as usize,
                (rgba & 255) as f32,
                ((rgba >> 8) & 255) as f32,
                ((rgba >> 16) & 255) as f32,
                ((rgba >> 24) & 255) as f32,
            );
        }

        if let Some(pop) = self.pop_sprite(t_ms) {
            draw_rgba_float(&mut buf, width, &pop);
        }

        // Ball, shadow, badge and sparkles use the same sprite art as the GIF.
        let ball_abs = self.plan.ball_abs_at(t_ms);
        let ball_r = self
            .plan
            .ball_radius_at(t_ms, g.track_r as f64, g.rest_r as f64);
        let (bx, by) = self.point_at(ball_abs, ball_r);
        let visual_scale = self.plan.ball_scale_at(t_ms);
        let hop = ((visual_scale - 1.0) / 0.15).clamp(0.0, 1.0);
        let sh_scale = 0.5 * (g.ball_r as f64 / 7.5) * (1.0 + 0.28 * hop);
        let sh_alpha = 0.72 * (1.0 - 0.25 * hop);
        draw_sprite_float(
            &mut buf,
            width,
            height,
            &a.shadow,
            bx + g.ball_r as f64 * 0.27 + 3.0 * hop,
            by + g.ball_r as f64 * 0.33 + 4.0 * hop,
            sh_scale,
            sh_alpha,
        );
        let fx = bx - bx.floor();
        let fy = by - by.floor();
        let phase = &a.ball_phases;
        let px = ((fx * phase.nx as f64).round() as u32) % phase.nx as u32;
        let py = ((fy * phase.ny as f64).round() as u32) % phase.ny as u32;
        let off_bytes = ((py * phase.nx as u32 + px) as usize) * phase.w * phase.h * 4;
        let spr = Sprite {
            w: phase.w,
            h: phase.h,
            data: &phase.data[off_bytes..off_bytes + phase.w * phase.h * 4],
        };
        let s = visual_scale;
        let cx = bx - (px as f64 / phase.nx as f64) * s;
        let cy = by - (py as f64 / phase.ny as f64) * s;
        draw_sprite_float(&mut buf, width, height, &spr, cx, cy, s, 1.0);

        let badge_scale = self.plan.badge_scale(t_ms);
        if badge_scale > 0.002 {
            let alpha = 1.0f64;
            let spr = &a.badges[a.badge_index(self.plan.target)];
            let scale = (2.0 * g.badge_r as f64) / spr.w as f64 * badge_scale;
            draw_sprite_float(
                &mut buf,
                width,
                height,
                spr,
                g.cx as f64,
                g.cy as f64,
                scale,
                alpha,
            );
            let sparkle_alpha = self.plan.sparkle_alpha(t_ms);
            if sparkle_alpha > 0.01 {
                let twinkle_t = reveal_t.min(0.60);
                let twinkle = 0.90 + 0.10 * (TAU * 1.3 * twinkle_t + self.plan.sparkle_phase).sin();
                let sz = g.badge_r as f64 / 64.0;
                let specs = [
                    (205.0_f64.to_radians(), g.badge_r as f64 * 1.32, 10.0 * sz),
                    (332.0_f64.to_radians(), g.badge_r as f64 * 1.48, 12.0 * sz),
                    (72.0_f64.to_radians(), g.badge_r as f64 * 1.28, 8.0 * sz),
                    (250.0_f64.to_radians(), g.badge_r as f64 * 1.56, 9.0 * sz),
                    (20.0_f64.to_radians(), g.badge_r as f64 * 1.40, 11.0 * sz),
                ];
                for (ang, radius, size) in specs {
                    let x = g.cx as f64 + radius * ang.cos();
                    let y = g.cy as f64 + radius * ang.sin();
                    draw_sprite_float(
                        &mut buf,
                        width,
                        height,
                        &a.sparkle,
                        x,
                        y,
                        (size * twinkle) / 28.0,
                        sparkle_alpha,
                    );
                }
            }
        }

        let mut out = vec![0u8; width * height * 4];
        for i in 0..width * height {
            let o = i * 4;
            out[o] = buf[o].round().clamp(0.0, 255.0) as u8;
            out[o + 1] = buf[o + 1].round().clamp(0.0, 255.0) as u8;
            out[o + 2] = buf[o + 2].round().clamp(0.0, 255.0) as u8;
            out[o + 3] = buf[o + 3].round().clamp(0.0, 255.0) as u8;
        }
        out
    }

    fn render_wheel_into(&self, t_ms: f64, buf: &mut [u8]) {
        let a = self.assets;
        let g = &a.geo;
        let width = g.width as usize;
        let height = g.height as usize;
        debug_assert_eq!(buf.len(), width * height);
        buf.copy_from_slice(a.background);
        let pal = a.palette;
        let lut = a.lut;

        // ---- rotating wheel -------------------------------------------------
        let wheel_edge = if self.plan.layout == crate::wheel::Layout::American {
            a.wheel_edge_american
        } else {
            a.wheel_edge_european
        };
        let wheel_hd = if self.plan.layout == crate::wheel::Layout::American {
            a.wheel_american_hd4
        } else {
            a.wheel_european_hd4
        };
        let wheel_flat = if self.plan.layout == crate::wheel::Layout::American {
            a.wheel_flat_american
        } else {
            a.wheel_flat_european
        };
        let pocket_mask = if self.plan.layout == crate::wheel::Layout::American {
            a.pocket_mask_american
        } else {
            a.pocket_mask_european
        };
        let dim = self.plan.dim_progress(t_ms);
        let slot = TAU / self.plan.layout.pockets().len() as f64;
        let wheel_time = if self.wheel_step_ms > 0.0 {
            let step = self.wheel_step_ms;
            let q = (t_ms / step).floor() * step;
            q.min(self.plan.hold_end_ms_public())
        } else {
            t_ms
        };
        let wheel_angle = self.plan.wheel_angle_at(wheel_time);
        let rot_sin = wheel_angle.sin();
        let rot_cos = wheel_angle.cos();
        let hd_w = (g.width * 4) as usize;
        let hd_c4 = (g.width * 2) as f64;
        let angle_steps = g.angle_steps as i64;
        let angle_mask = g.angle_steps - 1;
        let angle_bits = g.angle_steps.trailing_zeros();
        let widx = ((wheel_angle / TAU * angle_steps as f64).round() as i64).rem_euclid(angle_steps)
            as u32;
        let off = (angle_steps as u32 - widx) & angle_mask;
        let pos = &a.wheel_pos;
        let base = &a.wheel_base;
        let cov = &a.wheel_cov;

        let wheel_start = std::time::Instant::now();
        for i in 0..pos.len() {
            let p = pos[i] as usize;
            let b = base[i];
            let idx = (b & !angle_mask) + ((b + off) & angle_mask);
            let flat = wheel_flat[idx as usize];
            let ti = if dim == 0.0 && flat != 255 {
                flat
            } else {
                let x = (p % width) as f64 + 0.5;
                let y = (p / width) as f64 + 0.5;
                let dx = x - g.cx as f64;
                let dy = y - g.cy as f64;
                let r_px = (idx >> angle_bits) as f64 * WHEEL_RADIAL_STEP_PX;
                let edge = (wheel_edge[(idx >> 3) as usize] >> (idx & 7)) & 1 == 1;
                let mid = r_px >= g.pocket_inner_r as f64;
                let tx = dx * rot_cos + dy * rot_sin;
                let ty = -dx * rot_sin + dy * rot_cos;
                let (mut r, mut gg, mut b) = if edge || mid {
                    let sx = (hd_c4 + tx * 4.0 - 1.5) as f32;
                    let sy = (hd_c4 + ty * 4.0 - 1.5) as f32;
                    sample_wheel_4x16(wheel_hd, hd_w, sx, sy)
                } else {
                    let sx = (hd_c4 + tx * 4.0) as f32;
                    let sy = (hd_c4 + ty * 4.0) as f32;
                    sample_wheel_4x4(wheel_hd, hd_w, sx, sy)
                };
                if dim > 0.0 {
                    let body = (pocket_mask[(idx >> 3) as usize] >> (idx & 7)) & 1 == 1;
                    if body {
                        let winner =
                            wrap_rad(ty.atan2(tx) - self.plan.target_angle).abs() <= slot * 0.5;
                        if !winner {
                            let f = 1.0 - 0.18 * dim as f32;
                            r = (r as f32 * f).round() as u8;
                            gg = (gg as f32 * f).round() as u8;
                            b = (b as f32 * f).round() as u8;
                        }
                    }
                }
                lut_idx(&a.wheel_lut, r, gg, b)
            };
            let c = cov[i];
            if c == 255 {
                buf[p] = ti;
            } else {
                let srgb = palette_color(pal, ti);
                blend_rgba(buf, pal, lut, p, srgb[0], srgb[1], srgb[2], c);
            }
        }
        if let Some(tm) = &self.timers {
            tm.wheel_ns
                .fetch_add(wheel_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
        }

        // ---- static screen-space lighting overlay ---------------------------
        for o in &a.overlay {
            let rgba = o.rgba;
            let r = (rgba & 255) as u8;
            let gg = ((rgba >> 8) & 255) as u8;
            let b = ((rgba >> 16) & 255) as u8;
            let alpha = ((rgba >> 24) & 255) as u8;
            blend_rgba(buf, pal, lut, o.pos as usize, r, gg, b, alpha);
        }

        // ---- winner hover pop ----------------------------------------------
        if let Some(pop) = self.pop_sprite(t_ms) {
            draw_rgba_palette(buf, width, pal, lut, &pop);
        }
    }

    fn render_dynamic_into(&self, t_ms: f64, buf: &mut [u8]) {
        let dyn_start = std::time::Instant::now();
        let a = self.assets;
        let g = &a.geo;
        let width = g.width as usize;
        let height = g.height as usize;
        debug_assert_eq!(buf.len(), width * height);
        let pal = a.palette;
        let lut = a.lut;
        let reveal_t = (t_ms - self.plan.settle_ms as f64).max(0.0) / 1000.0;
        // ---- ball, motion streak, shadow ------------------------------------
        let ball_abs = self.plan.ball_abs_at(t_ms);
        let ball_r = self
            .plan
            .ball_radius_at(t_ms, g.track_r as f64, g.rest_r as f64);
        let (bx, by) = self.point_at(ball_abs, ball_r);
        let ball_diam = 2.0 * g.ball_r as f64;
        let visual_scale = self.plan.ball_scale_at(t_ms);

        // Continuous tapered streak along the real per-frame absolute arc.
        let t_prev = (t_ms - self.frame_ms).max(0.0);
        let prev_abs = self.plan.ball_abs_at(t_prev);
        let arc = wrap_rad(ball_abs - prev_abs).abs();
        let arc_px = arc * ball_r;
        if t_ms > 0.0 && arc_px >= 1.5 * ball_diam {
            let length = arc_px.min(60.0);
            if length >= 1.0 {
                let n = (length.ceil() as usize + 1).max(2);
                let t_span = self.frame_ms * (length / arc_px).clamp(0.0, 1.0);
                let mut samples = Vec::with_capacity(n);
                for k in 0..n {
                    let u = k as f64 / (n - 1) as f64;
                    let d = length * u;
                    let tt = (t_ms - t_span * u).max(0.0);
                    let ang = self.plan.ball_abs_at(tt);
                    let r = self
                        .plan
                        .ball_radius_at(tt, g.track_r as f64, g.rest_r as f64);
                    let (sx, sy) = self.point_at(ang, r);
                    let _ = d;
                    samples.push((sx, sy, u));
                }
                let mut minx = f64::MAX;
                let mut maxx = f64::MIN;
                let mut miny = f64::MAX;
                let mut maxy = f64::MIN;
                for s in &samples {
                    minx = minx.min(s.0 - 6.0);
                    maxx = maxx.max(s.0 + 6.0);
                    miny = miny.min(s.1 - 6.0);
                    maxy = maxy.max(s.1 + 6.0);
                }
                let x0 = minx.floor().max(0.0) as usize;
                let x1 = (maxx.ceil() as i64).clamp(0, width as i64) as usize;
                let y0 = miny.floor().max(0.0) as usize;
                let y1 = (maxy.ceil() as i64).clamp(0, height as i64) as usize;
                for py in y0..y1 {
                    for px in x0..x1 {
                        let fx = px as f64 + 0.5;
                        let fy = py as f64 + 0.5;
                        let mut best = f64::MAX;
                        let mut bu = 1.0;
                        for &(sx, sy, u) in &samples {
                            let dx = fx - sx;
                            let dy = fy - sy;
                            let d = dx * dx + dy * dy;
                            if d < best {
                                best = d;
                                bu = u;
                            }
                        }
                        let band = if bu < 0.2 {
                            0
                        } else if bu < 0.4 {
                            1
                        } else if bu < 0.6 {
                            2
                        } else if bu < 0.8 {
                            3
                        } else {
                            4
                        };
                        let width_frac = [0.4f64, 0.3, 0.225, 0.15, 0.1][band];
                        let half = ball_diam * width_frac;
                        if best <= half * half {
                            if band < 4 {
                                let p = py * width + px;
                                buf[p] = a.trail_lut[buf[p] as usize * 5 + band];
                            }
                        }
                    }
                }
            }
        }

        let hop = ((visual_scale - 1.0) / 0.15).clamp(0.0, 1.0);
        let sh_scale = 0.5 * (g.ball_r as f64 / 7.5) * (1.0 + 0.28 * hop);
        let sh_alpha = 0.72 * (1.0 - 0.25 * hop);
        draw_sprite(
            buf,
            width,
            height,
            pal,
            lut,
            &a.shadow,
            bx + g.ball_r as f64 * 0.27 + 3.0 * hop,
            by + g.ball_r as f64 * 0.33 + 4.0 * hop,
            sh_scale,
            sh_alpha,
        );

        // 8x8 sub-pixel ball phases, selected from the true centre.
        let fx = bx - bx.floor();
        let fy = by - by.floor();
        let phase = &a.ball_phases;
        let px = ((fx * phase.nx as f64).round() as u32) % phase.nx as u32;
        let py = ((fy * phase.ny as f64).round() as u32) % phase.ny as u32;
        let off_bytes = ((py * phase.nx as u32 + px) as usize) * phase.w * phase.h * 4;
        let spr = Sprite {
            w: phase.w,
            h: phase.h,
            data: &phase.data[off_bytes..off_bytes + phase.w * phase.h * 4],
        };
        let s = visual_scale;
        let cx = bx - (px as f64 / phase.nx as f64) * s;
        let cy = by - (py as f64 / phase.ny as f64) * s;
        draw_sprite(buf, width, height, pal, lut, &spr, cx, cy, s, 1.0);

        // ---- winner badge ---------------------------------------------------
        let badge_scale = self.plan.badge_scale(t_ms);
        if badge_scale > 0.002 {
            let alpha = 1.0f64;
            let spr = &a.badges[a.badge_index(self.plan.target)];
            let scale = (2.0 * g.badge_r as f64) / spr.w as f64 * badge_scale;
            draw_sprite(
                buf,
                width,
                height,
                pal,
                lut,
                spr,
                g.cx as f64,
                g.cy as f64,
                scale,
                alpha,
            );

            let sparkle_alpha = self.plan.sparkle_alpha(t_ms);
            if sparkle_alpha > 0.01 {
                let twinkle_t = reveal_t.min(0.60);
                let twinkle = 0.90 + 0.10 * (TAU * 1.3 * twinkle_t + self.plan.sparkle_phase).sin();
                let sz = g.badge_r as f64 / 64.0;
                let specs = [
                    (205.0_f64.to_radians(), g.badge_r as f64 * 1.32, 10.0 * sz),
                    (332.0_f64.to_radians(), g.badge_r as f64 * 1.48, 12.0 * sz),
                    (72.0_f64.to_radians(), g.badge_r as f64 * 1.28, 8.0 * sz),
                    (250.0_f64.to_radians(), g.badge_r as f64 * 1.56, 9.0 * sz),
                    (20.0_f64.to_radians(), g.badge_r as f64 * 1.40, 11.0 * sz),
                ];
                for (ang, radius, size) in specs {
                    let x = g.cx as f64 + radius * ang.cos();
                    let y = g.cy as f64 + radius * ang.sin();
                    draw_sprite(
                        buf,
                        width,
                        height,
                        pal,
                        lut,
                        &a.sparkle,
                        x,
                        y,
                        (size * twinkle) / 28.0,
                        sparkle_alpha,
                    );
                }
            }
        }
        if let Some(tm) = &self.timers {
            tm.dynamic_ns
                .fetch_add(dyn_start.elapsed().as_nanos() as u64, Ordering::Relaxed);
        }
    }

    /// Builds the screen-space winning-pocket sprite for the current pop
    /// value: a hard-edged 3-band shadow, the brightened sector, a 2.5 px
    /// gold outline and the digit re-sampled at 1.25x from the wheel texture.
    /// Returns straight RGBA at the fixed 400 px canvas size.
    fn pop_sprite(&self, t_ms: f64) -> Option<PopSprite> {
        let q = self.plan.reveal_progress(t_ms);
        if q <= 0.001 {
            return None;
        }
        let a = self.assets;
        let g = &a.geo;
        let width = g.width as usize;
        let height = g.height as usize;
        let (outer, width_scale, digit_scale) = pop_shape(q);
        let n = self.plan.layout.pockets().len() as f64;
        let half = std::f64::consts::PI / n * width_scale;
        let wheel_angle = self.plan.wheel_angle_at(t_ms);
        let winner_screen = self.plan.target_angle + wheel_angle;
        let wheel_hd = if self.plan.layout == crate::wheel::Layout::American {
            a.wheel_american_hd4
        } else {
            a.wheel_european_hd4
        };
        let pocket_mask = if self.plan.layout == crate::wheel::Layout::American {
            a.pocket_mask_american
        } else {
            a.pocket_mask_european
        };
        let hd_w = (g.width * 4) as usize;
        let hd_c4 = (g.width * 2) as f64;
        let angle_steps = g.angle_steps as i64;
        let angle_bits = g.angle_steps.trailing_zeros();
        let radial_scale = (outer - POP_INNER_R) / (POP_REST_OUTER_R - POP_INNER_R);
        let digit_r = POP_INNER_R + (155.0 - POP_INNER_R) * radial_scale;

        // Only the winning wedge (plus its 3 px shadow) needs compositing.
        let cx = g.cx as f64;
        let cy = g.cy as f64;
        let mut minx = f64::MAX;
        let mut maxx = f64::MIN;
        let mut miny = f64::MAX;
        let mut maxy = f64::MIN;
        let mut consider = |ang: f64, rad: f64| {
            let x = cx + rad * ang.cos();
            let y = cy + rad * ang.sin();
            minx = minx.min(x);
            maxx = maxx.max(x);
            miny = miny.min(y);
            maxy = maxy.max(y);
        };
        for cand in [
            0.0,
            std::f64::consts::FRAC_PI_2,
            std::f64::consts::PI,
            1.5 * std::f64::consts::PI,
        ] {
            if wrap_rad(cand - winner_screen).abs() <= half {
                consider(cand, outer + 4.0);
            }
        }
        for ang in [winner_screen - half, winner_screen, winner_screen + half] {
            consider(ang, POP_INNER_R - 4.0);
            consider(ang, outer + 4.0);
        }
        let x0 = (minx.floor() as i64 - 2).clamp(0, width as i64) as usize;
        let y0 = (miny.floor() as i64 - 2).clamp(0, height as i64) as usize;
        let x1 = ((maxx + POP_SHADOW_OFFSET).ceil() as i64 + 2).clamp(0, width as i64) as usize;
        let y1 = ((maxy + POP_SHADOW_OFFSET).ceil() as i64 + 2).clamp(0, height as i64) as usize;
        let sw = x1.saturating_sub(x0);
        let sh = y1.saturating_sub(y0);
        if sw == 0 || sh == 0 {
            return None;
        }
        let mut spr = vec![0u8; sw * sh * 4];
        let mut put = |pos: usize, r: f32, gg: f32, b: f32, alpha: f32| {
            if alpha <= 0.0 {
                return;
            }
            let o = pos * 4;
            let sa = alpha.clamp(0.0, 1.0);
            let da = spr[o + 3] as f32 / 255.0;
            let oa = sa + da * (1.0 - sa);
            if oa <= 1e-6 {
                return;
            }
            spr[o] = ((r * sa + spr[o] as f32 * da * (1.0 - sa)) / oa).round() as u8;
            spr[o + 1] = ((gg * sa + spr[o + 1] as f32 * da * (1.0 - sa)) / oa).round() as u8;
            spr[o + 2] = ((b * sa + spr[o + 2] as f32 * da * (1.0 - sa)) / oa).round() as u8;
            spr[o + 3] = (oa * 255.0).round() as u8;
        };
        for y in y0..y1 {
            for x in x0..x1 {
                let dx = x as f64 + 0.5 - cx;
                let dy = y as f64 + 0.5 - cy;
                let r = (dx * dx + dy * dy).sqrt();
                if r < 102.0 || r > outer + 4.0 {
                    continue;
                }
                let d = wrap_rad(dy.atan2(dx) - winner_screen);
                let radial_cov = edge_cover(r - POP_INNER_R).min(edge_cover(outer - r));
                let angular_cov = edge_cover((half - d.abs()) * r);
                let cov = radial_cov.min(angular_cov);
                let pos = (y - y0) * sw + (x - x0);

                if cov < 0.5 {
                    let sdx = dx - POP_SHADOW_OFFSET;
                    let sdy = dy - POP_SHADOW_OFFSET;
                    let sr = (sdx * sdx + sdy * sdy).sqrt();
                    if sr >= POP_INNER_R && sr <= outer {
                        let sd = wrap_rad(sdy.atan2(sdx) - winner_screen);
                        if sd.abs() <= half {
                            let inner = (sr - POP_INNER_R)
                                .min(outer - sr)
                                .min((half - sd.abs()) * sr);
                            let alpha = if inner < 1.0 {
                                150.0
                            } else if inner < 2.0 {
                                110.0
                            } else if inner < 3.0 {
                                70.0
                            } else {
                                0.0
                            };
                            put(pos, 5.0, 8.0, 16.0, alpha / 255.0);
                        }
                    }
                }

                if cov > 0.0 {
                    let edge_dist = (outer - r).min((half - d.abs()) * r).max(0.0);
                    let gold_cov = edge_cover(2.5 - edge_dist + 0.5).min(cov);
                    // Repaint the winner body in its exact original zone/bed
                    // colours (no brightened hue).  Digits are painted later.
                    let r_src = POP_INNER_R + (r - POP_INNER_R) / radial_scale;
                    let ang_src = self.plan.target_angle + d / width_scale;
                    let (zone, bed) = pocket_zone_colors(self.plan.target.color());
                    let (mut br, mut bg, mut bb) = if r_src < 140.0 { bed } else { zone };
                    let ridx = (r_src / WHEEL_RADIAL_STEP_PX).round() as u32;
                    let aidx = ((ang_src.rem_euclid(TAU) / TAU * angle_steps as f64).round() as i64)
                        .rem_euclid(angle_steps) as u32;
                    let src_idx = (ridx << angle_bits) | aidx;
                    let bit = src_idx as usize;
                    if (pocket_mask[bit >> 3] >> (bit & 7)) & 1 == 1 {
                        let tx = r_src * ang_src.cos();
                        let ty = r_src * ang_src.sin();
                        let sx = (hd_c4 + tx * 4.0 - 1.5) as f32;
                        let sy = (hd_c4 + ty * 4.0 - 1.5) as f32;
                        let (sr, sg, sb) = sample_wheel_4x16(wheel_hd, hd_w, sx, sy);
                        br = sr as f32;
                        bg = sg as f32;
                        bb = sb as f32;
                    }
                    let gc = gold_cov as f32;
                    let fr = br * (1.0 - gc) + POP_GOLD.0 * gc;
                    let fg = bg * (1.0 - gc) + POP_GOLD.1 * gc;
                    let fb = bb * (1.0 - gc) + POP_GOLD.2 * gc;
                    put(pos, fr, fg, fb, cov as f32);

                    let arc = d.abs() * r;
                    if (r - digit_r).abs() < 24.0 * digit_scale && arc < 30.0 * digit_scale {
                        let r_src = 155.0 + (r - digit_r) / digit_scale;
                        if (138.0..=171.0).contains(&r_src) {
                            let d_src = d * r / (digit_scale * r_src);
                            let ang_src = self.plan.target_angle + d_src;
                            let ridx = (r_src / WHEEL_RADIAL_STEP_PX).round() as u32;
                            let aidx = ((ang_src.rem_euclid(TAU) / TAU * angle_steps as f64).round()
                                as i64)
                                .rem_euclid(angle_steps)
                                as u32;
                            let src_idx = (ridx << angle_bits) | aidx;
                            let bit = src_idx as usize;
                            if (pocket_mask[bit >> 3] >> (bit & 7)) & 1 == 0 {
                                let tx = r_src * ang_src.cos();
                                let ty = r_src * ang_src.sin();
                                let sx = (hd_c4 + tx * 4.0 - 1.5) as f32;
                                let sy = (hd_c4 + ty * 4.0 - 1.5) as f32;
                                let (dr, dg, db) = sample_wheel_4x16(wheel_hd, hd_w, sx, sy);
                                put(pos, dr as f32, dg as f32, db as f32, (cov as f32).min(1.0));
                            }
                        }
                    }
                }
            }
        }
        Some(PopSprite {
            x0,
            y0,
            w: sw,
            h: sh,
            data: spr,
        })
    }

    #[inline]
    fn point_at(&self, angle: f64, radius: f64) -> (f64, f64) {
        let g = &self.assets.geo;
        (
            g.cx as f64 + radius * angle.cos(),
            g.cy as f64 + radius * angle.sin(),
        )
    }
}
