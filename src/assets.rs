use std::sync::OnceLock;

pub const TRANSPARENT: u8 = 255;

#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    pub width: u32,
    pub height: u32,
    pub cx: f32,
    pub cy: f32,
    pub outer_r: f32,
    pub track_inner_r: f32,
    pub track_outer_r: f32,
    pub track_r: f32,
    pub pocket_outer_r: f32,
    pub pocket_number_inner_r: f32,
    pub pocket_inner_r: f32,
    pub number_r: f32,
    pub rest_r: f32,
    pub ball_r: f32,
    pub badge_r: f32,
    pub angle_steps: u32,
}

pub struct BallPhases {
    pub w: usize,
    pub h: usize,
    pub nx: usize,
    pub ny: usize,
    pub data: &'static [u8],
}

#[derive(Clone, Copy)]
pub struct Sprite {
    pub w: usize,
    pub h: usize,
    pub data: &'static [u8],
}

pub struct Assets {
    pub geo: Geometry,
    pub background: &'static [u8],
    pub wheel_european_hd4: &'static [u8],
    pub wheel_american_hd4: &'static [u8],
    pub pocket_mask_european: &'static [u8],
    pub pocket_mask_american: &'static [u8],
    pub palette: &'static [u8],
    pub lut: &'static [u8],
    pub trail_lut: Vec<u8>,
    pub wheel_pos: Vec<u32>,
    pub wheel_base: Vec<u32>,
    pub wheel_cov: Vec<u8>,
    pub wheel_lut: Vec<u8>,
    pub wheel_flat_european: &'static [u8],
    pub wheel_flat_american: &'static [u8],
    pub wheel_edge_european: &'static [u8],
    pub wheel_edge_american: &'static [u8],
    pub overlay: Vec<OverlayPx>,
    pub ball_phases: BallPhases,
    pub shadow: Sprite,
    pub sparkle: Sprite,
    pub badges: Vec<Sprite>,
}

#[derive(Clone, Copy, Debug)]
pub struct OverlayPx {
    pub pos: u32,
    pub rgba: u32,
}

static ASSETS: OnceLock<Assets> = OnceLock::new();

const META_BYTES: &[u8] = include_bytes!("../assets/meta.bin");
const BACKGROUND_BYTES: &[u8] = include_bytes!("../assets/background.bin");
const WHEEL_EU_HD4_BYTES: &[u8] = include_bytes!("../assets/wheel_eu_hd4.bin");
const WHEEL_US_HD4_BYTES: &[u8] = include_bytes!("../assets/wheel_us_hd4.bin");
const WHEEL_MAP_BYTES: &[u8] = include_bytes!("../assets/wheel_map.bin");
const OVERLAY_BYTES: &[u8] = include_bytes!("../assets/overlay.bin");
const PALETTE_BYTES: &[u8] = include_bytes!("../assets/palette.bin");
const LUT_BYTES: &[u8] = include_bytes!("../assets/lut.bin");
const SHADOW_BYTES: &[u8] = include_bytes!("../assets/ball_shadow.bin");
const BALL_PHASES_BYTES: &[u8] = include_bytes!("../assets/ball_phases.bin");
const MASK_EU_BYTES: &[u8] = include_bytes!("../assets/pocket_mask_european.bin");
const MASK_US_BYTES: &[u8] = include_bytes!("../assets/pocket_mask_american.bin");
const WHEEL_EDGE_EU_BYTES: &[u8] = include_bytes!("../assets/wheel_edge_eu.bin");
const WHEEL_EDGE_US_BYTES: &[u8] = include_bytes!("../assets/wheel_edge_us.bin");
const WHEEL_LUT_BYTES: &[u8] = include_bytes!("../assets/wheel_lut.bin");
const WHEEL_FLAT_EU_BYTES: &[u8] = include_bytes!("../assets/wheel_flat_eu.bin");
const WHEEL_FLAT_US_BYTES: &[u8] = include_bytes!("../assets/wheel_flat_us.bin");
const SPARKLE_BYTES: &[u8] = include_bytes!("../assets/sparkle.bin");

