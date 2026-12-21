use crate::labels::ThemeLabels;
use crate::widget::ThemeWidget;
use crate::widget::render_view;
use smearor_commons_geometry::Fraction;
use smearor_commons_geometry::Pixels;
use smearor_render_utils::background_color;
use smearor_render_utils::draw_status_tile;
use smearor_render_utils::fill_background;
use smearor_render_utils::resolve_codepoint;
use smearor_render_utils::status_tile;
use smearor_render_utils::text_color;
use smearor_swipe_launcher_plugin_api::FfiGraphic;
use smearor_swipe_launcher_plugin_api::GraphicRenderer;
use tracing::trace;

impl GraphicRenderer for ThemeWidget {
    fn render_graphic(&self, width: u32, height: u32) -> FfiGraphic {
        trace!("ThemeWidget: render_graphic {}x{}", width, height);

        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let override_data = self.personalization.borrow().clone();
        let is_dark = matches!(override_data.effective_color_scheme(), smearor_personalization_model::ColorScheme::Dark);
        let bg = background_color(is_dark);
        fill_background(&mut pixels, width, height, bg);

        let text_col = self
            .config
            .text_colors
            .main_text_color()
            .map(|c| c.to_rgba())
            .unwrap_or_else(|| text_color(is_dark));
        let icon_col = self.config.icon.icon_color().map(|c| c.to_rgba()).unwrap_or(text_col);

        let status = self.latest_status.borrow();
        let personalization = self.latest_personalization.borrow();
        let labels = ThemeLabels::from_personalization(personalization.as_ref());
        let view_data = render_view(status.as_ref(), &self.config, &labels);

        let icon_char = resolve_codepoint(&view_data.icon_name).unwrap_or('\u{f1c5}');
        let icon_size = (width.min(height) as f32 * 0.5).min(36.0);
        let mut tile = if self.config.icon.icon_only() {
            status_tile(width, height, icon_char, Some(icon_col), ("", text_col), ("", text_col))
        } else {
            let mut t = status_tile(width, height, icon_char, Some(icon_col), (&view_data.main_text, text_col), (&view_data.info_text, text_col));
            if let Some(main) = t.lines.get_mut(0) {
                main.size = Some(Pixels::new((height as f32 * 0.2).clamp(8.0, 14.0)));
            }
            if let Some(info) = t.lines.get_mut(1) {
                info.size = Some(Pixels::new((height as f32 * 0.16).clamp(7.0, 12.0)));
                info.anchor = Some(Fraction::new(0.88));
            }
            t
        };
        if let Some(ref mut icon) = tile.icon {
            icon.size = Some(Pixels::new(icon_size));
        }
        draw_status_tile(&mut pixels, width, height, tile);

        FfiGraphic::from_pixels(width, height, pixels)
    }
}
