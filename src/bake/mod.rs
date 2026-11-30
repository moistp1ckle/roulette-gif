//! Asset baking.  This module is compiled only with the `bake` feature and is
//! never touched by the render path.
//!
//! Everything is authored at 2x and box-downsampled.  The rotating wheel is
//! rasterised in polar coordinates (radius x 8192 angles) so runtime rotation
//! is just an integer offset into a byte texture.

use std::fs;
use std::path::Path;
use std::time::Instant;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, Paint, Path as SkPath, PathBuilder, Pixmap,
    Point, PremultipliedColorU8, RadialGradient, Rect, SpreadMode, Stroke, Transform,
};

use crate::generate::AppError;
use crate::wheel::{Layout, Pocket, PocketColor};

const FONT: &[u8] = include_bytes!("../../assets/fonts/LilitaOne-Regular.ttf");
const ANGLE_STEPS: u32 = 8192;
const RADIAL_SAMPLES_PER_PX: f32 = 4.0;
const RADIAL_STEP_PX: f32 = 1.0 / RADIAL_SAMPLES_PER_PX;

// ---- design constants (400 px canvas; all scaled) --------------------------
const OUTER_R: f32 = 199.0;
const GOLD_BORDER_OUT: f32 = 198.0;
const GOLD_BORDER_IN: f32 = 195.0;
const TRACK_OUTER: f32 = 195.0;
const TRACK_INNER: f32 = 172.0;
const TRACK_R: f32 = 183.5;
const POCKET_OUTER: f32 = 170.0;
const POCKET_NUMBER_INNER: f32 = 140.0;
const POCKET_INNER: f32 = 106.0;
const NUMBER_R: f32 = 155.0;
const REST_R: f32 = 125.4;
const BALL_R: f32 = 7.5;
const BADGE_R: f32 = 62.0;
const HUB_R: f32 = 44.0;
const WHEEL_DRAW_R: f32 = 170.5;
const WHEEL_TEX_R: f32 = 171.5;

const INK: (u8, u8, u8) = (20, 10, 10);
const BALL_INK: (u8, u8, u8) = (16, 19, 26);
const WHITE: (u8, u8, u8) = (255, 255, 255);
const CREAM: (u8, u8, u8) = (255, 242, 190);
const RED: (u8, u8, u8) = (229, 36, 59);
const RED_BED: (u8, u8, u8) = (195, 31, 50);
const BLACK: (u8, u8, u8) = (39, 39, 53);
const BLACK_BED: (u8, u8, u8) = (33, 33, 45);
const BLACK_EDGE: (u8, u8, u8) = (91, 96, 128);
const GREEN: (u8, u8, u8) = (25, 180, 90);
const GREEN_BED: (u8, u8, u8) = (21, 153, 76);
const GOLD: (u8, u8, u8) = (245, 197, 66);
const GOLD_MID: (u8, u8, u8) = (224, 168, 46);
const GOLD_DARK: (u8, u8, u8) = (201, 139, 31);
const NAVY: (u8, u8, u8) = (22, 35, 59);
const NAVY_SHADOW: (u8, u8, u8) = (14, 24, 40);
const BALL_SHADOW: (u8, u8, u8) = (223, 227, 238);
const GOLD_HI: (u8, u8, u8) = (255, 240, 168);
const RED_DIM: (u8, u8, u8) = (188, 30, 48);
const RED_BED_DIM: (u8, u8, u8) = (160, 25, 41);
const BLACK_DIM: (u8, u8, u8) = (32, 32, 43);
const BLACK_BED_DIM: (u8, u8, u8) = (27, 27, 37);
const GREEN_DIM: (u8, u8, u8) = (21, 148, 74);
const GREEN_BED_DIM: (u8, u8, u8) = (17, 125, 62);

// ---- chip badge pattern (all radii are final 400 px canvas pixels) ---------
const BADGE_OUTLINE_R: f32 = 60.0;
const BADGE_GOLD_OUTER_R: f32 = 59.0;
const BADGE_GOLD_INNER_R: f32 = 56.0;
const BADGE_RIM_INNER_R: f32 = 42.0;
const BADGE_CREAM_INNER_R: f32 = 40.5;
const BADGE_NOTCH_R: f32 = 49.0;
const BADGE_NOTCH_SIZE: f32 = 7.0;
const BADGE_NOTCH_RADIUS: f32 = 1.5;
const BADGE_NOTCH_COUNT: usize = 12;
const BADGE_NUMBER_CAP: f32 = 40.0;
const BADGE_LABEL_CAP: f32 = 10.0;
const BADGE_TEXT_GAP: f32 = 7.0;
const BADGE_CREAM: (u8, u8, u8) = (255, 241, 208);

const BADGE_RED_RIM: (u8, u8, u8) = (196, 28, 50); // #C41C32
const BADGE_RED_INNER: (u8, u8, u8) = (229, 36, 59); // #E5243B
const BADGE_BLACK_RIM: (u8, u8, u8) = (27, 27, 38); // #1B1B26
const BADGE_BLACK_INNER: (u8, u8, u8) = (46, 46, 64); // #2E2E40
const BADGE_GREEN_RIM: (u8, u8, u8) = (19, 154, 76); // #139A4C
const BADGE_GREEN_INNER: (u8, u8, u8) = (25, 180, 90); // #19B45A

// ---- revision-7 centre palette (exact hex values) --------------------------
const CENTER_OUTER: (u8, u8, u8) = (27, 6, 10); // #1B060A outer band
const CENTER_MAIN: (u8, u8, u8) = (44, 11, 16); // #2C0B10 main field
const CENTER_INNER: (u8, u8, u8) = (79, 23, 34); // #4F1722 inner disc
const CENTER_RAY: (u8, u8, u8) = (62, 17, 25); // #3E1119 rays
const HUB_OUTLINE: (u8, u8, u8) = (20, 10, 10); // #140A0A

/// Swap `CENTER_THEME` for another theme to recolour the whole centre without
/// touching the drawing code.  The rotating layer uses flat fills only.
pub struct CenterTheme {
    pub outer: (u8, u8, u8),
    pub base: (u8, u8, u8),
    pub inner: (u8, u8, u8),
    pub ray: (u8, u8, u8),
}

pub const MAROON_CENTER: CenterTheme = CenterTheme {
    outer: CENTER_OUTER,
    base: CENTER_MAIN,
    inner: CENTER_INNER,
    ray: CENTER_RAY,
};

#[allow(dead_code)]
pub const NAVY_CENTER: CenterTheme = CenterTheme {
    outer: (12, 22, 38),
    base: (22, 35, 59),
    inner: (40, 61, 94),
    ray: (31, 47, 74),
};

#[allow(dead_code)]
pub const BURGUNDY_CENTER: CenterTheme = CenterTheme {
    outer: (56, 14, 23),
    base: (82, 24, 38),
    inner: (116, 46, 61),
    ray: (98, 33, 47),
};

pub const CENTER_THEME: CenterTheme = MAROON_CENTER;

fn centre_ramp_pairs() -> [((u8, u8, u8), (u8, u8, u8)); 6] {
    [
        (GOLD, CENTER_MAIN),
        (GOLD, CENTER_INNER),
        (GOLD, CENTER_OUTER),
        (CENTER_MAIN, CENTER_INNER),
        (CENTER_MAIN, CENTER_RAY),
        (HUB_OUTLINE, CENTER_INNER),
    ]
}

fn lerp_rgb(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> [u8; 3] {
    [
        (a.0 as f32 + (b.0 as f32 - a.0 as f32) * t).round() as u8,
        (a.1 as f32 + (b.1 as f32 - a.1 as f32) * t).round() as u8,
        (a.2 as f32 + (b.2 as f32 - a.2 as f32) * t).round() as u8,
    ]
}

fn aa_ramp_n(a: (u8, u8, u8), b: (u8, u8, u8), steps: usize) -> Vec<[u8; 3]> {
    (1..=steps)
        .map(|i| lerp_rgb(a, b, i as f32 / (steps + 1) as f32))
        .collect()
}

fn aa_ramps() -> Vec<[u8; 3]> {
    const PAIRS: &[((u8, u8, u8), (u8, u8, u8), usize)] = &[
        // Text and digit outline against every pocket tone.
        (WHITE, RED, 8),
        (WHITE, BLACK, 8),
        (WHITE, GREEN, 8),
        (WHITE, INK, 8),
        (INK, RED, 8),
        (INK, BLACK, 8),
        (INK, GREEN, 8),
        (INK, RED_BED, 6),
        (INK, BLACK_BED, 6),
        (INK, GREEN_BED, 6),
        // Gold rim, frets, badge ring and navy track.
        (GOLD, RED, 8),
        (GOLD, BLACK, 8),
        (GOLD, GREEN, 8),
        (GOLD, NAVY, 8),
        (GOLD, INK, 8),
        // Track outline and ball-on-navy edge.
        (NAVY, INK, 8),
        (WHITE, NAVY, 8),
        // Trail blends over the gold and maroon centre.
        (WHITE, GOLD, 6),
        (WHITE, CENTER_MAIN, 6),
        // Each pocket's number zone versus its darker bed (>= 4 steps).
        (RED, RED_BED, 4),
        (BLACK, BLACK_BED, 4),
        (GREEN, GREEN_BED, 4),
    ];
    let mut out = Vec::new();
    for &(a, b, steps) in PAIRS {
        out.extend(aa_ramp_n(a, b, steps));
    }
    for (a, b) in centre_ramp_pairs() {
        out.extend(aa_ramp_n(a, b, 6));
    }
    out
}

fn wheel_palette_colors() -> Vec<[u8; 3]> {
    let flats: &[[u8; 3]] = &[
        [255, 255, 255],
        [20, 10, 10],
        [229, 36, 59],
        [195, 31, 50],
        [39, 39, 53],
        [33, 33, 45],
        [91, 96, 128],
        [25, 180, 90],
        [21, 153, 76],
        [RED_DIM.0, RED_DIM.1, RED_DIM.2],
        [RED_BED_DIM.0, RED_BED_DIM.1, RED_BED_DIM.2],
        [BLACK_DIM.0, BLACK_DIM.1, BLACK_DIM.2],
        [BLACK_BED_DIM.0, BLACK_BED_DIM.1, BLACK_BED_DIM.2],
        [GREEN_DIM.0, GREEN_DIM.1, GREEN_DIM.2],
        [GREEN_BED_DIM.0, GREEN_BED_DIM.1, GREEN_BED_DIM.2],
        [245, 197, 66],
        [255, 226, 138],
        [224, 168, 46],
        [201, 139, 31],
        [255, 240, 168],
        [
            MAROON_CENTER.base.0,
            MAROON_CENTER.base.1,
            MAROON_CENTER.base.2,
        ],
        [CENTER_OUTER.0, CENTER_OUTER.1, CENTER_OUTER.2],
        [CENTER_INNER.0, CENTER_INNER.1, CENTER_INNER.2],
        [CENTER_RAY.0, CENTER_RAY.1, CENTER_RAY.2],
    ];
    let pairs: &[((u8, u8, u8), (u8, u8, u8))] = &[
        (WHITE, RED),
        (WHITE, BLACK),
        (WHITE, GREEN),
        (WHITE, INK),
        (INK, RED),
        (INK, BLACK),
        (INK, GREEN),
        (INK, RED_BED),
        (INK, BLACK_BED),
        (INK, GREEN_BED),
        (GOLD, RED),
        (GOLD, BLACK),
        (GOLD, GREEN),
        (GOLD, NAVY),
        (GOLD, INK),
        (NAVY, INK),
        (WHITE, NAVY),
        (WHITE, GOLD),
        (WHITE, MAROON_CENTER.base),
    ];
    let mut out = flats.to_vec();
    for &(a, b) in pairs {
        out.extend(aa_ramp_n(a, b, 8));
    }
    for &(a, b) in &[(RED, RED_BED), (BLACK, BLACK_BED), (GREEN, GREEN_BED)] {
        out.extend(aa_ramp_n(a, b, 4));
    }
    for (a, b) in centre_ramp_pairs() {
        out.extend(aa_ramp_n(a, b, 6));
    }
    unique_colors(&out)
}

// Exact colours pinned before the median cut.
const PINNED: &[[u8; 3]] = &[
    [255, 255, 255],
    [20, 10, 10],
    [16, 19, 26],
    [223, 227, 238],
    [255, 242, 190],
    [229, 36, 59],
    [195, 31, 50],
    [RED_DIM.0, RED_DIM.1, RED_DIM.2],
    [RED_BED_DIM.0, RED_BED_DIM.1, RED_BED_DIM.2],
    [39, 39, 53],
    [33, 33, 45],
    [BLACK_DIM.0, BLACK_DIM.1, BLACK_DIM.2],
    [BLACK_BED_DIM.0, BLACK_BED_DIM.1, BLACK_BED_DIM.2],
    [91, 96, 128],
    [25, 180, 90],
    [21, 153, 76],
    [GREEN_DIM.0, GREEN_DIM.1, GREEN_DIM.2],
    [GREEN_BED_DIM.0, GREEN_BED_DIM.1, GREEN_BED_DIM.2],
    [44, 11, 16],
    [27, 6, 10],
    [79, 23, 34],
    [62, 17, 25],
    [255, 240, 168],
    [245, 197, 66],
    [255, 226, 138],
    [224, 168, 46],
    [201, 139, 31],
    [22, 35, 59],
    [14, 24, 40],
    [10, 18, 32],
    [5, 10, 20],
    [5, 8, 16],
];

fn s(v: f32, size: u32) -> f32 {
    v * size as f32 / 400.0
}

fn rgba(r: u8, g: u8, b: u8, a: u8) -> Color {
    Color::from_rgba8(r, g, b, a)
}

fn solid_paint(rgb: (u8, u8, u8)) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(rgb.0, rgb.1, rgb.2, 255);
    p.anti_alias = true;
    p
}

