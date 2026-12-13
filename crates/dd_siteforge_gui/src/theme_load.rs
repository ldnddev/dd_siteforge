//! Omarchy theme load. Same `dd_siteforge_theme.yml` → `omarchy:` path as the TUI.
//! Colors are resolved here, not blended.

use std::path::PathBuf;
use std::process::Command;

use ldnddev_theme::{
    FONT_DEFAULT, FontStack, GuiTheme, Metrics, OmarchyChoice, OmarchyColors, OmarchyPaths,
    Palette, ParseMode, Rgb, ThemeMode, ThemeSource, follow_stamp, load_colors, load_from_str,
    resolve_gui_theme,
};

/// Last-resort palette when no Omarchy theme can be read. The shipped
/// retro-82 colors, so the window still opens on a machine without Omarchy.
const RETRO_82: &str =
    include_str!("../../ldnddev_theme/tests/fixtures/omarchy/retro-82/colors.toml");

#[derive(Clone, Debug)]
pub struct LiveTheme {
    pub gui: GuiTheme,
    pub metrics: Metrics,
    pub fonts: FontStack,
    pub label: String,
    pub choice: Option<OmarchyChoice>,
    pub stamp: Option<String>,
    pub warning: Option<String>,
}

impl LiveTheme {
    pub fn load(paths: &OmarchyPaths, reduced_motion: bool) -> Self {
        let (palette, label, warning) = read_theme_file();
        let choice = palette.as_ref().and_then(|palette| palette.omarchy.clone());
        let (gui, warning) = match (&palette, &choice) {
            (Some(palette), Some(choice)) => match load_colors(paths, choice) {
                Ok(colors) => (resolve_gui_theme(&colors), warning),
                Err(err) => (
                    gui_from_palette(palette),
                    Some(format!(
                        "omarchy theme failed ({err}); using theme file colors"
                    )),
                ),
            },
            (Some(palette), None) => (
                gui_from_palette(palette),
                warning.or_else(|| {
                    Some("theme file has no omarchy: key; using theme file colors".to_string())
                }),
            ),
            (None, _) => (
                resolve_gui_theme(&fallback_colors()),
                warning.or_else(|| Some("using retro-82".to_string())),
            ),
        };
        let family = fc_match_monospace();
        Self {
            gui,
            metrics: Metrics::standard().with_reduced_motion(reduced_motion),
            fonts: FontStack::from_family(&family),
            label,
            choice,
            stamp: follow_stamp(paths),
            warning,
        }
    }

    /// Re-read a followed theme and the fontconfig monospace family.
    pub fn refresh(&mut self, paths: &OmarchyPaths) -> bool {
        let family = fc_match_monospace();
        let font_changed = family != self.fonts.ui;
        if font_changed {
            self.fonts = FontStack::from_family(&family);
        }
        let Some(OmarchyChoice::Follow) = &self.choice else {
            return font_changed;
        };
        let stamp = follow_stamp(paths);
        if stamp == self.stamp && !font_changed {
            return false;
        }
        let reduced = self.metrics.reduced_motion;
        *self = Self::load(paths, reduced);
        true
    }

    pub fn mode_label(&self) -> &'static str {
        match self.gui.mode {
            ThemeMode::Dark => "dark",
            ThemeMode::Light => "light",
        }
    }
}

fn read_theme_file() -> (Option<Palette>, String, Option<String>) {
    let mut candidates = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("dd_siteforge_theme.yml"));
    }
    if let Some(home) = ldnddev_theme::default_config_home() {
        candidates.push(ldnddev_theme::global_theme_path(
            &home,
            "dd_siteforge_theme.yml",
        ));
    }
    for path in candidates {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        match load_from_str(&text, ParseMode::Lenient, ThemeSource::Local) {
            Ok(palette) => {
                return (Some(palette), path.display().to_string(), None);
            }
            Err(err) => {
                return (
                    None,
                    path.display().to_string(),
                    Some(format!("could not parse theme file: {err}")),
                );
            }
        }
    }
    (None, "built-in".to_string(), None)
}

