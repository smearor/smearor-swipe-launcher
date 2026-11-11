use std::fmt::Display;
use std::fmt::Formatter;
use std::ops::Deref;
use std::str::FromStr;

use serde::Deserialize;
use serde::Serialize;
use smearor_commons_color::ParseColorError;

/// RGBA color with components in the range [0.0, 1.0].
///
/// Thin newtype wrapper around [`smearor_commons_color::Color<f64>`] adding
/// the semantic constants and CSS class names used by `WidgetIconRendering`
/// implementations (e.g. green = safe, red = dangerous) and by
/// `WidgetIcon::icon_color` for user-configured icon colors.
///
/// Parsing (`FromStr`) accepts `#rgb`, `#rgba`, `#rrggbb` and `#rrggbbaa`
/// (with or without the leading `#`); `Display` formats as `#RRGGBB` when
/// opaque and `#RRGGBBAA` otherwise. Serde uses the same hex string format.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize, Serialize)]
#[serde(transparent)]
pub struct Color(pub smearor_commons_color::Color<f64>);

/// Error returned when parsing a hex color string fails.
pub type ColorParseError = ParseColorError;

impl Color {
    /// Creates a new opaque color from RGB components (alpha = 1.0).
    pub const fn new(r: f64, g: f64, b: f64) -> Self {
        Self(smearor_commons_color::Color::<f64>::new(r, g, b))
    }

    /// Creates a new color from RGBA components.
    pub const fn new_rgba(r: f64, g: f64, b: f64, a: f64) -> Self {
        Self(smearor_commons_color::Color::<f64>::new_rgba(r, g, b, a))
    }

    /// Black.
    pub const BLACK: Self = Self::new(0.0, 0.0, 0.0);

    /// White.
    pub const WHITE: Self = Self::new(1.0, 1.0, 1.0);

    /// Green — safe / low danger.
    pub const GREEN: Self = Self::new(0.0, 0.8, 0.2);

    /// Light green — low danger.
    pub const LIGHT_GREEN: Self = Self::new(0.5, 0.9, 0.3);

    /// Yellow — moderate / caution.
    pub const YELLOW: Self = Self::new(1.0, 0.85, 0.0);

    /// Orange — high danger.
    pub const ORANGE: Self = Self::new(1.0, 0.5, 0.0);

    /// Red — dangerous.
    pub const RED: Self = Self::new(0.9, 0.1, 0.1);

    /// Dark red — extreme danger.
    pub const DARK_RED: Self = Self::new(0.6, 0.0, 0.0);

    /// Dark blue — freezing.
    pub const DARK_BLUE: Self = Self::new(0.0, 0.0, 0.5);

    /// Blue — cold.
    pub const BLUE: Self = Self::new(0.1, 0.3, 0.9);

    /// Light blue — cool.
    pub const LIGHT_BLUE: Self = Self::new(0.4, 0.7, 1.0);

    /// Returns the CSS class name for this color.
    pub fn css_class(&self) -> &'static str {
        if *self == Self::GREEN {
            "icon-color-green"
        } else if *self == Self::LIGHT_GREEN {
            "icon-color-light-green"
        } else if *self == Self::YELLOW {
            "icon-color-yellow"
        } else if *self == Self::ORANGE {
            "icon-color-orange"
        } else if *self == Self::RED {
            "icon-color-red"
        } else if *self == Self::DARK_RED {
            "icon-color-dark-red"
        } else if *self == Self::DARK_BLUE {
            "icon-color-dark-blue"
        } else if *self == Self::BLUE {
            "icon-color-blue"
        } else if *self == Self::LIGHT_BLUE {
            "icon-color-light-blue"
        } else if *self == Self::BLACK {
            "icon-color-black"
        } else if *self == Self::WHITE {
            "icon-color-white"
        } else {
            "icon-color-default"
        }
    }

    /// Converts to RGBA bytes `[r, g, b, a]` for pixel-buffer rendering.
    pub fn to_rgba(&self) -> [u8; 4] {
        smearor_commons_color::Color::<u8>::from(self.0.clamp()).into()
    }
}

