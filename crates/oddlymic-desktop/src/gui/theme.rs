use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke};
use serde::{Deserialize, Deserializer, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeFamily {
    #[default]
    Forest,
    Mint,
    Bee,
    Parchment,
}

impl ThemeFamily {
    pub const ALL: [Self; 4] = [Self::Forest, Self::Mint, Self::Bee, Self::Parchment];

    pub fn label(self) -> &'static str {
        match self {
            Self::Forest => "森林",
            Self::Mint => "薄荷",
            Self::Bee => "蜜蜂",
            Self::Parchment => "羊皮纸",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Forest => "Forest",
            Self::Mint => "Mint",
            Self::Bee => "Bee",
            Self::Parchment => "Parchment",
        }
    }
}

impl<'de> Deserialize<'de> for ThemeFamily {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = Option::<String>::deserialize(deserializer)?;
        Ok(
            match raw.as_deref().map(str::to_ascii_lowercase).as_deref() {
                Some("mint") => Self::Mint,
                Some("bee") => Self::Bee,
                Some("parchment") => Self::Parchment,
                _ => Self::Forest,
            },
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ColorMode {
    #[default]
    Auto,
    Light,
    Dark,
}

impl ColorMode {
    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            Self::Auto => system_dark,
            Self::Light => false,
            Self::Dark => true,
        }
    }
}

