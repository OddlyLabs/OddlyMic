use super::{
    icons::{self, Icon},
    theme::{with_alpha, ColorMode, DockAppearance, ThemeTokens},
    widgets,
};
use eframe::egui::{
    self, Color32, CornerRadius, FontId, Order, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};

pub const MIN_DOCK_WIDTH: f32 = 36.0;
pub const MAX_DOCK_WIDTH: f32 = 48.0;
pub const COLLAPSED_WIDTH: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum NavPage {
    #[default]
    Home,
    Connect,
    Pairing,
    Diagnostics,
    Appearance,
}

impl NavPage {
    pub const ALL: [Self; 5] = [
        Self::Home,
        Self::Connect,
        Self::Pairing,
        Self::Diagnostics,
        Self::Appearance,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::Home => 0,
            Self::Connect => 1,
            Self::Pairing => 2,
            Self::Diagnostics => 3,
            Self::Appearance => 4,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Home => "总览",
            Self::Connect => "连接",
            Self::Pairing => "配对",
            Self::Diagnostics => "诊断",
            Self::Appearance => "外观",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Home => "实时音量与接收控制",
            Self::Connect => "输出后端与网络 / USB 传输",
            Self::Pairing => "配对码、二维码与密钥管理",
            Self::Diagnostics => "缓冲、时钟漂移与驱动遥测",
            Self::Appearance => "Qoder 多主题与悬浮 Dock",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Home => Icon::Mic,
            Self::Connect => Icon::Link,
            Self::Pairing => Icon::QrCode,
            Self::Diagnostics => Icon::Activity,
            Self::Appearance => Icon::Palette,
        }
    }
}

pub struct DockConfig {
    pub width: f32,
    pub auto_hide: bool,
    pub split: bool,
    pub appearance: DockAppearance,
}

pub struct DockRuntime {
    pub active_index_anim: f32,
    pub expand_anim: f32,
    pub split_anim: f32,
    pub press_pulse: f32,
    pub popover_open: bool,
    pub resizing: bool,
    pub hovered: bool,
}

impl Default for DockRuntime {
    fn default() -> Self {
        Self {
            active_index_anim: 0.0,
            expand_anim: 1.0,
            split_anim: 0.0,
            press_pulse: 0.0,
            popover_open: false,
            resizing: false,
            hovered: false,
        }
    }
}

impl DockRuntime {
    pub fn is_animating(&self, active_page: NavPage, cfg: &DockConfig) -> bool {
        let target_expand = if !cfg.auto_hide || self.hovered || self.popover_open || self.resizing
        {
            1.0
        } else {
            0.0
        };
        let target_split = if cfg.split { 1.0 } else { 0.0 };
        (self.active_index_anim - active_page.index() as f32).abs() > 0.005
            || (self.expand_anim - target_expand).abs() > 0.005
            || (self.split_anim - target_split).abs() > 0.005
            || self.press_pulse > 0.01
    }

    pub fn content_left_clearance(&self, cfg: &DockConfig) -> f32 {
        if cfg.auto_hide {
            24.0
        } else {
            cfg.width.clamp(MIN_DOCK_WIDTH, MAX_DOCK_WIDTH) + 18.0
        }
    }
}

pub struct DockOutput {
    pub config_changed: bool,
    pub toggle_mute: bool,
    pub toggle_light_dark: bool,
}

pub struct DockStatus {
    pub running: bool,
    pub connected: bool,
    pub muted: bool,
    pub has_warning: bool,
}

pub fn clamp_dock_width(w: f32) -> f32 {
    if w.is_finite() {
        w.clamp(MIN_DOCK_WIDTH, MAX_DOCK_WIDTH)
    } else {
        MIN_DOCK_WIDTH
    }
}

