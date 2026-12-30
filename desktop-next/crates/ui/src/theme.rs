//! Cores, raios e fonte dos mockups aprovados, sobre o tema da biblioteca.

use std::borrow::Cow;

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, Hsla, Pixels, px, rgba};
use omapasswd_next_platform::ThemePreference;

pub const PANEL_RADIUS: Pixels = px(20.);
pub const FONT: &str = "JetBrains Mono";

/// As cores de um modo (RRGGBBAA), do `:root` dos mockups.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub background: u32,
    pub foreground: u32,
    pub muted: u32,
    pub muted_foreground: u32,
    pub border: u32,
    pub input: u32,
    pub sidebar: u32,
    pub sidebar_accent: u32,
    pub primary: u32,
    pub primary_foreground: u32,
    pub primary_hover: u32,
    pub secondary: u32,
    pub secondary_hover: u32,
    pub hover: u32,
    pub selected: u32,
    pub selected_border: u32,
    pub ring: u32,
    pub red: u32,
    pub green: u32,
    pub yellow: u32,
    pub blue: u32,
    pub switch: u32,
    pub title_bar: u32,
    pub overlay: u32,
}

pub const LIGHT: Palette = Palette {
    background: 0xffffffff,
    foreground: 0x0a0a0aff,
    muted: 0xf5f5f5ff,
    muted_foreground: 0x686868ff,
    border: 0xe5e5e5ff,
    input: 0xe5e5e5ff,
    sidebar: 0xfafafaff,
    sidebar_accent: 0xe5e5e5ff,
    primary: 0x171717ff,
    primary_foreground: 0xfafafaff,
    primary_hover: 0x262626ff,
    secondary: 0xe5e5e5ff,
    secondary_hover: 0xd4d4d4ff,
    hover: 0xf5f5f5ff,
    selected: 0xbfdbfe33,
    selected_border: 0x60a5faff,
    ring: 0xa3a3a3ff,
    red: 0xdc2626ff,
    green: 0x15803dff,
    yellow: 0xa16207ff,
    blue: 0x2563ebff,
    switch: 0xd4d4d4ff,
    title_bar: 0xf8f8f8ff,
    overlay: 0x0000004d,
};

pub const DARK: Palette = Palette {
    background: 0x0a0a0aff,
    foreground: 0xfafafaff,
    muted: 0x262626ff,
    muted_foreground: 0xa3a3a3ff,
    border: 0x262626ff,
    input: 0x2f2f2fff,
    sidebar: 0x0a0a0aff,
    sidebar_accent: 0x262626ff,
    primary: 0xfafafaff,
    primary_foreground: 0x171717ff,
    primary_hover: 0xf5f5f5ff,
    secondary: 0x262626ff,
    secondary_hover: 0x333333ff,
    hover: 0x171717ff,
    selected: 0x1e40af33,
    selected_border: 0x1d4ed8ff,
    ring: 0x737373ff,
    red: 0xf87171ff,
    green: 0x4ade80ff,
    yellow: 0xfacc15ff,
    blue: 0x60a5faff,
    switch: 0x404040ff,
    title_bar: 0x171717ff,
    overlay: 0x00000099,
};

/// Uma vez por processo, antes da primeira janela.
pub fn init(preference: ThemePreference, system_dark: bool, cx: &mut App) {
    // Um arquivo por peso: de uma fonte variável, o gpui só desenha o normal.
    let fonts: [&[u8]; 3] = [
        include_bytes!("../fonts/JetBrainsMono-Regular.ttf"),
        include_bytes!("../fonts/JetBrainsMono-Medium.ttf"),
        include_bytes!("../fonts/JetBrainsMono-SemiBold.ttf"),
    ];
    if let Err(e) = cx.text_system().add_fonts(fonts.map(Cow::Borrowed).to_vec()) {
        eprintln!("omapasswd-next: fonte embutida recusada: {e}");
    }
    apply(preference, system_dark, cx);
}

