use crate::widget::Color;
use serde::Deserialize;
use serde::Serialize;
use typed_builder::TypedBuilder;

/// Default icon size in pixels for GTK widgets.
///
/// Widgets that render icons via GTK (`Image::set_pixel_size`, etc.) should use
/// this as the default `icon_size` value. Atomic widgets do **not** use this
/// constant — their icon size is derived from the physical button dimensions to
/// ensure room for `main_text` and `info_text`.
pub const DEFAULT_ICON_SIZE: i32 = 36;

/// Default icon_only value for GTK widgets.
pub const DEFAULT_ICON_ONLY: bool = false;

/// Default icon_color value for GTK widgets.
pub const DEFAULT_ICON_COLOR: Option<Color> = None;

/// Widget icon configuration for GTK layout.
///
/// When flattened into a widget config via `#[serde(flatten)]`, the TOML
/// fields `icon_size`, `icon_only`, and `icon_color` map directly to this struct.
#[derive(Debug, Clone, Deserialize, Serialize, TypedBuilder)]
#[serde(default)]
pub struct WidgetIcon {
    /// Icon size in pixels.
    #[builder(default, setter(into))]
    pub icon_size: i32,

    /// Show only the icon without text labels.
    #[builder(default, setter(into))]
    pub icon_only: bool,

    /// Optional icon color, parsed from a hex string (e.g. "#ff6600", "#f60", "#ff660080").
    /// Acts as a fallback when no semantic color is provided by the widget.
    #[builder(default, setter(into, strip_option))]
    pub icon_color: Option<Color>,
}

impl Default for WidgetIcon {
    fn default() -> Self {
        Self {
            icon_size: DEFAULT_ICON_SIZE,
            icon_only: DEFAULT_ICON_ONLY,
            icon_color: DEFAULT_ICON_COLOR,
        }
    }
}

impl WidgetIcon {
    /// Returns the icon size.
    pub fn icon_size(&self) -> i32 {
        self.icon_size
    }

    /// Returns the icon size, scaled by the given factor.
    pub fn icon_size_scaled(&self, scale: f32) -> i32 {
        ((self.icon_size as f32) * scale).round() as i32
    }

    /// Returns whether only the icon should be shown.
    pub fn icon_only(&self) -> bool {
        self.icon_only
    }

    /// Returns the configured icon color, if set.
    pub fn icon_color(&self) -> Option<Color> {
        self.icon_color
    }
}

#[cfg(test)]
mod serde_tests {
    use super::*;

    #[test]
    fn icon_color_parses_from_toml_hex() {
        #[derive(Deserialize)]
        struct Wrapper {
            #[serde(flatten)]
            icon: WidgetIcon,
        }
        let wrapper: Wrapper = toml::from_str(r##"icon_color = "#ff6600""##).unwrap();
        assert_eq!(wrapper.icon.icon_color, Some(Color::new(1.0, 102.0 / 255.0, 0.0)));
    }

    #[test]
    fn icon_color_absent_defaults_to_none() {
        #[derive(Deserialize)]
        struct Wrapper {
            #[serde(flatten)]
            icon: WidgetIcon,
        }
        let wrapper: Wrapper = toml::from_str(r#"icon_size = 48"#).unwrap();
        assert_eq!(wrapper.icon.icon_color, None);
    }

    #[test]
    fn icon_color_serializes_as_hex_string() {
        let icon = WidgetIcon {
            icon_color: Some(Color::new(1.0, 0.0, 0.0)),
            ..Default::default()
        };
        let json = serde_json::to_string(&icon).unwrap();
        assert!(json.contains("\"#FF0000\""), "expected hex string in {json}");
    }
}

#[cfg(test)]
mod scale_tests {
    use super::*;

    #[test]
    fn icon_size_scaled_default_unchanged() {
        let icon = WidgetIcon::default();
        assert_eq!(icon.icon_size_scaled(1.0), DEFAULT_ICON_SIZE);
    }

    #[test]
    fn icon_size_scaled_doubles() {
        let icon = WidgetIcon::default();
        assert_eq!(icon.icon_size_scaled(2.0), 72);
    }

    #[test]
    fn icon_size_scaled_halves() {
        let icon = WidgetIcon::default();
        assert_eq!(icon.icon_size_scaled(0.5), 18);
    }

    #[test]
    fn icon_size_scaled_custom_value() {
        let icon = WidgetIcon {
            icon_size: 24,
            icon_only: false,
            icon_color: None,
        };
        assert_eq!(icon.icon_size_scaled(1.0), 24);
        assert_eq!(icon.icon_size_scaled(1.5), 36);
        assert_eq!(icon.icon_size_scaled(3.0), 72);
    }

    #[test]
    fn icon_size_scaled_rounds_correctly() {
        let icon = WidgetIcon {
            icon_size: 17,
            icon_only: false,
            icon_color: None,
        };
        // 17 * 1.5 = 25.5 → rounds to 26
        assert_eq!(icon.icon_size_scaled(1.5), 26);
        // 17 * 0.75 = 12.75 → rounds to 13
        assert_eq!(icon.icon_size_scaled(0.75), 13);
    }
}
