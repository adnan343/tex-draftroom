use std::fs;
use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, CornerRadius, Stroke, Style, Visuals};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    System,
    Light,
    Dark,
}

impl Appearance {
    pub fn as_str(self) -> &'static str {
        match self {
            Appearance::System => "system",
            Appearance::Light => "light",
            Appearance::Dark => "dark",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "system" => Some(Appearance::System),
            "light" => Some(Appearance::Light),
            "dark" => Some(Appearance::Dark),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Appearance::System => "System",
            Appearance::Light => "Light",
            Appearance::Dark => "Dark",
        }
    }
}

pub fn load_appearance(user_data: &Path) -> Appearance {
    fs::read_to_string(user_data.join("appearance"))
        .ok()
        .and_then(|s| Appearance::parse(&s))
        .unwrap_or(Appearance::System)
}

pub fn save_appearance(user_data: &Path, appearance: Appearance) -> Result<(), String> {
    fs::create_dir_all(user_data).map_err(|e| format!("Could not create config directory: {e}"))?;
    let target = user_data.join("appearance");
    let temp = user_data.join(format!("appearance-{}", std::process::id()));
    fs::write(&temp, format!("{}\n", appearance.as_str()))
        .map_err(|e| format!("Could not save appearance: {e}"))?;
    if let Err(e) = fs::rename(&temp, &target) {
        let _ = fs::remove_file(&temp);
        return Err(format!("Could not update appearance: {e}"));
    }
    Ok(())
}

pub fn user_data_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("DRAFTROOM_USER_DATA") {
        if !custom.is_empty() {
            return PathBuf::from(custom);
        }
    }
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("TeX Draftroom")
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub surface: Color32,
    pub editor: Color32,
    pub sidebar: Color32,
    pub paper_mat: Color32,
    pub ink: Color32,
    pub muted: Color32,
    pub line: Color32,
    pub green: Color32,
    pub green_hover: Color32,
    pub on_green: Color32,
    pub green_soft: Color32,
    pub hover: Color32,
    pub active_ink: Color32,
    pub active_border: Color32,
    pub focus_ring: Color32,
    pub field_border: Color32,
    pub rust: Color32,
    pub error: Color32,
    pub error_surface: Color32,
    pub success: Color32,
    pub pending: Color32,
    pub editor_line: Color32,
    pub editor_selection: Color32,
    pub syntax_command: Color32,
    pub syntax_string: Color32,
    pub syntax_number: Color32,
    pub syntax_punctuation: Color32,
    pub syntax_name: Color32,
    pub split: Color32,
    pub paper_edge: Color32,
}

impl Palette {
    pub fn light() -> Self {
        Self {
            dark: false,
            surface: Color32::from_rgb(0xfa, 0xf9, 0xf5),
            editor: Color32::from_rgb(0xff, 0xfe, 0xfa),
            sidebar: Color32::from_rgb(0xf3, 0xf2, 0xec),
            paper_mat: Color32::from_rgb(0xe9, 0xe6, 0xdd),
            ink: Color32::from_rgb(0x25, 0x2e, 0x28),
            muted: Color32::from_rgb(0x59, 0x61, 0x58),
            line: Color32::from_rgb(0xde, 0xdf, 0xd5),
            green: Color32::from_rgb(0x28, 0x47, 0x35),
            green_hover: Color32::from_rgb(0x33, 0x56, 0x40),
            on_green: Color32::from_rgb(0xff, 0xfe, 0xfb),
            green_soft: Color32::from_rgb(0xe5, 0xeb, 0xe0),
            hover: Color32::from_rgb(0xeb, 0xec, 0xe3),
            active_ink: Color32::from_rgb(0x27, 0x4a, 0x34),
            active_border: Color32::from_rgb(0xd9, 0xe3, 0xd3),
            focus_ring: Color32::from_rgb(0x62, 0x7f, 0x5b),
            field_border: Color32::from_rgb(0xb9, 0xc5, 0xb6),
            rust: Color32::from_rgb(0x98, 0x54, 0x32),
            error: Color32::from_rgb(0x9d, 0x37, 0x2b),
            error_surface: Color32::from_rgb(0xf2, 0xe5, 0xdf),
            success: Color32::from_rgb(0x4b, 0x7d, 0x55),
            pending: Color32::from_rgb(0xb2, 0x76, 0x31),
            editor_line: Color32::from_rgb(0xf0, 0xf3, 0xe9),
            editor_selection: Color32::from_rgb(0xdc, 0xe8, 0xd7),
            syntax_command: Color32::from_rgb(0x30, 0x68, 0x49),
            syntax_string: Color32::from_rgb(0x8c, 0x53, 0x38),
            syntax_number: Color32::from_rgb(0x87, 0x59, 0x2d),
            syntax_punctuation: Color32::from_rgb(0x77, 0x72, 0x65),
            syntax_name: Color32::from_rgb(0x31, 0x5e, 0x69),
            split: Color32::from_rgb(0xe2, 0xe4, 0xd9),
            paper_edge: Color32::from_rgb(0xd9, 0xd6, 0xcc),
        }
    }

