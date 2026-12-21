use crate::labels::AudioLabel;
use crate::widget::AudioView;
use crate::widget::AudioWidget;
use smearor_audio_model::AudioStatusMessage;
use smearor_commons_drawing::DrawIndicatorOps;
use smearor_commons_drawing::TileCell;
use smearor_commons_drawing::TileGrid;
use smearor_commons_drawing::TileIcon;
use smearor_commons_drawing::TileText;
use smearor_commons_geometry::Grid;
use smearor_commons_geometry::Pixels;
use smearor_commons_geometry::Rect;
use smearor_commons_geometry::Vec2;
use smearor_render_utils::COLOR_STATE_OFF;
use smearor_render_utils::COLOR_TEXT_ACTIVE;
use smearor_render_utils::background_color;
use smearor_render_utils::draw_nerd_font_codepoint;
use smearor_render_utils::draw_specs;
use smearor_render_utils::draw_text_centered;
use smearor_render_utils::fill_background;
use smearor_render_utils::label_font;
use smearor_render_utils::nerd_font;
use smearor_render_utils::resolve_codepoint;
use smearor_render_utils::spec_color;
use smearor_render_utils::text_color;
use smearor_swipe_launcher_plugin_api::FfiGraphic;
use smearor_swipe_launcher_plugin_api::GraphicRenderer;
use smearor_swipe_launcher_plugin_api::SpanConfig;
use tracing::trace;

impl GraphicRenderer for AudioWidget {
    fn render_graphic(&self, width: u32, height: u32) -> FfiGraphic {
        trace!("AudioWidget: render_graphic {}x{}", width, height);

        let mut pixels = vec![0u8; (width * height * 4) as usize];
        fill_background(&mut pixels, width, height, background_color(false));

        let text_col = self
            .config
            .text_colors
            .main_text_color()
            .map(|c| c.to_rgba())
            .unwrap_or_else(|| text_color(false));
        let info_text_col = self.config.text_colors.info_text_color().map(|c| c.to_rgba()).unwrap_or(text_col);
        let icon_col = self.config.icon_config.icon_color().map(|c| c.to_rgba()).unwrap_or(text_col);
        let locale = self.personalization.borrow().effective_locale();
        let view = *self.current_view.borrow();

        let status = self.last_status.borrow();
        if view == AudioView::Devices {
            return render_devices_graphic(
                width,
                height,
                status.as_ref(),
                self.config.text_colors.main_text_color().map(|c| c.to_rgba()),
                &self.config.span,
            );
        }
        let (volume, is_muted, device_name) = match &*status {
            Some(status) => (status.volume, status.is_muted, status.active_device.as_ref().map(|d| d.name.as_str()).unwrap_or("Unknown")),
            None => (*self.current_volume.lock().unwrap_or_else(|e| e.into_inner()), false, "Unknown"),
        };
        let icon_char = Self::select_icon_char(volume, is_muted);

        let icon_size = (width.min(height) as f32 * 0.5).min(40.0);
        draw_nerd_font_codepoint(&mut pixels, width, height, icon_char, width as f32 / 2.0, height as f32 * 0.35, icon_size, icon_col);

        match view {
            AudioView::Compact => {
                let pct = if is_muted {
                    AudioLabel::Muted.localized_label(locale).to_string()
                } else {
                    format!("{:.0}%", volume * 100.0)
                };
                draw_text_centered(&mut pixels, width, height, &pct, height as f32 * 0.72, (height as f32 * 0.22).min(16.0).max(10.0), text_col);
            }
            AudioView::Expanded => {
                let label = AudioLabel::Volume.localized_label(locale);
                draw_text_centered(&mut pixels, width, height, label, height as f32 * 0.52, (height as f32 * 0.16).min(12.0).max(8.0), text_col);
                let pct = if is_muted {
                    AudioLabel::Muted.localized_label(locale).to_string()
                } else {
                    format!("{:.0}%", volume * 100.0)
                };
                draw_text_centered(&mut pixels, width, height, &pct, height as f32 * 0.72, (height as f32 * 0.22).min(16.0).max(10.0), text_col);
                draw_text_centered(
                    &mut pixels,
                    width,
                    height,
                    device_name,
                    height as f32 * 0.92,
                    (height as f32 * 0.16).min(12.0).max(8.0),
                    info_text_col,
                );
            }
            // Handled by the early return into `render_devices_graphic`.
            AudioView::Devices => {}
        }

        FfiGraphic::from_pixels(width, height, pixels)
    }
}

