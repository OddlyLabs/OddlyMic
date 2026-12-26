use crate::{
    audio,
    output::{Backend, Output},
    receiver::{Receiver, Stats},
    usb,
};
use anyhow::{Context, Result};

mod dock;
mod icons;
mod theme;
mod widgets;

use dock::{
    clamp_dock_width, DockConfig, DockRuntime, DockStatus, NavPage, MAX_DOCK_WIDTH, MIN_DOCK_WIDTH,
};
use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke};
use icons::Icon;
use oddlymic_core::datagram::Transport;
use oddlymic_core::protocol::{generate_key, parse_key};
use oddlymic_core::{
    discovery::{DiscoveryServer, PORT as DISCOVERY_PORT},
    pairing::Invitation,
    pairing_qr::PairingQr,
};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use theme::{ColorMode, DockAppearance, ThemeFamily, ThemeTokens};
use widgets::BtnKind;

#[derive(Clone, Serialize, Deserialize)]
struct Settings {
    bind: String,
    key: String,
    device: String,
    #[serde(default)]
    backend: Backend,
    #[serde(default)]
    udp: bool,
    #[serde(default)]
    opus: bool,
    #[serde(default = "discovery_default")]
    discovery: bool,
    #[serde(default)]
    usb_enabled: bool,
    #[serde(default)]
    usb_serial: String,
    #[serde(default)]
    adb_path: String,
    #[serde(default = "default_gain")]
    gain: u16,
    #[serde(default)]
    muted: bool,
    #[serde(default)]
    theme_family: ThemeFamily,
    #[serde(default)]
    color_mode: ColorMode,
    #[serde(default)]
    dock_appearance: DockAppearance,
    #[serde(default)]
    dock_auto_hide: bool,
    #[serde(default)]
    dock_split: bool,
    #[serde(default = "default_dock_width")]
    dock_width: f32,
}

fn default_gain() -> u16 {
    100
}

fn discovery_default() -> bool {
    true
}

fn default_dock_width() -> f32 {
    MIN_DOCK_WIDTH
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            bind: "0.0.0.0:48763".into(),
            key: generate_key(),
            device: String::new(),
            backend: Backend::VirtualCable,
            udp: false,
            opus: false,
            discovery: true,
            usb_enabled: false,
            usb_serial: String::new(),
            adb_path: String::new(),
            gain: 100,
            muted: false,
            theme_family: ThemeFamily::default(),
            color_mode: ColorMode::default(),
            dock_appearance: DockAppearance::default(),
            dock_auto_hide: false,
            dock_split: false,
            dock_width: MIN_DOCK_WIDTH,
        }
    }
}

impl Settings {
    fn load_from_slice(bytes: &[u8]) -> Result<Self> {
        let mut value: serde_json::Value =
            serde_json::from_slice(bytes).context("配置文件格式错误")?;
        if let Some(blob) = value.get_mut("key_dpapi") {
            #[cfg(windows)]
            {
                let protected: Vec<u8> =
                    serde_json::from_value(blob.take()).context("配对数据格式错误")?;
                let key = String::from_utf8(crate::settings_file::protect(&protected, false)?)?;
                value["key"] = key.into();
            }
            #[cfg(not(windows))]
            {
                let _ = blob;
                anyhow::bail!("请在原 Windows 账户中恢复配对设置");
            }
        }
        let mut settings: Self = serde_json::from_value(value).context("配置文件缺少必要字段")?;
        parse_key(&settings.key).context("配对密钥格式错误")?;
        settings
            .bind
            .parse::<std::net::SocketAddr>()
            .context("监听地址格式错误")?;
        settings.normalize();
        Ok(settings)
    }

    fn read(path: &std::path::Path) -> Result<Self> {
        match std::fs::read(path) {
            Ok(bytes) => Self::load_from_slice(&bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).context("读取现有设置失败"),
        }
    }

    // A theme or volume change must not commit an incomplete connection form.
    fn with_saved_connection(&self, saved: &Self) -> Self {
        Self {
            bind: saved.bind.clone(),
            key: saved.key.clone(),
            device: saved.device.clone(),
            backend: saved.backend,
            udp: saved.udp,
            opus: saved.opus,
            discovery: saved.discovery,
            usb_enabled: saved.usb_enabled,
            usb_serial: saved.usb_serial.clone(),
            ..self.clone()
        }
    }

    fn persist(&self, path: &std::path::Path, adb: &str) -> Result<()> {
        self.bind
            .parse::<std::net::SocketAddr>()
            .context("请检查监听地址和端口")?;
        parse_key(&self.key).context("配对密钥应为 64 位十六进制字符")?;
        let mut value = serde_json::to_value(self)?;
        #[cfg(windows)]
        {
            value["key_dpapi"] =
                crate::settings_file::protect(self.key.trim().as_bytes(), true)?.into();
            value.as_object_mut().unwrap().remove("key");
        }
        value["adb_path"] = adb.into();
        crate::settings_file::replace(path, &serde_json::to_vec_pretty(&value)?)
    }

    fn normalize(&mut self) {
        self.gain = self.gain.min(300);
        self.opus &= self.udp;
        self.dock_width = clamp_dock_width(self.dock_width);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BannerKind {
    Info,
    Success,
    Warn,
    Error,
}

struct App {
    settings: Settings,
    saved: Settings,
    key_draft: String,
    load_error: Option<String>,
    devices: Vec<String>,
    receiver: Option<Receiver>,
    output: Option<Output>,
    discovery: Option<DiscoveryServer>,
    usb: Option<usb::Manager>,
    usb_config: Option<(String, String, u16)>,
    applied_adb_path: String,
    banner_text: String,
    banner_kind: BannerKind,
    banner_at: Instant,
    show_key: bool,
    pairing_qr: Option<PairingQr>,
    last_audio_retry: Instant,
    in_hold: theme::PeakHold,
    out_hold: theme::PeakHold,
    active_page: NavPage,
    dock_runtime: DockRuntime,
    applied_theme_key: Option<(ThemeFamily, bool)>,
    tokens: ThemeTokens,
}

fn settings_path() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("OddlyMic/settings.json")
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, auto_start: bool) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        let (mut settings, load_error) = match Settings::read(&settings_path()) {
            Ok(settings) => (settings, None),
            Err(e) => (Settings::default(), Some(format!("{e:#}"))),
        };
        let devices = audio::devices().unwrap_or_default();
        if settings.device.is_empty() {
            settings.device = devices
                .iter()
                .find(|s| s.to_lowercase().contains("cable input"))
                .cloned()
                .unwrap_or_default();
        }
        let system_dark = cc.egui_ctx.system_theme() == Some(egui::Theme::Dark);
        let tokens = ThemeTokens::resolve(settings.theme_family, settings.color_mode, system_dark);
        theme::apply_theme(&cc.egui_ctx, &tokens);

        let applied_adb_path = settings.adb_path.clone();
        let mut dock_runtime = DockRuntime::default();
        if settings.dock_auto_hide {
            dock_runtime.expand_anim = 0.0;
        }
        if settings.dock_split {
            dock_runtime.split_anim = 1.0;
        }

