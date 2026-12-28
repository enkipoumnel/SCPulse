use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// Generates a multi-resolution SCPulse `.ico`
/// and embeds it as the Windows `.exe` icon via `llvm-windres`.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../scpulse-core/src/icon.rs");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR not set"));
    let ico_path = out_dir.join("scpulse.ico");
    let rc_path = out_dir.join("scpulse.rc");
    let obj_path = out_dir.join("scpulse_icon.o");

    let ico_bytes = generate_multi_res_ico(&[256, 128, 64, 48, 40, 32, 24, 20, 16]);
    if fs::write(&ico_path, ico_bytes).is_err() {
        return;
    }

    let rc_content = "1 ICON \"scpulse.ico\"\n";
    if fs::write(&rc_path, rc_content).is_err() {
        return;
    }

    for tool in ["llvm-windres", "x86_64-w64-mingw32-windres", "windres"] {
        if let Ok(status) = Command::new(tool)
            .current_dir(&out_dir)
            .args(["scpulse.rc", "-O", "coff", "-o", "scpulse_icon.o"])
            .status()
        {
            if status.success() && obj_path.exists() {
                println!("cargo:rustc-link-arg={}", obj_path.display());
                return;
            }
        }
    }
}

include!("../scpulse-core/src/icon.rs");

fn encode_ico_dib(size: usize) -> Vec<u8> {
    let dib_header_size: u32 = 40;
    let xor_size: u32 = (size * size * 4) as u32;
    let and_row_bytes = size.div_ceil(32) * 4;
    let and_size: u32 = (and_row_bytes * size) as u32;
    let mut out = Vec::with_capacity((dib_header_size + xor_size + and_size) as usize);

    out.extend_from_slice(&dib_header_size.to_le_bytes());
    out.extend_from_slice(&(size as i32).to_le_bytes());
    out.extend_from_slice(&((size * 2) as i32).to_le_bytes()); // XOR + AND height
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&32u16.to_le_bytes()); // 32bpp BGRA
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&(xor_size + and_size).to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    let rgba = icon_rgba_sized(size);
    for y in (0..size).rev() {
        for x in 0..size {
            let i = (y * size + x) * 4;
            out.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
        }
    }

    let start = out.len();
    out.resize(start + and_size as usize, 0);
    for y in 0..size {
        for x in 0..size {
            if rgba[((size - 1 - y) * size + x) * 4 + 3] == 0 {
                out[start + y * and_row_bytes + x / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    out
}

fn generate_multi_res_ico(sizes: &[usize]) -> Vec<u8> {
    let images: Vec<(usize, Vec<u8>)> = sizes.iter().map(|&s| (s, encode_ico_dib(s))).collect();
    let header_len = 6 + images.len() * 16;
    let total_len: usize = header_len + images.iter().map(|(_, d)| d.len()).sum::<usize>();
    let mut out = Vec::with_capacity(total_len);

    // ICONDIR (6 bytes)
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&(images.len() as u16).to_le_bytes());

    // ICONDIRENTRY list (16 bytes each)
    let mut offset = header_len as u32;
    for (size, data) in &images {
        let dim = if *size >= 256 { 0u8 } else { *size as u8 };
        out.push(dim);
        out.push(dim);
        out.push(0);
        out.push(0);
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&32u16.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&offset.to_le_bytes());
        offset += data.len() as u32;
    }

    for (_, data) in images {
        out.extend_from_slice(&data);
    }
    out
}
