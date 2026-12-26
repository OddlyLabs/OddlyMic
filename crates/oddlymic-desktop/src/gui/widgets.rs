use super::{
    icons::{self, Icon},
    theme::{mix, with_alpha, ThemeFamily, ThemeTokens},
};
use eframe::egui::{
    self, Color32, CornerRadius, FontId, Pos2, Rect, Response, RichText, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2,
};

pub fn paint_vertical_gradient(painter: &egui::Painter, rect: Rect, top: Color32, bottom: Color32) {
    if top == bottom {
        painter.rect_filled(rect, 0.0, top);
        return;
    }
    let mut mesh = egui::Mesh::default();
    let idx = mesh.vertices.len() as u32;
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.add_triangle(idx, idx + 1, idx + 2);
    mesh.add_triangle(idx, idx + 2, idx + 3);
    painter.add(Shape::mesh(mesh));
}

pub fn paint_inset_panel_shadow(painter: &egui::Painter, rect: Rect, tokens: &ThemeTokens) {
    let alpha = if tokens.is_dark { 58 } else { 18 };
    for (expand, a) in [(4.0, alpha / 3), (2.0, alpha / 2), (1.0, alpha)] {
        let shadow_rect = Rect::from_min_max(
            Pos2::new(rect.min.x - expand, rect.min.y + 1.0),
            Pos2::new(rect.max.x + expand * 0.4, rect.max.y + expand),
        );
        painter.rect_filled(
            shadow_rect,
            CornerRadius::same(13),
            Color32::from_rgba_unmultiplied(0, 0, 0, a),
        );
    }
}

pub fn section_card<R>(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    title: &str,
    subtitle: &str,
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    let fill = if tokens.is_dark {
        tokens.bg_elevated
    } else {
        tokens.bg_container
    };
    egui::Frame::default()
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, tokens.border_tertiary))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !title.is_empty() {
                ui.label(RichText::new(title).size(14.0).strong().color(tokens.text));
                if !subtitle.is_empty() {
                    ui.label(
                        RichText::new(subtitle)
                            .size(12.0)
                            .color(tokens.text_tertiary),
                    );
                }
                ui.add_space(6.0);
                dashed_divider(ui, tokens);
                ui.add_space(8.0);
            }
            body(ui)
        })
        .inner
}

pub fn dashed_divider(ui: &mut Ui, tokens: &ThemeTokens) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
    let y = rect.center().y;
    let color = with_alpha(
        tokens.border_tertiary,
        if tokens.is_dark { 220 } else { 240 },
    );
    let painter = ui.painter();
    let mut x = rect.min.x;
    while x < rect.max.x {
        let end = (x + 4.0).min(rect.max.x);
        painter.line_segment(
            [Pos2::new(x, y), Pos2::new(end, y)],
            Stroke::new(1.0_f32, color),
        );
        x += 7.0;
    }
}

pub fn hint(ui: &mut Ui, tokens: &ThemeTokens, text: impl Into<String>) {
    ui.label(
        RichText::new(text.into())
            .size(12.0)
            .color(tokens.text_tertiary),
    );
}

#[derive(Clone, Copy)]
pub enum BtnKind {
    Primary,
    DangerSolid,
    Raised,
    Secondary,
    Ghost,
}

