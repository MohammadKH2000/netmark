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

fn inside_rounded_rect(x: f32, y: f32, rx: f32, ry: f32, rw: f32, rh: f32, rad: f32) -> f32 {
    // Signed distance-like coverage (0.0 outside, 1.0 inside, smooth 1px AA edge)
    let cx = rx + rw * 0.5;
    let cy = ry + rh * 0.5;
    let qx = (x - cx).abs() - (rw * 0.5 - rad);
    let qy = (y - cy).abs() - (rh * 0.5 - rad);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    let outside = (ox * ox + oy * oy).sqrt();
    let inside = qx.max(qy).min(0.0);
    let dist = outside + inside - rad;
    (0.5 - dist).clamp(0.0, 1.0)
}

/// Generate a crisp 32x32 RGBA rounded signal-badge icon (cached per color/bars).
pub fn make_signal_icon(color_hex: &str, active_bars: u8) -> Image<'static> {
    const SIZE: u32 = 32;
    let key = (color_hex.to_string(), active_bars);
    let rgba = {
        let mut cache = ICON_CACHE.lock().unwrap();
        let map = cache.get_or_insert_with(HashMap::new);
        if let Some(bytes) = map.get(&key) {
            bytes.clone()
        } else {
            let (br, bg, bb) = parse_hex(color_hex);
            let mut buf = vec![0u8; (SIZE * SIZE * 4) as usize];
            let bars: [(f32, f32, f32, f32); 3] = [
                (7.0, 19.0, 4.0, 7.0),
                (14.0, 13.5, 4.0, 12.5),
                (21.0, 8.0, 4.0, 18.0),
            ];
            for y in 0..SIZE {
                for x in 0..SIZE {
                    let fx = x as f32 + 0.5;
                    let fy = y as f32 + 0.5;
                    let bg_cov = inside_rounded_rect(fx, fy, 2.0, 2.0, 28.0, 28.0, 7.0);
                    let mut r = br as f32;
                    let mut g = bg as f32;
                    let mut b = bb as f32;
                    let mut a = bg_cov;

                    for (idx, &(bx, by, bw, bh)) in bars.iter().enumerate() {
                        let cov = inside_rounded_rect(fx, fy, bx, by, bw, bh, 1.1);
                        if cov > 0.0 {
                            let bar_alpha = if (idx as u8) < active_bars { 1.0 } else { 0.34 };
                            let eff = cov * bar_alpha;
                            r = r * (1.0 - eff) + 255.0 * eff;
                            g = g * (1.0 - eff) + 255.0 * eff;
                            b = b * (1.0 - eff) + 255.0 * eff;
                            a = a.max(eff);
                        }
                    }

                    let o = ((y * SIZE + x) * 4) as usize;
                    buf[o] = r.round().clamp(0.0, 255.0) as u8;
                    buf[o + 1] = g.round().clamp(0.0, 255.0) as u8;
                    buf[o + 2] = b.round().clamp(0.0, 255.0) as u8;
                    buf[o + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
                }
            }
            map.insert(key, buf.clone());
            buf
        }
    };
    Image::new_owned(rgba, SIZE, SIZE)
}