const BADGE_BYTES: [&[u8]; 38] = [
    include_bytes!("../assets/badge_0.bin"),
    include_bytes!("../assets/badge_1.bin"),
    include_bytes!("../assets/badge_2.bin"),
    include_bytes!("../assets/badge_3.bin"),
    include_bytes!("../assets/badge_4.bin"),
    include_bytes!("../assets/badge_5.bin"),
    include_bytes!("../assets/badge_6.bin"),
    include_bytes!("../assets/badge_7.bin"),
    include_bytes!("../assets/badge_8.bin"),
    include_bytes!("../assets/badge_9.bin"),
    include_bytes!("../assets/badge_10.bin"),
    include_bytes!("../assets/badge_11.bin"),
    include_bytes!("../assets/badge_12.bin"),
    include_bytes!("../assets/badge_13.bin"),
    include_bytes!("../assets/badge_14.bin"),
    include_bytes!("../assets/badge_15.bin"),
    include_bytes!("../assets/badge_16.bin"),
    include_bytes!("../assets/badge_17.bin"),
    include_bytes!("../assets/badge_18.bin"),
    include_bytes!("../assets/badge_19.bin"),
    include_bytes!("../assets/badge_20.bin"),
    include_bytes!("../assets/badge_21.bin"),
    include_bytes!("../assets/badge_22.bin"),
    include_bytes!("../assets/badge_23.bin"),
    include_bytes!("../assets/badge_24.bin"),
    include_bytes!("../assets/badge_25.bin"),
    include_bytes!("../assets/badge_26.bin"),
    include_bytes!("../assets/badge_27.bin"),
    include_bytes!("../assets/badge_28.bin"),
    include_bytes!("../assets/badge_29.bin"),
    include_bytes!("../assets/badge_30.bin"),
    include_bytes!("../assets/badge_31.bin"),
    include_bytes!("../assets/badge_32.bin"),
    include_bytes!("../assets/badge_33.bin"),
    include_bytes!("../assets/badge_34.bin"),
    include_bytes!("../assets/badge_35.bin"),
    include_bytes!("../assets/badge_36.bin"),
    include_bytes!("../assets/badge_00.bin"),
];

fn read_u16(b: &[u8], off: usize) -> Result<u16, String> {
    b.get(off..off + 2)
        .map(|s| u16::from_le_bytes([s[0], s[1]]))
        .ok_or_else(|| "truncated asset".to_string())
}

fn read_u32(b: &[u8], off: usize) -> Result<u32, String> {
    b.get(off..off + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| "truncated asset".to_string())
}

fn read_f32(b: &[u8], off: usize) -> Result<f32, String> {
    Ok(f32::from_bits(read_u32(b, off)?))
}

fn check_magic(b: &[u8], magic: &[u8; 4]) -> Result<(), String> {
    if b.len() < 4 || &b[..4] != magic {
        return Err("asset magic mismatch (re-run `roulette-gif bake`)".into());
    }
    Ok(())
}

fn parse_sprite(bytes: &'static [u8], name: &str) -> Result<Sprite, String> {
    check_magic(bytes, b"SP01")?;
    let w = read_u16(bytes, 4)? as usize;
    let h = read_u16(bytes, 6)? as usize;
    let data = bytes
        .get(8..)
        .ok_or_else(|| format!("truncated sprite {name}"))?;
    if data.len() != w * h * 4 {
        return Err(format!(
            "sprite {name} size mismatch: {} != {}",
            data.len(),
            w * h * 4
        ));
    }
    Ok(Sprite { w, h, data })
}

pub fn assets() -> Result<&'static Assets, String> {
    if let Some(a) = ASSETS.get() {
        return Ok(a);
    }
    let built = build_assets()?;
    let _ = ASSETS.set(built);
    Ok(ASSETS.get().unwrap())
}

fn nearest_palette_index(palette: &[u8], r: u8, g: u8, b: u8) -> u8 {
    // The trail LUT is a small, fixed alpha ramp; weighted RGB keeps its
    // measured 50% head opacity from brightening through the perceptual LUT.
    let mut best = 0usize;
    let mut best_d = i32::MAX;
    for i in 0..255 {
        let dr = r as i32 - palette[i * 3] as i32;
        let dg = g as i32 - palette[i * 3 + 1] as i32;
        let db = b as i32 - palette[i * 3 + 2] as i32;
        let d = dr * dr * 2 + dg * dg * 4 + db * db * 3;
        if d < best_d {
            best_d = d;
            best = i;
        }
    }
    best as u8
}

fn build_trail_lut(palette: &[u8]) -> Vec<u8> {
    const ALPHA: [f32; 5] = [0.5, 0.375, 0.25, 0.125, 0.0];
    let mut out = vec![255u8; 256 * 5];
    for i in 0..255 {
        let r = palette[i * 3];
        let g = palette[i * 3 + 1];
        let b = palette[i * 3 + 2];
        for (band, a) in ALPHA.iter().enumerate() {
            let rr = (r as f32 + (255.0 - r as f32) * a).round() as u8;
            let gg = (g as f32 + (255.0 - g as f32) * a).round() as u8;
            let bb = (b as f32 + (255.0 - b as f32) * a).round() as u8;
            out[i * 5 + band] = nearest_palette_index(palette, rr, gg, bb);
        }
    }
    out
}