/// GUI tokens from the YAML `colors` map the TUI already paints.
/// retro-82 fills any token the file does not name.
fn gui_from_palette(palette: &Palette) -> GuiTheme {
    let mut theme = resolve_gui_theme(&fallback_colors());
    const PAIRS: &[(&str, &str)] = &[
        ("surface.base", "base_background"),
        ("surface.panel", "body_background"),
        ("surface.overlay", "modal_background"),
        ("surface.raised", "selected_background"),
        ("surface.input", "modal_background"),
        ("text.primary", "text_primary"),
        ("text.secondary", "text_secondary"),
        ("text.placeholder", "text_disabled"),
        ("text.accent", "text_active_focus"),
        ("text.on-accent", "text_inverse"),
        ("accent.fill", "text_active_focus"),
        ("border.subtle", "border_default"),
        ("border.card", "border_default"),
        ("border.active", "border_active"),
        ("border.input", "input_border_default"),
        ("caret", "cursor"),
        ("focus.ring", "input_border_focus"),
    ];
    for (token, key) in PAIRS {
        let Some(rgb) = palette.get(key) else {
            continue;
        };
        if let Some(slot) = theme.tokens.iter_mut().find(|item| item.name == *token) {
            slot.hex = rgb.to_hex();
            slot.rgb = rgb;
            slot.slot = (*key).to_string();
        }
    }
    if let Some(base) = palette.get("base_background") {
        if light_surface(base) {
            theme.mode = ThemeMode::Light;
        }
    }
    theme
}

fn light_surface(color: Rgb) -> bool {
    u16::from(color.r) + u16::from(color.g) + u16::from(color.b) > 380
}

fn fallback_colors() -> OmarchyColors {
    ldnddev_theme::colors_from_str(RETRO_82).unwrap_or_else(|_| {
        ldnddev_theme::colors_from_str("background = \"#05182e\"\nforeground = \"#f6dcac\"\n")
            .expect("minimal palette")
    })
}

/// `omarchy font current`: the first family `fc-match monospace` returns.
pub fn fc_match_monospace() -> String {
    let Ok(output) = Command::new("fc-match")
        .args(["monospace", "-f", "%{family}"])
        .output()
    else {
        return FONT_DEFAULT.to_string();
    };
    if !output.status.success() {
        return FONT_DEFAULT.to_string();
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let first = text
        .split([',', '\n'])
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches('"');
    if first.is_empty() {
        FONT_DEFAULT.to_string()
    } else {
        first.to_string()
    }
}

pub fn rgb(theme: &GuiTheme, name: &str) -> ldnddev_theme::Rgb {
    theme
        .rgb(name)
        .unwrap_or(ldnddev_theme::Rgb::new(255, 255, 255))
}

#[allow(dead_code)]
pub fn config_dir_hint() -> PathBuf {
    ldnddev_theme::default_config_home().unwrap_or_else(|| PathBuf::from(".config"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fc_match_returns_a_concrete_family() {
        let family = fc_match_monospace();
        assert!(!family.is_empty());
        assert_ne!(family, "monospace");
    }

    #[test]
    fn yaml_colors_fill_the_gui_when_omarchy_is_missing() {
        let mut palette = Palette::builtin();
        palette.set("base_background", Rgb::new(0x11, 0x22, 0x33));
        palette.set("text_primary", Rgb::new(0xEE, 0xDD, 0xCC));
        let theme = gui_from_palette(&palette);
        assert_eq!(theme.token("surface.base").unwrap().hex, "#112233");
        assert_eq!(theme.token("text.primary").unwrap().hex, "#EEDDCC");
    }

    #[test]
    fn fallback_retro_82_resolves_without_omarchy_installed() {
        let colors = fallback_colors();
        let theme = resolve_gui_theme(&colors);
        let base = theme.token("surface.base").unwrap();
        assert_eq!(base.hex, "#020c17");
        assert_eq!(theme.primary_button.as_str(), "filled");
    }
}
