// Shared by the Windows resource compiler, tray and application window.
pub const ICON_SIZE: usize = 32;
pub const PULSE_LIME: [u8; 3] = [202, 255, 54];
pub const PULSE_ORANGE: [u8; 3] = [255, 89, 14];

pub fn icon_rgba() -> Vec<u8> {
    icon_rgba_sized(ICON_SIZE)
}

/// Draw at the destination resolution so the small tray glyph stays legible.
pub fn icon_rgba_sized(size: usize) -> Vec<u8> {
    let mut rgba = Vec::with_capacity(size * size * 4);
    let scale = size as f32;
    let coverage = |distance: f32| (0.5 - distance * scale).clamp(0.0, 1.0);
    let blend = |a: [u8; 3], b: [u8; 3], amount: f32| -> [u8; 3] {
        std::array::from_fn(|i| (a[i] as f32 * (1.0 - amount) + b[i] as f32 * amount).round() as u8)
    };
    let radius = if size <= 24 { 0.057 } else { 0.052 };
    let bars = [
        (0.20, 0.12),
        (0.35, 0.225),
        (0.50, 0.33),
        (0.65, 0.19),
        (0.80, 0.095),
    ];
    for y in 0..size {
        for x in 0..size {
            let u = (x as f32 + 0.5) / scale;
            let v = (y as f32 + 0.5) / scale;
            let dx = (u - 0.5).abs() - 0.24;
            let dy = (v - 0.5).abs() - 0.24;
            let edge = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - 0.24;
            let bg = blend([37, 39, 43], [9, 10, 12], 0.35 * u + 0.65 * v);
            let mut color = blend(bg, [74, 76, 80], coverage(-edge - 0.012));
            for (cx, height) in bars {
                let cap = ((v - 0.51).abs() - height + radius).max(0.0);
                color = blend(color, PULSE_LIME, coverage((u - cx).hypot(cap) - radius));
            }
            color = blend(
                color,
                PULSE_ORANGE,
                coverage((u - 0.80).hypot(v - 0.295) - radius),
            );
            rgba.extend_from_slice(&color);
            rgba.push((coverage(edge) * 255.0).round() as u8);
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn badge_keeps_transparent_corners_and_two_accents() {
        for size in [16, 20, 24, 32, 48, 64, 128, 256] {
            let pixels = icon_rgba_sized(size);
            assert_eq!(pixels.len(), size * size * 4);
            assert_eq!(pixels[3], 0);
            assert!(pixels.chunks_exact(4).any(|p| p[1] > 200 && p[3] == 255));
            assert!(pixels
                .chunks_exact(4)
                .any(|p| p[0] > 180 && p[1] < 110 && p[3] == 255));
        }
    }
}