impl<'de> Deserialize<'de> for ColorMode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = Option::<String>::deserialize(deserializer)?;
        Ok(
            match raw.as_deref().map(str::to_ascii_lowercase).as_deref() {
                Some("light") => Self::Light,
                Some("dark") => Self::Dark,
                _ => Self::Auto,
            },
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DockAppearance {
    #[default]
    App,
    Light,
    Dark,
}

#[cfg(test)]
impl DockAppearance {
    pub const ALL: [Self; 3] = [Self::App, Self::Light, Self::Dark];
}

impl<'de> Deserialize<'de> for DockAppearance {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = Option::<String>::deserialize(deserializer)?;
        Ok(
            match raw.as_deref().map(str::to_ascii_lowercase).as_deref() {
                Some("light") => Self::Light,
                Some("dark") => Self::Dark,
                _ => Self::App,
            },
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeSwatch {
    pub bg_top: Color32,
    pub bg_bottom: Color32,
    pub accent: Color32,
    pub card: Color32,
    pub border: Color32,
    pub lines: Color32,
    pub dock: Color32,
    pub dock_ink: Color32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeTokens {
    pub family: ThemeFamily,
    pub is_dark: bool,
    pub window_top: Color32,
    pub window_bottom: Color32,
    pub shell: Color32,
    pub content: Color32,
    pub bg_container: Color32,
    pub bg_elevated: Color32,
    pub bg_spotlight: Color32,
    pub bg_highlight: Color32,
    pub bg_highlight_hover: Color32,
    pub bg_base: Color32,
    pub fill: Color32,
    pub fill_secondary: Color32,
    pub fill_tertiary: Color32,
    pub fill_quaternary: Color32,
    pub button_raised_bg: Color32,
    pub button_raised_hover: Color32,
    pub text: Color32,
    pub text_secondary: Color32,
    pub text_tertiary: Color32,
    pub text_quaternary: Color32,
    pub text_on_primary: Color32,
    pub border: Color32,
    pub border_secondary: Color32,
    pub border_tertiary: Color32,
    pub border_quaternary: Color32,
    pub border_inset: Color32,
    pub primary: Color32,
    pub primary_hover: Color32,
    pub primary_active: Color32,
    pub primary_bg: Color32,
    pub primary_bg_hover: Color32,
    pub primary_border: Color32,
    pub primary_text: Color32,
    pub link: Color32,
    pub success: Color32,
    pub success_bg: Color32,
    pub success_border: Color32,
    pub warn: Color32,
    pub warn_bg: Color32,
    pub warn_border: Color32,
    pub error: Color32,
    pub error_bg: Color32,
    pub error_border: Color32,
    pub info: Color32,
    pub info_bg: Color32,
    pub info_border: Color32,
    pub switch_off_bg: Color32,
    pub switch_off_border: Color32,
    pub swatch: ThemeSwatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DockColors {
    pub surface: Color32,
    pub surface_glass: Color32,
    pub ink: Color32,
    pub ink_idle: Color32,
    pub active_pill: Color32,
    pub hover_pill: Color32,
    pub border: Color32,
    pub specular_top: Color32,
    pub specular_bottom: Color32,
    pub shadow: Color32,
    pub divider: Color32,
    pub divider_hover: Color32,
    pub is_light_surface: bool,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb(
        ((hex >> 16) & 0xFF) as u8,
        ((hex >> 8) & 0xFF) as u8,
        (hex & 0xFF) as u8,
    )
}

pub fn with_alpha(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let lerp = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
    Color32::from_rgba_unmultiplied(
        lerp(a.r(), b.r()),
        lerp(a.g(), b.g()),
        lerp(a.b(), b.b()),
        lerp(a.a(), b.a()),
    )
}

impl ThemeTokens {
    pub fn resolve(family: ThemeFamily, mode: ColorMode, system_dark: bool) -> Self {
        Self::for_variant(family, mode.is_dark(system_dark))
    }

    pub fn for_variant(family: ThemeFamily, is_dark: bool) -> Self {
        match (family, is_dark) {
            (ThemeFamily::Forest, false) => Self::forest_light(),
            (ThemeFamily::Forest, true) => Self::forest_dark(),
            (ThemeFamily::Mint, false) => Self::mint_light(),
            (ThemeFamily::Mint, true) => Self::mint_dark(),
            (ThemeFamily::Bee, false) => Self::bee_light(),
            (ThemeFamily::Bee, true) => Self::bee_dark(),
            (ThemeFamily::Parchment, false) => Self::parchment_light(),
            (ThemeFamily::Parchment, true) => Self::parchment_dark(),
        }
    }

    pub fn dock_colors(&self, appearance: DockAppearance) -> DockColors {
        let light_surface = match appearance {
            DockAppearance::App => false,
            DockAppearance::Light => true,
            DockAppearance::Dark => false,
        };
        if light_surface {
            let surface = if self.family == ThemeFamily::Bee && !self.is_dark {
                rgb(0xFFFFFF)
            } else if self.is_dark {
                self.bg_highlight
            } else {
                self.bg_spotlight
            };
            let ink = if self.is_dark {
                self.text_on_primary
            } else {
                self.text
            };
            DockColors {
                surface,
                surface_glass: with_alpha(surface, 232),
                ink,
                ink_idle: with_alpha(ink, 155),
                active_pill: with_alpha(ink, 24),
                hover_pill: with_alpha(ink, 14),
                border: with_alpha(ink, 32),
                specular_top: with_alpha(Color32::WHITE, 180),
                specular_bottom: with_alpha(Color32::BLACK, 16),
                shadow: Color32::from_rgba_unmultiplied(
                    18,
                    30,
                    42,
                    if self.is_dark { 96 } else { 32 },
                ),
                divider: with_alpha(ink, 42),
                divider_hover: with_alpha(ink, 145),
                is_light_surface: true,
            }
        } else {
            let surface = match appearance {
                DockAppearance::Dark if !self.is_dark => self.bg_highlight,
                _ if !self.is_dark => self.bg_highlight,
                _ => self.bg_spotlight,
            };
            let ink = if self.is_dark {
                self.text
            } else {
                self.text_on_primary
            };
            DockColors {
                surface,
                surface_glass: with_alpha(surface, if self.is_dark { 232 } else { 228 }),
                ink,
                ink_idle: with_alpha(ink, 166),
                active_pill: with_alpha(ink, if self.is_dark { 36 } else { 42 }),
                hover_pill: with_alpha(ink, 22),
                border: with_alpha(Color32::WHITE, if self.is_dark { 26 } else { 22 }),
                specular_top: with_alpha(Color32::WHITE, if self.is_dark { 46 } else { 52 }),
                specular_bottom: with_alpha(Color32::BLACK, 64),
                shadow: Color32::from_rgba_unmultiplied(
                    0,
                    0,
                    0,
                    if self.is_dark { 115 } else { 64 },
                ),
                divider: with_alpha(ink, 44),
                divider_hover: with_alpha(ink, 155),
                is_light_surface: false,
            }
        }
    }

    fn forest_light() -> Self {
        Self {
            family: ThemeFamily::Forest,
            is_dark: false,
            window_top: rgb(0xF6F6F6),
            window_bottom: rgb(0xF2F4F2),
            shell: rgb(0xF6F6F6),
            content: rgb(0xFFFFFF),
            bg_container: rgb(0xFFFFFF),
            bg_elevated: rgb(0xF9F9F9),
            bg_spotlight: rgb(0xFAFAFA),
            bg_highlight: rgb(0x080807),
            bg_highlight_hover: rgb(0x1C1C1A),
            bg_base: rgb(0xFFFFFF),
            fill: rgb(0xDFDFDF),
            fill_secondary: rgb(0xEFEFEF),
            fill_tertiary: rgb(0xF6F6F6),
            fill_quaternary: rgb(0xFCFCFC),
            button_raised_bg: rgb(0xFFFFFF),
            button_raised_hover: rgb(0xF9F9F9),
            text: rgb(0x141414),
            text_secondary: rgb(0x636261),
            text_tertiary: rgb(0x797876),
            text_quaternary: rgb(0x9E9D9C),
            text_on_primary: rgb(0xFDFDFD),
            border: rgb(0xBCBBBA),
            border_secondary: rgb(0xDDDDDD),
            border_tertiary: rgb(0xE6E6E6),
            border_quaternary: rgb(0xEEEEEE),
            border_inset: Color32::from_rgba_unmultiplied(0, 0, 0, 20),
            primary: rgb(0x4B6F5A),
            primary_hover: rgb(0x436651),
            primary_active: rgb(0x3A5747),
            primary_bg: rgb(0xF2F4F2),
            primary_bg_hover: rgb(0xE8ECEA),
            primary_border: rgb(0xD5DBD8),
            primary_text: rgb(0x4B6F5A),
            link: rgb(0x4D9868),
            success: rgb(0x579B6E),
            success_bg: rgb(0xEBF7F0),
            success_border: rgb(0xB3DDC2),
            warn: rgb(0xC98816),
            warn_bg: rgb(0xFEFBE8),
            warn_border: rgb(0xFBE6C3),
            error: rgb(0xEC5B56),
            error_bg: rgb(0xFDF2F0),
            error_border: rgb(0xF7CEC9),
            info: rgb(0x3B81E9),
            info_bg: rgb(0xE9F6FE),
            info_border: rgb(0xBAE2FC),
            switch_off_bg: rgb(0xE4E5E4),
            switch_off_border: rgb(0xD2D4D2),
            swatch: ThemeSwatch {
                bg_top: rgb(0xF2F4F2),
                bg_bottom: rgb(0xF2F4F2),
                accent: rgb(0x4B765C),
                card: rgb(0xFBFCFB),
                border: rgb(0xD5DBD8),
                lines: rgb(0xC9CFCA),
                dock: rgb(0x080807),
                dock_ink: rgb(0xFDFDFD),
            },
        }
    }

    fn forest_dark() -> Self {
        Self {
            family: ThemeFamily::Forest,
            is_dark: true,
            window_top: rgb(0x242624),
            window_bottom: rgb(0x242624),
            shell: rgb(0x242624),
            content: rgb(0x191B1A),
            bg_container: rgb(0x191B1A),
            bg_elevated: rgb(0x252825),
            bg_spotlight: rgb(0x292E2A),
            bg_highlight: rgb(0xFFFFFF),
            bg_highlight_hover: rgb(0xEEEEEB),
            bg_base: rgb(0x222523),
            fill: rgb(0x363D37),
            fill_secondary: rgb(0x2D332E),
            fill_tertiary: rgb(0x252B26),
            fill_quaternary: rgb(0x212622),
            button_raised_bg: rgb(0x2D332E),
            button_raised_hover: rgb(0x363D37),
            text: rgb(0xD9DCD9),
            text_secondary: rgb(0xB3BAB4),
            text_tertiary: rgb(0x949D96),
            text_quaternary: rgb(0x8A948C),
            text_on_primary: rgb(0x080807),
            border: rgb(0x4B554D),
            border_secondary: rgb(0x404842),
            border_tertiary: rgb(0x363C37),
            border_quaternary: rgb(0x2B302C),
            border_inset: Color32::from_rgba_unmultiplied(255, 255, 255, 20),
            primary: rgb(0x4D9C61),
            primary_hover: rgb(0x62AD78),
            primary_active: rgb(0x428955),
            primary_bg: rgb(0x14261C),
            primary_bg_hover: rgb(0x1A2E21),
            primary_border: rgb(0x335942),
            primary_text: rgb(0x8EE5A1),
            link: rgb(0x8EE5A1),
            success: rgb(0x73CD94),
            success_bg: rgb(0x14261C),
            success_border: rgb(0x335942),
            warn: rgb(0xFAAD14),
            warn_bg: rgb(0x4A4019),
            warn_border: rgb(0x664D19),
            error: rgb(0xFF4D4F),
            error_bg: rgb(0x4A1A1B),
            error_border: rgb(0x663338),
            info: rgb(0x0B83F1),
            info_bg: rgb(0x1A2838),
            info_border: rgb(0x2A4050),
            switch_off_bg: rgb(0x4B534C),
            switch_off_border: rgb(0x576158),
            swatch: ThemeSwatch {
                bg_top: rgb(0x191B1A),
                bg_bottom: rgb(0x191B1A),
                accent: rgb(0x4D9C61),
                card: rgb(0x252825),
                border: rgb(0x363C37),
                lines: rgb(0x949D96),
                dock: rgb(0x292E2A),
                dock_ink: rgb(0xD9DCD9),
            },
        }
    }

    fn mint_light() -> Self {
        Self {
            family: ThemeFamily::Mint,
            is_dark: false,
            window_top: rgb(0xC9E8DD),
            window_bottom: rgb(0xC9E8DD),
            shell: rgb(0xC9E8DD),
            content: rgb(0xFFFFFF),
            bg_container: rgb(0xFFFFFF),
            bg_elevated: rgb(0xF9F9F9),
            bg_spotlight: rgb(0xFAFAFA),
            bg_highlight: rgb(0x080807),
            bg_highlight_hover: rgb(0x1C1C1A),
            bg_base: rgb(0xFFFFFF),
            fill: rgb(0xDFDFDF),
            fill_secondary: rgb(0xEAF2EF),
            fill_tertiary: rgb(0xF4F9F7),
            fill_quaternary: rgb(0xFBFEFC),
            button_raised_bg: rgb(0xFFFFFF),
            button_raised_hover: rgb(0xF4F9F7),
            text: rgb(0x2F4B2D),
            text_secondary: rgb(0x536157),
            text_tertiary: rgb(0x737F76),
            text_quaternary: rgb(0x98A29A),
            text_on_primary: rgb(0xF7FAF8),
            border: rgb(0xAFCBC1),
            border_secondary: rgb(0xD1E4DD),
            border_tertiary: rgb(0xE1EEE9),
            border_quaternary: rgb(0xEEF6F3),
            border_inset: Color32::from_rgba_unmultiplied(0, 0, 0, 20),
            primary: rgb(0x3B8F76),
            primary_hover: rgb(0x4FA98F),
            primary_active: rgb(0x2F7862),
            primary_bg: rgb(0xE6F5F0),
            primary_bg_hover: rgb(0xCFE9DF),
            primary_border: rgb(0xA9D8C8),
            primary_text: rgb(0x267861),
            link: rgb(0x2A7B68),
            success: rgb(0x579B6E),
            success_bg: rgb(0xEBF7F0),
            success_border: rgb(0xB3DDC2),
            warn: rgb(0xC98816),
            warn_bg: rgb(0xFEFBE8),
            warn_border: rgb(0xFBE6C3),
            error: rgb(0xEC5B56),
            error_bg: rgb(0xFDF2F0),
            error_border: rgb(0xF7CEC9),
            info: rgb(0x3B81E9),
            info_bg: rgb(0xE9F6FE),
            info_border: rgb(0xBAE2FC),
            switch_off_bg: rgb(0xD8E8E2),
            switch_off_border: rgb(0xBFD8CE),
            swatch: ThemeSwatch {
                bg_top: rgb(0xF1F8F5),
                bg_bottom: rgb(0xC9E8DD),
                accent: rgb(0x4FA98F),
                card: rgb(0xFBFDFC),
                border: rgb(0xD1E4DD),
                lines: rgb(0xAFCBC1),
                dock: rgb(0x080807),
                dock_ink: rgb(0xF7FAF8),
            },
        }
    }

    fn mint_dark() -> Self {
        Self {
            family: ThemeFamily::Mint,
            is_dark: true,
            window_top: rgb(0x0B110E),
            window_bottom: rgb(0x112820),
            shell: rgb(0x112820),
            content: rgb(0x121A16),
            bg_container: rgb(0x0E1411),
            bg_elevated: rgb(0x1A2420),
            bg_spotlight: rgb(0x1A2822),
            bg_highlight: rgb(0xEAF3EF),
            bg_highlight_hover: rgb(0xD8E7E0),
            bg_base: rgb(0x0A0F0D),
            fill: rgb(0x2B3731),
            fill_secondary: rgb(0x232E29),
            fill_tertiary: rgb(0x1A2420),
            fill_quaternary: rgb(0x151E1A),
            button_raised_bg: rgb(0x232E29),
            button_raised_hover: rgb(0x2B3731),
            text: rgb(0xEAF3EF),
            text_secondary: rgb(0xB0C3BA),
            text_tertiary: rgb(0x788F85),
            text_quaternary: rgb(0x52645C),
            text_on_primary: rgb(0x07130F),
            border: rgb(0x394A42),
            border_secondary: rgb(0x314039),
            border_tertiary: rgb(0x27332E),
            border_quaternary: rgb(0x1D2722),
            border_inset: Color32::from_rgba_unmultiplied(255, 255, 255, 20),
            primary: rgb(0x62C9A8),
            primary_hover: rgb(0x8DE2C5),
            primary_active: rgb(0x76D9B9),
            primary_bg: rgb(0x122A24),
            primary_bg_hover: rgb(0x18362E),
            primary_border: rgb(0x285546),
            primary_text: rgb(0x75D7B7),
            link: rgb(0x75D7B7),
            success: rgb(0x73CD94),
            success_bg: rgb(0x14261C),
            success_border: rgb(0x335942),
            warn: rgb(0xFAAD14),
            warn_bg: rgb(0x4A4019),
            warn_border: rgb(0x664D19),
            error: rgb(0xFF4D4F),
            error_bg: rgb(0x4A1A1B),
            error_border: rgb(0x663338),
            info: rgb(0x0B83F1),
            info_bg: rgb(0x1A2838),
            info_border: rgb(0x2A4050),
            switch_off_bg: rgb(0x3E4E46),
            switch_off_border: rgb(0x4A5E54),
            swatch: ThemeSwatch {
                bg_top: rgb(0x0B110E),
                bg_bottom: rgb(0x112820),
                accent: rgb(0x62C9A8),
                card: rgb(0x1A2420),
                border: rgb(0x314039),
                lines: rgb(0x52645C),
                dock: rgb(0x1A2822),
                dock_ink: rgb(0xEAF3EF),
            },
        }
    }

    fn bee_light() -> Self {
        Self {
            family: ThemeFamily::Bee,
            is_dark: false,
            window_top: rgb(0xE6E6B6),
            window_bottom: rgb(0xC4D0DA),
            shell: rgb(0xEAEED9),
            content: rgb(0xFFFFFF),
            bg_container: rgb(0xFFFFFF),
            bg_elevated: rgb(0xF9F9F9),
            bg_spotlight: rgb(0xD5DCBB),
            bg_highlight: rgb(0x080807),
            bg_highlight_hover: rgb(0x232320),
            bg_base: rgb(0xFFFFFF),
            fill: rgb(0xDFDFDF),
            fill_secondary: rgb(0xEFEFEF),
            fill_tertiary: rgb(0xF6F6F6),
            fill_quaternary: rgb(0xFCFCFC),
            button_raised_bg: rgb(0xFFFFFF),
            button_raised_hover: rgb(0xF8F8F4),
            text: rgb(0x141414),
            text_secondary: rgb(0x636261),
            text_tertiary: rgb(0x797876),
            text_quaternary: rgb(0x9E9D9C),
            text_on_primary: rgb(0xFDFDFD),
            border: rgb(0xBCBBBA),
            border_secondary: rgb(0xDDDDDD),
            border_tertiary: rgb(0xE6E6E6),
            border_quaternary: rgb(0xEEEEEE),
            border_inset: Color32::from_rgba_unmultiplied(0, 0, 0, 20),
            primary: rgb(0x0D0D0D),
            primary_hover: rgb(0x2E2E2B),
            primary_active: rgb(0x3A5747),
            primary_bg: rgb(0xF5F2E4),
            primary_bg_hover: rgb(0xECE6CC),
            primary_border: rgb(0xDED6B4),
            primary_text: rgb(0x4B6F5A),
            link: rgb(0x4D9868),
            success: rgb(0x579B6E),
            success_bg: rgb(0xEBF7F0),
            success_border: rgb(0xB3DDC2),
            warn: rgb(0xC98816),
            warn_bg: rgb(0xFEFBE8),
            warn_border: rgb(0xFBE6C3),
            error: rgb(0xEC5B56),
            error_bg: rgb(0xFDF2F0),
            error_border: rgb(0xF7CEC9),
            info: rgb(0x3B81E9),
            info_bg: rgb(0xE9F6FE),
            info_border: rgb(0xBAE2FC),
            switch_off_bg: rgb(0xE6E6DF),
            switch_off_border: rgb(0xD2D2C7),
            swatch: ThemeSwatch {
                bg_top: rgb(0xF3EFC7),
                bg_bottom: rgb(0xDDE7EF),
                accent: rgb(0xC4B267),
                card: rgb(0xF7F8F3),
                border: rgb(0xE7E8DF),
                lines: rgb(0xB7BAB4),
                dock: rgb(0x080807),
                dock_ink: rgb(0xFDFDFD),
            },
        }
    }

    fn bee_dark() -> Self {
        Self {
            family: ThemeFamily::Bee,
            is_dark: true,
            window_top: rgb(0x222012),
            window_bottom: rgb(0x131B22),
            shell: rgb(0x10110E),
            content: rgb(0x171814),
            bg_container: rgb(0x12130F),
            bg_elevated: rgb(0x20221D),
            bg_spotlight: rgb(0x292919),
            bg_highlight: rgb(0xF2F1E8),
            bg_highlight_hover: rgb(0xDFDED4),
            bg_base: rgb(0x0F100D),
            fill: rgb(0x363830),
            fill_secondary: rgb(0x2C2E28),
            fill_tertiary: rgb(0x23251F),
            fill_quaternary: rgb(0x1D1F1A),
            button_raised_bg: rgb(0x2C2E28),
            button_raised_hover: rgb(0x363830),
            text: rgb(0xF2F1E8),
            text_secondary: rgb(0xC1BFB1),
            text_tertiary: rgb(0x89877A),
            text_quaternary: rgb(0x626056),
            text_on_primary: rgb(0x171407),
            border: rgb(0x47483F),
            border_secondary: rgb(0x3B3D36),
            border_tertiary: rgb(0x30322D),
            border_quaternary: rgb(0x252721),
            border_inset: Color32::from_rgba_unmultiplied(255, 255, 255, 20),
            primary: rgb(0xE0C65C),
            primary_hover: rgb(0xF0DA78),
            primary_active: rgb(0xE8D06E),
            primary_bg: rgb(0x2E2916),
            primary_bg_hover: rgb(0x3A331A),
            primary_border: rgb(0x5A4D1F),
            primary_text: rgb(0xE6CE6A),
            link: rgb(0xE6CE6A),
            success: rgb(0x73CD94),
            success_bg: rgb(0x14261C),
            success_border: rgb(0x335942),
            warn: rgb(0xFAAD14),
            warn_bg: rgb(0x4A4019),
            warn_border: rgb(0x664D19),
            error: rgb(0xFF4D4F),
            error_bg: rgb(0x4A1A1B),
            error_border: rgb(0x663338),
            info: rgb(0x0B83F1),
            info_bg: rgb(0x1A2838),
            info_border: rgb(0x2A4050),
            switch_off_bg: rgb(0x4C4E44),
            switch_off_border: rgb(0x5A5C50),
            swatch: ThemeSwatch {
                bg_top: rgb(0x292713),
                bg_bottom: rgb(0x17232C),
                accent: rgb(0xE0C65C),
                card: rgb(0x1F211C),
                border: rgb(0x3E4038),
                lines: rgb(0x6F6D5D),
                dock: rgb(0x292919),
                dock_ink: rgb(0xF2F1E8),
            },
        }
    }

    fn parchment_light() -> Self {
        Self {
            family: ThemeFamily::Parchment,
            is_dark: false,
            window_top: rgb(0xF7F5F0),
            window_bottom: rgb(0xF3EFE8),
            shell: rgb(0xF7F5F0),
            content: rgb(0xFFFFFF),
            bg_container: rgb(0xFFFFFF),
            bg_elevated: rgb(0xF6F5F3),
            bg_spotlight: rgb(0xFFFFFF),
            bg_highlight: rgb(0x202116),
            bg_highlight_hover: rgb(0x2D2A22),
            bg_base: rgb(0xFFFFFF),
            fill: rgb(0xF1F0ED),
            fill_secondary: rgb(0xE9E8E5),
            fill_tertiary: rgb(0xF5F4F1),
            fill_quaternary: rgb(0xFAF9F7),
            button_raised_bg: rgb(0xFFFFFF),
            button_raised_hover: rgb(0xFAF9F7),
            text: rgb(0x202116),
            text_secondary: rgb(0x4A463C),
            text_tertiary: rgb(0x6B665C),
            text_quaternary: rgb(0xA7A49B),
            text_on_primary: rgb(0xFFF9F4),
            border: rgb(0xD4CFC6),
            border_secondary: rgb(0xE5E1D9),
            border_tertiary: rgb(0xEDE9E2),
            border_quaternary: rgb(0xF3EFE8),
            border_inset: Color32::from_rgba_unmultiplied(0, 0, 0, 20),
            primary: rgb(0xC96442),
            primary_hover: rgb(0xB24E32),
            primary_active: rgb(0xA9432A),
            primary_bg: rgb(0xF5ECE8),
            primary_bg_hover: rgb(0xEEDDD6),
            primary_border: rgb(0xF2C7B6),
            primary_text: rgb(0xC96442),
            link: rgb(0xC96442),
            success: rgb(0x5A7A5E),
            success_bg: rgb(0xEEF2ED),
            success_border: rgb(0xC5D4C4),
            warn: rgb(0x8A5A00),
            warn_bg: rgb(0xFFFBE6),
            warn_border: rgb(0xFFE5BF),
            error: rgb(0xC9363E),
            error_bg: rgb(0xFFF2F0),
            error_border: rgb(0xFFCCC7),
            info: rgb(0x3B81E9),
            info_bg: rgb(0xE9F6FE),
            info_border: rgb(0xBAE2FC),
            switch_off_bg: rgb(0xE6E3DD),
            switch_off_border: rgb(0xD4CFC6),
            swatch: ThemeSwatch {
                bg_top: rgb(0xFDFCFA),
                bg_bottom: rgb(0xF3EFE8),
                accent: rgb(0xC96442),
                card: rgb(0xFAF9F6),
                border: rgb(0xE5E1D9),
                lines: rgb(0xD4CFC6),
                dock: rgb(0x202116),
                dock_ink: rgb(0xFFF9F4),
            },
        }
    }

    fn parchment_dark() -> Self {
        Self {
            family: ThemeFamily::Parchment,
            is_dark: true,
            window_top: rgb(0x151310),
            window_bottom: rgb(0x292017),
            shell: rgb(0x292017),
            content: rgb(0x1B1815),
            bg_container: rgb(0x171512),
            bg_elevated: rgb(0x26221D),
            bg_spotlight: rgb(0x2C251F),
            bg_highlight: rgb(0xF1ECE5),
            bg_highlight_hover: rgb(0xDED5CC),
            bg_base: rgb(0x12100E),
            fill: rgb(0x3B352F),
            fill_secondary: rgb(0x302B26),
            fill_tertiary: rgb(0x26221D),
            fill_quaternary: rgb(0x201C18),
            button_raised_bg: rgb(0x302B26),
            button_raised_hover: rgb(0x3B352F),
            text: rgb(0xF1ECE5),
            text_secondary: rgb(0xC2B7AC),
            text_tertiary: rgb(0x8E8175),
            text_quaternary: rgb(0x665B52),
            text_on_primary: rgb(0x1B0E09),
            border: rgb(0x4B433B),
            border_secondary: rgb(0x413A33),
            border_tertiary: rgb(0x352F2A),
            border_quaternary: rgb(0x292520),
            border_inset: Color32::from_rgba_unmultiplied(255, 255, 255, 20),
            primary: rgb(0xE08A68),
            primary_hover: rgb(0xEEA184),
            primary_active: rgb(0xE79576),
            primary_bg: rgb(0x321F19),
            primary_bg_hover: rgb(0x43271F),
            primary_border: rgb(0x704233),
            primary_text: rgb(0xE79576),
            link: rgb(0xE79576),
            success: rgb(0x73CD94),
            success_bg: rgb(0x14261C),
            success_border: rgb(0x335942),
            warn: rgb(0xFAAD14),
            warn_bg: rgb(0x4A4019),
            warn_border: rgb(0x664D19),
            error: rgb(0xFF4D4F),
            error_bg: rgb(0x4A1A1B),
            error_border: rgb(0x663338),
            info: rgb(0x0B83F1),
            info_bg: rgb(0x1A2838),
            info_border: rgb(0x2A4050),
            switch_off_bg: rgb(0x524A42),
            switch_off_border: rgb(0x62584E),
            swatch: ThemeSwatch {
                bg_top: rgb(0x151310),
                bg_bottom: rgb(0x292017),
                accent: rgb(0xE08A68),
                card: rgb(0x26221D),
                border: rgb(0x413A33),
                lines: rgb(0x6E645B),
                dock: rgb(0x2C251F),
                dock_ink: rgb(0xF1ECE5),
            },
        }
    }
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let windir = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| "C:\\Windows".into());
    for (name, file) in [
        ("segoe", "segoeui.ttf"),
        ("msyh", "msyh.ttc"),
        ("consola", "consola.ttf"),
    ] {
        if let Ok(bytes) = std::fs::read(windir.join("Fonts").join(file)) {
            fonts
                .font_data
                .insert(name.into(), Arc::new(FontData::from_owned(bytes)));
        }
    }
    for (index, name) in ["segoe", "msyh"].iter().enumerate() {
        if fonts.font_data.contains_key(*name) {
            let list = fonts.families.entry(FontFamily::Proportional).or_default();
            list.insert(index.min(list.len()), (*name).into());
        }
    }
    for (index, name) in ["consola", "msyh"].iter().enumerate() {
        if fonts.font_data.contains_key(*name) {
            let list = fonts.families.entry(FontFamily::Monospace).or_default();
            list.insert(index.min(list.len()), (*name).into());
        }
    }
    ctx.set_fonts(fonts);
}

pub fn apply_theme(ctx: &egui::Context, tokens: &ThemeTokens) {
    ctx.set_theme(if tokens.is_dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });

    let mut visuals = if tokens.is_dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    visuals.panel_fill = tokens.shell;
    visuals.window_fill = tokens.bg_base;
    visuals.faint_bg_color = tokens.fill_tertiary;
    visuals.extreme_bg_color = tokens.bg_container;
    visuals.code_bg_color = tokens.fill_tertiary;
    visuals.override_text_color = Some(tokens.text);
    visuals.hyperlink_color = tokens.link;
    visuals.warn_fg_color = tokens.warn;
    visuals.error_fg_color = tokens.error;
    visuals.selection.bg_fill = tokens.primary_bg_hover;
    visuals.selection.stroke = Stroke::new(1.0_f32, tokens.primary);
    visuals.window_corner_radius = CornerRadius::same(16);
    visuals.window_stroke = Stroke::new(1.0_f32, tokens.border_tertiary);
    visuals.window_shadow = egui::Shadow {
        offset: [0, 12],
        blur: 28,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(0, 0, 0, if tokens.is_dark { 110 } else { 36 }),
    };
    visuals.popup_shadow = egui::Shadow {
        offset: [0, 8],
        blur: 20,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(0, 0, 0, if tokens.is_dark { 100 } else { 28 }),
    };
    visuals.menu_corner_radius = CornerRadius::same(12);

    visuals.widgets.noninteractive.bg_fill = tokens.bg_container;
    visuals.widgets.noninteractive.weak_bg_fill = tokens.fill_tertiary;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, tokens.border_tertiary);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, tokens.text_secondary);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = tokens.fill_secondary;
    visuals.widgets.inactive.weak_bg_fill = tokens.button_raised_bg;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, tokens.border_tertiary);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, tokens.text);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
    visuals.slider_trailing_fill = true;

    visuals.widgets.hovered.bg_fill = tokens.fill_tertiary;
    visuals.widgets.hovered.weak_bg_fill = tokens.button_raised_hover;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, tokens.border_secondary);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, tokens.text);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
    visuals.widgets.hovered.expansion = 0.0;

    visuals.widgets.active.bg_fill = tokens.primary_bg;
    visuals.widgets.active.weak_bg_fill = tokens.fill_secondary;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, tokens.primary);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, tokens.text);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);
    visuals.widgets.active.expansion = 0.0;

    visuals.widgets.open.bg_fill = tokens.bg_elevated;
    visuals.widgets.open.weak_bg_fill = tokens.fill_secondary;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, tokens.border_secondary);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, tokens.text);
    visuals.widgets.open.corner_radius = CornerRadius::same(8);

    ctx.set_visuals(visuals);

    ctx.style_mut(|style| {
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 5.0);
        style.spacing.interact_size.y = 28.0;
        style.spacing.slider_width = 180.0;
        style.spacing.combo_height = 240.0;
        style.spacing.scroll.bar_width = 6.0;
        style.spacing.scroll.floating = true;
        style.spacing.scroll.floating_width = 6.0;
        style.spacing.scroll.floating_allocated_width = 0.0;
        style.interaction.tooltip_delay = 0.25;
        use egui::{FontId, TextStyle::*};
        style.text_styles = [
            (Heading, FontId::proportional(20.0)),
            (Body, FontId::proportional(13.5)),
            (Button, FontId::proportional(13.0)),
            (Small, FontId::proportional(11.5)),
            (Monospace, FontId::monospace(12.5)),
        ]
        .into();
    });
}

