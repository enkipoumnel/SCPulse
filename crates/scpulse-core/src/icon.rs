// Single source of truth for the 32x32 SCPulse badge (SoundCloud-orange disc with three white
// pulse bars). Pure `std` so `scpulse-app/build.rs` can `include!` it for the `.exe` icon.

pub const ICON_SIZE: usize = 32;

/// Returns `ICON_SIZE * ICON_SIZE * 4` RGBA bytes, top-down rows.
pub fn icon_rgba() -> Vec<u8> {
    let mut rgba = vec![0u8; ICON_SIZE * ICON_SIZE * 4];
    let (cx, cy, radius) = (15.5f32, 15.5f32, 14.5f32);
    for y in 0..ICON_SIZE {
        for x in 0..ICON_SIZE {
            let (dx, dy) = (x as f32 - cx, y as f32 - cy);
            if (dx * dx + dy * dy).sqrt() > radius {
                continue;
            }
            let bar = ((9..=11).contains(&x) && (13..=22).contains(&y))
                || ((14..=17).contains(&x) && (8..=22).contains(&y))
                || ((20..=22).contains(&x) && (12..=22).contains(&y));
            let px: [u8; 4] = if bar {
                [255, 255, 255, 255]
            } else {
                [0xFF, 0x55, 0x00, 255] // SoundCloud Orange #FF5500
            };
            let idx = (y * ICON_SIZE + x) * 4;
            rgba[idx..idx + 4].copy_from_slice(&px);
        }
    }
    rgba
}