pub fn show(
    ctx: &egui::Context,
    tokens: &ThemeTokens,
    page: &mut NavPage,
    cfg: &mut DockConfig,
    runtime: &mut DockRuntime,
    status: &DockStatus,
    color_mode: &ColorMode,
) -> DockOutput {
    let mut output = DockOutput {
        config_changed: false,
        toggle_mute: false,
        toggle_light_dark: false,
    };

    cfg.width = clamp_dock_width(cfg.width);
    let viewport = ctx.screen_rect();
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05);

    // Check left-edge pointer proximity so auto-hide springs open cleanly on hover.
    let pointer = ctx.input(|i| i.pointer.hover_pos());
    let edge_hit = pointer.is_some_and(|p| {
        let hit_w = if runtime.expand_anim > 0.3 {
            cfg.width + 24.0
        } else {
            26.0
        };
        p.x <= viewport.min.x + hit_w
            && p.y >= viewport.min.y + 12.0
            && p.y <= viewport.max.y - 12.0
    });
    runtime.hovered = edge_hit;

    let want_expanded =
        !cfg.auto_hide || runtime.hovered || runtime.popover_open || runtime.resizing;
    let expand_target = if want_expanded { 1.0 } else { 0.0 };
    let k_expand = 1.0 - (-dt * 18.0).exp();
    runtime.expand_anim += (expand_target - runtime.expand_anim) * k_expand;
    if (runtime.expand_anim - expand_target).abs() < 0.004 {
        runtime.expand_anim = expand_target;
    }

    let split_target = if cfg.split { 1.0 } else { 0.0 };
    let k_split = 1.0 - (-dt * 14.0).exp();
    runtime.split_anim += (split_target - runtime.split_anim) * k_split;
    if (runtime.split_anim - split_target).abs() < 0.004 {
        runtime.split_anim = split_target;
    }

    let idx_target = page.index() as f32;
    let k_idx = 1.0 - (-dt * 19.0).exp();
    runtime.active_index_anim += (idx_target - runtime.active_index_anim) * k_idx;
    if (runtime.active_index_anim - idx_target).abs() < 0.004 {
        runtime.active_index_anim = idx_target;
    }

    if runtime.press_pulse > 0.0 {
        runtime.press_pulse = (runtime.press_pulse - dt * 4.5).max(0.0);
    }

    let dock_colors = tokens.dock_colors(cfg.appearance);
    let left_margin = 8.0;
    let area_rect = Rect::from_min_max(
        Pos2::new(viewport.min.x + left_margin, viewport.min.y + 12.0),
        Pos2::new(
            viewport.min.x + left_margin + MAX_DOCK_WIDTH + 8.0,
            viewport.max.y - 12.0,
        ),
    );

    let mut hovered_tooltip: Option<(Pos2, &'static str)> = None;
    let mut popover_anchor = Pos2::new(
        viewport.min.x + left_margin + cfg.width + 10.0,
        viewport.center().y,
    );

    egui::Area::new(egui::Id::new("qoder_floating_dock"))
        .order(Order::Foreground)
        .fixed_pos(area_rect.min)
        .interactable(true)
        .show(ctx, |ui| {
            ui.set_min_size(area_rect.size());
            let painter = ui.painter();

            let full_w = cfg.width;
            let cur_w = COLLAPSED_WIDTH + (full_w - COLLAPSED_WIDTH) * runtime.expand_anim;
            let scale = full_w / MIN_DOCK_WIDTH;
            let pad = 4.0 * scale;
            let btn_size = (full_w - pad * 2.0).max(24.0);
            let gap = 4.0 * scale;
            let nav_count = NavPage::ALL.len();
            let util_count = 3usize;
            let divider_h = 10.0 * scale;

            let nav_block_h = nav_count as f32 * btn_size + (nav_count - 1) as f32 * gap;
            let util_block_h = util_count as f32 * btn_size + (util_count - 1) as f32 * gap;
            let unified_h = pad * 2.0 + nav_block_h + divider_h + util_block_h;

            let collapsed_h = nav_count as f32 * 8.0 + 14.0;
            let avail_h = area_rect.height();

            if runtime.expand_anim < 0.25 {
                // Collapsed Qoder 12px dot-capsule
                let capsule_h = collapsed_h + (unified_h - collapsed_h) * runtime.expand_anim;
                let capsule = Rect::from_min_size(
                    Pos2::new(area_rect.min.x, area_rect.center().y - capsule_h * 0.5),
                    egui::vec2(cur_w, capsule_h),
                );
                paint_capsule(painter, capsule, &dock_colors, (cur_w * 0.5) as u8);
                let dot_step = 8.0;
                let start_y = capsule.center().y - ((nav_count - 1) as f32 * dot_step) * 0.5;
                let time = ui.input(|i| i.time) as f32;
                for (i, nav) in NavPage::ALL.iter().enumerate() {
                    let center = Pos2::new(capsule.center().x, start_y + i as f32 * dot_step);
                    let is_current = *nav == *page;
                    let dot_color = if *nav == NavPage::Home && status.connected {
                        if status.muted {
                            tokens.warn
                        } else {
                            tokens.success
                        }
                    } else if *nav == NavPage::Diagnostics && status.has_warning {
                        tokens.warn
                    } else if is_current {
                        dock_colors.ink
                    } else {
                        with_alpha(dock_colors.ink, 115)
                    };
                    if *nav == NavPage::Home && status.connected {
                        let breath = 0.5 + 0.5 * (time * 2.2).sin();
                        painter.circle_filled(
                            center,
                            3.6 + breath * 1.4,
                            with_alpha(dot_color, (70.0 * (1.0 - breath * 0.4)) as u8),
                        );
                    }
                    painter.circle_filled(center, if is_current { 2.3 } else { 1.8 }, dot_color);
                }
                return;
            }

            // Expanded dock geometry (interpolates smoothly between unified and split-capsule)
            let unified_top = (area_rect.center().y - unified_h * 0.5).max(area_rect.min.y + 4.0);
            let top_capsule_h = pad * 2.0 + nav_block_h;
            let bot_capsule_h = pad * 2.0 + util_block_h;

            let split_top_y = area_rect.min.y + 10.0;
            let split_bot_y =
                (area_rect.max.y - bot_capsule_h - 10.0).max(split_top_y + top_capsule_h + 24.0);

            let unified_bot_y = unified_top + pad + nav_block_h + divider_h - pad;

            let nav_cap_y = unified_top + (split_top_y - unified_top) * runtime.split_anim;
            let util_cap_y = unified_bot_y + (split_bot_y - unified_bot_y) * runtime.split_anim;

            let pulse_scale = 1.0 + runtime.press_pulse * 0.03;
            let pulse_expand = (cur_w * (pulse_scale - 1.0)) * 0.5;
            let pill_radius = if runtime.split_anim > 0.5 {
                12u8
            } else {
                (cur_w * 0.5).round().clamp(12.0, 24.0) as u8
            };

            if runtime.split_anim < 0.08 {
                let cap = Rect::from_min_size(
                    Pos2::new(area_rect.min.x - pulse_expand, unified_top - pulse_expand),
                    egui::vec2(cur_w + pulse_expand * 2.0, unified_h + pulse_expand * 2.0),
                );
                paint_capsule(painter, cap, &dock_colors, pill_radius);
            } else {
                let top_cap = Rect::from_min_size(
                    Pos2::new(area_rect.min.x - pulse_expand, nav_cap_y - pulse_expand),
                    egui::vec2(
                        cur_w + pulse_expand * 2.0,
                        top_capsule_h + pulse_expand * 2.0,
                    ),
                );
                let bot_cap = Rect::from_min_size(
                    Pos2::new(area_rect.min.x, util_cap_y),
                    egui::vec2(cur_w, bot_capsule_h),
                );
                // Subtle Qoder dashed vertical connector seam between split capsules
                if bot_cap.min.y > top_cap.max.y + 6.0 {
                    let seam_x = top_cap.center().x;
                    let mut y = top_cap.max.y + 5.0;
                    let seam_color =
                        with_alpha(tokens.border_secondary, (180.0 * runtime.split_anim) as u8);
                    while y < bot_cap.min.y - 5.0 {
                        let end = (y + 4.0).min(bot_cap.min.y - 5.0);
                        painter.line_segment(
                            [Pos2::new(seam_x, y), Pos2::new(seam_x, end)],
                            Stroke::new(1.0_f32, seam_color),
                        );
                        y += 9.0;
                    }
                }
                paint_capsule(painter, top_cap, &dock_colors, 12);
                paint_capsule(painter, bot_cap, &dock_colors, 12);
            }

            let btn_radius = (pill_radius as f32 - 4.0).clamp(7.0, 18.0) as u8;
            let nav_origin_y = nav_cap_y + pad;

            // FLIP-like smoothly sliding active indicator pill
            let indicator_y = nav_origin_y + runtime.active_index_anim * (btn_size + gap);
            let indicator_rect = Rect::from_min_size(
                Pos2::new(area_rect.min.x + pad, indicator_y),
                egui::vec2(btn_size, btn_size),
            );
            painter.rect_filled(
                indicator_rect,
                CornerRadius::same(btn_radius),
                dock_colors.active_pill,
            );

            // Navigation icons
            for (i, nav) in NavPage::ALL.iter().enumerate() {
                let btn_rect = Rect::from_min_size(
                    Pos2::new(
                        area_rect.min.x + pad,
                        nav_origin_y + i as f32 * (btn_size + gap),
                    ),
                    egui::vec2(btn_size, btn_size),
                );
                let resp = ui.interact(btn_rect, ui.id().with(("dock_nav", i)), Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    hovered_tooltip = Some((
                        Pos2::new(btn_rect.max.x + 10.0, btn_rect.center().y),
                        nav.label(),
                    ));
                }
                let is_active = *nav == *page;
                if !is_active && resp.hovered() {
                    painter.rect_filled(
                        btn_rect,
                        CornerRadius::same(btn_radius),
                        dock_colors.hover_pill,
                    );
                }
                if resp.clicked() && !is_active {
                    *page = *nav;
                    runtime.press_pulse = 1.0;
                }
                let ink = if is_active || resp.hovered() {
                    dock_colors.ink
                } else {
                    dock_colors.ink_idle
                };
                let icon_rect =
                    Rect::from_center_size(btn_rect.center(), Vec2::splat(16.0 * scale.min(1.22)));
                icons::paint(painter, icon_rect, nav.icon(), ink);

                // Live status badges on Home & Diagnostics
                if *nav == NavPage::Home && (status.running || status.muted) {
                    let dot_c = Pos2::new(btn_rect.max.x - 4.5, btn_rect.min.y + 4.5);
                    let dot_color = if status.connected && !status.muted {
                        tokens.success
                    } else {
                        tokens.warn
                    };
                    painter.circle_filled(dot_c, 3.3, dock_colors.surface);
                    painter.circle_filled(dot_c, 2.3, dot_color);
                } else if *nav == NavPage::Diagnostics && status.has_warning {
                    let dot_c = Pos2::new(btn_rect.max.x - 4.5, btn_rect.min.y + 4.5);
                    painter.circle_filled(dot_c, 3.3, dock_colors.surface);
                    painter.circle_filled(dot_c, 2.3, tokens.error);
                }
            }

            // Middle interactive divider (click = split/join, horizontal drag = resize 36..48px)
            let divider_center_y = if runtime.split_anim < 0.08 {
                unified_top + pad + nav_block_h + divider_h * 0.5
            } else {
                (nav_cap_y + top_capsule_h + util_cap_y) * 0.5
            };
            let divider_hit = Rect::from_center_size(
                Pos2::new(area_rect.min.x + cur_w * 0.5, divider_center_y),
                egui::vec2(cur_w, 12.0),
            );
            let div_resp = ui.interact(
                divider_hit,
                ui.id().with("dock_divider"),
                Sense::click_and_drag(),
            );
            if div_resp.hovered() || div_resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                hovered_tooltip = Some((
                    Pos2::new(divider_hit.max.x + 10.0, divider_hit.center().y),
                    "点击分体/合并 · 左右拖动调宽",
                ));
            }
            if div_resp.drag_started() {
                runtime.resizing = true;
            }
            if div_resp.dragged() {
                let new_w = clamp_dock_width(cfg.width + div_resp.drag_delta().x);
                if (new_w - cfg.width).abs() > 0.05 {
                    cfg.width = new_w;
                }
            }
            if div_resp.drag_stopped() {
                runtime.resizing = false;
                cfg.width = clamp_dock_width(cfg.width.round());
                output.config_changed = true;
            }
            if div_resp.clicked() {
                cfg.split = !cfg.split;
                output.config_changed = true;
            }
            let div_w = (20.0 * scale).min(cur_w - 10.0);
            let div_color = if div_resp.hovered() || div_resp.dragged() {
                dock_colors.divider_hover
            } else {
                dock_colors.divider
            };
            painter.line_segment(
                [
                    Pos2::new(divider_hit.center().x - div_w * 0.5, divider_center_y),
                    Pos2::new(divider_hit.center().x + div_w * 0.5, divider_center_y),
                ],
                Stroke::new(
                    if div_resp.hovered() { 1.8_f32 } else { 1.0_f32 },
                    div_color,
                ),
            );

            // Bottom utility controls: Quick Mute, Light/Dark Switch, Brand / Dock Menu
            let util_origin_y = util_cap_y + pad;
            let util_items = [
                (
                    if status.muted {
                        Icon::MicOff
                    } else {
                        Icon::Mic
                    },
                    if status.muted {
                        "取消静音"
                    } else {
                        "快速静音"
                    },
                    if status.muted {
                        Some(tokens.warn)
                    } else {
                        None
                    },
                ),
                (
                    match color_mode {
                        ColorMode::Dark => Icon::Sun,
                        ColorMode::Light => Icon::Moon,
                        ColorMode::Auto => {
                            if tokens.is_dark {
                                Icon::Sun
                            } else {
                                Icon::Moon
                            }
                        }
                    },
                    if tokens.is_dark {
                        "切换浅色"
                    } else {
                        "切换深色"
                    },
                    None,
                ),
            ];

            for (idx, (ic, tip, tint)) in util_items.iter().enumerate() {
                let r = Rect::from_min_size(
                    Pos2::new(
                        area_rect.min.x + pad,
                        util_origin_y + idx as f32 * (btn_size + gap),
                    ),
                    egui::vec2(btn_size, btn_size),
                );
                let resp = ui.interact(r, ui.id().with(("dock_util", idx)), Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    hovered_tooltip = Some((Pos2::new(r.max.x + 10.0, r.center().y), *tip));
                    painter.rect_filled(r, CornerRadius::same(btn_radius), dock_colors.hover_pill);
                }
                if idx == 0 && status.muted {
                    painter.rect_filled(
                        r,
                        CornerRadius::same(btn_radius),
                        with_alpha(tokens.warn, 48),
                    );
                }
                if resp.clicked() {
                    if idx == 0 {
                        output.toggle_mute = true;
                    } else {
                        output.toggle_light_dark = true;
                    }
                }
                let color = tint.unwrap_or(if resp.hovered() {
                    dock_colors.ink
                } else {
                    dock_colors.ink_idle
                });
                icons::paint(
                    painter,
                    Rect::from_center_size(r.center(), Vec2::splat(15.0 * scale.min(1.2))),
                    *ic,
                    color,
                );
            }

            // Bottom brand emblem / Dock Quick-Settings trigger
            let brand_rect = Rect::from_min_size(
                Pos2::new(
                    area_rect.min.x + pad,
                    util_origin_y + 2.0 * (btn_size + gap),
                ),
                egui::vec2(btn_size, btn_size),
            );
            popover_anchor = Pos2::new(
                brand_rect.max.x + 10.0,
                (brand_rect.center().y - 110.0).clamp(
                    viewport.min.y + 16.0,
                    (viewport.max.y - 250.0).max(viewport.min.y + 16.0),
                ),
            );
            let brand_resp =
                ui.interact(brand_rect, ui.id().with("dock_brand_menu"), Sense::click());
            if brand_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                hovered_tooltip = Some((
                    Pos2::new(brand_rect.max.x + 10.0, brand_rect.center().y),
                    "Dock 快捷设置",
                ));
            }
            if brand_resp.clicked() {
                runtime.popover_open = !runtime.popover_open;
            }
            if runtime.popover_open {
                painter.rect_stroke(
                    brand_rect.expand(1.5),
                    CornerRadius::same((btn_radius as f32 + 1.0) as u8),
                    Stroke::new(1.5_f32, tokens.primary),
                    StrokeKind::Outside,
                );
            }
            icons::paint_brand_emblem(
                painter,
                brand_rect.shrink(2.0),
                tokens,
                status.connected,
                status.muted,
            );

            let _ = avail_h;
        });

    // Qoder-style high-contrast floating tooltip beside hovered dock icon
    if !runtime.popover_open {
        if let Some((pos, text)) = hovered_tooltip {
            egui::Area::new(egui::Id::new("qoder_dock_tooltip"))
                .order(Order::Tooltip)
                .fixed_pos(Pos2::new(pos.x, pos.y - 13.0))
                .interactable(false)
                .show(ctx, |ui| {
                    let (bg, fg, border) = if tokens.is_dark {
                        (tokens.bg_elevated, tokens.text, tokens.border_tertiary)
                    } else {
                        (
                            tokens.bg_highlight,
                            tokens.text_on_primary,
                            Color32::TRANSPARENT,
                        )
                    };
                    egui::Frame::default()
                        .fill(bg)
                        .stroke(Stroke::new(1.0_f32, border))
                        .corner_radius(CornerRadius::same(7))
                        .inner_margin(egui::Margin::symmetric(9, 5))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(text)
                                    .font(FontId::proportional(12.0))
                                    .color(fg),
                            );
                        });
                });
        }
    }

    // Floating Frosted Dock Quick-Settings Popover
    if runtime.popover_open {
        let popover_resp = egui::Area::new(egui::Id::new("qoder_dock_popover"))
            .order(Order::Foreground)
            .fixed_pos(popover_anchor)
            .interactable(true)
            .show(ctx, |ui| {
                egui::Frame::default()
                    .fill(tokens.bg_elevated)
                    .stroke(Stroke::new(1.0_f32, tokens.border_secondary))
                    .corner_radius(CornerRadius::same(14))
                    .shadow(egui::Shadow {
                        offset: [0, 10],
                        blur: 24,
                        spread: 0,
                        color: Color32::from_rgba_unmultiplied(
                            0,
                            0,
                            0,
                            if tokens.is_dark { 140 } else { 42 },
                        ),
                    })
                    .inner_margin(egui::Margin::same(14))
                    .show(ui, |ui| {
                        ui.set_width(248.0);
                        ui.spacing_mut().slider_width = 136.0;
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("悬浮 Dock 设置")
                                    .size(13.5)
                                    .strong()
                                    .color(tokens.text),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if widgets::action_button(
                                        ui,
                                        tokens,
                                        Some(Icon::Close),
                                        "",
                                        widgets::BtnKind::Ghost,
                                        egui::vec2(24.0, 24.0),
                                    )
                                    .clicked()
                                    {
                                        runtime.popover_open = false;
                                    }
                                },
                            );
                        });
                        ui.add_space(6.0);
                        widgets::dashed_divider(ui, tokens);
                        ui.add_space(8.0);

                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("自动隐藏胶囊")
                                    .size(12.5)
                                    .color(tokens.text),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if widgets::qoder_switch(
                                        ui,
                                        tokens,
                                        "pop_autohide",
                                        &mut cfg.auto_hide,
                                    )
                                    .changed()
                                    {
                                        output.config_changed = true;
                                    }
                                },
                            );
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("分体胶囊模式")
                                    .size(12.5)
                                    .color(tokens.text),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if widgets::qoder_switch(
                                        ui,
                                        tokens,
                                        "pop_split",
                                        &mut cfg.split,
                                    )
                                    .changed()
                                    {
                                        output.config_changed = true;
                                    }
                                },
                            );
                        });
                        ui.add_space(8.0);
                        widgets::dashed_divider(ui, tokens);
                        ui.add_space(8.0);

                        ui.label(
                            egui::RichText::new("Dock 外观")
                                .size(11.5)
                                .color(tokens.text_tertiary),
                        );
                        ui.add_space(4.0);
                        if widgets::segmented_control(
                            ui,
                            tokens,
                            &mut cfg.appearance,
                            &[
                                (DockAppearance::App, "跟随", None),
                                (DockAppearance::Light, "浅色", None),
                                (DockAppearance::Dark, "深色", None),
                            ],
                        ) {
                            output.config_changed = true;
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("宽度")
                                    .size(12.0)
                                    .color(tokens.text_secondary),
                            );
                            let slider = ui.add(
                                egui::Slider::new(&mut cfg.width, MIN_DOCK_WIDTH..=MAX_DOCK_WIDTH)
                                    .step_by(1.0)
                                    .fixed_decimals(0)
                                    .suffix(" px"),
                            );
                            if slider.drag_stopped() || (slider.changed() && !slider.dragged()) {
                                output.config_changed = true;
                            }
                        });
                    });
            });

        // Close popover on click outside both popover and dock area.
        if ctx.input(|i| i.pointer.any_pressed()) {
            if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                if !popover_resp.response.rect.contains(pos) && !area_rect.contains(pos) {
                    runtime.popover_open = false;
                }
            }
        }
    }

    output
}

