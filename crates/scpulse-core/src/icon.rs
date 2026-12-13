// Single source of truth for the SCPulse badge (deep-purple-to-violet gradient squircle with
// glowing lavender/white 5-bar pulse waveform). Pure `std` so `scpulse-app/build.rs` can `include!`
// it to generate multi-resolution `.ico` resources for `SCPulse.exe`.

pub const ICON_SIZE: usize = 32;

/// Returns `ICON_SIZE * ICON_SIZE * 4` RGBA bytes, top-down rows.
pub fn icon_rgba() -> Vec<u8> {
    icon_rgba_sized(ICON_SIZE)
}

/// Renders an anti-aliased SCPulse squircle badge at any square resolution (`size x size`).
pub fn icon_rgba_sized(size: usize) -> Vec<u8> {
    let mut rgba = vec![0u8; size * size * 4];
    let s = size as f32;
    let half = s * 0.5;
    let pad = s * 0.04;
    let box_half = half - pad;
    let corner_r = s * 0.26;

    // 5 symmetric equalizer/pulse bars matching the SCPulse sidebar brand logo:
    // (normalized center_x, normalized half_height)
    let bars: [(f32, f32); 5] = [
        (0.24, 0.14),
        (0.37, 0.25),
        (0.50, 0.34),
        (0.63, 0.23),
        (0.76, 0.13),
    ];
    let bar_half_w = 0.044_f32;

    for y in 0..size {
        for x in 0..size {
            let px_x = x as f32 + 0.5;
            let px_y = y as f32 + 0.5;

            // Signed distance to rounded-rect squircle
            let dx = (px_x - half).abs() - (box_half - corner_r);
            let dy = (px_y - half).abs() - (box_half - corner_r);
            let dist = (dx.max(0.0).hypot(dy.max(0.0))) + dx.max(dy).min(0.0) - corner_r;

            let coverage = (0.7 - dist).clamp(0.0, 1.0);
            if coverage <= 0.001 {
                continue;
            }

            let nx = px_x / s;
            let ny = px_y / s;

            // Diagonal deep-violet to glowing-purple gradient (#1C1036 -> #6E3CE6 -> #B589FF)
            let t = ((nx * 0.55 + (1.0 - ny) * 0.45)).clamp(0.0, 1.0);
            let mut r = 28.0 + t * (132.0 - 28.0);
            let mut g = 16.0 + t * (74.0 - 16.0);
            let mut b = 56.0 + t * (238.0 - 56.0);

            // Soft radial inner glow behind the pulse bars
            let glow_d = ((nx - 0.5).hypot(ny - 0.5) * 2.1).clamp(0.0, 1.0);
            let glow = (1.0 - glow_d).powf(2.0) * 0.38;
            r += glow * 90.0;
            g += glow * 62.0;
            b += glow * 120.0;

            // Crisp 1px lavender rim highlight
            if dist > -1.35 && dist < 0.15 {
                let rim = (1.0 - (dist + 0.6).abs() / 0.85).clamp(0.0, 1.0) * 0.45;
                r = r * (1.0 - rim) + 210.0 * rim;
                g = g * (1.0 - rim) + 178.0 * rim;
                b = b * (1.0 - rim) + 255.0 * rim;
            }

            // Anti-aliased capsule pulse bars (white center, lavender outer bars)
            let mut bar_cov = 0.0_f32;
            let mut is_center_bar = false;
            for (bi, &(bx, bh)) in bars.iter().enumerate() {
                let bdx = (nx - bx).abs();
                let bdy = (ny - 0.5).abs();
                let cap_y = (bdy - (bh - bar_half_w).max(0.0)).max(0.0);
                let bdist = bdx.hypot(cap_y) - bar_half_w;
                let cov = (0.5 - bdist * s * 0.9).clamp(0.0, 1.0);
                if cov > bar_cov {
                    bar_cov = cov;
                    is_center_bar = bi == 1 || bi == 2 || bi == 3;
                }
            }

            if bar_cov > 0.0 {
                let (br, bg, bb) = if is_center_bar {
                    (255.0, 252.0, 255.0)
                } else {
                    (218.0, 194.0, 255.0)
                };
                r = r * (1.0 - bar_cov) + br * bar_cov;
                g = g * (1.0 - bar_cov) + bg * bar_cov;
                b = b * (1.0 - bar_cov) + bb * bar_cov;
            }

            let idx = (y * size + x) * 4;
            rgba[idx] = r.clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = g.clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = b.clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = (coverage * 255.0).round() as u8;
        }
    }
    rgba
}
