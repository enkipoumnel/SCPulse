use crate::theme;
use crate::Message;
use iced::mouse;
use iced::widget::canvas::{self, Canvas, Frame, Geometry, LineCap, LineJoin, Path, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

// ── Crisp Vector Icons (Zero-tofu on Windows & Linux) ────────────────────────

#[derive(Debug, Clone, Copy)]
pub enum IconKind {
    BrandWave,
    Home,
    Stream,
    Heart,
    HeartFilled,
    Playlists,
    History,
    Search,
    Cache,
    Settings,
    Queue,
    Play,
    Pause,
    Prev,
    Next,
    Shuffle,
    Repeat,
    Volume,
    Expand,
    Collapse,
    Plus,
    GameMode,
    Sync,
    Close,
    ChevronRight,
    Sliders,
}

pub fn icon<'a>(kind: IconKind, size: f32, color: Color) -> Element<'a, Message> {
    Canvas::new(IconProgram { kind, color })
        .width(Length::Fixed(size))
        .height(Length::Fixed(size))
        .into()
}

struct IconProgram {
    kind: IconKind,
    color: Color,
}

impl canvas::Program<Message> for IconProgram {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        let s = w.min(h);
        let ox = (w - s) * 0.5;
        let oy = (h - s) * 0.5;
        let p = |x: f32, y: f32| Point::new(ox + x * s, oy + y * s);

        let stroke_w = (s * 0.095).max(1.35);
        let stroke = Stroke::default()
            .with_color(self.color)
            .with_width(stroke_w)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);

        match self.kind {
            IconKind::BrandWave => {
                let heights = [0.24, 0.48, 0.82, 0.58, 0.92, 0.44, 0.26];
                let n = heights.len() as f32;
                let bar_w = (s / (n * 1.65)).max(1.8);
                let gap = (s - bar_w * n) / (n - 1.0);
                for (i, bh_ratio) in heights.iter().enumerate() {
                    let bh = s * bh_ratio;
                    let x = ox + i as f32 * (bar_w + gap);
                    let y = oy + (s - bh) * 0.5;
                    let c = if i % 2 == 0 {
                        theme::ACCENT
                    } else {
                        theme::ACCENT_BRIGHT
                    };
                    frame.fill_rectangle(Point::new(x, y), Size::new(bar_w, bh), c);
                }
            }
            IconKind::Home => {
                let roof = Path::new(|b| {
                    b.move_to(p(0.14, 0.46));
                    b.line_to(p(0.50, 0.15));
                    b.line_to(p(0.86, 0.46));
                });
                let body = Path::new(|b| {
                    b.move_to(p(0.24, 0.42));
                    b.line_to(p(0.24, 0.84));
                    b.line_to(p(0.76, 0.84));
                    b.line_to(p(0.76, 0.42));
                });
                frame.stroke(&roof, stroke);
                frame.stroke(&body, stroke);
            }
            IconKind::Stream => {
                for (y, x2) in [(0.26, 0.84), (0.50, 0.72), (0.74, 0.56)] {
                    let line = Path::line(p(0.16, y), p(x2, y));
                    frame.stroke(&line, stroke);
                }
                let tri = Path::new(|b| {
                    b.move_to(p(0.70, 0.62));
                    b.line_to(p(0.88, 0.73));
                    b.line_to(p(0.70, 0.84));
                    b.close();
                });
                frame.fill(&tri, self.color);
            }
            IconKind::Heart | IconKind::HeartFilled => {
                let heart = Path::new(|b| {
                    b.move_to(p(0.50, 0.84));
                    b.bezier_curve_to(p(0.12, 0.58), p(0.10, 0.24), p(0.32, 0.20));
                    b.bezier_curve_to(p(0.42, 0.18), p(0.48, 0.26), p(0.50, 0.33));
                    b.bezier_curve_to(p(0.52, 0.26), p(0.58, 0.18), p(0.68, 0.20));
                    b.bezier_curve_to(p(0.90, 0.24), p(0.88, 0.58), p(0.50, 0.84));
                    b.close();
                });
                if matches!(self.kind, IconKind::HeartFilled) {
                    frame.fill(&heart, self.color);
                } else {
                    frame.stroke(&heart, stroke);
                }
            }
            IconKind::Playlists => {
                for y in [0.26, 0.50, 0.74] {
                    frame.stroke(&Path::line(p(0.16, y), p(0.58, y)), stroke);
                }
                let stem = Path::new(|b| {
                    b.move_to(p(0.74, 0.68));
                    b.line_to(p(0.74, 0.28));
                    b.line_to(p(0.88, 0.33));
                });
                frame.stroke(&stem, stroke);
                frame.fill(&Path::circle(p(0.68, 0.71), s * 0.09), self.color);
            }
            IconKind::History => {
                frame.stroke(&Path::circle(p(0.50, 0.50), s * 0.35), stroke);
                let hands = Path::new(|b| {
                    b.move_to(p(0.50, 0.28));
                    b.line_to(p(0.50, 0.52));
                    b.line_to(p(0.66, 0.62));
                });
                frame.stroke(&hands, stroke);
            }
            IconKind::Search => {
                frame.stroke(&Path::circle(p(0.44, 0.44), s * 0.26), stroke);
                frame.stroke(&Path::line(p(0.64, 0.64), p(0.86, 0.86)), stroke);
            }
            IconKind::Cache => {
                let arrow = Path::new(|b| {
                    b.move_to(p(0.50, 0.16));
                    b.line_to(p(0.50, 0.64));
                    b.move_to(p(0.32, 0.48));
                    b.line_to(p(0.50, 0.66));
                    b.line_to(p(0.68, 0.48));
                });
                let tray = Path::new(|b| {
                    b.move_to(p(0.18, 0.70));
                    b.line_to(p(0.18, 0.84));
                    b.line_to(p(0.82, 0.84));
                    b.line_to(p(0.82, 0.70));
                });
                frame.stroke(&arrow, stroke);
                frame.stroke(&tray, stroke);
            }
            IconKind::Settings => {
                frame.stroke(&Path::circle(p(0.50, 0.50), s * 0.16), stroke);
                frame.stroke(&Path::circle(p(0.50, 0.50), s * 0.34), stroke);
            }
            IconKind::Queue => {
                for y in [0.26, 0.50, 0.74] {
                    frame.stroke(&Path::line(p(0.16, y), p(0.84, y)), stroke);
                }
            }
            IconKind::Play => {
                let tri = Path::new(|b| {
                    b.move_to(p(0.28, 0.18));
                    b.line_to(p(0.82, 0.50));
                    b.line_to(p(0.28, 0.82));
                    b.close();
                });
                frame.fill(&tri, self.color);
            }
            IconKind::Pause => {
                frame.fill_rectangle(
                    p(0.24, 0.20),
                    Size::new(s * 0.18, s * 0.60),
                    self.color,
                );
                frame.fill_rectangle(
                    p(0.58, 0.20),
                    Size::new(s * 0.18, s * 0.60),
                    self.color,
                );
            }
            IconKind::Prev => {
                frame.fill_rectangle(p(0.20, 0.22), Size::new(s * 0.11, s * 0.56), self.color);
                let tri = Path::new(|b| {
                    b.move_to(p(0.78, 0.22));
                    b.line_to(p(0.36, 0.50));
                    b.line_to(p(0.78, 0.78));
                    b.close();
                });
                frame.fill(&tri, self.color);
            }
            IconKind::Next => {
                let tri = Path::new(|b| {
                    b.move_to(p(0.22, 0.22));
                    b.line_to(p(0.64, 0.50));
                    b.line_to(p(0.22, 0.78));
                    b.close();
                });
                frame.fill(&tri, self.color);
                frame.fill_rectangle(p(0.69, 0.22), Size::new(s * 0.11, s * 0.56), self.color);
            }
            IconKind::Shuffle => {
                let p1 = Path::new(|b| {
                    b.move_to(p(0.16, 0.30));
                    b.line_to(p(0.38, 0.30));
                    b.line_to(p(0.62, 0.70));
                    b.line_to(p(0.84, 0.70));
                });
                let p2 = Path::new(|b| {
                    b.move_to(p(0.16, 0.70));
                    b.line_to(p(0.38, 0.70));
                    b.line_to(p(0.62, 0.30));
                    b.line_to(p(0.84, 0.30));
                });
                frame.stroke(&p1, stroke);
                frame.stroke(&p2, stroke);
            }
            IconKind::Repeat => {
                let loop_path = Path::new(|b| {
                    b.move_to(p(0.22, 0.44));
                    b.line_to(p(0.22, 0.28));
                    b.line_to(p(0.78, 0.28));
                    b.move_to(p(0.78, 0.56));
                    b.line_to(p(0.78, 0.72));
                    b.line_to(p(0.22, 0.72));
                });
                frame.stroke(&loop_path, stroke);
            }
            IconKind::Volume => {
                let speaker = Path::new(|b| {
                    b.move_to(p(0.16, 0.38));
                    b.line_to(p(0.34, 0.38));
                    b.line_to(p(0.54, 0.22));
                    b.line_to(p(0.54, 0.78));
                    b.line_to(p(0.34, 0.62));
                    b.line_to(p(0.16, 0.62));
                    b.close();
                });
                frame.fill(&speaker, self.color);
                let wave = Path::new(|b| {
                    b.move_to(p(0.68, 0.36));
                    b.quadratic_curve_to(p(0.82, 0.50), p(0.68, 0.64));
                });
                frame.stroke(&wave, stroke);
            }
            IconKind::Expand => {
                let tl = Path::new(|b| {
                    b.move_to(p(0.56, 0.20));
                    b.line_to(p(0.80, 0.20));
                    b.line_to(p(0.80, 0.44));
                    b.move_to(p(0.80, 0.20));
                    b.line_to(p(0.54, 0.46));
                });
                let br = Path::new(|b| {
                    b.move_to(p(0.44, 0.80));
                    b.line_to(p(0.20, 0.80));
                    b.line_to(p(0.20, 0.56));
                    b.move_to(p(0.20, 0.80));
                    b.line_to(p(0.46, 0.54));
                });
                frame.stroke(&tl, stroke);
                frame.stroke(&br, stroke);
            }
            IconKind::Collapse => {
                let c = Path::new(|b| {
                    b.move_to(p(0.24, 0.36));
                    b.line_to(p(0.50, 0.64));
                    b.line_to(p(0.76, 0.36));
                });
                frame.stroke(&c, stroke);
            }
            IconKind::Plus => {
                frame.stroke(&Path::line(p(0.50, 0.20), p(0.50, 0.80)), stroke);
                frame.stroke(&Path::line(p(0.20, 0.50), p(0.80, 0.50)), stroke);
            }
            IconKind::GameMode => {
                let pad = Path::rounded_rectangle(
                    p(0.14, 0.28),
                    Size::new(s * 0.72, s * 0.44),
                    (s * 0.16).into(),
                );
                frame.stroke(&pad, stroke);
                frame.stroke(&Path::line(p(0.28, 0.50), p(0.42, 0.50)), stroke);
                frame.stroke(&Path::line(p(0.35, 0.43), p(0.35, 0.57)), stroke);
                frame.fill(&Path::circle(p(0.66, 0.46), s * 0.045), self.color);
                frame.fill(&Path::circle(p(0.74, 0.54), s * 0.045), self.color);
            }
            IconKind::Sync => {
                let top = Path::new(|b| {
                    b.move_to(p(0.22, 0.42));
                    b.quadratic_curve_to(p(0.50, 0.12), p(0.78, 0.38));
                });
                let bot = Path::new(|b| {
                    b.move_to(p(0.78, 0.58));
                    b.quadratic_curve_to(p(0.50, 0.88), p(0.22, 0.62));
                });
                frame.stroke(&top, stroke);
                frame.stroke(&bot, stroke);
            }
            IconKind::Close => {
                frame.stroke(&Path::line(p(0.24, 0.24), p(0.76, 0.76)), stroke);
                frame.stroke(&Path::line(p(0.76, 0.24), p(0.24, 0.76)), stroke);
            }
            IconKind::ChevronRight => {
                let ch = Path::new(|b| {
                    b.move_to(p(0.36, 0.22));
                    b.line_to(p(0.66, 0.50));
                    b.line_to(p(0.36, 0.78));
                });
                frame.stroke(&ch, stroke);
            }
            IconKind::Sliders => {
                for (y, knob_x) in [(0.28, 0.36), (0.50, 0.66), (0.72, 0.44)] {
                    frame.stroke(&Path::line(p(0.16, y), p(0.84, y)), stroke);
                    frame.fill(&Path::circle(p(knob_x, y), s * 0.075), self.color);
                }
            }
        }

        vec![frame.into_geometry()]
    }
}