pub fn action_button(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    icon: Option<Icon>,
    label: &str,
    kind: BtnKind,
    min_size: Vec2,
) -> Response {
    let enabled = ui.is_enabled();
    let font_id = FontId::proportional(if min_size.y >= 34.0 { 13.5 } else { 13.0 });
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_id, Color32::WHITE);
    let icon_w = if icon.is_some() { 16.0 } else { 0.0 };
    let gap = if icon.is_some() && !label.is_empty() {
        6.0
    } else {
        0.0
    };
    let content_w = icon_w + gap + galley.size().x;
    let width = (content_w + 24.0).max(min_size.x);
    let height = min_size.y.max(28.0);

    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), Sense::click());
    if response.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let draw_rect = if pressed { rect.shrink(0.6) } else { rect };

    let (mut bg, mut fg, mut border, specular) = match kind {
        BtnKind::Primary => (
            if pressed {
                tokens.primary_active
            } else if hovered {
                tokens.primary_hover
            } else {
                tokens.primary
            },
            tokens.text_on_primary,
            Color32::TRANSPARENT,
            true,
        ),
        BtnKind::DangerSolid => (
            if pressed {
                mix(tokens.error, Color32::BLACK, 0.16)
            } else if hovered {
                mix(tokens.error, Color32::WHITE, 0.10)
            } else {
                tokens.error
            },
            Color32::WHITE,
            Color32::TRANSPARENT,
            true,
        ),
        BtnKind::Raised => (
            if hovered {
                tokens.button_raised_hover
            } else {
                tokens.button_raised_bg
            },
            tokens.text,
            if hovered {
                tokens.border_secondary
            } else {
                tokens.border_tertiary
            },
            true,
        ),
        BtnKind::Secondary => (
            if hovered {
                tokens.fill
            } else {
                tokens.fill_secondary
            },
            tokens.text,
            Color32::TRANSPARENT,
            false,
        ),
        BtnKind::Ghost => (
            if hovered {
                tokens.fill_secondary
            } else {
                Color32::TRANSPARENT
            },
            if hovered {
                tokens.text
            } else {
                tokens.text_secondary
            },
            Color32::TRANSPARENT,
            false,
        ),
    };

    if !enabled {
        bg = bg.gamma_multiply(0.55);
        fg = fg.gamma_multiply(0.5);
        border = border.gamma_multiply(0.55);
    }

    let radius = CornerRadius::same(if height >= 36.0 { 10 } else { 8 });
    let painter = ui.painter();
    if bg != Color32::TRANSPARENT {
        painter.rect_filled(draw_rect, radius, bg);
    }
    if border != Color32::TRANSPARENT {
        painter.rect_stroke(
            draw_rect,
            radius,
            Stroke::new(1.0_f32, border),
            StrokeKind::Inside,
        );
    }
    if specular && enabled {
        let hi_alpha = if tokens.is_dark { 18 } else { 52 };
        let r_inset = if height >= 36.0 { 11.0 } else { 9.0 };
        if draw_rect.width() > r_inset * 2.0 + 4.0 {
            painter.line_segment(
                [
                    Pos2::new(draw_rect.min.x + r_inset, draw_rect.min.y + 1.0),
                    Pos2::new(draw_rect.max.x - r_inset, draw_rect.min.y + 1.0),
                ],
                Stroke::new(1.0_f32, with_alpha(Color32::WHITE, hi_alpha)),
            );
        }
    }

    let start_x = draw_rect.center().x - content_w * 0.5;
    if let Some(ic) = icon {
        let icon_rect = Rect::from_center_size(
            Pos2::new(start_x + icon_w * 0.5, draw_rect.center().y),
            Vec2::splat(14.5),
        );
        icons::paint(painter, icon_rect, ic, fg);
    }
    if !label.is_empty() {
        let text_galley = ui.painter().layout_no_wrap(
            label.to_owned(),
            FontId::proportional(if min_size.y >= 34.0 { 13.5 } else { 13.0 }),
            fg,
        );
        let text_pos = Pos2::new(
            start_x + icon_w + gap,
            draw_rect.center().y - text_galley.size().y * 0.5,
        );
        painter.galley(text_pos, text_galley, fg);
    }
    response
}

pub fn qoder_switch(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    id_salt: &str,
    value: &mut bool,
) -> Response {
    let desired = egui::vec2(34.0, 20.0);
    let (rect, mut response) = ui.allocate_exact_size(desired, Sense::click());
    let enabled = ui.is_enabled();
    if response.hovered() && enabled {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if response.clicked() && enabled {
        *value = !*value;
        response.mark_changed();
    }

    let id = ui.make_persistent_id(id_salt);
    let anim = ui.ctx().animate_bool_with_time(id, *value, 0.16);
    // Mid-travel horizontal stretch replicates Qoder's elastic attraction switch.
    let stretch = (1.0 - (anim - 0.5).abs() * 2.0).clamp(0.0, 1.0);
    let hover_boost = if response.hovered() && enabled {
        1.5
    } else {
        0.0
    };

    let mut track = mix(tokens.switch_off_bg, tokens.primary, anim);
    let mut border = mix(tokens.switch_off_border, tokens.primary, anim);
    if !enabled {
        track = track.gamma_multiply(0.55);
        border = border.gamma_multiply(0.55);
    }

    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(10), track);
    painter.rect_stroke(
        rect,
        CornerRadius::same(10),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );

    let thumb_h = 16.0;
    let thumb_w = (thumb_h + stretch * 5.0 + hover_boost).min(23.0);
    let min_x = rect.min.x + 2.0;
    let max_x = rect.max.x - 2.0 - thumb_w;
    let x = min_x + (max_x - min_x) * anim;
    let thumb = Rect::from_min_size(
        Pos2::new(x, rect.center().y - thumb_h * 0.5),
        egui::vec2(thumb_w, thumb_h),
    );

    let thumb_shadow = thumb.translate(egui::vec2(0.0, 1.0));
    painter.rect_filled(
        thumb_shadow,
        CornerRadius::same(8),
        Color32::from_rgba_unmultiplied(0, 0, 0, 36),
    );
    let thumb_color = if *value {
        tokens.text_on_primary
    } else if tokens.is_dark {
        tokens.text
    } else {
        Color32::WHITE
    };
    painter.rect_filled(
        thumb,
        CornerRadius::same(8),
        if enabled {
            thumb_color
        } else {
            thumb_color.gamma_multiply(0.7)
        },
    );

    response
}