fn mode(preference: ThemePreference, system_dark: bool) -> ThemeMode {
    let dark = match preference {
        ThemePreference::Light => false,
        ThemePreference::Dark => true,
        ThemePreference::System => system_dark,
    };
    if dark { ThemeMode::Dark } else { ThemeMode::Light }
}

/// Aplica a preferência a todas as janelas.
pub fn apply(preference: ThemePreference, system_dark: bool, cx: &mut App) {
    let mode = mode(preference, system_dark);
    // Primeiro o modo: ele recarrega as cores da biblioteca.
    Theme::change(mode, None, cx);
    let p = if mode == ThemeMode::Dark { DARK } else { LIGHT };
    let c = |hex: u32| Hsla::from(rgba(hex));
    Theme::update(cx, |theme| {
        theme.font_family = FONT.into();
        theme.mono_font_family = FONT.into();
        theme.font_size = px(14.);
        theme.radius = px(10.);
        theme.radius_lg = px(14.);
        let colors = &mut theme.colors;
        colors.background = c(p.background);
        colors.foreground = c(p.foreground);
        colors.muted = c(p.muted);
        colors.muted_foreground = c(p.muted_foreground);
        colors.border = c(p.border);
        colors.input = c(p.input);
        colors.sidebar = c(p.sidebar);
        colors.sidebar_accent = c(p.sidebar_accent);
        colors.primary = c(p.primary);
        colors.primary_foreground = c(p.primary_foreground);
        colors.primary_hover = c(p.primary_hover);
        colors.secondary = c(p.secondary);
        colors.secondary_hover = c(p.secondary_hover);
        colors.list_hover = c(p.hover);
        colors.list_active = c(p.selected);
        colors.list_active_border = c(p.selected_border);
        colors.ring = c(p.ring);
        colors.danger = c(p.red);
        colors.success = c(p.green);
        colors.warning = c(p.yellow);
        colors.info = c(p.blue);
        colors.switch = c(p.switch);
        colors.title_bar = c(p.title_bar);
        colors.overlay = c(p.overlay);
    });
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icons::HUES;

    fn channels(hex: u32) -> [f64; 4] {
        hex.to_be_bytes().map(|b| f64::from(b) / 255.)
    }

    /// `top`, com a transparência dela, sobre `under`.
    fn over(top: u32, under: u32) -> [f64; 3] {
        let (t, u) = (channels(top), channels(under));
        std::array::from_fn(|i| t[i] * t[3] + u[i] * (1. - t[3]))
    }

    fn luminance(c: [f64; 3]) -> f64 {
        let l = c.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
        0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]
    }

    fn contrast(text: u32, surface: u32, under: u32) -> f64 {
        let (a, b) = (luminance(over(text, under)), luminance(over(surface, under)));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn every_text_has_enough_contrast_in_both_modes() {
        for (name, p) in [("claro", LIGHT), ("escuro", DARK)] {
            let surfaces = [p.background, p.sidebar, p.hover, p.selected, p.title_bar, p.muted];
            let mut pairs: Vec<(u32, u32)> =
                surfaces.iter().flat_map(|s| [(p.foreground, *s), (p.muted_foreground, *s)]).collect();
            pairs.extend([
                (p.primary_foreground, p.primary),
                (p.primary_foreground, p.primary_hover),
                (p.foreground, p.secondary),
                (p.foreground, p.secondary_hover),
                (p.foreground, p.sidebar_accent),
            ]);
            pairs.extend([p.red, p.green, p.yellow, p.blue].map(|c| (c, p.background)));
            pairs.extend(HUES.map(|h| if name == "claro" { h.light } else { h.dark }));
            for (text, surface) in pairs {
                let ratio = contrast(text, surface, p.background);
                assert!(ratio >= 4.5, "{name}: {text:08x} sobre {surface:08x} = {ratio:.2}");
            }
        }
    }

    #[test]
    fn the_preference_beats_the_system() {
        use ThemePreference::*;
        assert_eq!(mode(System, true), ThemeMode::Dark);
        assert_eq!(mode(System, false), ThemeMode::Light);
        assert_eq!(mode(Dark, false), ThemeMode::Dark);
        assert_eq!(mode(Light, true), ThemeMode::Light);
    }
}