// ── Interactive Audio Waveform Visualizer ────────────────────────────────────

pub fn waveform<'a>(
    seed: u64,
    progress: f32,
    is_active: bool,
    bar_count: usize,
    height: f32,
    seek_duration_ms: Option<u64>,
) -> Element<'a, Message> {
    Canvas::new(WaveformProgram {
        seed,
        progress: progress.clamp(0.0, 1.0),
        is_active,
        bar_count: bar_count.max(16),
        seek_duration_ms,
    })
    .width(Length::Fill)
    .height(Length::Fixed(height))
    .into()
}

struct WaveformProgram {
    seed: u64,
    progress: f32,
    is_active: bool,
    bar_count: usize,
    seek_duration_ms: Option<u64>,
}

impl canvas::Program<Message> for WaveformProgram {
    type State = ();

    fn update(
        &self,
        _state: &mut Self::State,
        event: canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> (canvas::event::Status, Option<Message>) {
        if let Some(duration_ms) = self.seek_duration_ms {
            if duration_ms > 0 {
                if let canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) =
                    event
                {
                    if let Some(pos) = cursor.position_in(bounds) {
                        let ratio = (pos.x / bounds.width.max(1.0)).clamp(0.0, 1.0);
                        let target_ms = (ratio as f64 * duration_ms as f64) as u64;
                        return (
                            canvas::event::Status::Captured,
                            Some(Message::SeekToMs(target_ms)),
                        );
                    }
                }
            }
        }
        (canvas::event::Status::Ignored, None)
    }