fn solid_paint_a(r: u8, g: u8, b: u8, a: u8) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(r, g, b, a);
    p.anti_alias = true;
    p
}

fn radial_gradient(
    cx: f32,
    cy: f32,
    radius: f32,
    stops: &[(f32, (u8, u8, u8, u8))],
) -> Paint<'static> {
    let mut p = Paint::default();
    let gs = stops
        .iter()
        .map(|&(o, c)| GradientStop::new(o, rgba(c.0, c.1, c.2, c.3)))
        .collect();
    p.shader = RadialGradient::new(
        Point::from_xy(cx, cy),
        Point::from_xy(cx, cy),
        radius,
        gs,
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap();
    p.anti_alias = true;
    p
}

fn add_arc(pb: &mut PathBuilder, cx: f32, cy: f32, r: f32, a0: f32, a1: f32) {
    let sweep = a1 - a0;
    let steps = ((sweep.abs() / (std::f32::consts::FRAC_PI_2)).ceil() as usize).max(1);
    let step = sweep / steps as f32;
    let k = 4.0 / 3.0 * (step / 4.0).tan();
    let mut a = a0;
    for _ in 0..steps {
        let b = a + step;
        let (sa, ca) = a.sin_cos();
        let (sb, cb) = b.sin_cos();
        let x0 = cx + r * ca;
        let y0 = cy + r * sa;
        let x3 = cx + r * cb;
        let y3 = cy + r * sb;
        let c1x = x0 - k * r * sa;
        let c1y = y0 + k * r * ca;
        let c2x = x3 + k * r * sb;
        let c2y = y3 - k * r * cb;
        pb.cubic_to(c1x, c1y, c2x, c2y, x3, y3);
        a = b;
    }
}

fn ring_path(cx: f32, cy: f32, r_in: f32, r_out: f32) -> Option<SkPath> {
    let mut pb = PathBuilder::new();
    pb.push_circle(cx, cy, r_out);
    pb.push_circle(cx, cy, r_in.max(0.0));
    pb.finish()
}

fn sector_path(cx: f32, cy: f32, r_in: f32, r_out: f32, a0: f32, a1: f32) -> Option<SkPath> {
    let mut pb = PathBuilder::new();
    let (s0, c0) = a0.sin_cos();
    let (s1, c1) = a1.sin_cos();
    pb.move_to(cx + r_out * c0, cy + r_out * s0);
    add_arc(&mut pb, cx, cy, r_out, a0, a1);
    pb.line_to(cx + r_in * c1, cy + r_in * s1);
    add_arc(&mut pb, cx, cy, r_in, a1, a0);
    pb.close();
    pb.finish()
}

fn fill_ring(pix: &mut Pixmap, cx: f32, cy: f32, r_in: f32, r_out: f32, paint: &Paint) {
    if let Some(path) = ring_path(cx, cy, r_in, r_out) {
        pix.fill_path(&path, paint, FillRule::EvenOdd, Transform::identity(), None);
    }
}

fn stroke_ring(pix: &mut Pixmap, cx: f32, cy: f32, r: f32, width: f32, paint: &Paint) {
    let mut pb = PathBuilder::new();
    pb.push_circle(cx, cy, r);
    if let Some(path) = pb.finish() {
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        pix.stroke_path(&path, paint, &stroke, Transform::identity(), None);
    }
}

fn stroke_line(pix: &mut Pixmap, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, paint: &Paint) {
    let mut pb = PathBuilder::new();
    pb.move_to(x0, y0);
    pb.line_to(x1, y1);
    if let Some(path) = pb.finish() {
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        pix.stroke_path(&path, paint, &stroke, Transform::identity(), None);
    }
}

fn fill_circle(pix: &mut Pixmap, cx: f32, cy: f32, r: f32, paint: &Paint) {
    let mut pb = PathBuilder::new();
    pb.push_circle(cx, cy, r);
    if let Some(path) = pb.finish() {
        pix.fill_path(&path, paint, FillRule::Winding, Transform::identity(), None);
    }
}

fn ellipse_path(cx: f32, cy: f32, rx: f32, ry: f32) -> Option<SkPath> {
    let mut pb = PathBuilder::new();
    if let Some(rect) = Rect::from_xywh(cx - rx, cy - ry, rx * 2.0, ry * 2.0) {
        pb.push_oval(rect);
    }
    pb.finish()
}

// ---- text ------------------------------------------------------------------

struct TextMask {
    w: usize,
    h: usize,
    fill: Vec<f32>,
    outline: Vec<f32>,
}

fn text_mask(font: &FontRef, text: &str, px: f32, outline: f32, letter_spacing: f32) -> TextMask {
    let scaled = font.as_scaled(PxScale::from(px));
    let ascent = scaled.ascent();
    let descent = scaled.descent();
    let pad = outline.ceil() + 3.0;
    let mut width = 0.0f32;
    for ch in text.chars() {
        let id = scaled.glyph_id(ch);
        width += scaled.h_advance(id) + letter_spacing;
    }
    let w = (width + pad * 2.0).ceil().max(1.0) as usize;
    let h = (ascent - descent + pad * 2.0).ceil().max(1.0) as usize;
    let baseline = pad + ascent;
    let mut fill = vec![0.0f32; w * h];
    let mut pen = 0.0f32;
    for ch in text.chars() {
        let id = scaled.glyph_id(ch);
        let mut glyph = scaled.scaled_glyph(ch);
        glyph.position = ab_glyph::point(pad + pen, baseline);
        if let Some(outlined) = scaled.outline_glyph(glyph) {
            let b = outlined.px_bounds();
            outlined.draw(|x, y, c| {
                let gx = b.min.x as i32 + x as i32;
                let gy = b.min.y as i32 + y as i32;
                if gx >= 0 && gy >= 0 && (gx as usize) < w && (gy as usize) < h {
                    let idx = gy as usize * w + gx as usize;
                    fill[idx] = (fill[idx] + c).min(1.0);
                }
            });
        }
        pen += scaled.h_advance(id) + letter_spacing;
    }

    // Dilate coverage for a consistent, chunky outline.
    let r = outline.ceil() as i32;
    let mut dil = vec![0.0f32; w * h];
    if r > 0 {
        let r2 = (outline + 0.5) * (outline + 0.5);
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let c = fill[y as usize * w + x as usize];
                if c <= 0.01 {
                    continue;
                }
                for dy in -r..=r {
                    for dx in -r..=r {
                        if (dx * dx + dy * dy) as f32 > r2 {
                            continue;
                        }
                        let nx = x + dx;
                        let ny = y + dy;
                        if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                            let di = ny as usize * w + nx as usize;
                            if dil[di] < c {
                                dil[di] = c;
                            }
                        }
                    }
                }
            }
        }
    } else {
        dil.copy_from_slice(&fill);
    }
    TextMask {
        w,
        h,
        fill,
        outline: dil,
    }
}

fn text_pixmap(
    font: &FontRef,
    text: &str,
    px: f32,
    fill: (u8, u8, u8),
    outline: (u8, u8, u8),
    outline_px: f32,
    letter_spacing: f32,
) -> Pixmap {
    let mask = text_mask(font, text, px, outline_px, letter_spacing);
    let mut pix = Pixmap::new(mask.w as u32, mask.h as u32).unwrap();
    for i in 0..mask.w * mask.h {
        let fc = mask.fill[i];
        let oc = mask.outline[i];
        if oc <= 0.003 && fc <= 0.003 {
            continue;
        }
        // fill over outline, in straight-alpha space
        let fa = fc.clamp(0.0, 1.0);
        let oa = oc.clamp(0.0, 1.0);
        let out_a = fa + oa * (1.0 - fa);
        if out_a <= 0.001 {
            continue;
        }
        let mix =
            |f: u8, o: u8| -> u8 { ((f as f32 * fa + o as f32 * oa * (1.0 - fa)) / out_a) as u8 };
        let r = mix(fill.0, outline.0);
        let g = mix(fill.1, outline.1);
        let b = mix(fill.2, outline.2);
        let a = (out_a * 255.0 + 0.5) as u8;
        let pr = (r as u32 * a as u32 / 255) as u8;
        let pg = (g as u32 * a as u32 / 255) as u8;
        let pb = (b as u32 * a as u32 / 255) as u8;
        pix.pixels_mut()[i] = PremultipliedColorU8::from_rgba(pr, pg, pb, a).unwrap();
    }
    pix
}

fn draw_text_centered(
    pix: &mut Pixmap,
    font: &FontRef,
    text: &str,
    cx: f32,
    cy: f32,
    px: f32,
    fill: (u8, u8, u8),
    outline: (u8, u8, u8),
    outline_px: f32,
    letter_spacing: f32,
    hscale: f32,
    rotation_deg: f32,
) {
    let text = text_pixmap(font, text, px, fill, outline, outline_px, letter_spacing);
    let w = text.width() as f32;
    let h = text.height() as f32;
    let rot = rotation_deg.to_radians();
    let (sa, ca) = rot.sin_cos();
    // translate(cx,cy) * rotate(rot) * scale_x(hscale) * translate(-w/2,-h/2)
    let ts = Transform::from_row(
        ca * hscale,
        sa * hscale,
        -sa,
        ca,
        cx - (ca * hscale * w * 0.5 - sa * h * 0.5),
        cy - (sa * hscale * w * 0.5 + ca * h * 0.5),
    );
    pix.draw_pixmap(
        0,
        0,
        text.as_ref(),
        &tiny_skia::PixmapPaint::default(),
        ts,
        None,
    );
}

// ---- raster helpers --------------------------------------------------------

fn downsample(src: &Pixmap, factor: u32) -> Pixmap {
    let dw = src.width() / factor;
    let dh = src.height() / factor;
    let mut dst = Pixmap::new(dw, dh).unwrap();
    let sp = src.pixels();
    let dp = dst.pixels_mut();
    let f2 = (factor * factor) as u32;
    for y in 0..dh {
        for x in 0..dw {
            let mut r = 0u32;
            let mut g = 0u32;
            let mut b = 0u32;
            let mut a = 0u32;
            for sy in 0..factor {
                for sx in 0..factor {
                    let p = sp[((y * factor + sy) * src.width() + x * factor + sx) as usize];
                    r += p.red() as u32;
                    g += p.green() as u32;
                    b += p.blue() as u32;
                    a += p.alpha() as u32;
                }
            }
            let a8 = (a / f2) as u8;
            let r8 = ((r / f2) as u8).min(a8);
            let g8 = ((g / f2) as u8).min(a8);
            let b8 = ((b / f2) as u8).min(a8);
            dp[(y * dw + x) as usize] = PremultipliedColorU8::from_rgba(r8, g8, b8, a8).unwrap();
        }
    }
    dst
}

fn straight_rgba(pix: &Pixmap) -> Vec<u8> {
    let mut out = Vec::with_capacity(pix.data().len());
    for p in pix.pixels() {
        let c = p.demultiply();
        out.push(c.red());
        out.push(c.green());
        out.push(c.blue());
        out.push(c.alpha());
    }
    out
}

fn sample_bilinear(pix: &Pixmap, x: f32, y: f32) -> (u8, u8, u8, u8) {
    let w = pix.width() as i32;
    let h = pix.height() as i32;
    let x = x.clamp(0.0, (w - 1) as f32);
    let y = y.clamp(0.0, (h - 1) as f32);
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let px = pix.pixels();
    let p00 = px[(y0 * w + x0) as usize];
    let p10 = px[(y0 * w + x1) as usize];
    let p01 = px[(y1 * w + x0) as usize];
    let p11 = px[(y1 * w + x1) as usize];
    let w00 = (1.0 - fx) * (1.0 - fy);
    let w10 = fx * (1.0 - fy);
    let w01 = (1.0 - fx) * fy;
    let w11 = fx * fy;
    let a = p00.alpha() as f32 * w00
        + p10.alpha() as f32 * w10
        + p01.alpha() as f32 * w01
        + p11.alpha() as f32 * w11;
    if a <= 0.5 {
        return (0, 0, 0, 0);
    }
    let r = p00.red() as f32 * w00
        + p10.red() as f32 * w10
        + p01.red() as f32 * w01
        + p11.red() as f32 * w11;
    let g = p00.green() as f32 * w00
        + p10.green() as f32 * w10
        + p01.green() as f32 * w01
        + p11.green() as f32 * w11;
    let b = p00.blue() as f32 * w00
        + p10.blue() as f32 * w10
        + p01.blue() as f32 * w01
        + p11.blue() as f32 * w11;
    let a8 = (a + 0.5) as u8;
    if a8 == 0 {
        return (0, 0, 0, 0);
    }
    (
        (r / a * 255.0).min(255.0) as u8,
        (g / a * 255.0).min(255.0) as u8,
        (b / a * 255.0).min(255.0) as u8,
        a8,
    )
}

