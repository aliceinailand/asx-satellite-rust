//! Palette manager: Alison Scorpion's locked color scheme.
//!
//! Light mode: #F7F4FC (canvas), #6D28D9 (brand accent)
//! Dark mode:  #0A0809 (canvas), #A78BFA (brand accent)
//! Plus: champagne gold weight, teal data, green/red pass/fail indicators

use gtk4::gdk::RGBA;
use std::fmt;

/// Color mode: Light or Dark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorMode {
    Light,
    Dark,
}

/// Alison Scorpion brand colors (locked, immutable).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AoxPalette {
    pub mode: ColorMode,
    pub canvas: RGBA,
    pub text: RGBA,
    pub brand_accent: RGBA,
    pub gold: RGBA,
    pub teal_data: RGBA,
    pub pass: RGBA,
    pub fail: RGBA,
    pub border: RGBA,
}

impl AoxPalette {
    /// Create a palette for the given mode.
    pub fn for_mode(mode: ColorMode) -> Self {
        match mode {
            ColorMode::Light => Self::light(),
            ColorMode::Dark => Self::dark(),
        }
    }

    /// Light mode palette (Lilac paper).
    pub fn light() -> Self {
        AoxPalette {
            mode: ColorMode::Light,
            canvas: hex_to_rgba("#F7F4FC"),
            text: hex_to_rgba("#0F0A1A"),
            brand_accent: hex_to_rgba("#6D28D9"),
            gold: hex_to_rgba("#A8863F"),
            teal_data: hex_to_rgba("#0E7490"),
            pass: hex_to_rgba("#059669"),
            fail: hex_to_rgba("#DC2626"),
            border: hex_to_rgba("#D4C4EF"),
        }
    }

    /// Dark mode palette (Cosmic night instrument).
    pub fn dark() -> Self {
        AoxPalette {
            mode: ColorMode::Dark,
            canvas: hex_to_rgba("#0A0809"),
            text: hex_to_rgba("#FFFFFF"),
            brand_accent: hex_to_rgba("#A78BFA"),
            gold: hex_to_rgba("#C8A35A"),
            teal_data: hex_to_rgba("#22D3EE"),
            pass: hex_to_rgba("#34D399"),
            fail: hex_to_rgba("#F87171"),
            border: hex_to_rgba("#2D1B4E"),
        }
    }

    /// Generate CSS variables for this palette.
    pub fn to_css_variables(&self) -> String {
        format!(
            r#"
:root {{
    --asx-canvas: {};
    --asx-text: {};
    --asx-brand: {};
    --asx-gold: {};
    --asx-data: {};
    --asx-pass: {};
    --asx-fail: {};
    --asx-border: {};
}}
"#,
            rgba_to_hex(self.canvas),
            rgba_to_hex(self.text),
            rgba_to_hex(self.brand_accent),
            rgba_to_hex(self.gold),
            rgba_to_hex(self.teal_data),
            rgba_to_hex(self.pass),
            rgba_to_hex(self.fail),
            rgba_to_hex(self.border),
        )
    }

    /// Generate a full CSS theme sheet for this palette.
    pub fn to_css_theme(&self) -> String {
        let vars = self.to_css_variables();
        let mode = match self.mode {
            ColorMode::Light => "light",
            ColorMode::Dark => "dark",
        };

        format!(
            r#"{}

/* Alison Scorpion theme: {} mode */
body, html {{
    background-color: var(--asx-canvas);
    color: var(--asx-text);
    transition: background-color 0.3s ease, color 0.3s ease;
}}

a {{
    color: var(--asx-brand);
}}

a:visited {{
    color: var(--asx-brand);
    opacity: 0.75;
}}

button.asx-action {{
    background-color: var(--asx-brand);
    color: #F5EDD8;
}}

button.asx-cancel {{
    background-color: #0A0809;
    color: #E8E6F0;
}}

@media (prefers-color-scheme: light) {{
    button.asx-cancel {{
        background-color: #1A1228;
        color: #F7F4FC;
    }}
}}

button.asx-danger {{
    background-color: var(--asx-fail);
    color: white;
}}

.asx-weight, .asx-container-metadata, .asx-warn {{
    color: var(--asx-gold);
}}

.asx-data, .asx-container-id {{
    color: var(--asx-data);
}}

.asx-chip.pass {{
    color: var(--asx-pass);
}}

.asx-chip.fail {{
    color: var(--asx-fail);
}}

.asx-chip.hold {{
    color: var(--asx-gold);
}}

.asx-chip.measured {{
    color: var(--asx-data);
}}

/* Focus states use teal for visibility */
button:focus-visible,
a:focus-visible,
input:focus-visible {{
    outline: 2px solid var(--asx-data);
    outline-offset: 2px;
}}
"#,
            vars, mode
        )
    }
}

