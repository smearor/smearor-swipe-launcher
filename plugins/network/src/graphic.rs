use crate::NetworkWidget;
use crate::widget::find_interface;
use crate::widget::render_view;
use smearor_commons_drawing::DrawIndicatorOps;
use smearor_commons_drawing::Gauge;
use smearor_commons_geometry::Fraction;
use smearor_commons_geometry::Pixels;
use smearor_commons_geometry::Vec2;
use smearor_network_model::NetworkInterfaceType;
use smearor_network_model::NetworkView;
use smearor_render_utils::COLOR_STATE_OFF;
use smearor_render_utils::background_color;
use smearor_render_utils::draw_specs;
use smearor_render_utils::draw_status_tile;
use smearor_render_utils::fill_background;
use smearor_render_utils::resolve_codepoint;
use smearor_render_utils::spec_color;
use smearor_render_utils::status_tile;
use smearor_render_utils::text_color;
use smearor_swipe_launcher_plugin_api::FfiGraphic;
use smearor_swipe_launcher_plugin_api::GraphicRenderer;
use smearor_swipe_launcher_plugin_api::ViewData;
use tracing::trace;

impl GraphicRenderer for NetworkWidget {
    fn render_graphic(&self, width: u32, height: u32) -> FfiGraphic {
        trace!("NetworkWidget: render_graphic {}x{}", width, height);

        let mut pixels = vec![0u8; (width * height * 4) as usize];
        fill_background(&mut pixels, width, height, background_color(false));

        let configured_icon_color = self.config.icon_config.icon_color().map(|c| c.to_rgba());
        let override_data = self.personalization.borrow().clone();

        let view_index = *self.current_view.borrow();
        let view = self.config.views.get(view_index).copied().unwrap_or(NetworkView::WifiStatus);

        let status = self.latest_status.borrow();
        let scan = self.latest_scan.borrow();
        let vpn = self.latest_vpn.borrow();

        let view_data = match status.as_ref() {
            None => ViewData::new("nf-md-network".to_string(), "Loading...".to_string(), String::new()),
            Some(s) => render_view(s, scan.as_ref(), vpn.as_ref(), &self.config, view, &override_data),
        }
        .with_text_colors(&self.config.text_colors);

        let text_col = view_data.main_text_color.map(|c| c.to_rgba()).unwrap_or_else(|| text_color(false));
        let info_text_col = view_data.info_text_color.map(|c| c.to_rgba()).unwrap_or(text_col);
        let icon_col = view_data.icon_color.map(|c| c.to_rgba()).or(configured_icon_color).unwrap_or(text_col);
        let icon_char = resolve_codepoint(&view_data.icon_name).unwrap_or('\u{f0928}');
        let icon_size = (width.min(height) as f32 * 0.5).min(40.0);
        let mut tile = status_tile(
            width,
            height,
            icon_char,
            Some(icon_col),
            (&view_data.main_text, text_col),
            (&view_data.info_text, info_text_col),
        );
        if let Some(ref mut icon) = tile.icon {
            icon.size = Some(Pixels::new(icon_size));
        }
        draw_status_tile(&mut pixels, width, height, tile);

        // The WiFi signal views carry a percentage — show it as a
        // gauge ring around the icon in the signal-level color.
        let signal = match view {
            NetworkView::WifiStatus => status
                .as_ref()
                .and_then(|s| find_interface(s, NetworkInterfaceType::Wifi))
                .and_then(|iface| iface.signal.as_ref().map(|s| *s)),
            NetworkView::WifiScan => scan
                .as_ref()
                .and_then(|s| s.access_points.iter().max_by_key(|ap| ap.signal))
                .map(|ap| ap.signal),
            _ => None,
        };
        if let Some(signal) = signal {
            draw_specs(&mut pixels, width, height, |target| {
                let center = Vec2::<Pixels, f32>::new(width as f32 / 2.0, height as f32 * 0.35);
                let gauge = Gauge::new(
                    center,
                    Pixels::new(icon_size * 0.62),
                    Pixels::new((height as f32 * 0.03).max(2.0)),
                    Fraction::new(f64::from(signal) / 100.0),
                    spec_color(icon_col),
                    spec_color(COLOR_STATE_OFF),
                );
                let _ = target.draw_gauge(gauge);
            });
        }

        FfiGraphic::from_pixels(width, height, pixels)
    }
}
