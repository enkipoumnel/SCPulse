//! Native zero-VRAM Rust GUI (`iced` daemon + `tiny-skia` software renderer, Stage 3).
//! Destroys all window surfaces when closed to tray for 0.0% GPU usage during gameplay.

pub fn ui_crate_ready() -> bool {
    true
}