impl Deref for Color {
    type Target = smearor_commons_color::Color<f64>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Display for Color {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for Color {
    type Err = ParseColorError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.parse().map(Self)
    }
}

impl From<smearor_commons_color::Color<f64>> for Color {
    fn from(c: smearor_commons_color::Color<f64>) -> Self {
        Self(c)
    }
}

impl From<Color> for smearor_commons_color::Color<f64> {
    fn from(c: Color) -> Self {
        c.0
    }
}

impl From<Color> for pixel_drawing::Color<f64> {
    fn from(c: Color) -> Self {
        Self::new_rgba(c.r, c.g, c.b, c.a)
    }
}

impl From<pixel_drawing::Color<f64>> for Color {
    fn from(c: pixel_drawing::Color<f64>) -> Self {
        Self::new_rgba(c.r, c.g, c.b, c.a)
    }
}

/// Trait for types that can provide icon rendering hints.
///
/// Implementations return an optional color (for semantic coloring based on
/// danger level or category) and an optional icon name (for data-driven icon
/// selection, e.g. wind direction icons).
pub trait WidgetIconRendering {
    /// Returns a semantic color for the icon, if applicable.
    fn get_icon_color(&self) -> Option<Color>;

    /// Returns a data-driven icon name, if applicable.
    fn get_icon_name(&self) -> Option<String>;

    fn get_icon_name_or_default(&self, default_value: &str) -> String {
        self.get_icon_name().unwrap_or(default_value.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_rgb_short() {
        let color = "#f60".parse::<Color>().unwrap();
        assert_eq!(color, Color::new_rgba(1.0, 102.0 / 255.0, 0.0, 1.0));
    }

    #[test]
    fn parse_rgba_short() {
        let color = "#f608".parse::<Color>().unwrap();
        assert_eq!(color, Color::new_rgba(1.0, 102.0 / 255.0, 0.0, 0x88 as f64 / 255.0));
    }

    #[test]
    fn parse_rrggbb() {
        let color = "#ff6600".parse::<Color>().unwrap();
        assert_eq!(color, Color::new_rgba(1.0, 102.0 / 255.0, 0.0, 1.0));
    }

    #[test]
    fn parse_rrggbbaa() {
        let color = "#ff660080".parse::<Color>().unwrap();
        assert_eq!(color, Color::new_rgba(1.0, 102.0 / 255.0, 0.0, 128.0 / 255.0));
    }

    #[test]
    fn parse_without_hash() {
        let color = "ff6600".parse::<Color>().unwrap();
        assert_eq!(color, Color::new_rgba(1.0, 102.0 / 255.0, 0.0, 1.0));
    }

    #[test]
    fn parse_invalid_format() {
        assert!("#ff".parse::<Color>().is_err());
        assert!("#ff660".parse::<Color>().is_err());
        assert!("#ff6600000".parse::<Color>().is_err());
    }

    #[test]
    fn parse_invalid_hex_digit() {
        assert!("#ff660g".parse::<Color>().is_err());
        assert!("#zzzzzz".parse::<Color>().is_err());
    }

    #[test]
    fn display_opaque() {
        let color = Color::new(1.0, 102.0 / 255.0, 0.0);
        assert_eq!(color.to_string(), "#FF6600");
    }

    #[test]
    fn display_with_alpha() {
        let color = Color::new_rgba(1.0, 102.0 / 255.0, 0.0, 128.0 / 255.0);
        assert_eq!(color.to_string(), "#FF660080");
    }

    #[test]
    fn display_parse_roundtrip() {
        let color = Color::new_rgba(1.0, 102.0 / 255.0, 0.0, 128.0 / 255.0);
        let parsed: Color = color.to_string().parse().unwrap();
        assert_eq!(parsed, color);
    }

    #[test]
    fn to_rgba_uses_alpha() {
        let color = Color::new_rgba(1.0, 0.0, 0.0, 0.5);
        let rgba = color.to_rgba();
        assert_eq!(rgba, [255, 0, 0, 128]);
    }

    #[test]
    fn existing_constants_are_opaque() {
        assert_eq!(Color::GREEN.a, 1.0);
        assert_eq!(Color::RED.a, 1.0);
        assert_eq!(Color::BLACK.a, 1.0);
    }

    #[test]
    fn serde_hex_roundtrip() {
        let color = Color::new_rgba(1.0, 102.0 / 255.0, 0.0, 128.0 / 255.0);
        let json = serde_json::to_string(&color).unwrap();
        assert_eq!(json, "\"#FF660080\"");
        let parsed: Color = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, color);
    }
}
