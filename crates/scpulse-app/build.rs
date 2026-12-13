use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// Generates a crisp 32x32 SoundCloud-Orange SCPulse `.ico` and embeds it as the Windows `.exe` icon
/// via `llvm-windres` (zero external image files or extra build crates needed).
fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let ico_path = out_dir.join("scpulse.ico");
    let rc_path = out_dir.join("scpulse.rc");
    let obj_path = out_dir.join("scpulse_icon.o");

    let ico_bytes = generate_32x32_ico();
    if fs::write(&ico_path, ico_bytes).is_err() {
        return;
    }

    let rc_content = "1 ICON \"scpulse.ico\"\n";
    if fs::write(&rc_path, rc_content).is_err() {
        return;
    }

    // Try llvm-windres (LLVM-MinGW) or windres
    for tool in ["llvm-windres", "x86_64-w64-mingw32-windres", "windres"] {
        if let Ok(status) = Command::new(tool)
            .current_dir(&out_dir)
            .args([
                "scpulse.rc",
                "-O",
                "coff",
                "-o",
                "scpulse_icon.o",
            ])
            .status()
        {
            if status.success() && obj_path.exists() {
                println!("cargo:rustc-link-arg={}", obj_path.display());
                return;
            }
        }
    }
}

fn generate_32x32_ico() -> Vec<u8> {
    const W: usize = 32;
    const H: usize = 32;
    let dib_header_size: u32 = 40;
    let xor_size: u32 = (W * H * 4) as u32;
    let and_size: u32 = ((W / 8) * H) as u32; // 32px wide -> 4 bytes per row (already 4-byte aligned)
    let image_bytes_size: u32 = dib_header_size + xor_size + and_size;

    let mut out = Vec::with_capacity((22 + image_bytes_size) as usize);

    // ICONDIR (6 bytes)
    out.extend_from_slice(&0u16.to_le_bytes()); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // type = 1 (ICO)
    out.extend_from_slice(&1u16.to_le_bytes()); // count = 1

    // ICONDIRENTRY (16 bytes)
    out.push(W as u8);
    out.push(H as u8);
    out.push(0); // color count
    out.push(0); // reserved
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bit count
    out.extend_from_slice(&image_bytes_size.to_le_bytes());
    out.extend_from_slice(&22u32.to_le_bytes()); // offset to DIB

    // BITMAPINFOHEADER (40 bytes)
    out.extend_from_slice(&dib_header_size.to_le_bytes());
    out.extend_from_slice(&(W as i32).to_le_bytes());
    out.extend_from_slice(&((H * 2) as i32).to_le_bytes()); // ICO DIB height = 2 * H (XOR + AND)
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // bpp
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&(xor_size + and_size).to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes()); // xppm
    out.extend_from_slice(&0i32.to_le_bytes()); // yppm
    out.extend_from_slice(&0u32.to_le_bytes()); // clr used
    out.extend_from_slice(&0u32.to_le_bytes()); // clr important

    // XOR bitmap: bottom-up BGRA pixels
    let cx = 15.5f32;
    let cy = 15.5f32;
    let radius = 14.5f32;

    for y in (0..H).rev() {
        for x in 0..W {
            let dx = (x as f32) - cx;
            let dy = (y as f32) - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= radius {
                let in_bar_1 = (9..=11).contains(&x) && (13..=22).contains(&y);
                let in_bar_2 = (14..=17).contains(&x) && (8..=22).contains(&y);
                let in_bar_3 = (20..=22).contains(&x) && (12..=22).contains(&y);
                if in_bar_1 || in_bar_2 || in_bar_3 {
                    out.extend_from_slice(&[255, 255, 255, 255]); // White BGRA
                } else {
                    out.extend_from_slice(&[0, 85, 255, 255]); // SoundCloud Orange #FF5500 in BGRA
                }
            } else {
                out.extend_from_slice(&[0, 0, 0, 0]);
            }
        }
    }

    // AND mask (all 0s since 32-bit alpha channel controls transparency)
    out.resize(out.len() + and_size as usize, 0);
    out
}