        let mut app = Self {
            saved: settings.clone(),
            key_draft: settings.key.clone(),
            load_error,
            settings,
            devices,
            receiver: None,
            output: None,
            discovery: None,
            usb: None,
            usb_config: None,
            applied_adb_path,
            banner_text: String::new(),
            banner_kind: BannerKind::Info,
            banner_at: Instant::now() - Duration::from_secs(20),
            show_key: false,
            pairing_qr: None,
            last_audio_retry: Instant::now(),
            in_hold: Default::default(),
            out_hold: Default::default(),
            active_page: NavPage::Home,
            dock_runtime,
            applied_theme_key: Some((tokens.family, tokens.is_dark)),
            tokens,
        };
        if auto_start && app.load_error.is_none() {
            app.begin();
        }
        app
    }

    fn notify(&mut self, kind: BannerKind, text: impl Into<String>) {
        self.banner_kind = kind;
        self.banner_text = text.into();
        self.banner_at = Instant::now();
    }

    fn sync_theme(&mut self, ctx: &egui::Context) {
        let system_dark = ctx.system_theme() == Some(egui::Theme::Dark);
        let is_dark = self.settings.color_mode.is_dark(system_dark);
        let key = (self.settings.theme_family, is_dark);
        if self.applied_theme_key != Some(key) {
            self.tokens = ThemeTokens::for_variant(key.0, key.1);
            theme::apply_theme(ctx, &self.tokens);
            self.applied_theme_key = Some(key);
        }
    }

    fn save_settings(&self) -> Result<()> {
        self.settings
            .with_saved_connection(&self.saved)
            .persist(&settings_path(), &self.applied_adb_path)
    }

    fn save_connection(&mut self) -> Result<()> {
        self.settings
            .persist(&settings_path(), &self.applied_adb_path)?;
        self.saved = self.settings.clone();
        Ok(())
    }

    fn save_key(&mut self) -> Result<()> {
        let mut next = self.settings.with_saved_connection(&self.saved);
        next.key = self.key_draft.trim().to_owned();
        next.persist(&settings_path(), &self.applied_adb_path)?;
        self.key_draft = next.key.clone();
        self.settings.key = next.key.clone();
        self.saved = next;
        self.pairing_qr = None;
        Ok(())
    }

    fn check_key_draft(&self) -> Result<()> {
        anyhow::ensure!(
            self.key_draft == self.settings.key,
            "请先在配对页保存或撤销密钥修改"
        );
        Ok(())
    }

    fn begin(&mut self) {
        let result = (|| -> Result<()> {
            anyhow::ensure!(
                self.settings.backend == Backend::NativeDriver || !self.settings.device.is_empty(),
                "请先选择 CABLE Input 或其他输出设备。"
            );
            self.check_key_draft()?;
            let key = parse_key(&self.settings.key)?;
            let address: std::net::SocketAddr = self
                .settings
                .bind
                .parse()
                .context("监听地址应为 IP:端口，例如 0.0.0.0:48763")?;
            if self.settings.usb_enabled {
                anyhow::ensure!(
                    !self.settings.udp
                        && address.is_ipv4()
                        && (address.ip().is_loopback() || address.ip().is_unspecified()),
                    "USB 模式需使用 TCP，且监听地址为 127.0.0.1 或 0.0.0.0"
                );
                anyhow::ensure!(
                    !self.settings.usb_serial.is_empty(),
                    "请先选择用于 USB 的手机"
                );
            }
            let receiver = Receiver::start_controlled(
                address,
                key,
                None,
                Transport::from_flags(self.settings.udp, self.settings.opus),
                self.settings.gain,
                self.settings.muted,
            )?;
            let output = Output::start(
                self.settings.backend,
                &self.settings.device,
                receiver.buffer.clone(),
            );
            self.save_connection()?;
            let discovery = if self.settings.discovery {
                match DiscoveryServer::start(
                    std::net::SocketAddr::new(receiver.address.ip(), DISCOVERY_PORT),
                    receiver.address.port(),
                    Transport::from_flags(self.settings.udp, self.settings.opus),
                    key,
                ) {
                    Ok(server) => Some(server),
                    Err(error) => {
                        self.notify(
                            BannerKind::Warn,
                            format!(
                                "音频已就绪，但局域网发现不可用：{error}。请在手机上填写电脑 IP。"
                            ),
                        );
                        None
                    }
                }
            } else {
                None
            };
            self.discovery = discovery;
            self.receiver = Some(receiver);
            match output {
                Ok(output) => self.output = Some(output),
                Err(error) => self.notify(
                    BannerKind::Warn,
                    format!("已开始接收；音频设备暂不可用，将自动重试：{error:#}"),
                ),
            }
            Ok(())
        })();
        match result {
            Err(error) => self.notify(BannerKind::Error, format!("{error:#}")),
            Ok(())
                if self.output.is_some()
                    && (!self.settings.discovery || self.discovery.is_some()) =>
            {
                self.notify(
                    BannerKind::Success,
                    "已就绪。请在手机上导入配对码，然后开始连接。",
                );
            }
            Ok(()) => {}
        }
    }

    fn stop(&mut self) {
        self.usb = None;
        self.usb_config = None;
        self.discovery = None;
        self.output = None;
        self.receiver = None;
        self.notify(BannerKind::Info, "已停止接收");
    }

    fn toggle_mute(&mut self) {
        self.settings.muted = !self.settings.muted;
        if let Some(receiver) = &self.receiver {
            receiver.set_muted(self.settings.muted);
        }
        if let Err(error) = self.save_settings() {
            self.notify(
                BannerKind::Warn,
                format!("静音已生效，但无法保存：{error:#}"),
            );
        }
    }

    fn toggle_light_dark(&mut self) {
        self.settings.color_mode = if self.tokens.is_dark {
            ColorMode::Light
        } else {
            ColorMode::Dark
        };
        let _ = self.save_settings();
    }

    fn pairing_code(&self) -> Result<String> {
        self.check_key_draft()?;
        let address: std::net::SocketAddr = self
            .receiver
            .as_ref()
            .map(|r| Ok(r.address))
            .unwrap_or_else(|| self.settings.bind.parse().context("监听地址应为 IP:端口"))?;
        anyhow::ensure!(
            address.port() != 0,
            "自动分配端口时，请先开始接收再复制配对码"
        );
        let host = if self.settings.usb_enabled {
            Some(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST))
        } else if self.settings.discovery {
            anyhow::ensure!(address.is_ipv4(), "局域网自动发现需要 IPv4 监听地址");
            anyhow::ensure!(
                self.receiver.is_none() || self.discovery.is_some(),
                "局域网发现启动失败；请停止并检查发现端口，或改用电脑 IP 和密钥配对"
            );
            None
        } else {
            oddlymic_core::pairing::validate_host(address.ip())
                .context("手动配对码需要把监听地址设为本机局域网 IP，或开启局域网发现")?;
            Some(address.ip())
        };
        Ok(Invitation {
            host,
            port: address.port(),
            transport: Transport::from_flags(self.settings.udp, self.settings.opus),
            key: parse_key(&self.settings.key)?,
        }
        .encode())
    }

    fn sync_usb(&mut self) {
        let port = self
            .receiver
            .as_ref()
            .map(|r| r.address.port())
            .or_else(|| {
                self.settings
                    .bind
                    .parse::<std::net::SocketAddr>()
                    .ok()
                    .map(|a| a.port())
            });
        let config = if self.settings.usb_enabled {
            port.filter(|p| *p != 0).map(|p| {
                (
                    self.applied_adb_path.clone(),
                    if self.receiver.is_some() {
                        self.settings.usb_serial.clone()
                    } else {
                        String::new()
                    },
                    p,
                )
            })
        } else {
            None
        };
        if config == self.usb_config {
            return;
        }
        self.usb = None;
        self.usb_config = config.clone();
        if let Some((adb, serial, port)) = config {
            match usb::Manager::start(usb::adb_path(&adb), serial, port) {
                Ok(manager) => self.usb = Some(manager),
                Err(error) => {
                    self.notify(BannerKind::Error, format!("无法启动 USB 管理：{error:#}"))
                }
            }
        }
    }

    fn copy_pairing_code(&mut self, ctx: &egui::Context) {
        match self.pairing_code().and_then(|code| {
            self.save_connection()?;
            Ok(code)
        }) {
            Ok(code) => {
                ctx.copy_text(code);
                self.notify(
                    BannerKind::Success,
                    "配对码已复制。请只导入到自己的手机，其中包含配对密钥。",
                );
            }
            Err(error) => self.notify(BannerKind::Error, format!("{error:#}")),
        }
    }

    fn open_pairing_qr(&mut self) {
        match self.pairing_code().and_then(|code| {
            let qr = PairingQr::new(&code)?;
            self.save_connection()?;
            Ok(qr)
        }) {
            Ok(qr) => self.pairing_qr = Some(qr),
            Err(error) => self.notify(BannerKind::Error, format!("{error:#}")),
        }
    }

    fn transport_summary(&self) -> &'static str {
        if self.settings.usb_enabled {
            "USB · ADB TCP"
        } else if self.settings.opus {
            "Wi-Fi · UDP Opus"
        } else if self.settings.udp {
            "Wi-Fi · UDP PCM"
        } else {
            "Wi-Fi · TCP"
        }
    }

    fn backend_summary(&self) -> String {
        match self.settings.backend {
            Backend::NativeDriver => "OddlyMic Microphone 原生驱动".into(),
            Backend::VirtualCable => {
                if self.settings.device.is_empty() {
                    "虚拟线缆（未选择设备）".into()
                } else {
                    self.settings.device.clone()
                }
            }
        }
    }

    fn render_banner(&self, ui: &mut egui::Ui, tokens: &ThemeTokens) {
        let elapsed = self.banner_at.elapsed();
        if self.banner_text.is_empty() || elapsed > Duration::from_secs(10) {
            return;
        }
        let fade = (1.0 - (elapsed.as_secs_f32() - 8.0).max(0.0) / 2.0).clamp(0.0, 1.0);
        let (accent, bg, border, icon) = match self.banner_kind {
            BannerKind::Success => (
                tokens.success,
                tokens.success_bg,
                tokens.success_border,
                Icon::Check,
            ),
            BannerKind::Warn => (
                tokens.warn,
                tokens.warn_bg,
                tokens.warn_border,
                Icon::Warning,
            ),
            BannerKind::Error => (
                tokens.error,
                tokens.error_bg,
                tokens.error_border,
                Icon::Warning,
            ),
            BannerKind::Info => (tokens.info, tokens.info_bg, tokens.info_border, Icon::Mic),
        };
        egui::Frame::default()
            .fill(bg.gamma_multiply(fade))
            .stroke(Stroke::new(1.0_f32, border.gamma_multiply(fade)))
            .corner_radius(CornerRadius::same(10))
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    let (icon_rect, _) =
                        ui.allocate_exact_size(egui::vec2(15.0, 15.0), egui::Sense::hover());
                    icons::paint(ui.painter(), icon_rect, icon, accent.gamma_multiply(fade));
                    ui.label(
                        RichText::new(&self.banner_text)
                            .size(12.5)
                            .color(tokens.text.gamma_multiply(fade)),
                    );
                });
            });
    }

    fn render_header(
        &mut self,
        ui: &mut egui::Ui,
        tokens: &ThemeTokens,
        status: Option<&Stats>,
        running: bool,
        connected: bool,
        output_ready: bool,
    ) {
        let (status_text, dot_color, pill_bg, pill_border, pulse) = if running && !output_ready {
            (
                "等待音频设备",
                tokens.warn,
                tokens.warn_bg,
                tokens.warn_border,
                false,
            )
        } else if connected && self.settings.muted {
            (
                "已连接 · 本机静音",
                tokens.warn,
                tokens.warn_bg,
                tokens.warn_border,
                false,
            )
        } else if connected {
            (
                "正在推流",
                tokens.success,
                tokens.success_bg,
                tokens.success_border,
                true,
            )
        } else if running {
            (
                "等待手机连接…",
                tokens.warn,
                tokens.warn_bg,
                tokens.warn_border,
                true,
            )
        } else {
            (
                "未在接收",
                tokens.text_tertiary,
                tokens.fill_tertiary,
                tokens.border_tertiary,
                false,
            )
        };

        ui.horizontal(|ui| {
            let (emblem_rect, _) =
                ui.allocate_exact_size(egui::vec2(30.0, 30.0), egui::Sense::hover());
            icons::paint_brand_emblem(
                ui.painter(),
                emblem_rect,
                tokens,
                connected,
                self.settings.muted,
            );
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("OddlyMic")
                            .size(16.0)
                            .strong()
                            .color(tokens.text),
                    );
                    ui.label(RichText::new("/").size(13.0).color(tokens.text_quaternary));
                    ui.label(
                        RichText::new(self.active_page.label())
                            .size(13.5)
                            .strong()
                            .color(tokens.text_secondary),
                    );
                });
                let sub = if let Some(s) = status.filter(|s| s.connected) {
                    format!("{} · {} 帧", s.peer, s.frames)
                } else {
                    self.active_page.subtitle().to_owned()
                };
                ui.label(RichText::new(sub).size(11.5).color(tokens.text_tertiary));
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if running {
                    if widgets::action_button(
                        ui,
                        tokens,
                        Some(Icon::Stop),
                        "停止接收",
                        BtnKind::DangerSolid,
                        egui::vec2(118.0, 34.0),
                    )
                    .clicked()
                    {
                        self.stop();
                    }
                } else if widgets::action_button(
                    ui,
                    tokens,
                    Some(Icon::Play),
                    "开始接收",
                    BtnKind::Primary,
                    egui::vec2(118.0, 34.0),
                )
                .clicked()
                {
                    self.begin();
                }

                ui.add_space(4.0);
                widgets::status_pill(
                    ui,
                    tokens,
                    status_text,
                    dot_color,
                    pill_bg,
                    pill_border,
                    pulse,
                );
            });
        });
    }

    fn render_levels_card(
        &mut self,
        ui: &mut egui::Ui,
        tokens: &ThemeTokens,
        status: Option<&Stats>,
    ) {
        widgets::section_card(
            ui,
            tokens,
            "实时音频与增益",
            "本机电平监控、静音切换与 0–300% 增益调节（运行中可实时调整）",
            |ui| {
                let inp = status.map_or(0.0, |s| s.peak);
                let out = status.map_or(0.0, |s| s.output_peak);
                let ih = self.in_hold.update(inp);
                let oh = self.out_hold.update(out);
                widgets::level_meter(ui, tokens, "输入", inp, ih);
                ui.add_space(2.0);
                widgets::level_meter(ui, tokens, "输出", out, oh);
                ui.add_space(8.0);
                widgets::dashed_divider(ui, tokens);
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    let mut muted = self.settings.muted;
                    let mute_sw = widgets::qoder_switch(ui, tokens, "home_mute_switch", &mut muted);
                    if mute_sw.changed() {
                        self.settings.muted = muted;
                        if let Some(receiver) = &self.receiver {
                            receiver.set_muted(self.settings.muted);
                        }
                        if let Err(error) = self.save_settings() {
                            self.notify(
                                BannerKind::Warn,
                                format!("静音已生效，但无法保存：{error:#}"),
                            );
                        }
                    }
                    ui.label(
                        RichText::new(if self.settings.muted {
                            "已静音"
                        } else {
                            "本机静音"
                        })
                        .size(13.0)
                        .color(if self.settings.muted {
                            tokens.warn
                        } else {
                            tokens.text
                        }),
                    );

                    ui.add_space(16.0);
                    ui.label(
                        RichText::new("增益")
                            .size(13.0)
                            .color(tokens.text_secondary),
                    );
                    let gain =
                        ui.add(egui::Slider::new(&mut self.settings.gain, 0..=300).suffix(" %"));
                    if gain.changed() {
                        if let Some(receiver) = &self.receiver {
                            let _ = receiver.set_gain(self.settings.gain);
                        }
                    }
                    if gain.drag_stopped() || (gain.changed() && !gain.dragged()) {
                        if let Err(error) = self.save_settings() {
                            self.notify(BannerKind::Warn, format!("无法保存增益：{error:#}"));
                        }
                    }
                    if self.settings.gain != 100
                        && widgets::action_button(
                            ui,
                            tokens,
                            None,
                            "重置",
                            BtnKind::Secondary,
                            egui::vec2(52.0, 26.0),
                        )
                        .clicked()
                    {
                        self.settings.gain = 100;
                        if let Some(receiver) = &self.receiver {
                            let _ = receiver.set_gain(100);
                        }
                        let _ = self.save_settings();
                    }
                });

                if let Some(s) = status.filter(|s| s.clipped_samples > 0) {
                    ui.add_space(6.0);
                    egui::Frame::default()
                        .fill(tokens.error_bg)
                        .stroke(Stroke::new(1.0_f32, tokens.error_border))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(egui::Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let (r, _) = ui.allocate_exact_size(
                                    egui::vec2(14.0, 14.0),
                                    egui::Sense::hover(),
                                );
                                icons::paint(ui.painter(), r, Icon::Warning, tokens.error);
                                ui.label(
                                    RichText::new(format!(
                                        "已削波 {} 个采样，若声音失真请适当降低增益。",
                                        s.clipped_samples
                                    ))
                                    .size(12.0)
                                    .color(tokens.error),
                                );
                            });
                        });
                }
            },
        );
    }

    fn render_pairing_actions_card(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        tokens: &ThemeTokens,
    ) {
        widgets::section_card(
            ui,
            tokens,
            "快捷配对",
            "在手机端扫描二维码或导入配对码即可同步连接参数与密钥",
            |ui| {
                ui.horizontal(|ui| {
                    let w = ((ui.available_width() - 8.0) * 0.5).max(130.0);
                    if widgets::action_button(
                        ui,
                        tokens,
                        Some(Icon::Copy),
                        "复制配对码",
                        BtnKind::Raised,
                        egui::vec2(w, 36.0),
                    )
                    .clicked()
                    {
                        self.copy_pairing_code(ctx);
                    }
                    if widgets::action_button(
                        ui,
                        tokens,
                        Some(Icon::QrCode),
                        "显示配对二维码",
                        BtnKind::Primary,
                        egui::vec2(w, 36.0),
                    )
                    .clicked()
                    {
                        self.open_pairing_qr();
                    }
                });
                if let Some(discovery) = &self.discovery {
                    ui.add_space(6.0);
                    widgets::hint(
                        ui,
                        tokens,
                        format!("已配对设备发现服务：{}", discovery.address()),
                    );
                }
                if let Some(usb) = &self.usb {
                    let msg = usb.status.lock().unwrap().message.clone();
                    if !msg.is_empty() {
                        ui.add_space(4.0);
                        widgets::hint(ui, tokens, format!("USB 状态：{msg}"));
                    }
                }
            },
        );
    }

    fn render_home_page(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        tokens: &ThemeTokens,
        status: Option<&Stats>,
    ) {
        self.render_levels_card(ui, tokens, status);
        ui.add_space(10.0);
        self.render_pairing_actions_card(ctx, ui, tokens);
        ui.add_space(10.0);

        widgets::section_card(
            ui,
            tokens,
            "当前链路概览",
            "快速核对输出设备、传输协议与实时缓冲状态",
            |ui| {
                let avail = (ui.available_width() - 16.0).max(320.0);
                let w0 = (avail * 0.44).floor();
                let w1 = (avail * 0.28).floor();
                let w2 = (avail - w0 - w1).max(100.0);
                ui.horizontal(|ui| {
                    ui.allocate_ui(egui::vec2(w0, 58.0), |ui| {
                        widgets::metric_tile(ui, tokens, "输出后端", &self.backend_summary(), None);
                    });
                    ui.allocate_ui(egui::vec2(w1, 58.0), |ui| {
                        widgets::metric_tile(
                            ui,
                            tokens,
                            "传输方式",
                            self.transport_summary(),
                            Some(tokens.primary_text),
                        );
                    });
                    let listen = self
                        .receiver
                        .as_ref()
                        .map(|r| r.address.to_string())
                        .unwrap_or_else(|| self.settings.bind.clone());
                    ui.allocate_ui(egui::vec2(w2, 58.0), |ui| {
                        widgets::metric_tile(ui, tokens, "监听地址", &listen, None);
                    });
                });

                if let Some(receiver) = &self.receiver {
                    let buf = receiver.buffer.snapshot();
                    ui.add_space(8.0);
                    widgets::dashed_divider(ui, tokens);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        widgets::hint(
                            ui,
                            tokens,
                            format!(
                                "缓冲 {} ms · 时钟 {:.0} ppm · 欠载 {} · 丢弃 {}",
                                buf.queued_samples / 48,
                                buf.drift_ppm,
                                buf.underruns,
                                buf.dropped
                            ),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if widgets::action_button(
                                ui,
                                tokens,
                                Some(Icon::Activity),
                                "详细诊断",
                                BtnKind::Ghost,
                                egui::vec2(86.0, 26.0),
                            )
                            .clicked()
                            {
                                self.active_page = NavPage::Diagnostics;
                            }
                        });
                    });
                } else {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        widgets::hint(ui, tokens, "需要调整输出设备、Wi-Fi/USB 或传输协议？");
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if widgets::action_button(
                                ui,
                                tokens,
                                Some(Icon::Sliders),
                                "前往连接配置",
                                BtnKind::Secondary,
                                egui::vec2(108.0, 26.0),
                            )
                            .clicked()
                            {
                                self.active_page = NavPage::Connect;
                            }
                        });
                    });
                }
            },
        );
    }

    fn render_connect_page(&mut self, ui: &mut egui::Ui, tokens: &ThemeTokens, running: bool) {
        if running {
            egui::Frame::default()
                .fill(tokens.warn_bg)
                .stroke(Stroke::new(1.0_f32, tokens.warn_border))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                        icons::paint(ui.painter(), r, Icon::Warning, tokens.warn);
                        ui.label(
                            RichText::new("当前正在接收音频，停止接收后可修改输出与连接配置。")
                                .size(12.5)
                                .color(tokens.text),
                        );
                    });
                });
            ui.add_space(10.0);
        }

        ui.add_enabled_ui(!running, |ui| {
            widgets::section_card(ui, tokens, "音频输出后端", "选择将手机音频路由至 VB-CABLE 虚拟线缆或 OddlyMic 原生驱动", |ui| {
                widgets::segmented_control(
                    ui,
                    tokens,
                    &mut self.settings.backend,
                    &[
                        (Backend::VirtualCable, "虚拟线缆（VB-CABLE）", None),
                        (Backend::NativeDriver, "OddlyMic Microphone 驱动", None),
                    ],
                );
                ui.add_space(10.0);

                if self.settings.backend == Backend::VirtualCable {
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("device")
                            .width((ui.available_width() - 96.0).max(200.0))
                            .selected_text(if self.settings.device.is_empty() {
                                "选择输出设备"
                            } else {
                                &self.settings.device
                            })
                            .show_ui(ui, |ui| {
                                for name in &self.devices {
                                    ui.selectable_value(&mut self.settings.device, name.clone(), name);
                                }
                            });
                        if widgets::action_button(
                            ui,
                            tokens,
                            Some(Icon::Refresh),
                            "刷新",
                            BtnKind::Raised,
                            egui::vec2(76.0, 28.0),
                        )
                        .clicked()
                        {
                            match audio::devices() {
                                Ok(list) => {
                                    self.devices = list;
                                    self.notify(BannerKind::Info, "音频输出设备列表已刷新");
                                }
                                Err(e) => self.notify(BannerKind::Error, e.to_string()),
                            }
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        widgets::hint(ui, tokens, "此处选 CABLE Input，会议软件里麦克风选 CABLE Output。");
                        ui.hyperlink_to(
                            RichText::new("获取 VB-CABLE ↗").size(12.0).color(tokens.link),
                            "https://vb-audio.com/Cable/",
                        );
                    });
                } else {
                    widgets::hint(
                        ui,
                        tokens,
                        "会议或录音软件中直接选择 OddlyMic Microphone，需已在本机安装 OddlyMic 驱动。",
                    );
                }
            });

            ui.add_space(10.0);

            widgets::section_card(ui, tokens, "连接与传输方式", "支持局域网 Wi-Fi（TCP / UDP PCM / UDP Opus）或 USB / ADB 自动转发", |ui| {
                let mut usb_mode = self.settings.usb_enabled;
                if widgets::segmented_control(
                    ui,
                    tokens,
                    &mut usb_mode,
                    &[
                        (false, "局域网 Wi-Fi", Some(Icon::Wifi)),
                        (true, "USB（ADB 自动转发）", Some(Icon::Usb)),
                    ],
                ) {
                    self.settings.usb_enabled = usb_mode;
                    let port = self
                        .settings
                        .bind
                        .parse::<std::net::SocketAddr>()
                        .map_or(48763, |a| a.port());
                    self.settings.udp = false;
                    self.settings.opus = false;
                    self.settings.discovery = !self.settings.usb_enabled;
                    self.settings.bind = format!(
                        "{}:{port}",
                        if self.settings.usb_enabled {
                            "127.0.0.1"
                        } else {
                            "0.0.0.0"
                        }
                    );
                }

                ui.add_space(10.0);
                widgets::dashed_divider(ui, tokens);
                ui.add_space(10.0);

                if self.settings.usb_enabled {
                    let phones = self
                        .usb
                        .as_ref()
                        .map(|m| m.status.lock().unwrap().devices.clone())
                        .unwrap_or_default();
                    ui.label(RichText::new("USB 手机设备").size(12.5).color(tokens.text_secondary));
                    ui.add_space(4.0);
                    egui::ComboBox::from_id_salt("usb_phone")
                        .width(ui.available_width().min(480.0))
                        .selected_text(if self.settings.usb_serial.is_empty() {
                            "选择已连接手机"
                        } else {
                            &self.settings.usb_serial
                        })
                        .show_ui(ui, |ui| {
                            for phone in phones {
                                ui.selectable_value(
                                    &mut self.settings.usb_serial,
                                    phone.serial.clone(),
                                    format!("{} · {} · {}", phone.model, phone.serial, phone.state),
                                );
                            }
                        });
                    ui.add_space(4.0);
                    widgets::hint(ui, tokens, "请在手机上开启并授权 USB 调试。仅管理所选设备与端口的转发。");

                    ui.add_space(10.0);
                    ui.label(
                        RichText::new("ADB 程序路径（留空则自动查找 Android SDK 或 PATH）")
                            .size(12.5)
                            .color(tokens.text_secondary),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.settings.adb_path)
                                .desired_width((ui.available_width() - 88.0).max(200.0)),
                        );
                        let dirty = self.settings.adb_path.trim() != self.applied_adb_path;
                        ui.add_enabled_ui(dirty, |ui| {
                            if widgets::action_button(
                                ui,
                                tokens,
                                None,
                                "应用",
                                BtnKind::Raised,
                                egui::vec2(72.0, 28.0),
                            )
                            .clicked()
                            {
                                let path = self.settings.adb_path.trim();
                                if path.is_empty() || std::path::Path::new(path).is_file() {
                                    self.applied_adb_path = path.to_owned();
                                    self.settings.adb_path = self.applied_adb_path.clone();
                                    match self.save_settings() {
                                        Ok(()) => self.notify(BannerKind::Success, "ADB 路径已应用"),
                                        Err(e) => self.notify(
                                            BannerKind::Warn,
                                            format!("ADB 路径已应用，但无法保存：{e:#}"),
                                        ),
                                    }
                                } else {
                                    self.notify(
                                        BannerKind::Error,
                                        "请选择存在的 adb 程序，或留空自动查找。",
                                    );
                                }
                            }
                        });
                    });
                } else {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new("局域网自动发现")
                                    .size(13.0)
                                    .color(tokens.text),
                            );
                            widgets::hint(
                                ui,
                                tokens,
                                "允许已配对手机在专用局域网通过 UDP 48764 自动找到本机。",
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            widgets::qoder_switch(ui, tokens, "lan_discovery", &mut self.settings.discovery);
                        });
                    });

                    ui.add_space(10.0);
                    widgets::dashed_divider(ui, tokens);
                    ui.add_space(10.0);

                    ui.horizontal(|ui| {
                        ui.label(RichText::new("传输协议").size(13.0).color(tokens.text));
                        ui.add_space(8.0);
                        let mut mode = (self.settings.udp, self.settings.opus);
                        if widgets::segmented_control(
                            ui,
                            tokens,
                            &mut mode,
                            &[
                                ((false, false), "TCP（默认）", None),
                                ((true, false), "UDP PCM", None),
                                ((true, true), "UDP Opus", None),
                            ],
                        ) {
                            self.settings.udp = mode.0;
                            self.settings.opus = mode.1;
                        }
                    });
                    ui.add_space(4.0);
                    if self.settings.opus {
                        widgets::hint(ui, tokens, "实验功能：32 kbit/s、20 ms 语音压缩包，支持 FEC/PLC；手机端也需开启 Opus。");
                    } else if self.settings.udp {
                        widgets::hint(ui, tokens, "实验功能：手机端需选择相同模式，并在防火墙放行监听端口的 TCP 与 UDP。");
                    } else {
                        widgets::hint(ui, tokens, "默认稳定模式：Noise 加密 TCP 流，兼容性最好。");
                    }
                }

                ui.add_space(10.0);
                widgets::dashed_divider(ui, tokens);
                ui.add_space(10.0);

                ui.horizontal(|ui| {
                    ui.label(RichText::new("监听地址").size(13.0).color(tokens.text));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.settings.bind)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(200.0),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::action_button(
                            ui,
                            tokens,
                            Some(Icon::Check),
                            "保存设置",
                            BtnKind::Raised,
                            egui::vec2(96.0, 28.0),
                        )
                        .clicked()
                        {
                            match self.save_connection() {
                                Ok(()) => self.notify(BannerKind::Success, "连接设置已保存"),
                                Err(e) => self.notify(BannerKind::Error, e.to_string()),
                            }
                        }
                    });
                });
            });
        });
    }

    fn render_pairing_page(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        tokens: &ThemeTokens,
        running: bool,
    ) {
        self.render_pairing_actions_card(ctx, ui, tokens);
        ui.add_space(10.0);

        ui.add_enabled_ui(!running, |ui| {
            widgets::section_card(
                ui,
                tokens,
                "配对密钥管理",
                "64 位十六进制 Noise 共享密钥，手机与电脑必须一致",
                |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.key_draft)
                            .password(!self.show_key)
                            .font(egui::TextStyle::Monospace)
                            .desired_width(f32::INFINITY),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if widgets::action_button(
                            ui,
                            tokens,
                            Some(if self.show_key {
                                Icon::EyeOff
                            } else {
                                Icon::Eye
                            }),
                            if self.show_key {
                                "隐藏密钥"
                            } else {
                                "显示密钥"
                            },
                            BtnKind::Secondary,
                            egui::vec2(92.0, 28.0),
                        )
                        .clicked()
                        {
                            self.show_key = !self.show_key;
                        }
                        if widgets::action_button(
                            ui,
                            tokens,
                            Some(Icon::Copy),
                            "复制密钥",
                            BtnKind::Raised,
                            egui::vec2(88.0, 28.0),
                        )
                        .clicked()
                        {
                            ctx.copy_text(self.key_draft.clone());
                            self.notify(BannerKind::Success, "密钥已复制到剪贴板");
                        }
                        if widgets::action_button(
                            ui,
                            tokens,
                            Some(Icon::Key),
                            "生成新密钥",
                            BtnKind::Raised,
                            egui::vec2(98.0, 28.0),
                        )
                        .clicked()
                        {
                            self.key_draft = generate_key();
                            self.notify(BannerKind::Info, "已生成新密钥，请保存并同步到手机端");
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if widgets::action_button(
                                ui,
                                tokens,
                                Some(Icon::Check),
                                "保存密钥",
                                BtnKind::Primary,
                                egui::vec2(92.0, 28.0),
                            )
                            .clicked()
                            {
                                match self.save_key() {
                                    Ok(()) => self.notify(BannerKind::Success, "密钥已保存"),
                                    Err(e) => self.notify(BannerKind::Error, e.to_string()),
                                }
                            }
                        });
                    });
                    if self.key_draft != self.settings.key && ui.button("撤销密钥修改").clicked()
                    {
                        self.key_draft = self.settings.key.clone();
                    }
                    if running {
                        ui.add_space(6.0);
                        widgets::hint(
                            ui,
                            tokens,
                            "运行期间密钥已锁定，停止接收后可重新生成或编辑。",
                        );
                    }
                },
            );
        });
    }

    fn render_diagnostics_page(
        &mut self,
        ui: &mut egui::Ui,
        tokens: &ThemeTokens,
        status: Option<&Stats>,
    ) {
        if let Some(s) = status {
            self.render_levels_card(ui, tokens, Some(s));
            ui.add_space(10.0);

            widgets::section_card(
                ui,
                tokens,
                "会话与音频缓冲遥测",
                "实时连接状态、抖动缓冲与时钟漂移补偿",
                |ui| {
                    let col_w = ((ui.available_width() - 16.0) / 3.0).max(140.0);
                    ui.horizontal(|ui| {
                        ui.allocate_ui(egui::vec2(col_w, 56.0), |ui| {
                            let peer = if s.peer.is_empty() {
                                "等待中"
                            } else {
                                &s.peer
                            };
                            widgets::metric_tile(ui, tokens, "客户端地址", peer, None);
                        });
                        ui.allocate_ui(egui::vec2(col_w, 56.0), |ui| {
                            widgets::metric_tile(
                                ui,
                                tokens,
                                "已收帧数",
                                &s.frames.to_string(),
                                Some(tokens.primary_text),
                            );
                        });
                        ui.allocate_ui(egui::vec2(col_w, 56.0), |ui| {
                            widgets::metric_tile(
                                ui,
                                tokens,
                                "削波采样",
                                &s.clipped_samples.to_string(),
                                if s.clipped_samples > 0 {
                                    Some(tokens.error)
                                } else {
                                    None
                                },
                            );
                        });
                    });
                    if !s.message.is_empty() {
                        ui.add_space(6.0);
                        widgets::hint(ui, tokens, format!("状态消息：{}", s.message));
                    }

                    if let Some(receiver) = &self.receiver {
                        let buffer = receiver.buffer.snapshot();
                        ui.add_space(8.0);
                        widgets::dashed_divider(ui, tokens);
                        ui.add_space(8.0);
                        let q_w = ((ui.available_width() - 24.0) / 4.0).max(105.0);
                        ui.horizontal(|ui| {
                            ui.allocate_ui(egui::vec2(q_w, 56.0), |ui| {
                                widgets::metric_tile(
                                    ui,
                                    tokens,
                                    "排队缓冲",
                                    &format!("{} ms", buffer.queued_samples / 48),
                                    None,
                                );
                            });
                            ui.allocate_ui(egui::vec2(q_w, 56.0), |ui| {
                                widgets::metric_tile(
                                    ui,
                                    tokens,
                                    "时钟漂移",
                                    &format!("{:.0} ppm", buffer.drift_ppm),
                                    None,
                                );
                            });
                            ui.allocate_ui(egui::vec2(q_w, 56.0), |ui| {
                                widgets::metric_tile(
                                    ui,
                                    tokens,
                                    "欠载次数",
                                    &buffer.underruns.to_string(),
                                    if buffer.underruns > 0 {
                                        Some(tokens.warn)
                                    } else {
                                        None
                                    },
                                );
                            });
                            ui.allocate_ui(egui::vec2(q_w, 56.0), |ui| {
                                widgets::metric_tile(
                                    ui,
                                    tokens,
                                    "丢弃帧",
                                    &buffer.dropped.to_string(),
                                    if buffer.dropped > 0 {
                                        Some(tokens.warn)
                                    } else {
                                        None
                                    },
                                );
                            });
                        });
                    }

                    if self.settings.udp {
                        ui.add_space(8.0);
                        widgets::dashed_divider(ui, tokens);
                        ui.add_space(8.0);
                        widgets::hint(
                            ui,
                            tokens,
                            format!(
                                "UDP 统计：乱序 {} · 丢失 {} · 迟到 {} · 拒绝 {}",
                                s.reordered, s.lost, s.late, s.rejected
                            ),
                        );
                    }
                    if self.settings.opus {
                        ui.add_space(4.0);
                        widgets::hint(
                            ui,
                            tokens,
                            format!(
                                "Opus 编解码：FEC {} · PLC {} · 解码错误 {} · 重置 {}",
                                s.fec, s.plc, s.decode_errors, s.resyncs
                            ),
                        );
                    }
                },
            );

            if let Some(native) = self.output.as_ref().and_then(Output::driver_status) {
                ui.add_space(10.0);
                widgets::section_card(
                    ui,
                    tokens,
                    "OddlyMic 原生驱动状态",
                    "内核虚拟麦克风捕获与供音间隔监控",
                    |ui| {
                        let col_w = ((ui.available_width() - 16.0) / 3.0).max(140.0);
                        ui.horizontal(|ui| {
                            ui.allocate_ui(egui::vec2(col_w, 56.0), |ui| {
                                let state = if native.device.capturing() {
                                    "使用中"
                                } else {
                                    "等待录音软件"
                                };
                                widgets::metric_tile(
                                    ui,
                                    tokens,
                                    "麦克风状态",
                                    state,
                                    if native.device.capturing() {
                                        Some(tokens.success)
                                    } else {
                                        None
                                    },
                                );
                            });
                            ui.allocate_ui(egui::vec2(col_w, 56.0), |ui| {
                                widgets::metric_tile(
                                    ui,
                                    tokens,
                                    "驱动队列",
                                    &format!("{} ms", native.device.queued_samples / 48),
                                    None,
                                );
                            });
                            ui.allocate_ui(egui::vec2(col_w, 56.0), |ui| {
                                widgets::metric_tile(
                                    ui,
                                    tokens,
                                    "停滞恢复",
                                    &format!("{} 次", native.capture_stalls),
                                    if native.capture_stalls > 0 {
                                        Some(tokens.warn)
                                    } else {
                                        None
                                    },
                                );
                            });
                        });
                        ui.add_space(6.0);
                        widgets::hint(
                        ui,
                        tokens,
                        format!(
                            "缺失采样 {} · 最长更新间隔 {:.1} ms · 超过 10 ms 更新 {} · 丢弃采样 {}",
                            native.missing_samples,
                            native.max_gap_us as f64 / 1000.0,
                            native.gaps_over_10ms,
                            native.discarded_samples
                        ),
                    );
                    },
                );
            }
        } else {
            widgets::section_card(
                ui,
                tokens,
                "诊断遥测",
                "启动接收后将在此展示帧率、缓冲水位、UDP/Opus 与驱动指标",
                |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(18.0);
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(32.0, 32.0), egui::Sense::hover());
                        icons::paint(ui.painter(), r, Icon::Activity, tokens.text_quaternary);
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("当前未处于接收状态")
                                .size(14.0)
                                .strong()
                                .color(tokens.text_secondary),
                        );
                        ui.add_space(4.0);
                        widgets::hint(
                            ui,
                            tokens,
                            "点击右上角或下方按钮开始接收，实时遥测将自动呈现。",
                        );
                        ui.add_space(12.0);
                        if widgets::action_button(
                            ui,
                            tokens,
                            Some(Icon::Play),
                            "立即开始接收",
                            BtnKind::Primary,
                            egui::vec2(140.0, 34.0),
                        )
                        .clicked()
                        {
                            self.begin();
                        }
                        ui.add_space(14.0);
                    });
                },
            );
        }
    }

    fn render_appearance_page(&mut self, ui: &mut egui::Ui, tokens: &ThemeTokens) {
        widgets::section_card(
            ui,
            tokens,
            "主题风格",
            "复刻 Qoder 0.6.11 四大主题家族（森林 / 薄荷 / 蜜蜂 / 羊皮纸）× 浅色与深色模式",
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("色彩模式").size(13.0).color(tokens.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut mode = self.settings.color_mode;
                        if widgets::segmented_control(
                            ui,
                            tokens,
                            &mut mode,
                            &[
                                (ColorMode::Auto, "跟随系统", Some(Icon::Monitor)),
                                (ColorMode::Light, "浅色", Some(Icon::Sun)),
                                (ColorMode::Dark, "深色", Some(Icon::Moon)),
                            ],
                        ) {
                            self.settings.color_mode = mode;
                            let _ = self.save_settings();
                        }
                    });
                });

                ui.add_space(12.0);
                let avail = ui.available_width();
                let cols = if avail >= 560.0 { 4 } else { 2 };
                let gap = 10.0;
                let card_w = ((avail - gap * (cols - 1) as f32) / cols as f32)
                    .floor()
                    .max(120.0);
                let preview_dark = tokens.is_dark;

                for row in ThemeFamily::ALL.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        for &family in row {
                            let selected = self.settings.theme_family == family;
                            if widgets::theme_swatch_card(
                                ui,
                                tokens,
                                family,
                                preview_dark,
                                selected,
                                card_w,
                            )
                            .clicked()
                            {
                                self.settings.theme_family = family;
                                let _ = self.save_settings();
                            }
                        }
                    });
                    ui.add_space(4.0);
                }
            },
        );

        ui.add_space(10.0);

        widgets::section_card(
            ui,
            tokens,
            "悬浮 Dock",
            "左侧悬浮胶囊导航栏支持自动隐藏小圆点、分体双胶囊、外观切换与 36–48 px 宽度拖动",
            |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("自动隐藏为圆点胶囊")
                                .size(13.0)
                                .color(tokens.text),
                        );
                        widgets::hint(
                            ui,
                            tokens,
                            "移开鼠标后折叠为 12 px 极简圆点胶囊，贴近左边缘即时滑出。",
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::qoder_switch(
                            ui,
                            tokens,
                            "cfg_dock_autohide",
                            &mut self.settings.dock_auto_hide,
                        )
                        .changed()
                        {
                            let _ = self.save_settings();
                        }
                    });
                });

                ui.add_space(8.0);
                widgets::dashed_divider(ui, tokens);
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("分体双胶囊模式")
                                .size(13.0)
                                .color(tokens.text),
                        );
                        widgets::hint(
                            ui,
                            tokens,
                            "也可直接点击 Dock 中间分隔线随时切换合并 / 分体形态。",
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::qoder_switch(
                            ui,
                            tokens,
                            "cfg_dock_split",
                            &mut self.settings.dock_split,
                        )
                        .changed()
                        {
                            let _ = self.save_settings();
                        }
                    });
                });

                ui.add_space(8.0);
                widgets::dashed_divider(ui, tokens);
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    ui.label(RichText::new("Dock 材质外观").size(13.0).color(tokens.text));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut app = self.settings.dock_appearance;
                        if widgets::segmented_control(
                            ui,
                            tokens,
                            &mut app,
                            &[
                                (DockAppearance::App, "跟随主题", None),
                                (DockAppearance::Light, "浅色玻璃", None),
                                (DockAppearance::Dark, "深色玻璃", None),
                            ],
                        ) {
                            self.settings.dock_appearance = app;
                            let _ = self.save_settings();
                        }
                    });
                });

                ui.add_space(8.0);
                widgets::dashed_divider(ui, tokens);
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    ui.label(RichText::new("Dock 宽度").size(13.0).color(tokens.text));
                    ui.add_space(8.0);
                    let slider = ui.add(
                        egui::Slider::new(
                            &mut self.settings.dock_width,
                            MIN_DOCK_WIDTH..=MAX_DOCK_WIDTH,
                        )
                        .step_by(1.0)
                        .fixed_decimals(0)
                        .suffix(" px"),
                    );
                    if slider.drag_stopped() || (slider.changed() && !slider.dragged()) {
                        self.settings.dock_width = clamp_dock_width(self.settings.dock_width);
                        let _ = self.save_settings();
                    }
                    widgets::hint(ui, tokens, "（也可左右拖动 Dock 分隔线微调）");
                });
            },
        );
    }

    fn render_qr_modal(&mut self, ctx: &egui::Context, tokens: &ThemeTokens) {
        if self
            .pairing_qr
            .as_ref()
            .is_some_and(|qr| self.pairing_code().as_deref().ok() != Some(qr.payload()))
        {
            self.pairing_qr = None;
            self.notify(BannerKind::Warn, "配对设置已更改，需要时请重新显示二维码。");
        }
        let Some(qr) = &self.pairing_qr else {
            return;
        };

        let mut open = true;
        egui::Window::new(
            RichText::new("与 Android 配对")
                .size(14.5)
                .strong()
                .color(tokens.text),
        )
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .frame(
            egui::Frame::window(&ctx.style())
                .fill(tokens.bg_base)
                .stroke(Stroke::new(1.0_f32, tokens.border_tertiary))
                .corner_radius(CornerRadius::same(18))
                .inner_margin(egui::Margin::same(18)),
        )
        .show(ctx, |ui| {
            ui.label(
                RichText::new("在手机端点击「扫描电脑二维码」即可快速填入连接参数。")
                    .size(13.0)
                    .color(tokens.text),
            );
            ui.add_space(6.0);
            egui::Frame::default()
                .fill(tokens.warn_bg)
                .stroke(Stroke::new(1.0_f32, tokens.warn_border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(egui::Margin::symmetric(10, 6))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("二维码包含完整配对密钥，请仅给自己的手机扫描。")
                            .size(12.0)
                            .color(tokens.warn),
                    );
                });
            ui.add_space(10.0);

            let pixels = ctx.pixels_per_point();
            let cell = (300.0 * pixels / qr.size() as f32).floor().max(1.0) / pixels;
            let side = cell * qr.size() as f32;
            let quiet = cell * 2.0;
            ui.vertical_centered(|ui| {
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(side + quiet * 2.0, side + quiet * 2.0),
                    egui::Sense::hover(),
                );
                let outer = egui::pos2(
                    (rect.min.x * pixels).round() / pixels,
                    (rect.min.y * pixels).round() / pixels,
                );
                ui.painter().rect_filled(
                    egui::Rect::from_min_size(outer, rect.size()),
                    10.0,
                    Color32::WHITE,
                );
                let origin = outer + egui::vec2(quiet, quiet);
                for y in 0..qr.size() {
                    for x in 0..qr.size() {
                        if qr.dark(x, y) {
                            let min = origin + egui::vec2(x as f32 * cell, y as f32 * cell);
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(min, egui::vec2(cell, cell)),
                                0.0,
                                Color32::BLACK,
                            );
                        }
                    }
                }
            });
            ui.add_space(8.0);
            widgets::hint(
                ui,
                tokens,
                "确认扫描结果后，在手机上点击「开始连接」才会开始录音。",
            );
        });
        if !open {
            self.pairing_qr = None;
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Some(error) = self.load_error.clone() {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.heading("无法加载 OddlyMic 设置");
                ui.label(error);
                ui.label(format!(
                    "已暂停自动接收和保存。请修复或还原 {} 后重试。",
                    settings_path().display()
                ));
                if ui.button("重新读取设置").clicked() {
                    match Settings::read(&settings_path()) {
                        Ok(settings) => {
                            self.key_draft = settings.key.clone();
                            self.applied_adb_path = settings.adb_path.clone();
                            self.saved = settings.clone();
                            self.settings = settings;
                            self.load_error = None;
                        }
                        Err(e) => self.load_error = Some(format!("{e:#}")),
                    }
                }
            });
            return;
        }
        self.sync_theme(ctx);
        if self.receiver.as_ref().is_some_and(Receiver::finished) {
            let mut receiver = self.receiver.take().unwrap();
            self.stop();
            if let Err(err) = receiver.stop() {
                self.notify(BannerKind::Error, format!("接收已退出：{err:#}"));
            }
        }
        self.sync_usb();
        if let Some(receiver) = self
            .receiver
            .as_ref()
            .filter(|_| self.last_audio_retry.elapsed() > Duration::from_secs(2))
        {
            self.last_audio_retry = Instant::now();
            match crate::output::recover(
                &mut self.output,
                self.settings.backend,
                &self.settings.device,
                receiver.buffer.clone(),
            ) {
                Ok(true) => self.notify(BannerKind::Success, "音频设备已重新连接"),
                Ok(false) => {}
                Err(e) => self.notify(BannerKind::Warn, format!("音频设备不可用，正在重试：{e}")),
            }
        }

        let tokens = self.tokens;
        let status = self
            .receiver
            .as_ref()
            .map(|r| r.stats.lock().unwrap().clone());
        let running = self.receiver.is_some();
        let connected = status.as_ref().is_some_and(|s| s.connected);
        let output_ready = self.output.as_ref().is_some_and(|o| o.error().is_none());
        let has_warning = status
            .as_ref()
            .is_some_and(|s| s.clipped_samples > 0 || s.decode_errors > 0)
            || (running && !output_ready);

        let mut dock_cfg = DockConfig {
            width: self.settings.dock_width,
            auto_hide: self.settings.dock_auto_hide,
            split: self.settings.dock_split,
            appearance: self.settings.dock_appearance,
        };
        let left_clearance = self.dock_runtime.content_left_clearance(&dock_cfg);

        // Qoder Loop Chrome: tinted/gradient outer shell + inset rounded content workspace
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let full_rect = ui.max_rect();
                widgets::paint_vertical_gradient(
                    ui.painter(),
                    full_rect,
                    tokens.window_top,
                    tokens.window_bottom,
                );

                let content_rect = egui::Rect::from_min_max(
                    egui::pos2(full_rect.min.x + left_clearance, full_rect.min.y + 8.0),
                    egui::pos2(full_rect.max.x - 8.0, full_rect.max.y - 8.0),
                );
                widgets::paint_inset_panel_shadow(ui.painter(), content_rect, &tokens);
                ui.painter().rect_filled(content_rect, CornerRadius::same(12), tokens.content);
                ui.painter().rect_stroke(
                    content_rect,
                    CornerRadius::same(12),
                    Stroke::new(1.0_f32, tokens.border_tertiary),
                    egui::StrokeKind::Inside,
                );

                let inner_rect = content_rect.shrink2(egui::vec2(20.0, 16.0));
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(inner_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                child.set_clip_rect(content_rect.shrink(1.0));

                self.render_header(
                    &mut child,
                    &tokens,
                    status.as_ref(),
                    running,
                    connected,
                    output_ready,
                );
                child.add_space(10.0);
                widgets::dashed_divider(&mut child, &tokens);
                child.add_space(10.0);

                self.render_banner(&mut child, &tokens);
                if !self.banner_text.is_empty() && self.banner_at.elapsed() <= Duration::from_secs(10) {
                    child.add_space(8.0);
                }

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(&mut child, |ui| {
                        let max_w = ui.available_width().min(740.0);
                        let side_pad = ((ui.available_width() - max_w) * 0.5).max(0.0);
                        ui.horizontal(|ui| {
                            if side_pad > 0.0 {
                                ui.add_space(side_pad);
                            }
                            ui.vertical(|ui| {
                                ui.set_width(max_w);
                                ui.spacing_mut().item_spacing.y = 8.0;
                                match self.active_page {
                                    NavPage::Home => {
                                        self.render_home_page(ctx, ui, &tokens, status.as_ref());
                                    }
                                    NavPage::Connect => {
                                        self.render_connect_page(ui, &tokens, running);
                                    }
                                    NavPage::Pairing => {
                                        self.render_pairing_page(ctx, ui, &tokens, running);
                                    }
                                    NavPage::Diagnostics => {
                                        self.render_diagnostics_page(ui, &tokens, status.as_ref());
                                    }
                                    NavPage::Appearance => {
                                        self.render_appearance_page(ui, &tokens);
                                    }
                                }
                                ui.add_space(12.0);
                                ui.vertical_centered(|ui| {
                                    widgets::hint(
                                        ui,
                                        &tokens,
                                        "48 kHz · 16-bit 单声道 · Noise 加密传输 · 局域网或 USB/ADB",
                                    );
                                });
                                ui.add_space(4.0);
                            });
                        });
                    });
            });

        // Floating Dock overlay on the left edge
        let dock_out = dock::show(
            ctx,
            &tokens,
            &mut self.active_page,
            &mut dock_cfg,
            &mut self.dock_runtime,
            &DockStatus {
                running,
                connected,
                muted: self.settings.muted,
                has_warning,
            },
            &self.settings.color_mode,
        );
        self.settings.dock_width = dock_cfg.width;
        self.settings.dock_auto_hide = dock_cfg.auto_hide;
        self.settings.dock_split = dock_cfg.split;
        self.settings.dock_appearance = dock_cfg.appearance;
        if dock_out.config_changed {
            let _ = self.save_settings();
        }
        if dock_out.toggle_mute {
            self.toggle_mute();
        }
        if dock_out.toggle_light_dark {
            self.toggle_light_dark();
        }

        self.render_qr_modal(ctx, &tokens);

        let fast_repaint = connected || self.dock_runtime.is_animating(self.active_page, &dock_cfg);
        ctx.request_repaint_after(Duration::from_millis(if fast_repaint {
            16
        } else if running {
            50
        } else {
            250
        }));
    }
}