// ---- palette ---------------------------------------------------------------

#[derive(Clone, Copy)]
struct Bin {
    count: u64,
    r: u64,
    g: u64,
    b: u64,
}

struct PaletteBuilder {
    bins: Vec<Bin>,
}

impl PaletteBuilder {
    fn new() -> Self {
        Self {
            bins: vec![
                Bin {
                    count: 0,
                    r: 0,
                    g: 0,
                    b: 0
                };
                32768
            ],
        }
    }

    fn add(&mut self, r: u8, g: u8, b: u8, weight: u32) {
        let key = (((r as usize) >> 3) << 10) | (((g as usize) >> 3) << 5) | ((b as usize) >> 3);
        let bin = &mut self.bins[key];
        bin.count += weight as u64;
        bin.r += r as u64 * weight as u64;
        bin.g += g as u64 * weight as u64;
        bin.b += b as u64 * weight as u64;
    }

    fn add_rgba(&mut self, r: u8, g: u8, b: u8, a: u8, weight: u32) {
        if a < 16 {
            return;
        }
        let w = (weight as u32 * a as u32 / 255).max(1);
        self.add(r, g, b, w);
    }

    fn finish_n(self, target: usize) -> Vec<[u8; 3]> {
        #[derive(Clone)]
        struct Entry {
            color: [u8; 3],
            weight: u32,
        }
        let mut entries = Vec::new();
        for bin in self.bins {
            if bin.count == 0 {
                continue;
            }
            let c = (
                (bin.r / bin.count) as u8,
                (bin.g / bin.count) as u8,
                (bin.b / bin.count) as u8,
            );
            entries.push(Entry {
                color: [c.0, c.1, c.2],
                weight: bin.count.min(u32::MAX as u64) as u32,
            });
        }
        if entries.is_empty() {
            return vec![[0, 0, 0]; target];
        }
        entries.sort_by_key(|e| (e.color[0], e.color[1], e.color[2]));

        #[derive(Clone)]
        struct BoxRange {
            start: usize,
            end: usize,
            rmin: u8,
            rmax: u8,
            gmin: u8,
            gmax: u8,
            bmin: u8,
            bmax: u8,
            weight: u64,
        }
        fn bounds(entries: &[Entry], start: usize, end: usize) -> BoxRange {
            let mut b = BoxRange {
                start,
                end,
                rmin: 255,
                rmax: 0,
                gmin: 255,
                gmax: 0,
                bmin: 255,
                bmax: 0,
                weight: 0,
            };
            for e in &entries[start..end] {
                b.rmin = b.rmin.min(e.color[0]);
                b.rmax = b.rmax.max(e.color[0]);
                b.gmin = b.gmin.min(e.color[1]);
                b.gmax = b.gmax.max(e.color[1]);
                b.bmin = b.bmin.min(e.color[2]);
                b.bmax = b.bmax.max(e.color[2]);
                b.weight += e.weight as u64;
            }
            b
        }
        let mut boxes = vec![bounds(&entries, 0, entries.len())];
        while boxes.len() < target {
            let mut best = None;
            let mut best_score = 0u64;
            for (i, b) in boxes.iter().enumerate() {
                if b.end - b.start < 2 {
                    continue;
                }
                let range = (b.rmax - b.rmin).max(b.gmax - b.gmin).max(b.bmax - b.bmin) as u64;
                let score = range * (b.weight + 1);
                if score > best_score {
                    best_score = score;
                    best = Some(i);
                }
            }
            let Some(i) = best else { break };
            let b = boxes[i].clone();
            let r_range = b.rmax - b.rmin;
            let g_range = b.gmax - b.gmin;
            let bb_range = b.bmax - b.bmin;
            let channel = if r_range >= g_range && r_range >= bb_range {
                0
            } else if g_range >= bb_range {
                1
            } else {
                2
            };
            entries[b.start..b.end].sort_by_key(|e| e.color[channel]);
            let mid = (b.start + b.end) / 2;
            boxes[i] = bounds(&entries, b.start, mid);
            boxes.push(bounds(&entries, mid, b.end));
        }
        let mut pal = Vec::with_capacity(target);
        for b in &boxes {
            let mut w = 0u64;
            let mut r = 0u64;
            let mut g = 0u64;
            let mut bl = 0u64;
            for e in &entries[b.start..b.end] {
                let ew = e.weight as u64;
                w += ew;
                r += e.color[0] as u64 * ew;
                g += e.color[1] as u64 * ew;
                bl += e.color[2] as u64 * ew;
            }
            if w == 0 {
                pal.push([0, 0, 0]);
            } else {
                pal.push([(r / w) as u8, (g / w) as u8, (bl / w) as u8]);
            }
        }
        while pal.len() < target {
            pal.push([0, 0, 0]);
        }
        pal.truncate(target);
        pal
    }
}