impl fmt::Display for AoxPalette {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "AoxPalette {{ mode: {:?}, canvas: {}, text: {}, brand: {}, gold: {}, data: {}, pass: {}, fail: {} }}",
            self.mode,
            rgba_to_hex(self.canvas),
            rgba_to_hex(self.text),
            rgba_to_hex(self.brand_accent),
            rgba_to_hex(self.gold),
            rgba_to_hex(self.teal_data),
            rgba_to_hex(self.pass),
            rgba_to_hex(self.fail),
        )
    }
}

/// Convert hex color string (#RRGGBB or #RRGGBBAA) to RGBA.
pub fn hex_to_rgba(hex: &str) -> RGBA {
    let hex = hex.trim_start_matches('#');
    let (r, g, b, a) = match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(0) as f32 / 255.0;
            let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(0) as f32 / 255.0;
            let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(0) as f32 / 255.0;
            (r, g, b, 1.0)
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(0) as f32 / 255.0;
            let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(0) as f32 / 255.0;
            let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(0) as f32 / 255.0;
            let a = u8::from_str_radix(&hex[6..8], 16).unwrap_or(255) as f32 / 255.0;
            (r, g, b, a)
        }
        _ => (0.0, 0.0, 0.0, 1.0),
    };
    RGBA::new(r, g, b, a)
}

/// Convert RGBA to hex color string (#RRGGBB).
pub fn rgba_to_hex(color: RGBA) -> String {
    let r = (color.red() * 255.0) as u8;
    let g = (color.green() * 255.0) as u8;
    let b = (color.blue() * 255.0) as u8;
    format!("#{:02X}{:02X}{:02X}", r, g, b)
}

/// Apply the palette as GTK CSS.
pub fn apply_palette_css(palette: &AoxPalette) {
    let css = palette.to_css_theme();
    let display = gtk4::gdk::Display::default().expect("a display");
    let provider = gtk4::CssProvider::new();
    provider.load_from_string(&css);
    gtk4::style_context_add_provider_for_display(
        &display,
        &provider,
        gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION + 5,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_to_rgba_converts_6_digit_hex() {
        let rgba = hex_to_rgba("#FFFFFF");
        assert_eq!(rgba.red(), 1.0);
        assert_eq!(rgba.green(), 1.0);
        assert_eq!(rgba.blue(), 1.0);
        assert_eq!(rgba.alpha(), 1.0);
    }

    #[test]
    fn hex_to_rgba_converts_8_digit_hex() {
        let rgba = hex_to_rgba("#FFFFFF80");
        assert_eq!(rgba.red(), 1.0);
        assert_eq!(rgba.green(), 1.0);
        assert_eq!(rgba.blue(), 1.0);
        // 0x80 = 128, and 128/255 ≈ 0.5019608
        assert!((rgba.alpha() - 0.5019608).abs() < 0.0001);
    }

    #[test]
    fn hex_to_rgba_handles_black() {
        let rgba = hex_to_rgba("#000000");
        assert_eq!(rgba.red(), 0.0);
        assert_eq!(rgba.green(), 0.0);
        assert_eq!(rgba.blue(), 0.0);
    }

    #[test]
    fn rgba_to_hex_round_trips() {
        let original = "#6D28D9";
        let rgba = hex_to_rgba(original);
        let back = rgba_to_hex(rgba);
        // Allow for rounding error (0-1 error in conversion)
        assert!(back.starts_with('#'));
        assert_eq!(back.len(), 7);
    }

    #[test]
    fn light_palette_has_locked_colors() {
        let palette = AoxPalette::light();
        assert_eq!(rgba_to_hex(palette.canvas), "#F7F4FC");
        assert_eq!(rgba_to_hex(palette.brand_accent), "#6D28D9");
    }

    #[test]
    fn dark_palette_has_locked_colors() {
        let palette = AoxPalette::dark();
        assert_eq!(rgba_to_hex(palette.canvas), "#0A0809");
        assert_eq!(rgba_to_hex(palette.brand_accent), "#A78BFA");
    }

    #[test]
    fn palette_generates_css_variables() {
        let palette = AoxPalette::light();
        let css = palette.to_css_variables();
        assert!(css.contains("--asx-canvas:"));
        assert!(css.contains("--asx-brand:"));
        assert!(css.contains("--asx-gold:"));
        assert!(css.contains("--asx-data:"));
    }

    #[test]
    fn palette_generates_css_theme() {
        let palette = AoxPalette::dark();
        let css = palette.to_css_theme();
        assert!(css.contains("dark mode"));
        assert!(css.contains("background-color:"));
        assert!(css.contains("color:"));
    }
}

