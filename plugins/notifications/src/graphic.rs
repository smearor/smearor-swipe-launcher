use crate::labels::NotificationLabel;
use crate::widget::NotificationView;
use crate::widget::NotificationWidget;
use smearor_commons_drawing::Badge;
use smearor_commons_drawing::DrawIndicatorOps;
use smearor_commons_drawing::StatusTile;
use smearor_commons_drawing::TileIcon;
use smearor_commons_drawing::TileText;
use smearor_commons_geometry::Circle;
use smearor_commons_geometry::Fraction;
use smearor_commons_geometry::Pixels;
use smearor_commons_geometry::Rect;
use smearor_commons_geometry::Vec2;
use smearor_notifications_model::NotificationInfo;
use smearor_render_utils::COLOR_BACKGROUND;
use smearor_render_utils::COLOR_TEXT_ACTIVE;
use smearor_render_utils::background_color;
use smearor_render_utils::draw_specs;
use smearor_render_utils::draw_status_tile;
use smearor_render_utils::fill_background;
use smearor_render_utils::label_font;
use smearor_render_utils::nerd_font;
use smearor_render_utils::spec_color;
use smearor_render_utils::text_color;
use smearor_swipe_launcher_plugin_api::FfiGraphic;
use smearor_swipe_launcher_plugin_api::GraphicRenderer;
use tracing::trace;

impl GraphicRenderer for NotificationWidget {
    fn render_graphic(&self, width: u32, height: u32) -> FfiGraphic {
        trace!("NotificationWidget: render_graphic {}x{}", width, height);

        let mut pixels = vec![0u8; (width * height * 4) as usize];
        fill_background(&mut pixels, width, height, background_color(false));

        let text_col = text_color(false);
        let override_data = self.personalization.borrow().clone();
        let view = *self.current_view.borrow();

        let status = self.last_status.borrow();
        let (unread_count, do_not_disturb, notifications) = match &*status {
            Some(s) => (s.unread_count, s.do_not_disturb, &s.notifications),
            None => (0, false, &stabby::vec::Vec::<NotificationInfo>::new()),
        };

        let icon_char = if do_not_disturb { '\u{f1e6}' } else { '\u{f0f3}' };

        let bounds = Rect::new(Vec2::<Pixels>::new(0.0, 0.0), Vec2::<Pixels>::new(width as f64, height as f64));
        let mut icon = TileIcon::new(icon_char);
        icon.font = nerd_font();
        icon.color = Some(spec_color(text_col));
        icon.size = Some(Pixels::new((width.min(height) as f32 * 0.5).min(40.0)));
        let mut tile = StatusTile::new(bounds).with_icon(icon);

        let text_font = label_font().or_else(nerd_font);
        let summary = if let NotificationView::Expanded = view {
            let label = NotificationLabel::Notifications.localized_label(override_data.effective_locale());
            let mut label_text = TileText::new(label, spec_color(text_col));
            label_text.font = text_font;
            label_text.size = Some(Pixels::new((height as f32 * 0.16).clamp(8.0, 12.0)));
            label_text.anchor = Some(Fraction::new(0.52));
            tile.lines.push(label_text);
            notifications.first().map(|f| f.summary.as_str()).unwrap_or("")
        } else {
            ""
        };
        let mut info_text = TileText::new(summary, spec_color(text_col));
        info_text.font = text_font;
        tile.lines.push(info_text);
        draw_status_tile(&mut pixels, width, height, tile);

        // The unread count renders as a badge disc at the main-line anchor.
        let count_text = format!("{}", unread_count);
        let mut badge = Badge::new(
            Circle::new(Vec2::<Pixels>::new(width as f64 / 2.0, height as f64 * 0.72), (height as f64 * 0.15).max(10.0)),
            &count_text,
            spec_color(COLOR_TEXT_ACTIVE),
            spec_color(COLOR_BACKGROUND),
        );
        badge.font = label_font();
        draw_specs(&mut pixels, width, height, |target| {
            let _ = target.draw_badge(badge);
        });

        FfiGraphic::from_pixels(width, height, pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smearor_notifications_model::NotificationInfo;
    use smearor_notifications_model::NotificationStatusMessage;
    use smearor_swipe_launcher_plugin_api::PluginConfig;
    use std::str::FromStr;

    /// Dumps a real `NotificationWidget` button — an injected unread
    /// count renders the bell icon plus the `Badge` disc.
    /// `cargo test -p smearor-notifications-widget dump -- --ignored`
    /// writes /tmp/notifications.png.
    #[test]
    #[ignore]
    fn dump() {
        let config = PluginConfig::from_str(r#"{"widget":"notifications"}"#).unwrap();
        let widget = NotificationWidget::new(config, None).unwrap();
        let notification = NotificationInfo {
            app_name: "CI".into(),
            summary: "Build finished".into(),
            ..Default::default()
        };
        let mut notifications = stabby::vec::Vec::new();
        notifications.push(notification);
        *widget.last_status.borrow_mut() = Some(NotificationStatusMessage::new(false, notifications, 7));
        let graphic = widget.render_graphic(72, 72);
        let img: image::RgbaImage = image::ImageBuffer::from_raw(graphic.width, graphic.height, graphic.as_pixels().to_vec()).unwrap();
        img.save("/tmp/notifications.png").unwrap();
    }
}