    fn mouse_interaction(
        &self,
        _state: &Self::State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if self.seek_duration_ms.is_some() && cursor.is_over(bounds) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        if w <= 2.0 || h <= 2.0 {
            return vec![frame.into_geometry()];
        }

        let n = self.bar_count;
        let step = w / n as f32;
        let bar_w = (step * 0.56).clamp(1.5, 3.2);
        let center_y = h * 0.5;
        let max_half_h = (h * 0.46).max(2.0);

        let played_cutoff = if self.is_active {
            (self.progress * n as f32) as usize
        } else {
            0
        };

        let mut rng = self
            .seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);

        for i in 0..n {
            // Smooth musical envelope + pseudo-random peaks
            let t = i as f32 / n as f32;
            let env = 0.35
                + 0.45 * (t * std::f32::consts::PI).sin()
                + 0.20 * ((t * 7.5 + (self.seed % 11) as f32).sin().abs());

            rng = rng
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let noise = ((rng >> 33) as f32) / (u32::MAX as f32);
            let amp = (0.14 + env * (0.35 + 0.65 * noise)).clamp(0.14, 1.0);

            let half_h = max_half_h * amp;
            let x = i as f32 * step + (step - bar_w) * 0.5;
            let y = center_y - half_h;

            let color = if self.is_active && i <= played_cutoff {
                if i == played_cutoff {
                    theme::ACCENT_SOFT
                } else if i % 3 == 0 {
                    theme::ACCENT_BRIGHT
                } else {
                    theme::ACCENT
                }
            } else if self.is_active {
                Color::from_rgba(1.0, 1.0, 1.0, 0.20)
            } else {
                Color::from_rgba(1.0, 1.0, 1.0, 0.14)
            };

            frame.fill_rectangle(Point::new(x, y), Size::new(bar_w, half_h * 2.0), color);
        }