pub fn segmented_control<T: Copy + PartialEq>(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    current: &mut T,
    options: &[(T, &str, Option<Icon>)],
) -> bool {
    let mut changed = false;
    let enabled = ui.is_enabled();
    let font = FontId::proportional(12.5);
    let widths: Vec<(f32, f32)> = options
        .iter()
        .map(|&(_, label, icon)| {
            let text_w = ui
                .painter()
                .layout_no_wrap(label.to_owned(), font.clone(), tokens.text)
                .size()
                .x;
            let icon_w = if icon.is_some() { 15.0 } else { 0.0 };
            let gap = if icon.is_some() { 5.0 } else { 0.0 };
            let w = (icon_w + gap + text_w + 18.0).max(56.0);
            (w, text_w)
        })
        .collect();
    let total_w: f32 = widths.iter().map(|(w, _)| *w).sum::<f32>()
        + 2.0 * options.len().saturating_sub(1) as f32
        + 6.0;

    ui.allocate_ui_with_layout(
        egui::vec2(total_w, 30.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            egui::Frame::default()
                .fill(tokens.fill_secondary)
                .stroke(Stroke::new(1.0_f32, tokens.border_quaternary))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::same(2))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for (idx, &(value, label, icon)) in options.iter().enumerate() {
                            let selected = *current == value;
                            let (w, text_w) = widths[idx];
                            let icon_w = if icon.is_some() { 15.0 } else { 0.0 };
                            let gap = if icon.is_some() { 5.0 } else { 0.0 };
                            let (rect, resp) =
                                ui.allocate_exact_size(egui::vec2(w, 26.0), Sense::click());
                            if resp.hovered() && enabled {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.clicked() && enabled && !selected {
                                *current = value;
                                changed = true;
                            }
                            let painter = ui.painter();
                            if selected {
                                painter.rect_filled(
                                    rect,
                                    CornerRadius::same(8),
                                    tokens.bg_container,
                                );
                                painter.rect_stroke(
                                    rect,
                                    CornerRadius::same(8),
                                    Stroke::new(1.0_f32, tokens.border_tertiary),
                                    StrokeKind::Inside,
                                );
                            } else if resp.hovered() && enabled {
                                painter.rect_filled(
                                    rect,
                                    CornerRadius::same(8),
                                    with_alpha(tokens.bg_container, 110),
                                );
                            }
                            let mut fg = if selected {
                                tokens.text
                            } else {
                                tokens.text_secondary
                            };
                            if !enabled {
                                fg = fg.gamma_multiply(0.5);
                            }
                            let content_w = icon_w + gap + text_w;
                            let sx = rect.center().x - content_w * 0.5;
                            if let Some(ic) = icon {
                                icons::paint(
                                    painter,
                                    Rect::from_center_size(
                                        Pos2::new(sx + icon_w * 0.5, rect.center().y),
                                        Vec2::splat(13.0),
                                    ),
                                    ic,
                                    fg,
                                );
                            }
                            let galley = painter.layout_no_wrap(label.to_owned(), font.clone(), fg);
                            painter.galley(
                                Pos2::new(
                                    sx + icon_w + gap,
                                    rect.center().y - galley.size().y * 0.5,
                                ),
                                galley,
                                fg,
                            );
                        }
                    });
                });
        },
    );
    changed
}

pub fn status_pill(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    label: &str,
    dot_color: Color32,
    bg: Color32,
    border: Color32,
    pulse: bool,
) {
    let time = ui.input(|i| i.time) as f32;
    let alpha_mul = if pulse {
        0.72 + 0.28 * (time * 3.0).sin()
    } else {
        1.0
    };
    let fg = if dot_color == tokens.text_tertiary {
        tokens.text_secondary
    } else {
        dot_color
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(12.0), fg);
    let pill_w = 10.0 + 8.0 + 6.0 + galley.size().x + 12.0;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(pill_w, 26.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(13), bg);
    painter.rect_stroke(
        rect,
        CornerRadius::same(13),
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );
    let dot_c = Pos2::new(rect.min.x + 14.0, rect.center().y);
    if pulse {
        painter.circle_filled(dot_c, 5.2, with_alpha(dot_color, (64.0 * alpha_mul) as u8));
    }
    painter.circle_filled(dot_c, 3.6, dot_color.gamma_multiply(alpha_mul));
    painter.galley(
        Pos2::new(rect.min.x + 24.0, rect.center().y - galley.size().y * 0.5),
        galley,
        fg,
    );
}