fn build_assets() -> Result<Assets, String> {
    check_magic(META_BYTES, b"RGM1")?;
    let width = read_u16(META_BYTES, 4)? as u32;
    let height = read_u16(META_BYTES, 6)? as u32;
    let angle_steps = read_u16(META_BYTES, 8)? as u32;
    let radial_steps = read_u16(META_BYTES, 10)? as u32;
    if width == 0 || height == 0 || !angle_steps.is_power_of_two() || radial_steps == 0 {
        return Err("invalid meta.bin dimensions".into());
    }
    let f = |i: usize| read_f32(META_BYTES, 12 + i * 4);
    let geo = Geometry {
        width,
        height,
        cx: f(0)?,
        cy: f(1)?,
        outer_r: f(2)?,
        track_inner_r: f(3)?,
        track_outer_r: f(4)?,
        track_r: f(5)?,
        pocket_outer_r: f(6)?,
        pocket_number_inner_r: f(7)?,
        pocket_inner_r: f(8)?,
        number_r: f(9)?,
        rest_r: f(10)?,
        ball_r: f(11)?,
        badge_r: f(12)?,
        angle_steps,
    };
    if geo.outer_r < 190.0
        || geo.track_outer_r <= geo.track_inner_r
        || geo.pocket_outer_r <= geo.pocket_inner_r
        || geo.number_r <= geo.pocket_number_inner_r
    {
        return Err("invalid meta.bin geometry".into());
    }

    check_magic(BACKGROUND_BYTES, b"BG01")?;
    let bw = read_u16(BACKGROUND_BYTES, 4)? as u32;
    let bh = read_u16(BACKGROUND_BYTES, 6)? as u32;
    if bw != width || bh != height {
        return Err("background dimensions do not match meta.bin".into());
    }
    let background = BACKGROUND_BYTES.get(8..).ok_or("truncated background")?;
    if background.len() != (width * height) as usize {
        return Err("background size mismatch".into());
    }

    let parse_hd4 = |bytes: &'static [u8], name: &str| -> Result<&'static [u8], String> {
        check_magic(bytes, b"WH02")?;
        let w = read_u16(bytes, 4)? as u32;
        let h = read_u16(bytes, 6)? as u32;
        if w != width * 4 || h != height * 4 {
            return Err(format!("{name} HD4 dimensions do not match meta.bin"));
        }
        let data = bytes.get(8..).ok_or_else(|| format!("truncated {name}"))?;
        if data.len() != (w * h * 3) as usize {
            return Err(format!("{name} HD4 texture size mismatch"));
        }
        Ok(data)
    };
    let wheel_european_hd4 = parse_hd4(WHEEL_EU_HD4_BYTES, "european HD4")?;
    let wheel_american_hd4 = parse_hd4(WHEEL_US_HD4_BYTES, "american HD4")?;

    let parse_mask = |bytes: &'static [u8], name: &str| -> Result<&'static [u8], String> {
        check_magic(bytes, b"PM01")?;
        let wr = read_u16(bytes, 4)? as u32;
        let wa = read_u16(bytes, 6)? as u32;
        if wr != radial_steps || wa != angle_steps {
            return Err(format!("{name} mask dimensions do not match meta.bin"));
        }
        let bits = bytes.get(8..).ok_or_else(|| format!("truncated {name}"))?;
        if bits.len() != ((wr * wa + 7) / 8) as usize {
            return Err(format!("{name} mask size mismatch"));
        }
        Ok(bits)
    };
    let pocket_mask_european = parse_mask(MASK_EU_BYTES, "european pocket")?;
    let pocket_mask_american = parse_mask(MASK_US_BYTES, "american pocket")?;

    check_magic(WHEEL_MAP_BYTES, b"WM01")?;
    let count = read_u32(WHEEL_MAP_BYTES, 4)? as usize;
    let expected = 8usize + count * 12;
    if WHEEL_MAP_BYTES.len() != expected {
        return Err("wheel map size mismatch".into());
    }
    let mut wheel_pos = Vec::with_capacity(count);
    let mut wheel_base = Vec::with_capacity(count);
    let mut wheel_cov = Vec::with_capacity(count);
    for chunk in WHEEL_MAP_BYTES[8..].chunks_exact(12) {
        wheel_pos.push(u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
        wheel_base.push(u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]));
        wheel_cov.push(chunk[8]);
    }

    check_magic(OVERLAY_BYTES, b"OV01")?;
    let ocount = read_u32(OVERLAY_BYTES, 4)? as usize;
    let oex = 8usize + ocount * 8;
    if OVERLAY_BYTES.len() != oex {
        return Err("overlay size mismatch".into());
    }
    let mut overlay = Vec::with_capacity(ocount);
    for chunk in OVERLAY_BYTES[8..].chunks_exact(8) {
        overlay.push(OverlayPx {
            pos: u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]),
            rgba: u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]),
        });
    }

    let parse_edge = |bytes: &'static [u8], name: &str| -> Result<&'static [u8], String> {
        check_magic(bytes, b"WE01")?;
        let wr = read_u16(bytes, 4)? as u32;
        let wa = read_u16(bytes, 6)? as u32;
        if wr != radial_steps || wa != angle_steps {
            return Err(format!("{name} edge mask dimensions do not match meta.bin"));
        }
        let bits = bytes.get(8..).ok_or_else(|| format!("truncated {name}"))?;
        if bits.len() != ((wr * wa + 7) / 8) as usize {
            return Err(format!("{name} edge mask size mismatch"));
        }
        Ok(bits)
    };
    if WHEEL_LUT_BYTES.len() != 262144 {
        return Err("wheel_lut.bin must be 262144 bytes".into());
    }
    let wheel_lut = WHEEL_LUT_BYTES.to_vec();
    let wheel_edge_european = parse_edge(WHEEL_EDGE_EU_BYTES, "european edge")?;
    let wheel_edge_american = parse_edge(WHEEL_EDGE_US_BYTES, "american edge")?;
    let parse_flat = |bytes: &'static [u8], name: &str| -> Result<&'static [u8], String> {
        check_magic(bytes, b"WF01")?;
        let wr = read_u16(bytes, 4)? as u32;
        let wa = read_u16(bytes, 6)? as u32;
        if wr != radial_steps || wa != angle_steps {
            return Err(format!("{name} flat map dimensions do not match meta.bin"));
        }
        let data = bytes.get(8..).ok_or_else(|| format!("truncated {name}"))?;
        if data.len() != (wr * wa) as usize {
            return Err(format!("{name} flat map size mismatch"));
        }
        Ok(data)
    };
    let wheel_flat_european = parse_flat(WHEEL_FLAT_EU_BYTES, "european flat")?;
    let wheel_flat_american = parse_flat(WHEEL_FLAT_US_BYTES, "american flat")?;

    if PALETTE_BYTES.len() != 256 * 3 {
        return Err("palette.bin must be 256*3 bytes".into());
    }
    if LUT_BYTES.len() != 262144 {
        return Err("lut.bin must be 262144 bytes".into());
    }
    check_magic(BALL_PHASES_BYTES, b"BP01")?;
    let bw = read_u16(BALL_PHASES_BYTES, 4)? as usize;
    let bh = read_u16(BALL_PHASES_BYTES, 6)? as usize;
    let nx = read_u16(BALL_PHASES_BYTES, 8)? as usize;
    let ny = read_u16(BALL_PHASES_BYTES, 10)? as usize;
    let data = BALL_PHASES_BYTES.get(12..).ok_or("truncated ball phases")?;
    if bw == 0 || bh == 0 || nx == 0 || ny == 0 || data.len() != nx * ny * bw * bh * 4 {
        return Err("ball_phases.bin size mismatch".into());
    }
    let ball_phases = BallPhases {
        w: bw,
        h: bh,
        nx,
        ny,
        data,
    };

    let shadow = parse_sprite(SHADOW_BYTES, "ball_shadow")?;
    let sparkle = parse_sprite(SPARKLE_BYTES, "sparkle")?;
    let mut badges = Vec::with_capacity(38);
    for i in 0..38 {
        badges.push(parse_sprite(BADGE_BYTES[i], "badge")?);
    }

    Ok(Assets {
        geo,
        background,
        wheel_european_hd4,
        wheel_american_hd4,
        pocket_mask_european,
        pocket_mask_american,
        palette: PALETTE_BYTES,
        lut: LUT_BYTES,
        trail_lut: build_trail_lut(PALETTE_BYTES),
        wheel_pos,
        wheel_base,
        wheel_cov,
        wheel_lut,
        wheel_flat_european,
        wheel_flat_american,
        wheel_edge_european,
        wheel_edge_american,
        overlay,
        ball_phases,
        shadow,
        sparkle,
        badges,
    })
}

impl Assets {
    #[inline]
    pub fn badge_index(&self, pocket: crate::wheel::Pocket) -> usize {
        match pocket {
            crate::wheel::Pocket::Num(n) => n as usize,
            crate::wheel::Pocket::DoubleZero => 37,
        }
    }
}