fn srgb_to_lab(c: [u8; 3]) -> [f32; 3] {
    let linear = |v: u8| {
        let x = v as f32 / 255.0;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    let r = linear(c[0]);
    let g = linear(c[1]);
    let b = linear(c[2]);
    let x = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047;
    let y = 0.2126729 * r + 0.7151522 * g + 0.0721750 * b;
    let z = (0.0193339 * r + 0.1191920 * g + 0.9503041 * b) / 1.08883;
    let f = |t: f32| {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let fx = f(x);
    let fy = f(y);
    let fz = f(z);
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// CIE76 colour difference for the acceptance edge/speck gates.
pub fn delta_e(a: [u8; 3], b: [u8; 3]) -> f64 {
    let la = srgb_to_lab(a);
    let lb = srgb_to_lab(b);
    lab_dist2(la, lb).sqrt() as f64
}

#[inline]
fn lab_dist2(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dl = a[0] - b[0];
    let da = a[1] - b[1];
    let db = a[2] - b[2];
    dl * dl + da * da + db * db
}

fn nearest_palette_index(palette: &[[u8; 3]], c: [u8; 3]) -> u8 {
    let target = srgb_to_lab(c);
    let mut best = 0usize;
    let mut best_d = f32::MAX;
    for (i, p) in palette.iter().enumerate() {
        let d = lab_dist2(target, srgb_to_lab(*p));
        if d < best_d {
            best_d = d;
            best = i;
        }
    }
    best as u8
}

/// 6-bit/channel perceptual lookup table.  CIELAB keeps the dark maroon /
/// navy ramps from collapsing into the same LUT bin while the pale gold and
/// white ramps stay separated.
fn build_lut(palette: &[[u8; 3]]) -> Vec<u8> {
    let labs: Vec<[f32; 3]> = palette.iter().map(|c| srgb_to_lab(*c)).collect();
    let mut lut = vec![0u8; 262144];
    for key in 0..262144usize {
        let r = ((key >> 12) & 63) as u8 * 4 + 2;
        let g = ((key >> 6) & 63) as u8 * 4 + 2;
        let b = (key & 63) as u8 * 4 + 2;
        let target = srgb_to_lab([r, g, b]);
        let mut best = 0usize;
        let mut best_d = f32::MAX;
        for (i, c) in labs.iter().enumerate() {
            let d = lab_dist2(target, *c);
            if d < best_d {
                best_d = d;
                best = i;
            }
        }
        lut[key] = best as u8;
    }
    lut
}

#[inline]
fn lut_index(lut: &[u8], r: i32, g: i32, b: i32) -> u8 {
    let r = r.clamp(0, 255) as usize >> 2;
    let g = g.clamp(0, 255) as usize >> 2;
    let b = b.clamp(0, 255) as usize >> 2;
    lut[(r << 12) | (g << 6) | b]
}

// ---- art -------------------------------------------------------------------

fn draw_static_base_hi(size: u32) -> Pixmap {
    let ss = 8u32;
    let n = size * ss;
    let c = n as f32 * 0.5;
    let u = |v: f32| s(v, size) * ss as f32;
    let mut pix = Pixmap::new(n, n).unwrap();

    // 1 px dark silhouette; the gold border and track sit inside it.
    fill_circle(&mut pix, c, c, u(OUTER_R), &solid_paint(INK));
    fill_ring(
        &mut pix,
        c,
        c,
        u(GOLD_BORDER_IN),
        u(GOLD_BORDER_OUT),
        &solid_paint(GOLD),
    );
    fill_ring(
        &mut pix,
        c,
        c,
        u(TRACK_INNER),
        u(TRACK_OUTER),
        &solid_paint(NAVY),
    );
    // 4 px darker inner-shadow band at the outer edge of the track.
    fill_ring(
        &mut pix,
        c,
        c,
        u(191.0),
        u(TRACK_OUTER),
        &solid_paint(NAVY_SHADOW),
    );

    // Crisp glass shine over the top-left of the bowl (static).
    for (r, width, a0, a1, alpha) in [
        (184.0f32, 7.0f32, 3.55f32, 4.45f32, 80u8),
        (186.5, 1.8, 3.66, 4.24, 170),
        (194.5, 2.4, 3.75, 4.15, 70),
    ] {
        let mut pb = PathBuilder::new();
        let rr = u(r);
        let (s0, c0) = a0.sin_cos();
        pb.move_to(c + rr * c0, c + rr * s0);
        add_arc(&mut pb, c, c, rr, a0, a1);
        if let Some(path) = pb.finish() {
            let stroke = Stroke {
                width: u(width),
                line_cap: LineCap::Round,
                ..Default::default()
            };
            pix.stroke_path(
                &path,
                &solid_paint_a(255, 255, 255, alpha),
                &stroke,
                Transform::identity(),
                None,
            );
        }
    }

    pix
}

fn draw_static_base(size: u32) -> Pixmap {
    downsample(&draw_static_base_hi(size), 8)
}

fn pocket_colours(p: Pocket) -> ((u8, u8, u8), (u8, u8, u8)) {
    match p.color() {
        PocketColor::Red => (RED, RED_BED),
        PocketColor::Black => (BLACK, BLACK_BED),
        PocketColor::Green => (GREEN, GREEN_BED),
    }
}

fn draw_wheel(size: u32, font: &FontRef, layout: Layout) -> Pixmap {
    let ss = 8.0f32;
    let n = (size as f32 * ss) as u32;
    let c = n as f32 * 0.5;
    let mut pix = Pixmap::new(n, n).unwrap();
    let u = |v: f32| v * size as f32 / 400.0 * ss;

    fill_circle(&mut pix, c, c, u(WHEEL_TEX_R + 0.5), &solid_paint(INK));

    // Layered maroon cone: darker outer band, main field, lighter inner
    // disc.  Flat cel fills only; the static overlay supplies the light.
    fill_circle(
        &mut pix,
        c,
        c,
        u(POCKET_INNER),
        &solid_paint(CENTER_THEME.outer),
    );
    fill_circle(&mut pix, c, c, u(93.0), &solid_paint(CENTER_THEME.base));
    fill_circle(&mut pix, c, c, u(62.0), &solid_paint(CENTER_THEME.inner));

    // Twelve faint thin rays from r62 to r104, rotating with the wheel.
    for i in 0..12 {
        let ang = (15.0 + 30.0 * i as f32).to_radians();
        let (sa, ca) = ang.sin_cos();
        let x0 = c + u(62.0) * ca;
        let y0 = c + u(62.0) * sa;
        let x1 = c + u(104.0) * ca;
        let y1 = c + u(104.0) * sa;
        stroke_line(
            &mut pix,
            x0,
            y0,
            x1,
            y1,
            u(1.5),
            &solid_paint(CENTER_THEME.ray),
        );
    }

    // One gold ring at r62: 1 px darker inner edge plus 1 px gold face.
    fill_ring(&mut pix, c, c, u(60.0), u(62.0), &solid_paint(GOLD));
    fill_ring(&mut pix, c, c, u(60.0), u(61.0), &solid_paint(GOLD_MID));

    // Exactly one border at the cone edge: the same 2 px gold line style.
    fill_ring(
        &mut pix,
        c,
        c,
        u(POCKET_INNER - 2.0),
        u(POCKET_INNER),
        &solid_paint(GOLD),
    );

    // Four 7 px gold spokes with 1.5 px dark outline and turret knobs.
    // Cardinal spokes keep clear of the 15 + 30k stud ring.
    for i in 0..4 {
        let ang = i as f32 * std::f32::consts::FRAC_PI_2;
        let (sa, ca) = ang.sin_cos();
        let x0 = c + u(24.0) * ca;
        let y0 = c + u(24.0) * sa;
        let x1 = c + u(92.0) * ca;
        let y1 = c + u(92.0) * sa;
        stroke_line(&mut pix, x0, y0, x1, y1, u(10.0), &solid_paint(INK));
        stroke_line(&mut pix, x0, y0, x1, y1, u(7.0), &solid_paint(GOLD));
        fill_circle(&mut pix, x1, y1, u(8.5), &solid_paint(INK));
        fill_circle(&mut pix, x1, y1, u(7.0), &solid_paint(GOLD));
    }

    // Stepped gold turret.  Specular dot is a static overlay.
    fill_circle(&mut pix, c, c, u(HUB_R), &solid_paint(GOLD));
    // Hub outline at r44-45, drawn over the turret edge so it stays exact.
    fill_ring(
        &mut pix,
        c,
        c,
        u(HUB_R),
        u(HUB_R + 1.0),
        &solid_paint(HUB_OUTLINE),
    );
    stroke_ring(&mut pix, c, c, u(28.0), u(1.25), &solid_paint(INK));
    fill_circle(&mut pix, c, c, u(28.0), &solid_paint(GOLD_MID));
    stroke_ring(&mut pix, c, c, u(14.0), u(1.0), &solid_paint(INK));
    fill_circle(&mut pix, c, c, u(14.0), &solid_paint(GOLD_HI));

    // Gold fret bed; the cone edge itself already carries its one border.
    fill_ring(
        &mut pix,
        c,
        c,
        u(POCKET_INNER),
        u(POCKET_OUTER),
        &solid_paint(GOLD),
    );

    let pockets = layout.pockets();
    let step = std::f32::consts::TAU / pockets.len() as f32;
    // 1.5 px frets at the middle of the number band.
    let margin = 0.75 / NUMBER_R;

    for (i, &p) in pockets.iter().enumerate() {
        let centre = -std::f32::consts::FRAC_PI_2 + i as f32 * step;
        let a0 = centre - step * 0.5 + margin;
        let a1 = centre + step * 0.5 - margin;
        let (outer, bed) = pocket_colours(p);
        if let Some(path) = sector_path(c, c, u(POCKET_INNER + 0.6), u(POCKET_NUMBER_INNER), a0, a1)
        {
            pix.fill_path(
                &path,
                &solid_paint(bed),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
        if let Some(path) = sector_path(c, c, u(POCKET_NUMBER_INNER), u(POCKET_OUTER - 0.6), a0, a1)
        {
            pix.fill_path(
                &path,
                &solid_paint(outer),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
        if p.color() == PocketColor::Black {
            if let Some(path) =
                sector_path(c, c, u(POCKET_INNER + 0.7), u(POCKET_INNER + 1.9), a0, a1)
            {
                pix.fill_path(
                    &path,
                    &solid_paint(BLACK_EDGE),
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
    }

    let text_scale = ss / 2.0;
    let font_size = 48.0 * size as f32 / 400.0 * text_scale;
    let outline_px = 1.5 * size as f32 / 400.0 * ss;
    let spacing = 0.5 * size as f32 / 400.0 * ss;
    for (i, &p) in pockets.iter().enumerate() {
        let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * step;
        let (sa, ca) = ang.sin_cos();
        let tx = c + u(NUMBER_R) * ca;
        let ty = c + u(NUMBER_R) * sa;
        let rotation = (ang.to_degrees() + 90.0).rem_euclid(360.0);
        draw_text_centered(
            &mut pix,
            font,
            p.label(),
            tx,
            ty,
            font_size,
            WHITE,
            INK,
            outline_px,
            spacing,
            0.72,
            rotation,
        );
    }

    // Extra ring under the static lip, to keep the polar edge opaque.
    fill_ring(
        &mut pix,
        c,
        c,
        u(POCKET_OUTER),
        u(WHEEL_TEX_R),
        &solid_paint(GOLD_DARK),
    );
    pix
}

fn draw_pocket_mask(size: u32, font: &FontRef, layout: Layout) -> Pixmap {
    let ss = 8.0f32;
    let n = (size as f32 * ss) as u32;
    let c = n as f32 * 0.5;
    let u = |v: f32| v * size as f32 / 400.0 * ss;
    let mut pix = Pixmap::new(n, n).unwrap();

    let pockets = layout.pockets();
    let step = std::f32::consts::TAU / pockets.len() as f32;
    let margin = 0.75 / NUMBER_R;
    for (i, _) in pockets.iter().enumerate() {
        let centre = -std::f32::consts::FRAC_PI_2 + i as f32 * step;
        let a0 = centre - step * 0.5 + margin;
        let a1 = centre + step * 0.5 - margin;
        if let Some(path) = sector_path(c, c, u(POCKET_INNER + 0.6), u(POCKET_OUTER - 0.6), a0, a1)
        {
            pix.fill_path(
                &path,
                &solid_paint(WHITE),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    // Remove the digits (and their outlines) from the hover mask.
    let text_scale = ss / 2.0;
    let font_size = 48.0 * size as f32 / 400.0 * text_scale;
    let outline_px = 1.5 * size as f32 / 400.0 * ss;
    let spacing = 0.5 * size as f32 / 400.0 * ss;
    let hscale = 0.72f32;
    let mut paint = tiny_skia::PixmapPaint::default();
    paint.blend_mode = tiny_skia::BlendMode::DestinationOut;
    for (i, &p) in pockets.iter().enumerate() {
        let ang = -std::f32::consts::FRAC_PI_2 + i as f32 * step;
        let (sa, ca) = ang.sin_cos();
        let tx = c + u(NUMBER_R) * ca;
        let ty = c + u(NUMBER_R) * sa;
        let rotation = (ang.to_degrees() + 90.0).rem_euclid(360.0);
        let text = text_pixmap(font, p.label(), font_size, WHITE, INK, outline_px, spacing);
        let w = text.width() as f32;
        let h = text.height() as f32;
        let rot = rotation.to_radians();
        let (sina, cosa) = rot.sin_cos();
        let ts = Transform::from_row(
            cosa * hscale,
            sina * hscale,
            -sina,
            cosa,
            tx - (cosa * hscale * w * 0.5 - sina * h * 0.5),
            ty - (sina * hscale * w * 0.5 + cosa * h * 0.5),
        );
        pix.draw_pixmap(0, 0, text.as_ref(), &paint, ts, None);
    }
    pix
}

fn draw_overlay_hi(size: u32) -> Pixmap {
    let ss = 8u32;
    let n = size * ss;
    let c = n as f32 * 0.5;
    let u = |v: f32| v * size as f32 / 400.0 * ss as f32;
    let mut pix = Pixmap::new(n, n).unwrap();

    // Static 2 px gold lip covering the rotating pocket edge.
    fill_ring(&mut pix, c, c, u(170.0), u(172.0), &solid_paint(GOLD));

    // Static top-left light on the cone.  Layered crescent bands imply a
    // directional highlight without a hard radial seam across the flat cone.
    for (r, width, a0, a1, alpha, rgb) in [
        (101.0f32, 10.0f32, 3.62f32, 4.34f32, 13u8, (255, 248, 220)),
        (87.0, 12.0, 3.66, 4.30, 11, (255, 248, 220)),
        (72.0, 10.0, 3.70, 4.24, 8, (255, 248, 220)),
        (99.0, 3.0, 3.72, 4.24, 14, (255, 248, 220)),
        (79.0, 2.2, 3.68, 4.20, 10, (255, 248, 220)),
    ] {
        let mut pb = PathBuilder::new();
        let rr = u(r);
        let (s0, c0) = a0.sin_cos();
        pb.move_to(c + rr * c0, c + rr * s0);
        add_arc(&mut pb, c, c, rr, a0, a1);
        if let Some(path) = pb.finish() {
            let stroke = Stroke {
                width: u(width),
                line_cap: LineCap::Round,
                ..Default::default()
            };
            pix.stroke_path(
                &path,
                &solid_paint_a(rgb.0, rgb.1, rgb.2, alpha),
                &stroke,
                Transform::identity(),
                None,
            );
        }
    }
    // Static bottom-right cone shadow, also crescent-shaped.
    for (r, width, a0, a1, alpha) in [
        (101.0f32, 9.0f32, 0.18f32, 0.92f32, 28u8),
        (87.0, 10.0, 0.24, 0.86, 20),
        (72.0, 8.0, 0.30, 0.80, 10),
    ] {
        let mut pb = PathBuilder::new();
        let rr = u(r);
        let (s0, c0) = a0.sin_cos();
        pb.move_to(c + rr * c0, c + rr * s0);
        add_arc(&mut pb, c, c, rr, a0, a1);
        if let Some(path) = pb.finish() {
            let stroke = Stroke {
                width: u(width),
                line_cap: LineCap::Round,
                ..Default::default()
            };
            pix.stroke_path(
                &path,
                &solid_paint_a(10, 18, 32, alpha),
                &stroke,
                Transform::identity(),
                None,
            );
        }
    }
    // Static inner shadow just inside the cone's outer edge for depth.
    fill_ring(
        &mut pix,
        c,
        c,
        u(102.5),
        u(105.5),
        &solid_paint_a(8, 18, 14, 30),
    );
    // Static soft highlight along the upper pocket ring.
    let rr = u(163.0);
    let (s0, c0) = 3.70f32.sin_cos();
    let mut pb = PathBuilder::new();
    pb.move_to(c + rr * c0, c + rr * s0);
    add_arc(&mut pb, c, c, rr, 3.70, 4.32);
    if let Some(path) = pb.finish() {
        let stroke = Stroke {
            width: u(7.0),
            line_cap: LineCap::Round,
            ..Default::default()
        };
        pix.stroke_path(
            &path,
            &solid_paint_a(255, 255, 255, 9),
            &stroke,
            Transform::identity(),
            None,
        );
    }
    // Static hub specular.
    if let Some(e) = ellipse_path(c - u(4.0), c - u(5.0), u(4.2), u(2.6)) {
        pix.fill_path(
            &e,
            &solid_paint_a(CREAM.0, CREAM.1, CREAM.2, 225),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    if let Some(e) = ellipse_path(c - u(4.6), c - u(5.6), u(1.7), u(1.0)) {
        pix.fill_path(
            &e,
            &solid_paint_a(255, 255, 255, 230),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }

    pix
}

fn draw_overlay(size: u32) -> Pixmap {
    downsample(&draw_overlay_hi(size), 8)
}

fn draw_ball_phase(px: u32, py: u32) -> Pixmap {
    let ss = 4u32;
    let n = 18u32 * ss;
    let c = n as f32 * 0.5;
    let dx = px as f32 * ss as f32 / 8.0;
    let dy = py as f32 * ss as f32 / 8.0;
    let cx = c + dx;
    let cy = c + dy;
    let mut pix = Pixmap::new(n, n).unwrap();

    fill_circle(&mut pix, cx, cy, 30.0, &solid_paint(WHITE));
    // one cool shadow tone on the lower-right
    let mut pb = PathBuilder::new();
    let rr = 25.5f32;
    let (s0, c0) = 0.20f32.sin_cos();
    pb.move_to(cx + rr * c0, cy + rr * s0);
    add_arc(&mut pb, cx, cy, rr, 0.20, 1.85);
    if let Some(path) = pb.finish() {
        let stroke = Stroke {
            width: 3.2,
            line_cap: LineCap::Round,
            ..Default::default()
        };
        pix.stroke_path(
            &path,
            &solid_paint(BALL_SHADOW),
            &stroke,
            Transform::identity(),
            None,
        );
    }
    // dark outline inside the 15 px silhouette
    stroke_ring(&mut pix, cx, cy, 27.0, 6.0, &solid_paint(BALL_INK));
    // cream specular
    if let Some(e) = ellipse_path(cx - 7.0, cy - 8.0, 5.2, 3.6) {
        pix.fill_path(
            &e,
            &solid_paint(CREAM),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    if let Some(e) = ellipse_path(cx - 8.0, cy - 9.0, 2.2, 1.5) {
        pix.fill_path(
            &e,
            &solid_paint(WHITE),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    downsample(&pix, ss as u32)
}

fn draw_shadow() -> Pixmap {
    let ss = 4u32;
    let k = ss as f32 / 2.0;
    let n = (96.0 * k) as u32;
    let c = 48.0f32 * k;
    let mut pix = Pixmap::new(n, n).unwrap();
    fill_circle(
        &mut pix,
        c,
        c,
        44.0 * k,
        &radial_gradient(
            c,
            c,
            44.0 * k,
            &[
                (0.0, (5, 8, 16, 145)),
                (0.42, (5, 8, 16, 100)),
                (0.72, (5, 8, 16, 36)),
                (1.0, (5, 8, 16, 0)),
            ],
        ),
    );
    downsample(&pix, ss as u32)
}

fn draw_sparkle() -> Pixmap {
    let ss = 4u32;
    let k = ss as f32 / 2.0;
    let n = (64.0 * k) as u32;
    let c = 32.0f32 * k;
    let mut pix = Pixmap::new(n, n).unwrap();
    fill_circle(
        &mut pix,
        c,
        c,
        28.0 * k,
        &radial_gradient(
            c,
            c,
            28.0 * k,
            &[
                (0.0, (255, 226, 138, 90)),
                (0.5, (255, 220, 110, 34)),
                (1.0, (255, 210, 100, 0)),
            ],
        ),
    );
    let mut pb = PathBuilder::new();
    pb.move_to(c, c - 28.0 * k);
    pb.quad_to(c + 4.8 * k, c - 5.0 * k, c + 28.0 * k, c);
    pb.quad_to(c + 4.8 * k, c + 5.0 * k, c, c + 28.0 * k);
    pb.quad_to(c - 4.8 * k, c + 5.0 * k, c - 28.0 * k, c);
    pb.quad_to(c - 4.8 * k, c - 5.0 * k, c, c - 28.0 * k);
    pb.close();
    if let Some(path) = pb.finish() {
        pix.fill_path(
            &path,
            &solid_paint(WHITE),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    fill_circle(&mut pix, c, c, 5.5 * k, &solid_paint(CREAM));
    fill_circle(&mut pix, c, c, 2.4 * k, &solid_paint(WHITE));
    downsample(&pix, ss as u32)
}

fn alpha_bounds(pix: &Pixmap) -> Option<(i32, i32, i32, i32)> {
    let w = pix.width() as i32;
    let h = pix.height() as i32;
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = -1;
    let mut max_y = -1;
    for y in 0..h {
        for x in 0..w {
            if pix.pixels()[(y * w + x) as usize].alpha() > 40 {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    (max_x >= min_x).then_some((min_x, min_y, max_x, max_y))
}

/// Draw the main number optically centred in the badge, with the colour label
/// stacked below it.  Both pixmaps are placed by their ink bounds so the group
/// does not drift with glyph ascent/descent or outline padding.
fn draw_badge_stack(pix: &mut Pixmap, number: &Pixmap, label: &Pixmap, cx: f32, cy: f32, gap: f32) {
    let Some((nx0, ny0, nx1, ny1)) = alpha_bounds(number) else {
        return;
    };
    let Some((lx0, ly0, lx1, _ly1)) = alpha_bounds(label) else {
        return;
    };
    let nw = (nx1 - nx0 + 1) as f32;
    let nh = (ny1 - ny0 + 1) as f32;
    let lw = (lx1 - lx0 + 1) as f32;
    let lh = (alpha_bounds(label).map(|b| b.3 - b.1 + 1).unwrap_or(1)) as f32;
    // Centre the whole number + gap + label stack, not just the number.
    let total = nh + gap + lh;
    let top = cy - total * 0.5;
    let ndx = cx - nw * 0.5 - nx0 as f32;
    let ndy = top - ny0 as f32;
    pix.draw_pixmap(
        0,
        0,
        number.as_ref(),
        &tiny_skia::PixmapPaint::default(),
        Transform::from_translate(ndx, ndy),
        None,
    );
    let ldx = cx - lw * 0.5 - lx0 as f32;
    let ldy = top + nh + gap - ly0 as f32;
    pix.draw_pixmap(
        0,
        0,
        label.as_ref(),
        &tiny_skia::PixmapPaint::default(),
        Transform::from_translate(ldx, ldy),
        None,
    );
}

fn badge_tones(p: Pocket) -> ((u8, u8, u8), (u8, u8, u8)) {
    match p.color() {
        PocketColor::Red => (BADGE_RED_RIM, BADGE_RED_INNER),
        PocketColor::Black => (BADGE_BLACK_RIM, BADGE_BLACK_INNER),
        PocketColor::Green => (BADGE_GREEN_RIM, BADGE_GREEN_INNER),
    }
}

fn rounded_rect_path(cx: f32, cy: f32, w: f32, h: f32, r: f32, angle: f32) -> Option<SkPath> {
    let (sa, ca) = angle.sin_cos();
    let rot = |x: f32, y: f32| (cx + x * ca - y * sa, cy + x * sa + y * ca);
    let hw = w * 0.5;
    let hh = h * 0.5;
    let rr = r.min(hw).min(hh);
    let mut pb = PathBuilder::new();
    let (x, y) = rot(hw - rr, -hh);
    pb.move_to(x, y);
    let (x, y) = rot(-hw + rr, -hh);
    pb.line_to(x, y);
    let c = rot(-hw, -hh);
    let p = rot(-hw, -hh + rr);
    pb.quad_to(c.0, c.1, p.0, p.1);
    let (x, y) = rot(-hw, hh - rr);
    pb.line_to(x, y);
    let c = rot(-hw, hh);
    let p = rot(-hw + rr, hh);
    pb.quad_to(c.0, c.1, p.0, p.1);
    let (x, y) = rot(hw - rr, hh);
    pb.line_to(x, y);
    let c = rot(hw, hh);
    let p = rot(hw, hh - rr);
    pb.quad_to(c.0, c.1, p.0, p.1);
    let (x, y) = rot(hw, -hh + rr);
    pb.line_to(x, y);
    let c = rot(hw, -hh);
    let p = rot(hw - rr, -hh);
    pb.quad_to(c.0, c.1, p.0, p.1);
    pb.close();
    pb.finish()
}

fn draw_badge(pocket: Pocket, font: &FontRef, size: u32) -> Pixmap {
    let out = ((124.0 * size as f32 / 400.0).round() as u32).clamp(96, 512);
    let ss = 8u32;
    let big = out * ss;
    let c = big as f32 * 0.5;
    let k = ss as f32;
    let mut pix = Pixmap::new(big, big).unwrap();
    let (rim, disc) = badge_tones(pocket);
    let label = match pocket.color() {
        PocketColor::Red => "RED",
        PocketColor::Black => "BLACK",
        PocketColor::Green => "GREEN",
    };

    // 1 px outline, 3 px gold ring, then the darker chip rim.
    fill_circle(&mut pix, c, c, BADGE_OUTLINE_R * k, &solid_paint(INK));
    fill_circle(&mut pix, c, c, BADGE_GOLD_OUTER_R * k, &solid_paint(GOLD));
    fill_circle(&mut pix, c, c, BADGE_GOLD_INNER_R * k, &solid_paint(rim));

    // Twelve cream rounded notches centred on r49, 7 px radial/tangential.
    for i in 0..BADGE_NOTCH_COUNT {
        let ang = i as f32 * std::f32::consts::TAU / BADGE_NOTCH_COUNT as f32;
        let nx = c + BADGE_NOTCH_R * k * ang.cos();
        let ny = c + BADGE_NOTCH_R * k * ang.sin();
        if let Some(path) = rounded_rect_path(
            nx,
            ny,
            BADGE_NOTCH_SIZE * k,
            BADGE_NOTCH_SIZE * k,
            BADGE_NOTCH_RADIUS * k,
            ang + std::f32::consts::FRAC_PI_2,
        ) {
            pix.fill_path(
                &path,
                &solid_paint(BADGE_CREAM),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    // Thin cream ring at 80%, then the flat inner disc.
    fill_circle(
        &mut pix,
        c,
        c,
        BADGE_RIM_INNER_R * k,
        &solid_paint_a(BADGE_CREAM.0, BADGE_CREAM.1, BADGE_CREAM.2, 204),
    );
    fill_circle(&mut pix, c, c, BADGE_CREAM_INNER_R * k, &solid_paint(disc));

    let number_font = BADGE_NUMBER_CAP / 0.615 * k;
    let label_font = BADGE_LABEL_CAP / 0.588 * k;
    let number = text_pixmap(font, pocket.label(), number_font, WHITE, INK, 3.5 * k, 0.0);
    let label = text_pixmap(font, label, label_font, CREAM, INK, 1.5 * k, 0.0);
    draw_badge_stack(&mut pix, &number, &label, c, c, BADGE_TEXT_GAP * k);
    downsample(&pix, ss)
}

fn straight_rgb8(pix: &Pixmap) -> Vec<u8> {
    let mut out = Vec::with_capacity(pix.width() as usize * pix.height() as usize * 3);
    for p in pix.pixels() {
        let c = p.demultiply();
        out.push(c.red());
        out.push(c.green());
        out.push(c.blue());
    }
    out
}

fn make_polar_mask(mask: &Pixmap, size: u32, radial_steps: u32) -> Vec<u8> {
    let center_src = size as f32 * 2.0;
    let count = (radial_steps * ANGLE_STEPS) as usize;
    let mut out = vec![0u8; (count + 7) / 8];
    for ri in 0..radial_steps {
        let r_out = ri as f32 * RADIAL_STEP_PX;
        let r_src = r_out * 4.0;
        let row = ri * ANGLE_STEPS;
        for ai in 0..ANGLE_STEPS {
            let a = ai as f32 * std::f32::consts::TAU / ANGLE_STEPS as f32;
            let (sa, ca) = a.sin_cos();
            let x = center_src + r_src * ca;
            let y = center_src + r_src * sa;
            let (_, _, _, alpha) = sample_bilinear(mask, x, y);
            if alpha >= 128 {
                let idx = (row + ai) as usize;
                out[idx >> 3] |= 1 << (idx & 7);
            }
        }
    }
    out
}

fn make_polar_indices(
    wheel: &Pixmap,
    size: u32,
    lut: &[u8],
    palette: &[[u8; 3]],
) -> (Vec<u8>, Vec<u8>, u32) {
    let radial_steps = (s(WHEEL_TEX_R, size) * RADIAL_SAMPLES_PER_PX).ceil() as u32 + 1;
    let center_src = size as f32 * 2.0;
    let count = (radial_steps * ANGLE_STEPS) as usize;
    let mut idx = vec![0u8; count];
    for ri in 0..radial_steps {
        let r_out = ri as f32 * RADIAL_STEP_PX;
        let row = ri * ANGLE_STEPS;
        for ai in 0..ANGLE_STEPS {
            let a = ai as f32 * std::f32::consts::TAU / ANGLE_STEPS as f32;
            let (sa, ca) = a.sin_cos();
            let x = center_src + r_out * 4.0 * ca;
            let y = center_src + r_out * 4.0 * sa;
            let (r, g, b, alpha) = sample_bilinear(wheel, x, y);
            if alpha >= 128 {
                idx[(row + ai) as usize] = lut_index(lut, r as i32, g as i32, b as i32);
            } else {
                idx[(row + ai) as usize] = lut_index(lut, 10, 18, 32);
            }
        }
    }
    // Mark texels whose half-pixel footprint crosses a colour edge.
    let mut edge = vec![0u8; (count + 7) / 8];
    for ri in 0..radial_steps {
        let r = (ri as f32 * RADIAL_STEP_PX).max(1.0);
        let _ = r;
        let step = 1i64;
        let row = ri * ANGLE_STEPS;
        for ai in 0..ANGLE_STEPS {
            let center = idx[(row + ai) as usize];
            let mut is_edge = false;
            for (dr, da) in [(0i64, -step), (0, step), (-1, 0), (1, 0)] {
                let rr = ri as i64 + dr;
                if rr < 0 || rr >= radial_steps as i64 {
                    continue;
                }
                let aa = (ai as i64 + da).rem_euclid(ANGLE_STEPS as i64) as u32;
                let n = idx[(rr as u32 * ANGLE_STEPS + aa) as usize];
                let a = palette[center as usize];
                let b = palette[n as usize];
                let d = (a[0] as i32 - b[0] as i32)
                    .abs()
                    .max((a[1] as i32 - b[1] as i32).abs())
                    .max((a[2] as i32 - b[2] as i32).abs());
                // Keep the subtle band and ray edges on the 16-tap path
                // without turning every AA texel into an expensive sample.
                if d > 20 {
                    is_edge = true;
                    break;
                }
            }
            if is_edge {
                let bit = (row + ai) as usize;
                edge[bit >> 3] |= 1 << (bit & 7);
            }
        }
    }
    (idx, edge, radial_steps)
}

fn make_wheel_flat(
    wheel: &Pixmap,
    size: u32,
    radial_steps: u32,
    wheel_lut: &[u8],
    wheel_to_global: &[u8],
) -> Vec<u8> {
    let center = size as f32 * 2.0;
    let w = wheel.width() as i32;
    let h = wheel.height() as i32;
    let pixels = wheel.pixels();
    let mut out = vec![255u8; (radial_steps * ANGLE_STEPS) as usize];
    for ri in 0..radial_steps {
        let r = ri as f32 * RADIAL_STEP_PX;
        let row = ri * ANGLE_STEPS;
        for ai in 0..ANGLE_STEPS {
            let a = ai as f32 * std::f32::consts::TAU / ANGLE_STEPS as f32;
            let (sa, ca) = a.sin_cos();
            let fx = center + r * 4.0 * ca;
            let fy = center + r * 4.0 * sa;
            let cx = fx.round() as i32;
            let cy = fy.round() as i32;
            if cx < 3 || cy < 3 || cx >= w - 3 || cy >= h - 3 {
                continue;
            }
            let p0 = pixels[(cy * w + cx) as usize];
            if p0.alpha() != 255 {
                continue;
            }
            let key = (p0.red(), p0.green(), p0.blue());
            let mut uniform = true;
            'outer: for yy in -3..=3 {
                for xx in -3..=3 {
                    let p = pixels[((cy + yy) * w + cx + xx) as usize];
                    if p.alpha() != 255 || (p.red(), p.green(), p.blue()) != key {
                        uniform = false;
                        break 'outer;
                    }
                }
            }
            if uniform {
                let local = lut_index(wheel_lut, key.0 as i32, key.1 as i32, key.2 as i32);
                out[(row + ai) as usize] = wheel_to_global[local as usize];
            }
        }
    }
    out
}

fn make_wheel_map(size: u32, radial_steps: u32) -> Vec<u8> {
    let c = size as f32 * 0.5;
    let wheel_r = s(WHEEL_DRAW_R, size);
    let mut entries = Vec::new();
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - c;
            let dy = y as f32 + 0.5 - c;
            let r = (dx * dx + dy * dy).sqrt();
            if r > wheel_r {
                continue;
            }
            let mut theta = dy.atan2(dx);
            if theta < 0.0 {
                theta += std::f32::consts::TAU;
            }
            let aidx =
                ((theta / std::f32::consts::TAU) * ANGLE_STEPS as f32).floor() as u32 % ANGLE_STEPS;
            let ridx = ((r * RADIAL_SAMPLES_PER_PX).round() as u32).min(radial_steps - 1);
            entries.push((y * size + x, ridx * ANGLE_STEPS + aidx));
        }
    }
    let mut out = Vec::with_capacity(8 + entries.len() * 12);
    out.extend_from_slice(b"WM01");
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for (pos, base) in entries {
        out.extend_from_slice(&pos.to_le_bytes());
        out.extend_from_slice(&base.to_le_bytes());
        out.extend_from_slice(&[255, 0, 0, 0]);
    }
    out
}

// ---- asset writing ---------------------------------------------------------

fn write_sprite(path: &Path, pix: &Pixmap) -> Result<(), AppError> {
    let data = straight_rgba(pix);
    let mut out = Vec::with_capacity(8 + data.len());
    out.extend_from_slice(b"SP01");
    out.extend_from_slice(&(pix.width() as u16).to_le_bytes());
    out.extend_from_slice(&(pix.height() as u16).to_le_bytes());
    out.extend_from_slice(&data);
    fs::write(path, out).map_err(|e| AppError::runtime(format!("write {path:?}: {e}")))?;
    Ok(())
}

fn write_bin(path: &Path, data: &[u8]) -> Result<(), AppError> {
    fs::write(path, data).map_err(|e| AppError::runtime(format!("write {path:?}: {e}")))?;
    Ok(())
}

fn unique_colors(list: &[[u8; 3]]) -> Vec<[u8; 3]> {
    let mut out = Vec::new();
    for &c in list {
        if !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

pub fn bake_all(size: u32) -> Result<(), AppError> {
    let t0 = Instant::now();
    let font = FontRef::try_from_slice(FONT)
        .map_err(|e| AppError::runtime(format!("font load failed: {e}")))?;

    let base = draw_static_base(size);
    let base_rgba = straight_rgba(&base);
    let wheel_eu_8x = draw_wheel(size, &font, Layout::European);
    let wheel_us_8x = draw_wheel(size, &font, Layout::American);
    let wheel_eu_4x = downsample(&wheel_eu_8x, 2);
    let wheel_us_4x = downsample(&wheel_us_8x, 2);
    let wheel_eu_1x = downsample(&wheel_eu_8x, 8);
    let wheel_us_1x = downsample(&wheel_us_8x, 8);
    let wheel_eu_hd4 = straight_rgb8(&wheel_eu_4x);
    let wheel_us_hd4 = straight_rgb8(&wheel_us_4x);
    let wheel_eu_rgb = straight_rgb8(&wheel_eu_1x);
    let wheel_us_rgb = straight_rgb8(&wheel_us_1x);
    let mask_eu = downsample(&draw_pocket_mask(size, &font, Layout::European), 2);
    let mask_us = downsample(&draw_pocket_mask(size, &font, Layout::American), 2);
    let radial_steps = (s(WHEEL_TEX_R, size) * RADIAL_SAMPLES_PER_PX).ceil() as u32 + 1;
    let angle_steps = ANGLE_STEPS;
    let mask_eu_bits = make_polar_mask(&mask_eu, size, radial_steps);
    let mask_us_bits = make_polar_mask(&mask_us, size, radial_steps);
    let overlay = draw_overlay(size);
    let overlay_rgba = straight_rgba(&overlay);
    let shadow = draw_shadow();
    let sparkle = draw_sparkle();

    let mut ball_phases = Vec::with_capacity(64);
    for py in 0..8u32 {
        for px in 0..8u32 {
            ball_phases.push(draw_ball_phase(px, py));
        }
    }
    let mut badges = Vec::with_capacity(38);
    for n in 0..=36u8 {
        badges.push(draw_badge(Pocket::Num(n), &font, size));
    }
    badges.push(draw_badge(Pocket::DoubleZero, &font, size));

    // ---- global palette ----------------------------------------------------
    let mut pinned = unique_colors(PINNED);
    pinned.extend(aa_ramps());
    let pinned = unique_colors(&pinned);
    if pinned.len() >= 255 {
        return Err(AppError::runtime(format!(
            "too many pinned palette colours: {}",
            pinned.len()
        )));
    }
    let mut pb = PaletteBuilder::new();
    for chunk in base_rgba.chunks_exact(4) {
        pb.add_rgba(chunk[0], chunk[1], chunk[2], chunk[3], 1);
    }
    for wheel_rgb in [&wheel_eu_rgb, &wheel_us_rgb] {
        let stride = 1;
        for i in (0..wheel_rgb.len()).step_by(3 * stride) {
            pb.add(wheel_rgb[i], wheel_rgb[i + 1], wheel_rgb[i + 2], 1);
        }
    }
    for frame in &ball_phases {
        let rgba = straight_rgba(frame);
        for c in rgba.chunks_exact(4) {
            pb.add_rgba(c[0], c[1], c[2], c[3], 7);
        }
    }
    for frame in [&shadow, &sparkle] {
        let rgba = straight_rgba(frame);
        for c in rgba.chunks_exact(4) {
            pb.add_rgba(c[0], c[1], c[2], c[3], 5);
        }
    }
    for b in &badges {
        let rgba = straight_rgba(b);
        for c in rgba.chunks_exact(4) {
            pb.add_rgba(c[0], c[1], c[2], c[3], 3);
        }
    }
    for c in overlay_rgba.chunks_exact(4) {
        pb.add_rgba(c[0], c[1], c[2], c[3], 2);
    }
    // Phase composites: ball over the track/pockets, shadow and hover tint.
    let phase_blends: &[((u8, u8, u8), (u8, u8, u8), f32)] = &[
        (NAVY, WHITE, 0.25),
        (NAVY, WHITE, 0.50),
        (NAVY, WHITE, 0.75),
        (NAVY_SHADOW, WHITE, 0.55),
        (RED, WHITE, 0.50),
        (BLACK, WHITE, 0.50),
        (GREEN, WHITE, 0.50),
        (BLACK_EDGE, WHITE, 0.50),
        (RED, GOLD, 0.18),
        (BLACK, GOLD, 0.18),
        (GREEN, GOLD, 0.18),
        (NAVY, BLACK, 0.40),
        (WHITE, GOLD, 0.25),
        (WHITE, GOLD, 0.50),
        (WHITE, GOLD, 0.75),
        (WHITE, MAROON_CENTER.base, 0.50),
    ];
    for &(under, over, alpha) in phase_blends {
        let blend = [
            (under.0 as f32 * (1.0 - alpha) + over.0 as f32 * alpha) as u8,
            (under.1 as f32 * (1.0 - alpha) + over.1 as f32 * alpha) as u8,
            (under.2 as f32 * (1.0 - alpha) + over.2 as f32 * alpha) as u8,
        ];
        for _ in 0..24 {
            pb.add(blend[0], blend[1], blend[2], 1);
        }
    }
    let mut palette_vec = pb.finish_n(255 - pinned.len());
    palette_vec.extend_from_slice(&pinned);
    let mut palette = [[0u8; 3]; 255];
    for (i, c) in palette_vec.iter().take(255).enumerate() {
        palette[i] = *c;
    }
    let lut = build_lut(&palette[..]);

    let wheel_palette = wheel_palette_colors();
    let wheel_lut = build_lut(&wheel_palette);
    let (mut wheel_eu_idx, wheel_eu_edge, radial_steps) =
        make_polar_indices(&wheel_eu_4x, size, &wheel_lut, &wheel_palette);
    let (mut wheel_us_idx, wheel_us_edge, radial_us) =
        make_polar_indices(&wheel_us_4x, size, &wheel_lut, &wheel_palette);
    let wheel_to_global: Vec<u8> = wheel_palette
        .iter()
        .map(|c| nearest_palette_index(&palette, *c))
        .collect();
    for v in wheel_eu_idx.iter_mut().chain(wheel_us_idx.iter_mut()) {
        *v = wheel_to_global[*v as usize];
    }
    // Pin the 1 px hub outline in the polar texture itself.  One dark ring at
    // r44-45 reads exactly at every angle instead of depending on the 1x
    // downsample phase.
    let hub_idx = nearest_palette_index(&palette, [HUB_OUTLINE.0, HUB_OUTLINE.1, HUB_OUTLINE.2]);
    let hub_ri0 = (HUB_R / RADIAL_STEP_PX).round() as u32;
    let hub_ri1 = ((HUB_R + 1.0) / RADIAL_STEP_PX).round() as u32;
    for idx in [&mut wheel_eu_idx, &mut wheel_us_idx] {
        for ri in hub_ri0..hub_ri1 {
            let row = ri * ANGLE_STEPS;
            for ai in 0..ANGLE_STEPS {
                idx[(row + ai) as usize] = hub_idx;
            }
        }
    }
    let runtime_wheel_lut: Vec<u8> = wheel_lut
        .iter()
        .map(|i| wheel_to_global[*i as usize])
        .collect();
    let wheel_flat_eu = make_wheel_flat(
        &wheel_eu_4x,
        size,
        radial_steps,
        &wheel_lut,
        &wheel_to_global,
    );
    let wheel_flat_us = make_wheel_flat(
        &wheel_us_4x,
        size,
        radial_steps,
        &wheel_lut,
        &wheel_to_global,
    );
    if radial_steps != radial_us {
        return Err(AppError::runtime("layout texture dimension mismatch"));
    }
    let wheel_map = make_wheel_map(size, radial_steps);
    let dir = Path::new("assets");
    let mut wp = Vec::with_capacity(4 + wheel_palette.len() * 3);
    wp.extend_from_slice(b"WP01");
    wp.extend_from_slice(&(wheel_palette.len() as u16).to_le_bytes());
    for c in &wheel_palette {
        wp.extend_from_slice(c);
    }
    write_bin(&dir.join("wheel_palette.bin"), &wp)?;
    write_bin(&dir.join("wheel_lut.bin"), &runtime_wheel_lut)?;
    for (name, indices) in [
        ("wheel_european.bin", &wheel_eu_idx),
        ("wheel_american.bin", &wheel_us_idx),
    ] {
        let mut wh = Vec::with_capacity(8 + indices.len());
        wh.extend_from_slice(b"WH01");
        wh.extend_from_slice(&(radial_steps as u16).to_le_bytes());
        wh.extend_from_slice(&(ANGLE_STEPS as u16).to_le_bytes());
        wh.extend_from_slice(indices);
        write_bin(&dir.join(name), &wh)?;
    }

    // ---- quantise background ----------------------------------------------
    let mut background_idx = vec![255u8; (size * size) as usize];
    for i in 0..size as usize * size as usize {
        let a = base_rgba[i * 4 + 3];
        if a >= 128 {
            background_idx[i] = lut_index(
                &lut,
                base_rgba[i * 4] as i32,
                base_rgba[i * 4 + 1] as i32,
                base_rgba[i * 4 + 2] as i32,
            );
        }
    }

    // ---- overlay pixel list ------------------------------------------------
    let mut overlay_px = Vec::new();
    for y in 0..size {
        for x in 0..size {
            let i = ((y * size + x) * 4) as usize;
            let a = overlay_rgba[i + 3];
            if a == 0 {
                continue;
            }
            let packed = overlay_rgba[i] as u32
                | ((overlay_rgba[i + 1] as u32) << 8)
                | ((overlay_rgba[i + 2] as u32) << 16)
                | ((a as u32) << 24);
            overlay_px.push((y * size + x, packed));
        }
    }

    // ---- meta --------------------------------------------------------------
    let mut meta = Vec::new();
    meta.extend_from_slice(b"RGM1");
    meta.extend_from_slice(&(size as u16).to_le_bytes());
    meta.extend_from_slice(&(size as u16).to_le_bytes());
    meta.extend_from_slice(&(angle_steps as u16).to_le_bytes());
    meta.extend_from_slice(&(radial_steps as u16).to_le_bytes());
    for v in [
        size as f32 * 0.5,
        size as f32 * 0.5,
        s(OUTER_R, size),
        s(TRACK_INNER, size),
        s(TRACK_OUTER, size),
        s(TRACK_R, size),
        s(POCKET_OUTER, size),
        s(POCKET_NUMBER_INNER, size),
        s(POCKET_INNER, size),
        s(NUMBER_R, size),
        s(REST_R, size),
        s(BALL_R, size),
        s(BADGE_R, size),
        s(WHEEL_DRAW_R, size),
    ] {
        meta.extend_from_slice(&v.to_le_bytes());
    }

    fs::create_dir_all(dir).map_err(|e| AppError::runtime(format!("assets dir: {e}")))?;
    write_bin(&dir.join("meta.bin"), &meta)?;

    let mut bg_out = Vec::with_capacity(8 + background_idx.len());
    bg_out.extend_from_slice(b"BG01");
    bg_out.extend_from_slice(&(size as u16).to_le_bytes());
    bg_out.extend_from_slice(&(size as u16).to_le_bytes());
    bg_out.extend_from_slice(&background_idx);
    write_bin(&dir.join("background.bin"), &bg_out)?;

    for (name, rgb) in [
        ("wheel_eu_hd4.bin", &wheel_eu_hd4),
        ("wheel_us_hd4.bin", &wheel_us_hd4),
    ] {
        let mut hd = Vec::with_capacity(8 + rgb.len());
        hd.extend_from_slice(b"WH02");
        hd.extend_from_slice(&((size * 4) as u16).to_le_bytes());
        hd.extend_from_slice(&((size * 4) as u16).to_le_bytes());
        hd.extend_from_slice(rgb);
        write_bin(&dir.join(name), &hd)?;
    }
    for (name, flat) in [
        ("wheel_flat_eu.bin", &wheel_flat_eu),
        ("wheel_flat_us.bin", &wheel_flat_us),
    ] {
        let mut flat_out = Vec::with_capacity(8 + flat.len());
        flat_out.extend_from_slice(b"WF01");
        flat_out.extend_from_slice(&(radial_steps as u16).to_le_bytes());
        flat_out.extend_from_slice(&(ANGLE_STEPS as u16).to_le_bytes());
        flat_out.extend_from_slice(flat);
        write_bin(&dir.join(name), &flat_out)?;
    }
    for (name, bits) in [
        ("wheel_edge_eu.bin", &wheel_eu_edge),
        ("wheel_edge_us.bin", &wheel_us_edge),
    ] {
        let mut we_out = Vec::with_capacity(8 + bits.len());
        we_out.extend_from_slice(b"WE01");
        we_out.extend_from_slice(&(radial_steps as u16).to_le_bytes());
        we_out.extend_from_slice(&(ANGLE_STEPS as u16).to_le_bytes());
        we_out.extend_from_slice(bits);
        write_bin(&dir.join(name), &we_out)?;
    }
    for (name, bits) in [
        ("pocket_mask_european.bin", &mask_eu_bits),
        ("pocket_mask_american.bin", &mask_us_bits),
    ] {
        let mut m_out = Vec::with_capacity(8 + bits.len());
        m_out.extend_from_slice(b"PM01");
        m_out.extend_from_slice(&(radial_steps as u16).to_le_bytes());
        m_out.extend_from_slice(&(angle_steps as u16).to_le_bytes());
        m_out.extend_from_slice(bits);
        write_bin(&dir.join(name), &m_out)?;
    }

    write_bin(&dir.join("wheel_map.bin"), &wheel_map)?;

    let mut ov_out = Vec::with_capacity(8 + overlay_px.len() * 8);
    ov_out.extend_from_slice(b"OV01");
    ov_out.extend_from_slice(&(overlay_px.len() as u32).to_le_bytes());
    for (pos, rgba) in &overlay_px {
        ov_out.extend_from_slice(&pos.to_le_bytes());
        ov_out.extend_from_slice(&rgba.to_le_bytes());
    }
    write_bin(&dir.join("overlay.bin"), &ov_out)?;

    let mut pal = Vec::with_capacity(256 * 3);
    for c in palette {
        pal.extend_from_slice(&c);
    }
    pal.extend_from_slice(&[0, 0, 0]);
    write_bin(&dir.join("palette.bin"), &pal)?;
    write_bin(&dir.join("lut.bin"), &lut)?;

    let mut bp_out = Vec::with_capacity(16 + ball_phases.len() * 18 * 18 * 4);
    bp_out.extend_from_slice(b"BP01");
    bp_out.extend_from_slice(&18u16.to_le_bytes());
    bp_out.extend_from_slice(&18u16.to_le_bytes());
    bp_out.extend_from_slice(&8u16.to_le_bytes());
    bp_out.extend_from_slice(&8u16.to_le_bytes());
    for frame in &ball_phases {
        bp_out.extend_from_slice(&straight_rgba(frame));
    }
    write_bin(&dir.join("ball_phases.bin"), &bp_out)?;

    write_sprite(&dir.join("ball_shadow.bin"), &shadow)?;
    write_sprite(&dir.join("sparkle.bin"), &sparkle)?;
    for (i, b) in badges.iter().enumerate() {
        let name = if i == 37 {
            "badge_00.bin".to_string()
        } else {
            format!("badge_{i}.bin")
        };
        write_sprite(&dir.join(name), b)?;
    }

    eprintln!(
        "[bake] size={} radial_steps={} angle_steps={} pinned={} overlay_px={} ball_phases={} assets_in={}ms",
        size,
        radial_steps,
        angle_steps,
        pinned.len(),
        overlay_px.len(),
        ball_phases.len(),
        t0.elapsed().as_millis()
    );
    Ok(())
}

// ---- palette-free 4x reference --------------------------------------------

pub struct RefArt {
    base: Pixmap,
    overlay: Pixmap,
    wheel: Pixmap,
}

pub fn build_ref_art(layout: Layout, size: u32) -> Result<RefArt, AppError> {
    let font = FontRef::try_from_slice(FONT)
        .map_err(|e| AppError::runtime(format!("font load failed: {e}")))?;
    Ok(RefArt {
        base: downsample(&draw_static_base_hi(size), 2),
        overlay: downsample(&draw_overlay_hi(size), 2),
        wheel: downsample(&draw_wheel(size, &font, layout), 2),
    })
}

fn sprite_to_pixmap(spr: &crate::assets::Sprite) -> Option<Pixmap> {
    let mut pix = Pixmap::new(spr.w as u32, spr.h as u32)?;
    for (i, p) in pix.pixels_mut().iter_mut().enumerate() {
        let o = i * 4;
        let a = spr.data[o + 3];
        let r = (spr.data[o] as u32 * a as u32 / 255) as u8;
        let g = (spr.data[o + 1] as u32 * a as u32 / 255) as u8;
        let b = (spr.data[o + 2] as u32 * a as u32 / 255) as u8;
        *p = PremultipliedColorU8::from_rgba(r, g, b, a)?;
    }
    Some(pix)
}

fn draw_ref_sprite(
    canvas: &mut Pixmap,
    spr: &crate::assets::Sprite,
    cx: f64,
    cy: f64,
    scale: f64,
    alpha: f64,
) {
    if scale <= 0.001 || alpha <= 0.001 {
        return;
    }
    let Some(pm) = sprite_to_pixmap(spr) else {
        return;
    };
    let dw = spr.w as f64 * scale * 4.0;
    let dh = spr.h as f64 * scale * 4.0;
    let ts = Transform::from_row(
        (dw / spr.w as f64) as f32,
        0.0,
        0.0,
        (dh / spr.h as f64) as f32,
        (cx * 4.0 - dw * 0.5) as f32,
        (cy * 4.0 - dh * 0.5) as f32,
    );
    let mut paint = tiny_skia::PixmapPaint::default();
    paint.opacity = alpha.clamp(0.0, 1.0) as f32;
    canvas.draw_pixmap(0, 0, pm.as_ref(), &paint, ts, None);
}

fn draw_ref_trail(
    canvas: &mut Pixmap,
    plan: &crate::anim::SpinPlan,
    t_ms: f64,
    g: &crate::assets::Geometry,
) {
    let t_prev = (t_ms - 40.0).max(0.0);
    let ball_abs = plan.ball_abs_at(t_ms);
    let prev_abs = plan.ball_abs_at(t_prev);
    let arc = wrap_ref(ball_abs - prev_abs).abs();
    let ball_r = plan.ball_radius_at(t_ms, g.track_r as f64, g.rest_r as f64);
    let ball_diam = 2.0 * g.ball_r as f64;
    let arc_px = arc * ball_r;
    if t_ms <= 0.0 || arc_px < 1.5 * ball_diam {
        return;
    }
    let length = arc_px.min(60.0);
    let n = ((length * 2.0).ceil() as usize + 1).max(2);
    let top = frame_ms_ref();
    let t_span = top * (length / arc_px).clamp(0.0, 1.0);
    let mut pts = Vec::with_capacity(n);
    for k in 0..n {
        let u = k as f64 / (n - 1) as f64;
        let tt = (t_ms - t_span * u).max(0.0);
        let ang = plan.ball_abs_at(tt);
        let r = plan.ball_radius_at(tt, g.track_r as f64, g.rest_r as f64);
        let x = (g.cx as f64 + r * ang.cos()) * 4.0;
        let y = (g.cy as f64 + r * ang.sin()) * 4.0;
        pts.push((x, y, u, 0.0));
    }
    let alpha = [0.5f32, 0.375, 0.25, 0.125];
    for band in 0..4 {
        let lo = band as f64 * 0.2;
        let hi = (band + 1) as f64 * 0.2;
        let mut left = Vec::new();
        let mut right = Vec::new();
        for i in 0..pts.len() {
            let (x, y, u, _) = pts[i];
            if u + 0.001 < lo || u > hi + 0.001 {
                continue;
            }
            let half = ball_diam * [0.4f64, 0.3, 0.225, 0.15][band] * 4.0;
            let (px, py, _, _) = pts[i.saturating_sub(1)];
            let (nx, ny, _, _) = pts[(i + 1).min(pts.len() - 1)];
            let mut tx = nx - px;
            let mut ty = ny - py;
            let len = (tx * tx + ty * ty).sqrt().max(1e-6);
            tx /= len;
            ty /= len;
            left.push((x - ty * half, y + tx * half));
            right.push((x + ty * half, y - tx * half));
        }
        if left.len() < 2 {
            continue;
        }
        let mut pb = PathBuilder::new();
        pb.move_to(left[0].0 as f32, left[0].1 as f32);
        for p in &left[1..] {
            pb.line_to(p.0 as f32, p.1 as f32);
        }
        for p in right.iter().rev() {
            pb.line_to(p.0 as f32, p.1 as f32);
        }
        pb.close();
        if let Some(path) = pb.finish() {
            canvas.fill_path(
                &path,
                &solid_paint_a(255, 255, 255, (alpha[band] * 255.0) as u8),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
}

fn frame_ms_ref() -> f64 {
    40.0
}

fn wrap_ref(x: f64) -> f64 {
    (x + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
}

#[allow(clippy::too_many_arguments)]
fn draw_ref_pop(
    canvas: &mut Pixmap,
    wheel: &Pixmap,
    plan: &crate::anim::SpinPlan,
    t_ms: f64,
    a: &crate::assets::Assets,
    g: &crate::assets::Geometry,
) {
    use crate::render::{pop_shape, POP_GOLD, POP_INNER_R, POP_REST_OUTER_R, POP_SHADOW_OFFSET};
    let q = plan.reveal_progress(t_ms);
    if q <= 0.001 {
        return;
    }
    let (outer, width_scale, digit_scale) = pop_shape(q);
    let half = std::f64::consts::PI / plan.layout.pockets().len() as f64 * width_scale;
    let wheel_angle = plan.wheel_angle_at(t_ms);
    let winner_screen = plan.target_angle + wheel_angle;
    let mask = if plan.layout == crate::wheel::Layout::American {
        a.pocket_mask_american
    } else {
        a.pocket_mask_european
    };
    let angle_steps = g.angle_steps as i64;
    let angle_bits = g.angle_steps.trailing_zeros();
    let radial_scale = (outer - POP_INNER_R) / (POP_REST_OUTER_R - POP_INNER_R);
    let digit_r = POP_INNER_R + (155.0 - POP_INNER_R) * radial_scale;
    let w = canvas.width() as i64;
    let h = canvas.height() as i64;
    let s4 = 4.0f64;
    let interior = POP_INNER_R;
    let edge = |d: f64| ((d * s4) + 0.5).clamp(0.0, 1.0);
    for py in 0..h {
        for px in 0..w {
            let x = (px as f64 + 0.5) / s4;
            let y = (py as f64 + 0.5) / s4;
            let dx = x - g.cx as f64;
            let dy = y - g.cy as f64;
            let r = (dx * dx + dy * dy).sqrt();
            if r < 102.0 || r > outer + 4.0 {
                continue;
            }
            let d = crate::render::wrap_rad_public(dy.atan2(dx) - winner_screen);
            let radial_cov = edge(r - interior).min(edge(outer - r));
            let angular_cov = edge((half - d.abs()) * r);
            let cov = radial_cov.min(angular_cov);
            let pos = (py * w + px) as usize;
            if cov < 0.5 {
                let sdx = dx - POP_SHADOW_OFFSET;
                let sdy = dy - POP_SHADOW_OFFSET;
                let sr = (sdx * sdx + sdy * sdy).sqrt();
                if sr >= interior && sr <= outer {
                    let sd = crate::render::wrap_rad_public(sdy.atan2(sdx) - winner_screen);
                    if sd.abs() <= half {
                        let inner = (sr - interior).min(outer - sr).min((half - sd.abs()) * sr);
                        let alpha = if inner < 1.0 {
                            150.0
                        } else if inner < 2.0 {
                            110.0
                        } else if inner < 3.0 {
                            70.0
                        } else {
                            0.0
                        };
                        if alpha > 0.0 {
                            blend_ref_px(canvas, pos, 5.0, 8.0, 16.0, alpha / 255.0);
                        }
                    }
                }
            }
            if cov <= 0.0 {
                continue;
            }
            let edge_dist = (outer - r).min((half - d.abs()) * r).max(0.0);
            let gold_cov = edge(2.5 - edge_dist + 0.5).min(cov);
            let r_src = POP_INNER_R + (r - POP_INNER_R) / radial_scale;
            let ang_src = plan.target_angle + d / width_scale;
            let (zone, bed) = crate::render::pocket_zone_colors(plan.target.color());
            let (mut br, mut bg, mut bb) = if r_src < 140.0 { bed } else { zone };
            let ridx = (r_src / (1.0 / 4.0)).round() as u32;
            let aidx = ((ang_src.rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU
                * angle_steps as f64)
                .round() as i64)
                .rem_euclid(angle_steps) as u32;
            let src_idx = (ridx << angle_bits) | aidx;
            let bit = src_idx as usize;
            if (mask[bit >> 3] >> (bit & 7)) & 1 == 1 {
                let tx = r_src * ang_src.cos();
                let ty = r_src * ang_src.sin();
                let wx = (g.cx as f64 + tx) * s4;
                let wy = (g.cy as f64 + ty) * s4;
                let (sr, sg, sb, _) = sample_bilinear(wheel, wx as f32, wy as f32);
                br = sr as f32;
                bg = sg as f32;
                bb = sb as f32;
            }
            let gc = gold_cov as f32;
            let fr = br * (1.0 - gc) + POP_GOLD.0 * gc;
            let fg = bg * (1.0 - gc) + POP_GOLD.1 * gc;
            let fb = bb * (1.0 - gc) + POP_GOLD.2 * gc;
            blend_ref_px(canvas, pos, fr, fg, fb, cov as f32);

            let arc = d.abs() * r;
            if (r - digit_r).abs() < 24.0 * digit_scale && arc < 30.0 * digit_scale {
                let r_src = 155.0 + (r - digit_r) / digit_scale;
                if (138.0..=171.0).contains(&r_src) {
                    let d_src = d * r / (digit_scale * r_src);
                    let ang_src = plan.target_angle + d_src;
                    let ridx = (r_src / (1.0 / 4.0)).round() as u32;
                    let aidx = ((ang_src.rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU
                        * angle_steps as f64)
                        .round() as i64)
                        .rem_euclid(angle_steps) as u32;
                    let src_idx = (ridx << angle_bits) | aidx;
                    let bit = src_idx as usize;
                    if (mask[bit >> 3] >> (bit & 7)) & 1 == 0 {
                        let tx = r_src * ang_src.cos();
                        let ty = r_src * ang_src.sin();
                        let wx = (g.cx as f64 + tx) * s4;
                        let wy = (g.cy as f64 + ty) * s4;
                        let (dr, dg, db, _) = sample_bilinear(wheel, wx as f32, wy as f32);
                        blend_ref_px(canvas, pos, dr as f32, dg as f32, db as f32, 1.0);
                    }
                }
            }
        }
    }
}

#[inline]
fn blend_ref_px(canvas: &mut Pixmap, pos: usize, r: f32, g: f32, b: f32, a: f32) {
    if a <= 0.0 {
        return;
    }
    let d = canvas.pixels()[pos];
    let ia = 1.0 - a;
    let dr = d.red() as f32 * ia;
    let dg = d.green() as f32 * ia;
    let db = d.blue() as f32 * ia;
    let da = d.alpha() as f32 * ia;
    let or = (r * a + dr).round().clamp(0.0, 255.0) as u8;
    let og = (g * a + dg).round().clamp(0.0, 255.0) as u8;
    let ob = (b * a + db).round().clamp(0.0, 255.0) as u8;
    let oa = ((a * 255.0 + da).round().clamp(0.0, 255.0)) as u8;
    if let Some(px) = PremultipliedColorU8::from_rgba(or, og, ob, oa) {
        canvas.pixels_mut()[pos] = px;
    }
}

pub fn render_ref_frame(art: &RefArt, plan: &crate::anim::SpinPlan, t_ms: f64) -> Vec<u8> {
    let a = match crate::assets::assets() {
        Ok(a) => a,
        Err(_) => return vec![0; 400 * 400 * 4],
    };
    let g = &a.geo;
    let size = g.width;
    let c4 = size as f32 * 2.0;
    let mut canvas = art.base.clone();
    let angle = plan.wheel_angle_at(t_ms).to_degrees() as f32;
    let ts = Transform::from_rotate_at(angle, c4, c4);
    let mut paint = tiny_skia::PixmapPaint::default();
    paint.quality = tiny_skia::FilterQuality::Bilinear;
    canvas.draw_pixmap(0, 0, art.wheel.as_ref(), &paint, ts, None);
    canvas.draw_pixmap(
        0,
        0,
        art.overlay.as_ref(),
        &tiny_skia::PixmapPaint::default(),
        Transform::identity(),
        None,
    );
    draw_ref_pop(&mut canvas, &art.wheel, plan, t_ms, a, g);

    let ball_abs = plan.ball_abs_at(t_ms);
    let ball_r = plan.ball_radius_at(t_ms, g.track_r as f64, g.rest_r as f64);
    let bx = g.cx as f64 + ball_r * ball_abs.cos();
    let by = g.cy as f64 + ball_r * ball_abs.sin();
    draw_ref_trail(&mut canvas, plan, t_ms, g);

    let visual_scale = plan.ball_scale_at(t_ms);
    let ball_diam = 2.0 * g.ball_r as f64;
    let hop = ((visual_scale - 1.0) / 0.15).clamp(0.0, 1.0);
    let sh_scale = 0.5 * (g.ball_r as f64 / 7.5) * (1.0 + 0.28 * hop);
    let sh_alpha = 0.72 * (1.0 - 0.25 * hop);
    draw_ref_sprite(
        &mut canvas,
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
    let spr = crate::assets::Sprite {
        w: phase.w,
        h: phase.h,
        data: &phase.data[off_bytes..off_bytes + phase.w * phase.h * 4],
    };
    let cx = bx - (px as f64 / phase.nx as f64) * visual_scale;
    let cy = by - (py as f64 / phase.ny as f64) * visual_scale;
    draw_ref_sprite(&mut canvas, &spr, cx, cy, visual_scale, 1.0);

    let badge_scale = plan.badge_scale(t_ms);
    if badge_scale > 0.002 {
        let alpha = 1.0;
        let spr = &a.badges[a.badge_index(plan.target)];
        let scale = (2.0 * g.badge_r as f64) / spr.w as f64 * badge_scale;
        draw_ref_sprite(&mut canvas, spr, g.cx as f64, g.cy as f64, scale, alpha);
    }

    let down = downsample(&canvas, 4);
    let mut out = vec![0u8; (size * size * 4) as usize];
    for (i, p) in down.pixels().iter().enumerate() {
        let c = p.demultiply();
        out[i * 4] = c.red();
        out[i * 4 + 1] = c.green();
        out[i * 4 + 2] = c.blue();
        out[i * 4 + 3] = c.alpha();
    }
    let _ = ball_diam;
    out
}

// ---- contact sheet ---------------------------------------------------------

pub fn write_contact_sheet(
    pocket: Pocket,
    layout: Layout,
    seed: u64,
    spin: crate::anim::SpinSpec,
    out: &Path,
) -> Result<(), AppError> {
    use crate::anim::{EndAt, SpinPlan, Timeline};
    use crate::assets::assets;
    use crate::render::Renderer;
    use crate::rng::Rng;

    let a = assets().map_err(AppError::runtime)?;
    let mut rng = Rng::new(seed);
    let spin_ms = spin.choose(&mut rng);
    let timeline = Timeline::new(spin_ms, 25).map_err(AppError::usage)?;
    let plan = SpinPlan::new(layout, pocket, timeline.settle_ms, seed, EndAt::Random);
    // The review sheet covers the final 1.5 s: the hover pop, the badge
    // pop-in and the held result, plus the same-run RGBA still.
    let mut picks = Vec::new();
    let mut n = 0usize;
    let start = timeline.settle_ms;
    let end = timeline.settle_ms + crate::anim::HOLD_MS;
    for (&t, &_delay) in timeline
        .frame_times_ms
        .iter()
        .zip(timeline.delays_cs.iter())
    {
        if t < start || t > end {
            continue;
        }
        if n % 3 == 0 {
            picks.push((t, plan.phase_at(t as f64).name(), false));
        }
        n += 1;
    }
    let last = timeline.settle_ms + crate::anim::HOLD_ANIM_MS;
    picks.push((last, "final", true));
    let w = a.geo.width;
    let h = a.geo.height;
    let label_h = 24u32;
    let cols = 5u32;
    let rows = ((picks.len() as u32 + cols - 1) / cols).max(1);
    let cell_w = w;
    let cell_h = h + label_h;
    let sheet_w = cols * cell_w;
    let sheet_h = rows * cell_h;
    let mut sheet = Pixmap::new(sheet_w, sheet_h).unwrap();
    sheet.fill(Color::from_rgba8(18, 20, 24, 255));
    let font =
        FontRef::try_from_slice(FONT).map_err(|e| AppError::runtime(format!("font load: {e}")))?;
    let renderer = Renderer::new(a, plan).with_frame_ms(timeline.frame_ms as f64);
    for (i, &(t, phase, is_still)) in picks.iter().enumerate() {
        let mut fp = Pixmap::new(w, h).unwrap();
        if is_still {
            let rgba = renderer.render_rgba_at(t as f64);
            for j in 0..(w * h) as usize {
                let a = rgba[j * 4 + 3] as u32;
                let r = (rgba[j * 4] as u32 * a / 255) as u8;
                let g = (rgba[j * 4 + 1] as u32 * a / 255) as u8;
                let b = (rgba[j * 4 + 2] as u32 * a / 255) as u8;
                fp.pixels_mut()[j] = PremultipliedColorU8::from_rgba(r, g, b, a as u8).unwrap();
            }
        } else {
            let frame = renderer.render_frame(t as f64);
            for (j, &idx) in frame.iter().enumerate() {
                let px = if idx == 255 {
                    [43u8, 45, 49]
                } else {
                    let o = idx as usize * 3;
                    [a.palette[o], a.palette[o + 1], a.palette[o + 2]]
                };
                fp.pixels_mut()[j] =
                    PremultipliedColorU8::from_rgba(px[0], px[1], px[2], 255).unwrap();
            }
        }
        let col = i as u32 % cols;
        let row = i as u32 / cols;
        let x = (col * cell_w) as i32;
        let y = (row * cell_h) as i32;
        sheet.draw_pixmap(
            x,
            y,
            fp.as_ref(),
            &tiny_skia::PixmapPaint::default(),
            Transform::identity(),
            None,
        );
        let label = if is_still {
            format!("t={}ms  FINAL STILL", t)
        } else {
            format!("t={}ms  {}", t, phase)
        };
        draw_text_centered(
            &mut sheet,
            &font,
            &label,
            x as f32 + w as f32 * 0.5,
            y as f32 + h as f32 + label_h as f32 * 0.5,
            14.0,
            (241, 234, 216),
            (0, 0, 0),
            1.2,
            0.0,
            1.0,
            0.0,
        );
    }

    if let Some(parent) = out.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| AppError::runtime(format!("create {parent:?}: {e}")))?;
        }
    }
    let data = straight_rgba(&sheet);
    let file =
        fs::File::create(out).map_err(|e| AppError::runtime(format!("create {out:?}: {e}")))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), sheet_w, sheet_h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|e| AppError::runtime(format!("png header: {e}")))?;
    writer
        .write_image_data(&data)
        .map_err(|e| AppError::runtime(format!("png data: {e}")))?;
    Ok(())
}
