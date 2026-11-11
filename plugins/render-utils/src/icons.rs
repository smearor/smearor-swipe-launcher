// Icon codepoint resolution — delegates to nerd-fonts-rs newtypes.

pub use nerd_fonts_rs::CodePoint;
pub use nerd_fonts_rs::IconName;

/// Resolves an icon name (e.g. `"fa-gamepad"`, `"nf-fa-gamepad"` or
/// `"nf-fa-gamepad-symbolic"`) to its Unicode codepoint.
///
/// Returns `None` for unknown icon names.
pub fn resolve_codepoint(icon_name: &str) -> Option<char> {
    IconName::parse(icon_name).and_then(|name| nerd_fonts_rs::icons::codepoint_map::REVERSE_ICONS.get(name.as_ref()).copied())
}