fn paint_capsule(
    painter: &egui::Painter,
    rect: Rect,
    colors: &super::theme::DockColors,
    radius: u8,
) {
    let cr = CornerRadius::same(radius);
    let shadow_rect = rect.translate(egui::vec2(0.0, 2.5)).expand(1.5);
    painter.rect_filled(
        shadow_rect,
        CornerRadius::same(radius.saturating_add(2)),
        colors.shadow,
    );
    painter.rect_filled(rect, cr, colors.surface_glass);
    painter.rect_stroke(
        rect,
        cr,
        Stroke::new(1.0_f32, colors.border),
        StrokeKind::Inside,
    );

    // Paint specular edge glints strictly inside the flat horizontal segment of the capsule.
    let inset = radius as f32 + 1.0;
    if rect.width() > inset * 2.0 + 4.0 {
        painter.line_segment(
            [
                Pos2::new(rect.min.x + inset, rect.min.y + 1.0),
                Pos2::new(rect.max.x - inset, rect.min.y + 1.0),
            ],
            Stroke::new(1.0_f32, colors.specular_top),
        );
        painter.line_segment(
            [
                Pos2::new(rect.min.x + inset, rect.max.y - 1.0),
                Pos2::new(rect.max.x - inset, rect.max.y - 1.0),
            ],
            Stroke::new(1.0_f32, colors.specular_bottom),
        );
    }
}