    pub fn dark() -> Self {
        Self {
            dark: true,
            surface: Color32::from_rgb(0x1d, 0x24, 0x20),
            editor: Color32::from_rgb(0x18, 0x1e, 0x1b),
            sidebar: Color32::from_rgb(0x21, 0x29, 0x23),
            paper_mat: Color32::from_rgb(0x11, 0x17, 0x13),
            ink: Color32::from_rgb(0xe7, 0xed, 0xe6),
            muted: Color32::from_rgb(0xaa, 0xb8, 0xab),
            line: Color32::from_rgb(0x38, 0x45, 0x3b),
            green: Color32::from_rgb(0xaf, 0xcf, 0xae),
            green_hover: Color32::from_rgb(0xc3, 0xe0, 0xc2),
            on_green: Color32::from_rgb(0x18, 0x29, 0x1d),
            green_soft: Color32::from_rgb(0x2c, 0x40, 0x32),
            hover: Color32::from_rgb(0x2d, 0x39, 0x31),
            active_ink: Color32::from_rgb(0xd6, 0xe9, 0xd4),
            active_border: Color32::from_rgb(0x42, 0x5b, 0x47),
            focus_ring: Color32::from_rgb(0xa2, 0xc3, 0x9e),
            field_border: Color32::from_rgb(0x56, 0x67, 0x5a),
            rust: Color32::from_rgb(0xe4, 0xab, 0x84),
            error: Color32::from_rgb(0xf1, 0xa8, 0x9f),
            error_surface: Color32::from_rgb(0x4b, 0x2c, 0x2a),
            success: Color32::from_rgb(0x8a, 0xbc, 0x91),
            pending: Color32::from_rgb(0xe0, 0xa9, 0x6a),
            editor_line: Color32::from_rgb(0x25, 0x2f, 0x27),
            editor_selection: Color32::from_rgb(0x3b, 0x55, 0x40),
            syntax_command: Color32::from_rgb(0x9a, 0xc4, 0x9c),
            syntax_string: Color32::from_rgb(0xe3, 0xae, 0x87),
            syntax_number: Color32::from_rgb(0xe5, 0xc0, 0x8a),
            syntax_punctuation: Color32::from_rgb(0xae, 0xb8, 0xac),
            syntax_name: Color32::from_rgb(0x93, 0xc7, 0xcd),
            split: Color32::from_rgb(0x2e, 0x3a, 0x31),
            paper_edge: Color32::from_rgb(0x55, 0x5d, 0x53),
        }
    }

    pub fn for_appearance(appearance: Appearance, system_dark: bool) -> Self {
        let use_dark = match appearance {
            Appearance::System => system_dark,
            Appearance::Light => false,
            Appearance::Dark => true,
        };
        if use_dark { Self::dark() } else { Self::light() }
    }

    pub fn apply(&self, ctx: &egui::Context) {
        let mut visuals = if self.dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        visuals.override_text_color = Some(self.ink);
        visuals.panel_fill = self.surface;
        visuals.window_fill = self.editor;
        visuals.window_stroke = Stroke::new(1.0, self.field_border);
        visuals.window_corner_radius = CornerRadius::same(10);
        visuals.extreme_bg_color = self.editor;
        visuals.faint_bg_color = self.sidebar;
        visuals.selection.bg_fill = self.editor_selection;
        visuals.selection.stroke = Stroke::new(1.0, self.focus_ring);

        visuals.widgets.noninteractive.bg_fill = self.surface;
        visuals.widgets.noninteractive.weak_bg_fill = self.surface;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.line);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.ink);

        visuals.widgets.inactive.bg_fill = Color32::TRANSPARENT;
        visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, self.line);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, self.ink);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(6);

        visuals.widgets.hovered.bg_fill = self.hover;
        visuals.widgets.hovered.weak_bg_fill = self.hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, self.field_border);
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, self.ink);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(6);

        visuals.widgets.active.bg_fill = self.green_soft;
        visuals.widgets.active.weak_bg_fill = self.green_soft;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0, self.active_border);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0, self.active_ink);
        visuals.widgets.active.corner_radius = CornerRadius::same(6);

        let mut style = Style::default();
        style.visuals = visuals;
        style.spacing.item_spacing = egui::vec2(6.0, 5.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.scroll.bar_width = 7.0;
        let theme = if self.dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        };
        ctx.set_theme(theme);
        ctx.set_style_of(theme, style);
    }
}
