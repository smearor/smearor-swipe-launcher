//! GTK4 color application for icon and text widgets.
//!
//! Provides functions to apply custom colors to `gtk4::Image` and
//! `gtk4::Label` widgets via display-scoped `CssProvider`s.

use gtk4::prelude::WidgetExt;

use crate::widget::Color;

/// Applies a configured icon color to a GTK `Image` via a display-scoped `CssProvider`.
///
/// A unique CSS class is added to the icon widget, and a CSS rule targeting only that class
/// is loaded on the display. This follows the GTK 4.10 recommendation to avoid widget-scoped
/// `StyleContext::add_provider` (deprecated since 4.10).
///
/// On each call, all previously applied `icon-color-*` CSS classes are removed from the
/// icon before the new class is added. This prevents CSS class accumulation across
/// repeated calls (e.g. theme color changes).
pub fn apply_icon_color(icon: &gtk4::Image, color: impl Into<Color>) {
    let color = color.into();

    let existing_classes: Vec<String> = icon
        .css_classes()
        .iter()
        .filter(|c| c.starts_with("icon-color-"))
        .map(|c| c.to_string())
        .collect();

    for class_name in existing_classes {
        icon.remove_css_class(&class_name);
    }

    let class_name = format!(
        "icon-color-{:02x}{:02x}{:02x}{:02x}",
        (color.r * 255.0).round() as u8,
        (color.g * 255.0).round() as u8,
        (color.b * 255.0).round() as u8,
        (color.a * 255.0).round() as u8
    );
    icon.add_css_class(&class_name);
    let css = format!(
        ".{} {{ color: rgba({}, {}, {}, {}); }}",
        class_name,
        (color.r * 255.0).round() as u8,
        (color.g * 255.0).round() as u8,
        (color.b * 255.0).round() as u8,
        color.a
    );
    let provider = gtk4::CssProvider::new();
    provider.load_from_data(&css);
    let display = icon.display();
    gtk4::style_context_add_provider_for_display(&display, &provider, gtk4::STYLE_PROVIDER_PRIORITY_USER);
}

/// Applies a configured text color to a GTK `Label` via a display-scoped `CssProvider`.
///
/// Accepts `Option<Color>` so callers can pass `None` to reset to the default CSS class.
/// On each call, all previously applied `text-color-*` CSS classes are removed from the
/// label before the new class (if any) is added. This prevents CSS class accumulation
/// across repeated `update_ui()` calls (e.g. semantic color changes Normal → Warning → Critical).
/// The dynamic CSS rule includes `opacity: 1;` to neutralise the `opacity: 0.8` from
/// `.widget-info-text`, ensuring the user's configured color is applied exactly as specified.
pub fn apply_text_color(label: &gtk4::Label, color: Option<impl Into<Color>>) {
    let existing_classes: Vec<String> = label
        .css_classes()
        .iter()
        .filter(|c| c.starts_with("text-color-"))
        .map(|c| c.to_string())
        .collect();

    for class_name in existing_classes {
        label.remove_css_class(&class_name);
    }

    if let Some(color) = color.map(Into::into) {
        let class_name = format!(
            "text-color-{:02x}{:02x}{:02x}{:02x}",
            (color.r * 255.0).round() as u8,
            (color.g * 255.0).round() as u8,
            (color.b * 255.0).round() as u8,
            (color.a * 255.0).round() as u8
        );
        label.add_css_class(&class_name);
        let css = format!(
            ".{} {{ color: rgba({}, {}, {}, {}); opacity: 1; }}",
            class_name,
            (color.r * 255.0).round() as u8,
            (color.g * 255.0).round() as u8,
            (color.b * 255.0).round() as u8,
            color.a
        );
        let provider = gtk4::CssProvider::new();
        provider.load_from_data(&css);
        gtk4::style_context_add_provider_for_display(&label.display(), &provider, gtk4::STYLE_PROVIDER_PRIORITY_USER);
    }
}