pub fn run(auto_start: bool) -> Result<()> {
    eframe::run_native(
        "OddlyMic",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([860.0, 700.0])
                .with_min_inner_size([660.0, 560.0]),
            ..Default::default()
        },
        Box::new(move |cc| Ok(Box::new(App::new(cc, auto_start)))),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrupt_settings_are_never_replaced_by_a_new_pairing() {
        let path = std::env::temp_dir().join(format!(
            "oddlymic-settings-{}-{}.json",
            std::process::id(),
            generate_key()
        ));
        assert!(Settings::read(&path).is_ok());
        for bytes in [
            &b"{"[..],
            b"{}",
            br#"{"bind":"127.0.0.1:48763","device":"x","key":"1234"}"#,
        ] {
            std::fs::write(&path, bytes).unwrap();
            assert!(Settings::read(&path).is_err());
            assert_eq!(std::fs::read(&path).unwrap(), bytes);
        }
        std::fs::remove_file(&path).unwrap();
        assert!(Settings::read(path.parent().unwrap()).is_err());
    }

    #[test]
    fn autosave_keeps_applied_connection_and_rejects_partial_key() {
        let saved = Settings::default();
        let path = std::env::temp_dir().join(format!(
            "oddlymic-draft-{}-{}.json",
            std::process::id(),
            generate_key()
        ));
        let draft = Settings {
            key: "ab".into(),
            bind: "127.".into(),
            adb_path: "not applied".into(),
            muted: true,
            gain: 120,
            usb_enabled: true,
            ..saved.clone()
        };
        draft
            .with_saved_connection(&saved)
            .persist(&path, "adb.exe")
            .unwrap();
        #[cfg(windows)]
        {
            let bytes = std::fs::read(&path).unwrap();
            let mut json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert!(json.get("key").is_none());
            assert!(json["key_dpapi"].is_array());
            json["key_dpapi"] = serde_json::json!([1, 2, 3]);
            assert!(Settings::load_from_slice(&serde_json::to_vec(&json).unwrap()).is_err());
        }
        let broken = Settings {
            key: draft.key,
            ..saved.clone()
        };
        assert!(broken.persist(&path, "").is_err());
        let loaded = Settings::read(&path).unwrap();
        assert_eq!(loaded.key, saved.key);
        assert_eq!(loaded.bind, saved.bind);
        assert_eq!(loaded.adb_path, "adb.exe");
        assert!(loaded.muted && !loaded.usb_enabled && loaded.gain == 120);
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn legacy_settings_json_upgrades_without_losing_pairing_key() {
        let legacy = br#"{
            "bind": "192.168.1.5:48763",
            "key": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "device": "CABLE Input (VB-Audio Virtual Cable)",
            "backend": "VirtualCable",
            "udp": true,
            "opus": true,
            "discovery": false,
            "usb_enabled": false,
            "usb_serial": "",
            "adb_path": "C:\\adb.exe",
            "gain": 145,
            "muted": true
        }"#;
        let loaded = Settings::load_from_slice(legacy).unwrap();
        assert_eq!(loaded.bind, "192.168.1.5:48763");
        assert_eq!(
            loaded.key,
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef"
        );
        assert_eq!(loaded.device, "CABLE Input (VB-Audio Virtual Cable)");
        assert_eq!(loaded.gain, 145);
        assert!(loaded.muted);
        assert!(loaded.udp && loaded.opus);
        assert_eq!(loaded.theme_family, ThemeFamily::Forest);
        assert_eq!(loaded.color_mode, ColorMode::Auto);
        assert_eq!(loaded.dock_appearance, DockAppearance::App);
        assert!(!loaded.dock_auto_hide);
        assert!(!loaded.dock_split);
        assert_eq!(loaded.dock_width, MIN_DOCK_WIDTH);
    }

    #[test]
    fn unknown_theme_values_preserve_pairing_key_and_clamp_dock_width() {
        let json = br#"{
            "bind": "0.0.0.0:48763",
            "key": "abcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcd",
            "device": "CABLE Input",
            "theme_family": "future-neon",
            "color_mode": "midnight-ultra",
            "dock_appearance": "glass-v9",
            "dock_width": 999.0,
            "gain": 500
        }"#;
        let loaded = Settings::load_from_slice(json).unwrap();
        assert_eq!(
            loaded.key,
            "abcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcdefabcd"
        );
        assert_eq!(loaded.theme_family, ThemeFamily::Forest);
        assert_eq!(loaded.color_mode, ColorMode::Auto);
        assert_eq!(loaded.dock_appearance, DockAppearance::App);
        assert_eq!(loaded.dock_width, MAX_DOCK_WIDTH);
        assert_eq!(loaded.gain, 300);
    }

    #[test]
    fn settings_roundtrip_preserves_qoder_preferences() {
        let orig = Settings {
            theme_family: ThemeFamily::Parchment,
            color_mode: ColorMode::Dark,
            dock_appearance: DockAppearance::Light,
            dock_auto_hide: true,
            dock_split: true,
            dock_width: 44.0,
            ..Default::default()
        };
        let bytes = serde_json::to_vec(&orig).unwrap();
        let back = Settings::load_from_slice(&bytes).unwrap();
        assert_eq!(back.key, orig.key);
        assert_eq!(back.theme_family, ThemeFamily::Parchment);
        assert_eq!(back.color_mode, ColorMode::Dark);
        assert_eq!(back.dock_appearance, DockAppearance::Light);
        assert!(back.dock_auto_hide);
        assert!(back.dock_split);
        assert_eq!(back.dock_width, 44.0);
    }
}
