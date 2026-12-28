use super::*;
/// Minimalist Apple-Music-style living ambient motion over the blurred cover in Fullscreen view.
/// Zero distracting particles or rings — just a smooth, gently shifting dual-tone gradient wash.
pub fn ambient_fullscreen_bg<'a, Message: 'a>(
    time: f64,
    bass_energy: f32,
    is_playing: bool,
    accent: Option<Color>,
    has_blurred_bg: bool,
) -> Element<'a, Message> {
    Element::new(AmbientFullscreenBg {
        time,
        bass_energy: bass_energy.clamp(0.0, 1.0),
        is_playing,
        accent,
        has_blurred_bg,
    })
}

struct AmbientFullscreenBg {
    time: f64,
    bass_energy: f32,
    is_playing: bool,
    accent: Option<Color>,
    has_blurred_bg: bool,
}

#[inline]
fn sand_hash(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[inline]
fn sand_unit(seed: u64) -> f32 {
    ((sand_hash(seed) >> 40) as f32) / ((1u32 << 24) as f32)
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for AmbientFullscreenBg {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &self,
        _tree: &mut widget::Tree,
        _renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        _tree: &widget::Tree,
        renderer: &mut iced::Renderer,
        _theme: &iced::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;

        let bounds = layout.bounds();
        if bounds.width < 16.0 || bounds.height < 16.0 {
            return;
        }

        let accent_c = self.accent.unwrap_or(theme::colors().accent);
        let (ar, ag, ab) = (accent_c.r, accent_c.g, accent_c.b);
        let (sr, sg, sb) = shift_hue_rgb(ar, ag, ab, 36.0);
        let t = self.time as f32;
        let energy = if self.is_playing { 1.0 } else { 0.45 };
        let soft_bass = self.bass_energy * 0.08 * energy;

        // Smoothly rotating dual-tone linear gradient wash so the blurred cover feels subtly alive
        // without any distinct shapes, dots, or rings.
        let angle = iced::Radians(t * 0.22);
        let base_a = if self.has_blurred_bg { 0.48 } else { 0.96 };
        let wash_a = if self.has_blurred_bg {
            (0.24 + soft_bass + 0.04 * (t * 0.45).sin()).clamp(0.16, 0.38)
        } else {
            0.32
        };

        let grad = iced::gradient::Linear::new(angle)
            .add_stop(
                0.0,
                Color::from_rgba(ar * 0.28, ag * 0.28, ab * 0.28, base_a),
            )
            .add_stop(
                0.5,
                Color::from_rgba(
                    7.0 / 255.0 + sr * 0.14,
                    6.0 / 255.0 + sg * 0.14,
                    11.0 / 255.0 + sb * 0.14,
                    (base_a - wash_a * 0.35).clamp(0.28, 0.96),
                ),
            )
            .add_stop(
                1.0,
                Color::from_rgba(sr * 0.26, sg * 0.26, sb * 0.26, base_a),
            );

        renderer.fill_quad(
            Quad {
                bounds,
                border: Border {
                    color: Color::from_rgba(ar, ag, ab, (0.24 + soft_bass * 1.4).clamp(0.20, 0.42)),
                    width: 1.0,
                    radius: 16.0.into(),
                },
                ..Quad::default()
            },
            Background::Gradient(iced::Gradient::Linear(grad)),
        );
    }
}
/// Shifts an RGB color's hue by `deg` degrees while preserving saturation & luminance,
/// giving every track cover an automatic dual-tone cinematic accent pair.
fn shift_hue_rgb(r: f32, g: f32, b: f32, deg: f32) -> (f32, f32, f32) {
    let max_c = r.max(g).max(b);
    let min_c = r.min(g).min(b);
    let delta = max_c - min_c;
    let l = (max_c + min_c) * 0.5;
    if delta < 1e-4 {
        return (r, g, b);
    }
    let s = delta / (1.0 - (2.0 * l - 1.0).abs()).max(1e-4);
    let mut h = if (max_c - r).abs() < 1e-5 {
        60.0 * (((g - b) / delta).rem_euclid(6.0))
    } else if (max_c - g).abs() < 1e-5 {
        60.0 * (((b - r) / delta) + 2.0)
    } else {
        60.0 * (((r - g) / delta) + 4.0)
    };
    h = (h + deg).rem_euclid(360.0);

    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = l - c * 0.5;
    let (r1, g1, b1) = match h {
        h if h < 60.0 => (c, x, 0.0),
        h if h < 120.0 => (x, c, 0.0),
        h if h < 180.0 => (0.0, c, x),
        h if h < 240.0 => (0.0, x, c),
        h if h < 300.0 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (
        (r1 + m).clamp(0.0, 1.0),
        (g1 + m).clamp(0.0, 1.0),
        (b1 + m).clamp(0.0, 1.0),
    )
}

/// Mouse-transparent falling snow overlay for Winter Mode (batched native quads, 0 allocations).
pub fn snow_overlay<'a, Message: 'a>(time: f64) -> Element<'a, Message> {
    Element::new(SnowOverlay { time })
}

struct SnowOverlay {
    time: f64,
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for SnowOverlay {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &self,
        _tree: &mut widget::Tree,
        _renderer: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        _tree: &widget::Tree,
        renderer: &mut iced::Renderer,
        _theme: &iced::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;

        let bounds = layout.bounds();
        if bounds.width < 16.0 || bounds.height < 16.0 {
            return;
        }

        let t = self.time as f32;
        // Subtle frosty ice-blue vignette bar along top edge
        renderer.fill_quad(
            Quad {
                bounds: Rectangle {
                    x: bounds.x,
                    y: bounds.y,
                    width: bounds.width,
                    height: 3.0,
                },
                ..Quad::default()
            },
            Background::Color(Color::from_rgba(147.0 / 255.0, 197.0 / 255.0, 1.0, 0.35)),
        );

        let snow_colors: [(f32, f32, f32); 4] = [
            (186.0 / 255.0, 230.0 / 255.0, 1.0), // frosty sky-ice
            (224.0 / 255.0, 242.0 / 255.0, 1.0), // pale winter blue
            (237.0 / 255.0, 233.0 / 255.0, 1.0), // soft lavender snow
            (1.0, 1.0, 1.0),                     // pure snow white
        ];

        const FLAKES: usize = 115;
        for i in 0..FLAKES {
            let base = (i as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x517c_c1b7_2722_0a95;
            let u0 = sand_unit(base ^ 1);
            let u1 = sand_unit(base ^ 2);
            let u2 = sand_unit(base ^ 3);
            let u3 = sand_unit(base ^ 4);

            let layer = i % 3;
            let fall_speed = match layer {
                0 => 0.028 + u1 * 0.018,
                1 => 0.048 + u1 * 0.024,
                _ => 0.072 + u1 * 0.032,
            };
            let wind_speed = match layer {
                0 => 0.006,
                1 => 0.012,
                _ => 0.018,
            };

            let y_norm = (u1 as f64 + self.time * fall_speed as f64).rem_euclid(1.0) as f32;
            let sway = (t * (0.8 + u2 * 1.1) + u0 * std::f32::consts::TAU).sin()
                * (0.012 + (layer as f32) * 0.008);
            let x_norm = (u0 as f64 + self.time * wind_speed + sway as f64).rem_euclid(1.0) as f32;

            let size = match layer {
                0 => 2.0 + u3 * 1.0,
                1 => 3.0 + u3 * 1.4,
                _ => 4.2 + u3 * 2.0,
            };

            let px = bounds.x + x_norm * (bounds.width - size);
            let py = bounds.y + y_norm * (bounds.height - size);

            let v_fade = (y_norm * 14.0)
                .min(1.0)
                .min(((1.0 - y_norm) * 14.0).min(1.0));
            let base_alpha = match layer {
                0 => 0.28,
                1 => 0.48,
                _ => 0.72,
            };
            let alpha = (base_alpha * v_fade).clamp(0.02, 0.85);
            let (r, g, b) = snow_colors[i % snow_colors.len()];

            renderer.fill_quad(
                Quad {
                    bounds: Rectangle {
                        x: px,
                        y: py,
                        width: size,
                        height: size,
                    },
                    border: Border {
                        radius: (size * 0.5).into(),
                        ..Default::default()
                    },
                    ..Quad::default()
                },
                Background::Color(Color::from_rgba(r, g, b, alpha)),
            );
        }
    }
}
