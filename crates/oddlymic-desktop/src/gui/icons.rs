use super::theme::{with_alpha, ThemeTokens};
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};
use std::f32::consts::PI;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Mic,
    MicOff,
    Link,
    QrCode,
    Activity,
    Palette,
    Play,
    Stop,
    Refresh,
    Copy,
    Key,
    Eye,
    EyeOff,
    Wifi,
    Usb,
    Sun,
    Moon,
    Monitor,
    Check,
    Warning,
    Close,
    Sliders,
}

fn arc_points(center: Pos2, radius: f32, start_rad: f32, end_rad: f32, steps: usize) -> Vec<Pos2> {
    (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let a = start_rad + (end_rad - start_rad) * t;
            Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin())
        })
        .collect()
}

pub fn paint(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let u = s / 16.0;
    let sw = (1.5 * u).max(1.25);
    let stroke = Stroke::new(sw, color);
    let p = |x: f32, y: f32| Pos2::new(c.x + (x - 8.0) * u, c.y + (y - 8.0) * u);

    match icon {
        Icon::Mic => {
            let capsule = Rect::from_min_max(p(5.6, 2.0), p(10.4, 9.2));
            painter.rect_stroke(capsule, 2.4 * u, stroke, StrokeKind::Middle);
            let arc = arc_points(p(8.0, 8.2), 4.2 * u, 0.08 * PI, 0.92 * PI, 14);
            painter.add(Shape::line(arc, stroke));
            painter.line_segment([p(8.0, 12.4), p(8.0, 14.4)], stroke);
            painter.line_segment([p(5.6, 14.4), p(10.4, 14.4)], stroke);
        }
        Icon::MicOff => {
            let capsule = Rect::from_min_max(p(5.6, 2.0), p(10.4, 9.0));
            painter.rect_stroke(capsule, 2.4 * u, stroke, StrokeKind::Middle);
            let arc = arc_points(p(8.0, 8.2), 4.2 * u, 0.15 * PI, 0.85 * PI, 12);
            painter.add(Shape::line(arc, stroke));
            painter.line_segment([p(8.0, 12.4), p(8.0, 14.4)], stroke);
            painter.line_segment([p(2.4, 2.4), p(13.6, 13.6)], stroke);
        }
        Icon::Link => {
            let left = Rect::from_min_max(p(1.8, 5.5), p(8.5, 10.5));
            let right = Rect::from_min_max(p(7.5, 5.5), p(14.2, 10.5));
            painter.rect_stroke(left, 2.5 * u, stroke, StrokeKind::Middle);
            painter.rect_stroke(right, 2.5 * u, stroke, StrokeKind::Middle);
            painter.line_segment([p(5.8, 8.0), p(10.2, 8.0)], stroke);
        }
        Icon::QrCode => {
            let tl = Rect::from_min_max(p(2.2, 2.2), p(6.8, 6.8));
            let tr = Rect::from_min_max(p(9.2, 2.2), p(13.8, 6.8));
            let bl = Rect::from_min_max(p(2.2, 9.2), p(6.8, 13.8));
            painter.rect_stroke(tl, 1.2 * u, stroke, StrokeKind::Middle);
            painter.rect_stroke(tr, 1.2 * u, stroke, StrokeKind::Middle);
            painter.rect_stroke(bl, 1.2 * u, stroke, StrokeKind::Middle);
            for (x, y) in [(9.4, 9.4), (12.0, 9.4), (9.4, 12.0), (12.0, 12.0)] {
                painter.rect_filled(
                    Rect::from_min_size(p(x, y), Vec2::splat(1.8 * u)),
                    0.4 * u,
                    color,
                );
            }
        }
        Icon::Activity => {
            let pts = vec![
                p(1.5, 8.5),
                p(4.4, 8.5),
                p(6.2, 3.2),
                p(9.4, 12.8),
                p(11.3, 7.6),
                p(14.5, 7.6),
            ];
            painter.add(Shape::line(pts, stroke));
        }
        Icon::Palette => {
            painter.circle_stroke(p(8.0, 8.0), 5.8 * u, stroke);
            for (x, y) in [(5.6, 6.4), (8.0, 4.9), (10.4, 6.4), (6.0, 9.6)] {
                painter.circle_filled(p(x, y), 0.95 * u, color);
            }
            painter.circle_stroke(p(10.2, 10.2), 1.25 * u, stroke);
        }
        Icon::Play => {
            painter.add(Shape::convex_polygon(
                vec![p(4.4, 2.8), p(13.2, 8.0), p(4.4, 13.2)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Stop => {
            painter.rect_filled(
                Rect::from_min_max(p(3.6, 3.6), p(12.4, 12.4)),
                2.0 * u,
                color,
            );
        }
        Icon::Refresh => {
            let arc = arc_points(p(8.0, 8.0), 5.0 * u, -0.75 * PI, 0.72 * PI, 18);
            painter.add(Shape::line(arc, stroke));
            painter.add(Shape::line(
                vec![p(10.8, 2.2), p(12.6, 4.7), p(9.6, 5.2)],
                stroke,
            ));
        }
        Icon::Copy => {
            let back = Rect::from_min_max(p(5.5, 2.2), p(13.4, 10.2));
            let front = Rect::from_min_max(p(2.6, 5.6), p(10.4, 13.6));
            painter.rect_stroke(back, 1.8 * u, stroke, StrokeKind::Middle);
            painter.rect_stroke(front, 1.8 * u, stroke, StrokeKind::Middle);
        }
        Icon::Key => {
            painter.circle_stroke(p(5.2, 8.0), 3.0 * u, stroke);
            painter.line_segment([p(8.2, 8.0), p(14.2, 8.0)], stroke);
            painter.line_segment([p(11.6, 8.0), p(11.6, 10.6)], stroke);
            painter.line_segment([p(13.8, 8.0), p(13.8, 10.1)], stroke);
        }
        Icon::Eye => {
            let top = vec![
                p(1.8, 8.0),
                p(4.8, 4.4),
                p(8.0, 3.8),
                p(11.2, 4.4),
                p(14.2, 8.0),
            ];
            let bot = vec![
                p(1.8, 8.0),
                p(4.8, 11.6),
                p(8.0, 12.2),
                p(11.2, 11.6),
                p(14.2, 8.0),
            ];
            painter.add(Shape::line(top, stroke));
            painter.add(Shape::line(bot, stroke));
            painter.circle_stroke(p(8.0, 8.0), 1.9 * u, stroke);
        }
        Icon::EyeOff => {
            let top = vec![
                p(1.8, 8.0),
                p(4.8, 4.6),
                p(8.0, 4.0),
                p(11.2, 4.6),
                p(14.2, 8.0),
            ];
            let bot = vec![
                p(1.8, 8.0),
                p(4.8, 11.4),
                p(8.0, 12.0),
                p(11.2, 11.4),
                p(14.2, 8.0),
            ];
            painter.add(Shape::line(top, stroke));
            painter.add(Shape::line(bot, stroke));
            painter.line_segment([p(2.4, 2.4), p(13.6, 13.6)], stroke);
        }
        Icon::Wifi => {
            for r in [6.2, 3.8] {
                let pts = arc_points(p(8.0, 12.2), r * u, -0.78 * PI, -0.22 * PI, 14);
                painter.add(Shape::line(pts, stroke));
            }
            painter.circle_filled(p(8.0, 12.5), 1.2 * u, color);
        }
        Icon::Usb => {
            painter.line_segment([p(8.0, 2.2), p(8.0, 13.6)], stroke);
            painter.add(Shape::line(
                vec![p(6.0, 4.2), p(8.0, 2.2), p(10.0, 4.2)],
                stroke,
            ));
            painter.add(Shape::line(
                vec![p(8.0, 10.6), p(4.6, 8.4), p(4.6, 6.2)],
                stroke,
            ));
            painter.add(Shape::line(
                vec![p(8.0, 9.4), p(11.4, 7.6), p(11.4, 5.6)],
                stroke,
            ));
            painter.circle_filled(p(4.6, 5.8), 1.1 * u, color);
            painter.rect_filled(
                Rect::from_center_size(p(11.4, 5.2), Vec2::splat(2.0 * u)),
                0.4 * u,
                color,
            );
            painter.circle_filled(p(8.0, 13.2), 1.35 * u, color);
        }
        Icon::Sun => {
            painter.circle_stroke(p(8.0, 8.0), 2.8 * u, stroke);
            for i in 0..8 {
                let a = i as f32 * PI * 0.25;
                let a0 = Pos2::new(c.x + 4.8 * u * a.cos(), c.y + 4.8 * u * a.sin());
                let a1 = Pos2::new(c.x + 6.3 * u * a.cos(), c.y + 6.3 * u * a.sin());
                painter.line_segment([a0, a1], stroke);
            }
        }
        Icon::Moon => {
            let outer = arc_points(p(8.4, 8.0), 5.2 * u, 0.22 * PI, 1.48 * PI, 18);
            painter.add(Shape::line(outer, stroke));
            let inner = arc_points(p(10.6, 6.4), 4.0 * u, 0.48 * PI, 1.24 * PI, 12);
            painter.add(Shape::line(inner, stroke));
        }
        Icon::Monitor => {
            let screen = Rect::from_min_max(p(2.0, 2.8), p(14.0, 10.6));
            painter.rect_stroke(screen, 1.6 * u, stroke, StrokeKind::Middle);
            painter.line_segment([p(8.0, 10.6), p(8.0, 13.2)], stroke);
            painter.line_segment([p(5.2, 13.2), p(10.8, 13.2)], stroke);
        }
        Icon::Check => {
            painter.add(Shape::line(
                vec![p(3.0, 8.4), p(6.6, 11.8), p(13.2, 4.4)],
                stroke,
            ));
        }
        Icon::Warning => {
            painter.add(Shape::closed_line(
                vec![p(8.0, 2.3), p(14.0, 13.2), p(2.0, 13.2)],
                stroke,
            ));
            painter.line_segment([p(8.0, 6.2), p(8.0, 9.6)], stroke);
            painter.circle_filled(p(8.0, 11.5), 0.9 * u, color);
        }
        Icon::Close => {
            painter.line_segment([p(3.6, 3.6), p(12.4, 12.4)], stroke);
            painter.line_segment([p(12.4, 3.6), p(3.6, 12.4)], stroke);
        }
        Icon::Sliders => {
            for (y, x) in [(4.2, 6.0), (8.0, 10.4), (11.8, 5.0)] {
                painter.line_segment([p(2.2, y), p(13.8, y)], stroke);
                painter.circle_filled(p(x, y), 1.55 * u, color);
            }
        }
    }
}

pub fn paint_brand_emblem(
    painter: &egui::Painter,
    rect: Rect,
    tokens: &ThemeTokens,
    active: bool,
    muted: bool,
) {
    let radius = (rect.width() * 0.28).round().clamp(4.0, 10.0);
    let plate = if active && !muted {
        tokens.primary
    } else if active && muted {
        tokens.warn
    } else {
        tokens.primary
    };
    let ink = if active && muted {
        if tokens.is_dark {
            Color32::from_rgb(0x18, 0x13, 0x06)
        } else {
            Color32::WHITE
        }
    } else {
        tokens.text_on_primary
    };

    painter.rect_filled(rect, CornerRadius::same(radius as u8), plate);
    painter.rect_stroke(
        rect,
        CornerRadius::same(radius as u8),
        Stroke::new(
            1.0_f32,
            with_alpha(Color32::WHITE, if tokens.is_dark { 36 } else { 70 }),
        ),
        StrokeKind::Inside,
    );

    let inner = rect.shrink(rect.width() * 0.2);
    let s = inner.width().min(inner.height());
    let u = s / 16.0;
    let c = inner.center();
    let p = |x: f32, y: f32| Pos2::new(c.x + (x - 8.0) * u, c.y + (y - 8.0) * u);
    let sw = (1.7 * u).max(1.3);
    let stroke = Stroke::new(sw, ink);

    let ring = arc_points(p(8.0, 7.8), 5.6 * u, -0.82 * PI, 0.82 * PI, 20);
    painter.add(Shape::line(ring, stroke));
    let mic = Rect::from_min_max(p(6.1, 4.0), p(9.9, 9.6));
    painter.rect_filled(mic, 1.9 * u, ink);
    painter.line_segment([p(8.0, 11.4), p(8.0, 13.6)], stroke);
}