#[derive(Default)]
pub struct PeakHold {
    value: f32,
    since: Option<std::time::Instant>,
}

impl PeakHold {
    pub fn update(&mut self, level: f32) -> f32 {
        let now = std::time::Instant::now();
        let expired = self
            .since
            .is_none_or(|t| now.duration_since(t).as_millis() > 1500);
        if level >= self.value || expired {
            self.value = if expired && level < self.value {
                (self.value - 0.02).max(level)
            } else {
                level
            };
            if level >= self.value {
                self.since = Some(now);
            }
        }
        self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relative_luminance(c: Color32) -> f32 {
        let ch = |v: u8| {
            let s = v as f32 / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
    }

    fn contrast_ratio(a: Color32, b: Color32) -> f32 {
        let la = relative_luminance(a);
        let lb = relative_luminance(b);
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn all_eight_themes_are_distinct_and_readable() {
        let mut signatures = Vec::new();
        for family in ThemeFamily::ALL {
            for is_dark in [false, true] {
                let t = ThemeTokens::for_variant(family, is_dark);
                assert_eq!(t.family, family);
                assert_eq!(t.is_dark, is_dark);
                assert!(
                    contrast_ratio(t.text, t.content) >= 7.0,
                    "low body contrast for {family:?} dark={is_dark}"
                );
                assert!(
                    contrast_ratio(t.text_on_primary, t.primary) >= 3.0,
                    "low primary CTA contrast for {family:?} dark={is_dark}"
                );
                for appearance in DockAppearance::ALL {
                    let d = t.dock_colors(appearance);
                    assert!(
                        contrast_ratio(d.ink, d.surface) >= 7.0,
                        "low dock contrast for {family:?} dark={is_dark} dock={appearance:?}"
                    );
                }
                signatures.push((t.shell, t.content, t.primary));
            }
        }
        signatures.sort_by_key(|(a, b, c)| (a.to_array(), b.to_array(), c.to_array()));
        signatures.dedup();
        assert_eq!(signatures.len(), 8);
    }

    #[test]
    fn auto_mode_tracks_system_dark_flag() {
        let light = ThemeTokens::resolve(ThemeFamily::Forest, ColorMode::Auto, false);
        let dark = ThemeTokens::resolve(ThemeFamily::Forest, ColorMode::Auto, true);
        assert!(!light.is_dark);
        assert!(dark.is_dark);
        assert_ne!(light.content, dark.content);
    }

    #[test]
    fn resilient_enum_deserialization_falls_back_to_defaults() {
        let family: ThemeFamily = serde_json::from_str("\"unknown-future-theme\"").unwrap();
        let mode: ColorMode = serde_json::from_str("\"solarized\"").unwrap();
        let dock: DockAppearance = serde_json::from_str("\"transparent-ultra\"").unwrap();
        assert_eq!(family, ThemeFamily::Forest);
        assert_eq!(mode, ColorMode::Auto);
        assert_eq!(dock, DockAppearance::App);
    }
}