        vec![frame.into_geometry()]
    }
}

// ── Atmospheric Procedural Artwork (Hero Swirl, Mix Cards, Track Covers) ─────

#[derive(Debug, Clone, Copy)]
pub enum ArtStyle {
    HeroFluid(u64),
    MixCard(u8),
    TrackCover(u64),
}

pub fn artwork_backdrop<'a>(
    style: ArtStyle,
    width: Length,
    height: Length,
    radius: f32,
) -> Element<'a, Message> {
    Canvas::new(ArtworkProgram { style, radius })
        .width(width)
        .height(height)
        .into()
}

struct ArtworkProgram {
    style: ArtStyle,
    radius: f32,
}

impl canvas::Program<Message> for ArtworkProgram {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        if w <= 1.0 || h <= 1.0 {
            return vec![frame.into_geometry()];
        }

        let base_rect = Path::rounded_rectangle(Point::ORIGIN, bounds.size(), self.radius.into());

        match self.style {
            ArtStyle::HeroFluid(seed) => {
                // Deep obsidian-violet base
                frame.fill(
                    &base_rect,
                    Color::from_rgb(22.0 / 255.0, 16.0 / 255.0, 34.0 / 255.0),
                );

                // Layered glowing clouds on the right half (inspired by Velvet Arithmetic hero)
                let shift = ((seed % 7) as f32) * 0.03;
                let orbs = [
                    (0.76 + shift, 0.34, 0.42, Color::from_rgba(0.62, 0.36, 0.96, 0.32)),
                    (0.88, 0.62, 0.36, Color::from_rgba(0.86, 0.56, 0.92, 0.24)),
                    (0.64, 0.76, 0.32, Color::from_rgba(0.45, 0.22, 0.85, 0.28)),
                    (0.92, 0.20, 0.24, Color::from_rgba(0.95, 0.78, 0.98, 0.20)),
                ];
                for (cx, cy, r, col) in orbs {
                    let circle = Path::circle(Point::new(w * cx, h * cy), h.max(w * 0.45) * r);
                    frame.fill(&circle, col);
                }

                // Swirling luminous ribbon arcs on right half
                for i in 0..5 {
                    let fi = i as f32;
                    let ribbon = Path::new(|b| {
                        b.move_to(Point::new(w * (0.48 + fi * 0.04), h * (1.08 - fi * 0.06)));
                        b.bezier_curve_to(
                            Point::new(w * (0.62 + fi * 0.03), h * (0.18 + fi * 0.09)),
                            Point::new(w * (0.78 - fi * 0.02), h * (0.86 - fi * 0.10)),
                            Point::new(w * 1.04, h * (0.12 + fi * 0.14)),
                        );
                    });
                    let alpha = 0.26 - fi * 0.035;
                    let color = if i % 2 == 0 {
                        Color::from_rgba(0.86, 0.70, 1.0, alpha)
                    } else {
                        Color::from_rgba(0.98, 0.86, 0.95, alpha * 0.85)
                    };
                    frame.stroke(
                        &ribbon,
                        Stroke::default()
                            .with_color(color)
                            .with_width(14.0 - fi * 2.0)
                            .with_line_cap(LineCap::Round),
                    );
                }
            }
            ArtStyle::MixCard(idx) => {
                let (bg, orb1, orb2, accent) = match idx % 4 {
                    0 => (
                        Color::from_rgb(38.0 / 255.0, 24.0 / 255.0, 58.0 / 255.0),
                        Color::from_rgba(0.68, 0.42, 0.92, 0.42),
                        Color::from_rgba(0.95, 0.56, 0.68, 0.28),
                        Color::from_rgba(0.85, 0.72, 1.0, 0.25),
                    ),
                    1 => (
                        Color::from_rgb(48.0 / 255.0, 26.0 / 255.0, 52.0 / 255.0),
                        Color::from_rgba(0.94, 0.54, 0.38, 0.36),
                        Color::from_rgba(0.62, 0.34, 0.86, 0.36),
                        Color::from_rgba(1.0, 0.76, 0.60, 0.24),
                    ),
                    2 => (
                        Color::from_rgb(24.0 / 255.0, 32.0 / 255.0, 48.0 / 255.0),
                        Color::from_rgba(0.42, 0.58, 0.82, 0.34),
                        Color::from_rgba(0.55, 0.44, 0.88, 0.30),
                        Color::from_rgba(0.75, 0.84, 0.98, 0.20),
                    ),
                    _ => (
                        Color::from_rgb(34.0 / 255.0, 22.0 / 255.0, 52.0 / 255.0),
                        Color::from_rgba(0.64, 0.38, 0.90, 0.40),
                        Color::from_rgba(0.42, 0.26, 0.72, 0.35),
                        Color::from_rgba(0.82, 0.68, 1.0, 0.24),
                    ),
                };

                frame.fill(&base_rect, bg);
                frame.fill(&Path::circle(Point::new(w * 0.28, h * 0.26), w * 0.48), orb1);
                frame.fill(&Path::circle(Point::new(w * 0.80, h * 0.42), w * 0.44), orb2);

                let horizon = Path::new(|b| {
                    b.move_to(Point::new(0.0, h * 0.62));
                    b.quadratic_curve_to(Point::new(w * 0.50, h * 0.36), Point::new(w, h * 0.58));
                });
                frame.stroke(
                    &horizon,
                    Stroke::default()
                        .with_color(accent)
                        .with_width(6.0)
                        .with_line_cap(LineCap::Round),
                );
            }
            ArtStyle::TrackCover(seed) => {
                let palettes: [(Color, Color, Color); 6] = [
                    (
                        Color::from_rgb(0.18, 0.11, 0.28),
                        Color::from_rgba(0.75, 0.48, 1.0, 0.55),
                        Color::from_rgba(0.95, 0.72, 0.92, 0.40),
                    ),
                    (
                        Color::from_rgb(0.13, 0.15, 0.27),
                        Color::from_rgba(0.48, 0.62, 0.98, 0.52),
                        Color::from_rgba(0.76, 0.58, 1.0, 0.38),
                    ),
                    (
                        Color::from_rgb(0.24, 0.12, 0.24),
                        Color::from_rgba(0.96, 0.52, 0.68, 0.48),
                        Color::from_rgba(0.72, 0.44, 0.96, 0.42),
                    ),
                    (
                        Color::from_rgb(0.14, 0.12, 0.22),
                        Color::from_rgba(0.62, 0.52, 0.88, 0.50),
                        Color::from_rgba(0.92, 0.86, 1.0, 0.30),
                    ),
                    (
                        Color::from_rgb(0.20, 0.14, 0.28),
                        Color::from_rgba(0.84, 0.56, 0.98, 0.50),
                        Color::from_rgba(0.46, 0.72, 0.96, 0.36),
                    ),
                    (
                        Color::from_rgb(0.16, 0.11, 0.20),
                        Color::from_rgba(0.88, 0.60, 0.54, 0.45),
                        Color::from_rgba(0.68, 0.44, 0.94, 0.42),
                    ),
                ];
                let (bg, c1, c2) = palettes[(seed as usize) % palettes.len()];
                frame.fill(&base_rect, bg);

                let px = 0.25 + ((seed % 5) as f32) * 0.11;
                let py = 0.22 + (((seed / 7) % 5) as f32) * 0.12;
                frame.fill(&Path::circle(Point::new(w * px, h * py), w * 0.52), c1);
                frame.fill(
                    &Path::circle(Point::new(w * (1.0 - px), h * (1.0 - py)), w * 0.42),
                    c2,
                );

                // Subtle organic wave ribbon inside cover
                let wave = Path::new(|b| {
                    b.move_to(Point::new(w * 0.08, h * 0.72));
                    b.bezier_curve_to(
                        Point::new(w * 0.35, h * 0.28),
                        Point::new(w * 0.65, h * 0.84),
                        Point::new(w * 0.92, h * 0.32),
                    );
                });
                frame.stroke(
                    &wave,
                    Stroke::default()
                        .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.22))
                        .with_width((w * 0.08).max(1.8))
                        .with_line_cap(LineCap::Round),
                );
            }
        }

        vec![frame.into_geometry()]
    }
}
