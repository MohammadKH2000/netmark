use std::collections::HashMap;
use std::sync::Mutex;
use tauri::image::Image;

type IconCacheMap = HashMap<(String, u8), Vec<u8>>;

static ICON_CACHE: Mutex<Option<IconCacheMap>> = Mutex::new(None);

fn parse_hex(hex: &str) -> (u8, u8, u8) {
    let h = hex.trim_start_matches('#');
    if h.len() == 6 {
        let r = u8::from_str_radix(&h[0..2], 16).unwrap_or(0x1f);
        let g = u8::from_str_radix(&h[2..4], 16).unwrap_or(0x6f);
        let b = u8::from_str_radix(&h[4..6], 16).unwrap_or(0xeb);
        (r, g, b)
    } else {
        (0x1f, 0x6f, 0xeb)
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn sd_rounded_rect(x: f32, y: f32, rx: f32, ry: f32, rw: f32, rh: f32, rad: f32) -> f32 {
    let cx = rx + rw * 0.5;
    let cy = ry + rh * 0.5;
    let qx = (x - cx).abs() - (rw * 0.5 - rad);
    let qy = (y - cy).abs() - (rh * 0.5 - rad);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - rad
}

fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay)).clamp(0.0, 1.0);
    ((pax - bax * h).powi(2) + (pay - bay * h).powi(2)).sqrt()
}

fn derive_palette(color_hex: &str) -> ([f32; 3], [f32; 3], [f32; 3]) {
    // Tuned palettes matching the SVG/ICO brand mark and status tints.
    match color_hex.to_ascii_lowercase().as_str() {
        "#1f6feb" | "#358aff" | "#2f81f7" => (
            [53.0, 138.0, 255.0],
            [15.0, 76.0, 186.0],
            [145.0, 224.0, 255.0],
        ),
        "#2ea043" | "#3fb950" => (
            [56.0, 198.0, 92.0],
            [28.0, 128.0, 56.0],
            [202.0, 255.0, 214.0],
        ),
        "#d29922" => (
            [232.0, 174.0, 52.0],
            [176.0, 114.0, 14.0],
            [255.0, 241.0, 186.0],
        ),
        "#f85149" => (
            [250.0, 96.0, 88.0],
            [186.0, 38.0, 36.0],
            [255.0, 210.0, 208.0],
        ),
        _ => {
            let (r, g, b) = parse_hex(color_hex);
            let top = [
                (r as f32 * 1.18).min(255.0),
                (g as f32 * 1.18).min(255.0),
                (b as f32 * 1.18).min(255.0),
            ];
            let bot = [r as f32 * 0.72, g as f32 * 0.72, b as f32 * 0.72];
            let acc = [
                lerp(r as f32, 255.0, 0.72),
                lerp(g as f32, 255.0, 0.72),
                lerp(b as f32, 255.0, 0.72),
            ];
            (top, bot, acc)
        }
    }
}