/// Renders the `Devices` view — the output devices as a `TileGrid`
/// of `Stack` cells (speaker icon + truncated name). The active
/// device is accented, the rest dimmed; without a status yet the
/// button shows the loading icon.
fn render_devices_graphic(
    width: u32,
    height: u32,
    status: Option<&AudioStatusMessage>,
    text_color_override: Option<smearor_render_utils::Color>,
    span: &SpanConfig,
) -> FfiGraphic {
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    fill_background(&mut pixels, width, height, background_color(false));

    let Some(status) = status else {
        draw_nerd_font_codepoint(
            &mut pixels,
            width,
            height,
            '\u{f04c3}',
            width as f32 / 2.0,
            height as f32 * 0.5,
            height as f32 * 0.4,
            text_color(false),
        );
        return FfiGraphic::from_pixels(width, height, pixels);
    };

    let names: Vec<String> = status.output_devices.iter().map(|d| d.name.chars().take(6).collect::<String>()).collect();
    draw_specs(&mut pixels, width, height, |target| {
        let text_col = spec_color(text_color_override.unwrap_or_else(|| text_color(false)));
        let accent = spec_color(COLOR_TEXT_ACTIVE);
        let dim_col = spec_color(COLOR_STATE_OFF);
        let cells: Vec<TileCell> = names
            .iter()
            .zip(status.output_devices.iter())
            .map(|(name, device)| {
                let active = device.is_default;
                TileCell::Stack {
                    icon: TileIcon::new(resolve_codepoint("nf-fa-volume_high").unwrap_or('\u{f028}'))
                        .with_font(nerd_font().expect("nerd font embedded"))
                        .with_color(if active { accent } else { dim_col }),
                    text: TileText::new(name.as_str(), if active { text_col } else { dim_col }).with_font(label_font().expect("label font embedded")),
                }
            })
            .collect();
        if cells.is_empty() {
            return;
        }
        let bounds = Rect::new(Vec2::<Pixels>::default(), Vec2::<Pixels>::new(f64::from(width), f64::from(height)));
        // In a span group the host slices the combined raster at key
        // edges — `SpanConfig::grid_for` aligns cells to that key grid;
        // standalone keeps the compact two-column layout.
        let cell_grid = if span.is_standalone() {
            Grid::for_items(cells.len() as u32, 2)
        } else {
            span.grid_for(cells.len() as u32).cell_grid()
        };
        let grid = TileGrid::new(bounds, cell_grid).with_cells(&cells);
        let _ = target.draw_tile_grid(grid);
    });

    FfiGraphic::from_pixels(width, height, pixels)
}

impl AudioWidget {
    fn select_icon_char(volume: f32, is_muted: bool) -> char {
        if is_muted {
            '\u{f026}'
        } else if volume > 0.66 {
            '\u{f028}'
        } else if volume > 0.33 {
            '\u{f027}'
        } else if volume > 0.0 {
            '\u{f027}'
        } else {
            '\u{f026}'
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widget::AudioView;
    use smearor_audio_model::AudioDevice;
    use smearor_swipe_launcher_plugin_api::PluginConfig;
    use std::str::FromStr;

    /// Dumps the `Devices` view — four injected output devices render
    /// as a 2x2 `TileGrid` of `Stack` cells, the default accented.
    /// `cargo test -p smearor-audio-widget dump_devices -- --ignored`
    /// writes /tmp/audio_devices.png.
    #[test]
    #[ignore]
    fn dump_devices() {
        let config = PluginConfig::from_str(r#"{"widget":"audio"}"#).unwrap();
        let widget = AudioWidget::new(config, None).unwrap();
        widget.set_view(AudioView::Devices);

        let mut output_devices = stabby::vec::Vec::new();
        for (id, (name, default)) in [("Speakers", true), ("Headphones", false), ("HDMI Out", false), ("USB Audio", false)]
            .iter()
            .enumerate()
        {
            output_devices.push(AudioDevice {
                id: id as u32,
                name: stabby::string::String::from(name.to_string()),
                is_default: *default,
            });
        }
        *widget.last_status.borrow_mut() = Some(AudioStatusMessage::new(0.42, false, output_devices, stabby::vec::Vec::new(), stabby::option::Option::None()));

        let graphic = widget.render_graphic(72, 72);
        let img: image::RgbaImage = image::ImageBuffer::from_raw(graphic.width, graphic.height, graphic.as_pixels().to_vec()).unwrap();
        img.save("/tmp/audio_devices.png").unwrap();
    }

    /// Dumps the `Devices` view rendered as one combined span buffer —
    /// `span_rows=2, span_cols=2` at 144x144 aligns the four devices
    /// one cell per key, so the host slices each physical LCD at the
    /// 72px edges and each member's click selects its own device.
    /// `cargo test -p smearor-audio-widget dump_devices_span -- --ignored`
    /// writes /tmp/audio_devices_span.png.
    #[test]
    #[ignore]
    fn dump_devices_span() {
        let config = PluginConfig::from_str(r#"{"widget":"audio","span_group":"devices","span_index":0,"span_rows":2,"span_cols":2}"#).unwrap();
        let widget = AudioWidget::new(config, None).unwrap();
        widget.set_view(AudioView::Devices);

        let mut output_devices = stabby::vec::Vec::new();
        for (id, (name, default)) in [("Speakers", true), ("Headphones", false), ("HDMI Out", false), ("USB Audio", false)]
            .iter()
            .enumerate()
        {
            output_devices.push(AudioDevice {
                id: id as u32,
                name: stabby::string::String::from(name.to_string()),
                is_default: *default,
            });
        }
        *widget.last_status.borrow_mut() = Some(AudioStatusMessage::new(0.42, false, output_devices, stabby::vec::Vec::new(), stabby::option::Option::None()));

        let layout = widget.config.span.grid_for(4);
        assert_eq!(layout.cell_grid(), Grid::new(2, 2));
        let member = widget.config.span.member().expect("span_index 0 is in range");
        assert_eq!(layout.cells_of_key(member).count(), 1);

        let graphic = widget.render_graphic(144, 144);
        let img: image::RgbaImage = image::ImageBuffer::from_raw(graphic.width, graphic.height, graphic.as_pixels().to_vec()).unwrap();
        img.save("/tmp/audio_devices_span.png").unwrap();
    }
}