pub fn level_meter(ui: &mut Ui, tokens: &ThemeTokens, label: &str, level: f32, hold: f32) {
    ui.horizontal(|ui| {
        ui.add_sized(
            [38.0, 18.0],
            egui::Label::new(RichText::new(label).size(12.0).color(tokens.text_tertiary)),
        );
        let width = (ui.available_width() - 48.0).max(100.0);
        let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 13.0), Sense::hover());
        let painter = ui.painter();
        const SEGMENTS: usize = 40;
        let gap = 2.0;
        let seg = ((rect.width() - gap * (SEGMENTS - 1) as f32) / SEGMENTS as f32).max(1.0);
        let lit = (level.clamp(0.0, 1.0) * SEGMENTS as f32).ceil() as usize;
        let held = (hold.clamp(0.0, 1.0) * SEGMENTS as f32).ceil() as usize;
        for i in 0..SEGMENTS {
            let frac = (i + 1) as f32 / SEGMENTS as f32;
            let color = if frac > 0.708 {
                tokens.error
            } else if frac > 0.251 {
                tokens.warn
            } else {
                tokens.success
            };
            let is_peak = held > 0 && i + 1 == held;
            let on = i < lit || is_peak;
            let x = rect.min.x + i as f32 * (seg + gap);
            let r = Rect::from_min_size(Pos2::new(x, rect.min.y), egui::vec2(seg, rect.height()));
            painter.rect_filled(r, 2.0, if on { color } else { tokens.fill_secondary });
        }
        let db = if level > 0.0005 {
            format!("{:>4.0} dB", 20.0 * level.log10())
        } else {
            "-inf".into()
        };
        ui.add_sized(
            [42.0, 18.0],
            egui::Label::new(
                RichText::new(db)
                    .monospace()
                    .size(11.0)
                    .color(tokens.text_tertiary),
            ),
        );
    });
}

pub fn metric_tile(
    ui: &mut Ui,
    tokens: &ThemeTokens,
    label: &str,
    value: &str,
    accent: Option<Color32>,
) {
    let tile_w = ui.available_width();
    egui::Frame::default()
        .fill(tokens.fill_tertiary)
        .stroke(Stroke::new(1.0_f32, tokens.border_quaternary))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(12, 9))
        .show(ui, |ui| {
            let inner_w = (tile_w - 24.0).max(60.0);
            ui.allocate_ui_with_layout(
                egui::vec2(inner_w, 38.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_min_width(inner_w);
                    ui.set_max_width(inner_w);
                    ui.label(RichText::new(label).size(11.5).color(tokens.text_tertiary));
                    ui.add_space(2.0);
                    let resp = ui.add(
                        egui::Label::new(
                            RichText::new(value)
                                .monospace()
                                .size(13.0)
                                .strong()
                                .color(accent.unwrap_or(tokens.text)),
                        )
                        .truncate(),
                    );
                    if value.len() > 16 {
                        resp.on_hover_text(value);
                    }
                },
            );
        });
}

fn paint_rounded_vertical_gradient(
    painter: &egui::Painter,
    rect: Rect,
    radius: u8,
    top: Color32,
    bottom: Color32,
) {
    if top == bottom {
        painter.rect_filled(rect, CornerRadius::same(radius), top);
        return;
    }
    let cr = CornerRadius::same(radius);
    let mid = mix(top, bottom, 0.5);
    painter.rect_filled(rect, cr, mid);
    let top_half = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, rect.center().y + 1.0));
    let bot_half = Rect::from_min_max(Pos2::new(rect.min.x, rect.center().y - 1.0), rect.max);
    painter.rect_filled(
        top_half,
        CornerRadius {
            nw: radius,
            ne: radius,
            sw: 0,
            se: 0,
        },
        top,
    );
    painter.rect_filled(
        bot_half,
        CornerRadius {
            nw: 0,
            ne: 0,
            sw: radius,
            se: radius,
        },
        bottom,
    );
    let band = Rect::from_min_max(
        Pos2::new(rect.min.x + 1.0, rect.min.y + radius as f32),
        Pos2::new(rect.max.x - 1.0, rect.max.y - radius as f32),
    );
    if band.height() > 2.0 {
        paint_vertical_gradient(painter, band, top, bottom);
    }
}