/// Generate a crisp 32x32 RGBA NetMark brand icon (matching `NetMarkLogo.tsx` & `icon.ico`).
/// `strength` (0..=3) subtly modulates the endpoint node brightness for live signal feedback.
pub fn make_signal_icon(color_hex: &str, strength: u8) -> Image<'static> {
    const SIZE: u32 = 32;
    const SS: usize = 3;
    const POLY: [(f32, f32); 4] = [(7.6, 21.6), (12.7, 10.6), (18.2, 20.6), (23.8, 10.4)];
    const STROKE_R: f32 = 1.65;
    const END_X: f32 = 23.8;
    const END_Y: f32 = 10.4;
    const END_OUTER_R: f32 = 2.55;
    const END_INNER_R: f32 = 1.05;

    let key = (color_hex.to_string(), strength.min(3));
    let rgba = {
        let mut cache = ICON_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let map = cache.get_or_insert_with(HashMap::new);
        if let Some(bytes) = map.get(&key) {
            bytes.clone()
        } else {
            let (top, bot, accent) = derive_palette(color_hex);
            let mark_alpha = match key.1 {
                0 => 0.62,
                1 => 0.80,
                _ => 1.0,
            };
            let aa_w = 0.55f32;
            let cov = |sd: f32| (0.5 - sd / aa_w).clamp(0.0, 1.0);
            let mut buf = vec![0u8; (SIZE * SIZE * 4) as usize];
            let inv_ss = 1.0 / SS as f32;

            for y in 0..SIZE {
                for x in 0..SIZE {
                    let (mut ar, mut ag, mut ab, mut aa) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
                    for sy in 0..SS {
                        for sx in 0..SS {
                            let fx = x as f32 + (sx as f32 + 0.5) * inv_ss;
                            let fy = y as f32 + (sy as f32 + 0.5) * inv_ss;
                            let bg_cov = cov(sd_rounded_rect(fx, fy, 1.5, 1.5, 29.0, 29.0, 7.5));
                            if bg_cov <= 0.0 {
                                continue;
                            }
                            let t = (((fx - 2.0) * 0.45 + (fy - 2.0) * 0.65) / 29.0).clamp(0.0, 1.0);
                            let mut r = lerp(top[0], bot[0], t);
                            let mut g = lerp(top[1], bot[1], t);
                            let mut b = lerp(top[2], bot[2], t);

                            let rim = cov(sd_rounded_rect(fx, fy, 2.2, 2.2, 27.6, 27.6, 6.9))
                                - cov(sd_rounded_rect(fx, fy, 2.8, 2.8, 26.4, 26.4, 6.4));
                            if rim > 0.0 {
                                let hl = (1.0 - (fy - 1.5) / 14.0).clamp(0.0, 1.0) * rim * 0.24;
                                r = lerp(r, 255.0, hl);
                                g = lerp(g, 255.0, hl);
                                b = lerp(b, 255.0, hl);
                            }

                            let d_end = ((fx - END_X).powi(2) + (fy - END_Y).powi(2)).sqrt();
                            let halo = (1.0 - d_end / 6.2).clamp(0.0, 1.0);
                            let h_alpha = halo * halo * 0.28 * mark_alpha;
                            r = lerp(r, accent[0], h_alpha);
                            g = lerp(g, accent[1], h_alpha);
                            b = lerp(b, accent[2], h_alpha);

                            let base_cov = cov(sd_segment(fx, fy, 7.0, 21.6, 25.0, 21.6) - 0.48) * 0.22;
                            if base_cov > 0.0 {
                                r = lerp(r, 255.0, base_cov);
                                g = lerp(g, 255.0, base_cov);
                                b = lerp(b, 255.0, base_cov);
                            }

                            let mut d_poly = f32::MAX;
                            let mut d_sh = f32::MAX;
                            for w in POLY.windows(2) {
                                d_poly = d_poly.min(sd_segment(fx, fy, w[0].0, w[0].1, w[1].0, w[1].1));
                                d_sh = d_sh.min(sd_segment(fx, fy - 0.55, w[0].0, w[0].1, w[1].0, w[1].1));
                            }
                            let sh_cov = (1.0 - (d_sh - STROKE_R) / 1.4).clamp(0.0, 1.0) * 0.2;
                            if sh_cov > 0.0 {
                                r = lerp(r, 8.0, sh_cov);
                                g = lerp(g, 22.0, sh_cov);
                                b = lerp(b, 58.0, sh_cov);
                            }

                            let line_cov = cov(d_poly - STROKE_R) * mark_alpha;
                            if line_cov > 0.0 {
                                r = lerp(r, 255.0, line_cov);
                                g = lerp(g, 255.0, line_cov);
                                b = lerp(b, 255.0, line_cov);
                            }

                            let end_outer = cov(d_end - END_OUTER_R) * mark_alpha;
                            if end_outer > 0.0 {
                                r = lerp(r, accent[0], end_outer);
                                g = lerp(g, accent[1], end_outer);
                                b = lerp(b, accent[2], end_outer);
                            }
                            let end_inner = cov(d_end - END_INNER_R);
                            if end_inner > 0.0 {
                                r = lerp(r, bot[0], end_inner);
                                g = lerp(g, bot[1], end_inner);
                                b = lerp(b, bot[2], end_inner);
                            }

                            ar += r * bg_cov;
                            ag += g * bg_cov;
                            ab += b * bg_cov;
                            aa += bg_cov;
                        }
                    }

                    if aa > 0.0001 {
                        let o = ((y * SIZE + x) * 4) as usize;
                        buf[o] = (ar / aa).round().clamp(0.0, 255.0) as u8;
                        buf[o + 1] = (ag / aa).round().clamp(0.0, 255.0) as u8;
                        buf[o + 2] = (ab / aa).round().clamp(0.0, 255.0) as u8;
                        buf[o + 3] = ((aa / (SS * SS) as f32) * 255.0).round().clamp(0.0, 255.0) as u8;
                    }
                }
            }
            map.insert(key, buf.clone());
            buf
        }
    };
    Image::new_owned(rgba, SIZE, SIZE)
}
