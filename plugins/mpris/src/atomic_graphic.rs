use crate::atomic::MprisAtomicView;
use crate::atomic::MprisAtomicWidget;
use smearor_commons_drawing::DrawIndicatorOps;
use smearor_commons_drawing::TileCell;
use smearor_commons_drawing::TileGrid;
use smearor_commons_drawing::TileIcon;
use smearor_commons_geometry::Pixels;
use smearor_commons_geometry::Rect;
use smearor_commons_geometry::Vec2;
use smearor_render_utils::COLOR_STATE_OFF;
use smearor_render_utils::COLOR_TEXT_ACTIVE;
use smearor_render_utils::draw_image_cover;
use smearor_render_utils::draw_specs;
use smearor_render_utils::nerd_font;
use smearor_render_utils::resolve_codepoint;
use smearor_render_utils::resolve_file_uri;
use smearor_render_utils::spec_color;
use smearor_render_utils::text_color;
use smearor_swipe_launcher_plugin_api::AtomicGraphicRenderer;
use tracing::debug;

impl AtomicGraphicRenderer for MprisAtomicWidget {
    fn render_graphic(&self, pixels: &mut [u8], width: u32, height: u32) -> bool {
        if self.view == MprisAtomicView::Transport {
            return render_transport(pixels, width, height, self);
        }

        let status = self.latest_status.borrow();
        let Some(status) = status.as_ref() else {
            return false;
        };

        if !status.has_player {
            return false;
        }

        let Some(metadata) = status.metadata.as_ref() else {
            return false;
        };

        let Some(art_url) = metadata.art_url.as_ref() else {
            return false;
        };

        let art_path = resolve_file_uri(art_url.as_str());
        debug!("MprisAtomicWidget: loading album art from '{}'", art_path);

        if draw_image_cover(pixels, width, height, &art_path) {
            debug!("MprisAtomicWidget: album art rendered {}x{}", width, height);
            true
        } else {
            debug!("MprisAtomicWidget: failed to load album art from '{}'", art_path);
            false
        }
    }
}

/// Renders the `Transport` span — one transport icon per span key
/// (previous | play-pause | next) as `TileCell::Icon` cells aligned
/// to the key grid via `SpanConfig::grid_for`. Without a status the
/// strip renders dimmed; while playing the middle cell is accented.
fn render_transport(pixels: &mut [u8], width: u32, height: u32, widget: &MprisAtomicWidget) -> bool {
    let status = widget.latest_status.borrow();
    let has_player = status.as_ref().map(|s| s.has_player).unwrap_or(false);
    let is_playing = status
        .as_ref()
        .map(|s| s.playback_status == smearor_mpris_model::MprisPlaybackStatus::Playing)
        .unwrap_or(false);
    let play_icon = status.as_ref().map(|s| s.playback_status.playback_icon_name()).unwrap_or("nf-fa-play");

    let base = spec_color(if has_player { text_color(false) } else { COLOR_STATE_OFF });
    let middle = spec_color(if is_playing {
        COLOR_TEXT_ACTIVE
    } else if has_player {
        text_color(false)
    } else {
        COLOR_STATE_OFF
    });
    let names = ["nf-fa-step_backward", play_icon, "nf-fa-step_forward"];
    let colors = [base, middle, base];

    draw_specs(pixels, width, height, |target| {
        let cells: Vec<TileCell> = names
            .iter()
            .zip(colors.iter())
            .map(|(name, color)| {
                TileCell::Icon(
                    TileIcon::new(resolve_codepoint(name).unwrap_or('\u{f001}'))
                        .with_font(nerd_font().expect("nerd font embedded"))
                        .with_color(*color),
                )
            })
            .collect();
        let bounds = Rect::new(Vec2::<Pixels>::default(), Vec2::<Pixels>::new(f64::from(width), f64::from(height)));
        let layout = widget.config.span.grid_for(cells.len() as u32);
        let grid = TileGrid::new(bounds, layout.cell_grid()).with_cells(&cells);
        let _ = target.draw_tile_grid(grid);
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use smearor_mpris_model::MprisLoopStatus;
    use smearor_mpris_model::MprisPlaybackStatus;
    use smearor_mpris_model::MprisStatusMessage;
    use smearor_swipe_launcher_plugin_api::GraphicRenderer;
    use smearor_swipe_launcher_plugin_api::PluginConfig;
    use std::str::FromStr;

    /// Dumps the `Transport` span — `span_cols=3` at 216x72 lays the
    /// three transport icons out one cell per key; while playing the
    /// middle cell shows the pause icon accented. Like `mpris_song`'s
    /// album art, the grid only renders under `render_mode =
    /// "graphic_only"`; otherwise the button falls back to the
    /// play/pause icon of the default pipeline.
    /// `cargo test -p smearor-mpris-widget dump_transport -- --ignored`
    /// writes /tmp/mpris_transport.png.
    #[test]
    #[ignore]
    fn dump_transport() {
        let config = PluginConfig::from_str(
            r#"{"widget":"mpris_transport","render_mode":"graphic_only","span_group":"transport","span_index":0,"span_rows":1,"span_cols":3}"#,
        )
        .unwrap();
        let widget = MprisAtomicWidget::new(config, None).unwrap();
        *widget.latest_status.borrow_mut() = Some(MprisStatusMessage::new(
            true,
            stabby::option::Option::None(),
            stabby::vec::Vec::new(),
            MprisPlaybackStatus::Playing,
            stabby::option::Option::None(),
            0,
            MprisLoopStatus::None,
            false,
            0.5,
        ));

        let layout = widget.config.span.grid_for(3);
        assert_eq!(layout.cell_grid(), smearor_commons_geometry::Grid::new(3, 1));
        let graphic = GraphicRenderer::render_graphic(&widget, 216, 72);
        let img: image::RgbaImage = image::ImageBuffer::from_raw(graphic.width, graphic.height, graphic.as_pixels().to_vec()).unwrap();
        img.save("/tmp/mpris_transport.png").unwrap();
    }
}