pub fn theme_swatch_card(
    ui: &mut Ui,
    active_tokens: &ThemeTokens,
    family: ThemeFamily,
    preview_dark: bool,
    selected: bool,
    width: f32,
) -> Response {
    let preview = ThemeTokens::for_variant(family, preview_dark);
    let sw = preview.swatch;
    let card_h = (width * 5.0 / 8.0).round().max(84.0);
    let total_h = card_h + 30.0;
    let (outer, response) = ui.allocate_exact_size(egui::vec2(width, total_h), Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let painter = ui.painter();
    let preview_rect = Rect::from_min_size(outer.min, egui::vec2(width, card_h));

    paint_rounded_vertical_gradient(painter, preview_rect, 10, sw.bg_top, sw.bg_bottom);

    // Mini Qoder left floating dock pill
    let dock_w = (width * 0.085).clamp(9.0, 13.0);
    let dock_h = card_h * 0.62;
    let dock_rect = Rect::from_min_size(
        Pos2::new(
            preview_rect.min.x + 6.0,
            preview_rect.center().y - dock_h * 0.5,
        ),
        egui::vec2(dock_w, dock_h),
    );
    painter.rect_filled(dock_rect, CornerRadius::same((dock_w * 0.5) as u8), sw.dock);
    for i in 0..3 {
        let cy = dock_rect.min.y + 8.0 + i as f32 * ((dock_h - 16.0) / 2.0);
        let alpha = if i == 0 { 240 } else { 120 };
        painter.circle_filled(
            Pos2::new(dock_rect.center().x, cy),
            1.7,
            with_alpha(sw.dock_ink, alpha),
        );
    }

    // Mini inset content card
    let content_rect = Rect::from_min_max(
        Pos2::new(dock_rect.max.x + 6.0, preview_rect.min.y + 8.0),
        Pos2::new(preview_rect.max.x - 8.0, preview_rect.max.y - 8.0),
    );
    painter.rect_filled(content_rect, CornerRadius::same(7), sw.card);
    painter.rect_stroke(
        content_rect,
        CornerRadius::same(7),
        Stroke::new(1.0_f32, sw.border),
        StrokeKind::Inside,
    );

    // Header pill & skeleton lines inside mini card
    let inner_x = content_rect.min.x + 8.0;
    let pill = Rect::from_min_size(
        Pos2::new(inner_x, content_rect.min.y + 9.0),
        egui::vec2((content_rect.width() * 0.34).max(20.0), 8.0),
    );
    painter.rect_filled(pill, CornerRadius::same(4), sw.accent);

    for (idx, frac) in [0.74_f32, 0.58, 0.42].iter().enumerate() {
        let y = pill.max.y + 7.0 + idx as f32 * 9.0;
        if y + 4.0 < content_rect.max.y - 5.0 {
            let line = Rect::from_min_size(
                Pos2::new(inner_x, y),
                egui::vec2((content_rect.width() - 16.0) * *frac, 4.0),
            );
            painter.rect_filled(line, CornerRadius::same(2), with_alpha(sw.lines, 185));
        }
    }

    let stroke_color = if selected {
        active_tokens.primary
    } else if response.hovered() {
        active_tokens.border
    } else {
        active_tokens.border_tertiary
    };
    let stroke_w: f32 = if selected { 2.0 } else { 1.0 };
    painter.rect_stroke(
        preview_rect,
        CornerRadius::same(10),
        Stroke::new(stroke_w, stroke_color),
        StrokeKind::Inside,
    );

    if selected {
        let badge_c = Pos2::new(preview_rect.max.x - 13.0, preview_rect.min.y + 13.0);
        painter.circle_filled(badge_c, 8.5, active_tokens.primary);
        icons::paint(
            painter,
            Rect::from_center_size(badge_c, Vec2::splat(10.0)),
            Icon::Check,
            active_tokens.text_on_primary,
        );
    }

    let label_y = preview_rect.max.y + 6.0;
    let title_galley = painter.layout_no_wrap(
        family.label().to_owned(),
        FontId::proportional(13.0),
        if selected {
            active_tokens.primary_text
        } else {
            active_tokens.text
        },
    );
    painter.galley(
        Pos2::new(outer.min.x + 2.0, label_y),
        title_galley,
        active_tokens.text,
    );

    let sub_galley = painter.layout_no_wrap(
        family.subtitle().to_owned(),
        FontId::proportional(11.0),
        active_tokens.text_tertiary,
    );
    painter.galley(
        Pos2::new(outer.max.x - sub_galley.size().x - 2.0, label_y + 1.5),
        sub_galley,
        active_tokens.text_tertiary,
    );

    response
}
