use crate::config::WorkspaceSwitcherConfig;
use crate::widget::WorkspaceSwitcherWidget;
use smearor_commons_drawing::DrawIndicatorOps;
use smearor_commons_drawing::ProgressBar;
use smearor_commons_drawing::TileCell;
use smearor_commons_drawing::TileGrid;
use smearor_commons_drawing::TileIcon;
use smearor_commons_drawing::TileText;
use smearor_commons_geometry::Fraction;
use smearor_commons_geometry::Grid;
use smearor_commons_geometry::Pixels;
use smearor_commons_geometry::Rect;
use smearor_commons_geometry::Vec2;
use smearor_model_compositor::WorkspaceInfo;
use smearor_render_utils::COLOR_STATE_OFF;
use smearor_render_utils::COLOR_TEXT_ACTIVE;
use smearor_render_utils::background_color;
use smearor_render_utils::draw_label_text;
use smearor_render_utils::draw_nerd_font_icon;
use smearor_render_utils::draw_specs;
use smearor_render_utils::fill_background;
use smearor_render_utils::label_font;
use smearor_render_utils::nerd_font;
use smearor_render_utils::resolve_codepoint;
use smearor_render_utils::spec_color;
use smearor_render_utils::text_color;
use smearor_swipe_launcher_plugin_api::FfiGraphic;
use smearor_swipe_launcher_plugin_api::GraphicRenderer;
use tracing::debug;

impl GraphicRenderer for WorkspaceSwitcherWidget {
    fn render_graphic(&self, width: u32, height: u32) -> FfiGraphic {
        debug!("WorkspaceSwitcherWidget: render_graphic {}x{}", width, height);

        if self.config.overview {
            return render_overview_graphic(width, height, &self.workspaces.borrow(), &self.config);
        }

        let mut pixels = vec![0u8; (width * height * 4) as usize];

        let is_active = false;
        let bg = background_color(is_active);
        fill_background(&mut pixels, width, height, bg);

        let ws_list = self.workspaces.borrow();
        let icon_class = if ws_list.is_empty() {
            "nf-md-loading".to_string()
        } else {
            let idx = *self.current_view.borrow();
            let idx = idx.min(ws_list.len() - 1);
            let ws = &ws_list[idx];
            let key = ws.workspace_id.to_string();
            self.config.icon_map.get(&key).cloned().unwrap_or_else(|| self.config.default_icon.clone())
        };

        let icon_color = self.config.icon_config.icon_color().map(|c| c.to_rgba());
        draw_nerd_font_icon(&mut pixels, width, height, &icon_class, is_active, icon_color);

        if !self.config.icon_config.icon_only() {
            let ws_list = self.workspaces.borrow();
            if !ws_list.is_empty() {
                let idx = *self.current_view.borrow();
                let idx = idx.min(ws_list.len() - 1);
                let ws = &ws_list[idx];

                if self.config.show_label {
                    let label_text = ws.workspace_name.to_string();
                    if !label_text.is_empty() {
                        let main_color = self.config.text_colors.main_text_color().map(|c| c.to_rgba());
                        draw_label_text(&mut pixels, width, height, &label_text, is_active, main_color);
                    }
                }

                if ws_list.len() > 1 {
                    let fraction = idx as f32 / (ws_list.len() - 1) as f32;
                    let bar_color = smearor_render_utils::COLOR_TEXT;
                    draw_specs(&mut pixels, width, height, |target| {
                        let bar = ProgressBar::new(Fraction::new(f64::from(fraction)), spec_color(bar_color), Pixels::new(4.0f32));
                        let _ = target.draw_progress_bar(bar);
                    });
                }
            } else {
                let main_color = self.config.text_colors.main_text_color().map(|c| c.to_rgba());
                draw_label_text(&mut pixels, width, height, "...", is_active, main_color);
            }
        }

        FfiGraphic::from_pixels(width, height, pixels)
    }
}

/// Renders the overview — a `TileGrid` of all workspaces as `Stack`
/// cells (icon + name). The compositor-reported active workspace is
/// accented, the rest dimmed.
fn render_overview_graphic(width: u32, height: u32, ws_list: &[WorkspaceInfo], config: &WorkspaceSwitcherConfig) -> FfiGraphic {
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    fill_background(&mut pixels, width, height, background_color(false));

    if ws_list.is_empty() {
        draw_nerd_font_icon(&mut pixels, width, height, "nf-md-loading", false, None);
        return FfiGraphic::from_pixels(width, height, pixels);
    }

    let names: Vec<String> = ws_list.iter().map(|ws| ws.workspace_name.to_string()).collect();
    let icons: Vec<String> = ws_list
        .iter()
        .map(|ws| {
            config
                .icon_map
                .get(&ws.workspace_id.to_string())
                .cloned()
                .unwrap_or_else(|| config.default_icon.clone())
        })
        .collect();

    draw_specs(&mut pixels, width, height, |target| {
        let text_col = spec_color(text_color(false));
        let accent = spec_color(COLOR_TEXT_ACTIVE);
        let dim_col = spec_color(COLOR_STATE_OFF);
        let cells: Vec<TileCell> = names
            .iter()
            .zip(icons.iter())
            .zip(ws_list.iter())
            .map(|((name, icon), ws)| {
                let active = ws.is_active;
                TileCell::Stack {
                    icon: TileIcon::new(resolve_codepoint(icon).unwrap_or('\u{f2db}'))
                        .with_font(nerd_font().expect("nerd font embedded"))
                        .with_color(if active { accent } else { dim_col }),
                    text: TileText::new(name.as_str(), if active { text_col } else { dim_col }).with_font(label_font().expect("label font embedded")),
                }
            })
            .collect();
        let bounds = Rect::new(Vec2::<Pixels>::default(), Vec2::<Pixels>::new(f64::from(width), f64::from(height)));
        // In a span group the host slices the combined raster at key
        // edges — `SpanConfig::grid_for` aligns cells to that key grid;
        // standalone keeps the compact three-column overview.
        let cell_grid = if config.span.is_standalone() {
            Grid::for_items(cells.len() as u32, 3)
        } else {
            config.span.grid_for(cells.len() as u32).cell_grid()
        };
        let grid = TileGrid::new(bounds, cell_grid).with_cells(&cells);
        let _ = target.draw_tile_grid(grid);
    });

    FfiGraphic::from_pixels(width, height, pixels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use smearor_model_compositor::WorkspaceInfo;
    use smearor_swipe_launcher_plugin_api::PluginConfig;
    use std::str::FromStr;

    /// Dumps a real `WorkspaceSwitcherWidget` button — an injected
    /// five-workspace list at index 2 renders icon + label + the
    /// `ProgressBar` spec strip at the 2/(5-1) fraction.
    /// `cargo test -p smearor-workspace-switcher dump -- --ignored`
    /// writes /tmp/workspace_switcher.png.
    #[test]
    #[ignore]
    fn dump() {
        let config = PluginConfig::from_str(r#"{"widget":"workspace_switcher"}"#).unwrap();
        let widget = WorkspaceSwitcherWidget::new(config, None).unwrap();
        *widget.workspaces.borrow_mut() = (1..=5)
            .map(|index| WorkspaceInfo {
                workspace_id: index,
                workspace_name: index.to_string().into(),
                monitor_index: 0,
                is_active: index == 3,
            })
            .collect();
        *widget.current_view.borrow_mut() = 2;
        let graphic = widget.render_graphic(72, 72);
        let img: image::RgbaImage = image::ImageBuffer::from_raw(graphic.width, graphic.height, graphic.as_pixels().to_vec()).unwrap();
        img.save("/tmp/workspace_switcher.png").unwrap();
    }

    /// Dumps the overview mode — six injected workspaces render as a
    /// 3x2 `TileGrid` of `Stack` cells, the active one accented.
    /// `cargo test -p smearor-workspace-switcher dump_overview -- --ignored`
    /// writes /tmp/workspace_overview.png.
    #[test]
    #[ignore]
    fn dump_overview() {
        let config = PluginConfig::from_str(r#"{"widget":"workspace_switcher","overview":true}"#).unwrap();
        let widget = WorkspaceSwitcherWidget::new(config, None).unwrap();
        *widget.workspaces.borrow_mut() = (1..=6)
            .map(|index| WorkspaceInfo {
                workspace_id: index,
                workspace_name: index.to_string().into(),
                monitor_index: 0,
                is_active: index == 3,
            })
            .collect();
        let graphic = widget.render_graphic(72, 72);
        let img: image::RgbaImage = image::ImageBuffer::from_raw(graphic.width, graphic.height, graphic.as_pixels().to_vec()).unwrap();
        img.save("/tmp/workspace_overview.png").unwrap();
    }

    /// Dumps the overview rendered as one combined span buffer —
    /// `span_rows=2, span_cols=2` at 144x144 lays the four workspaces
    /// out as a 2x2 cell grid (one cell per key) so the host can slice
    /// each physical key at the 72px edges. A member's key maps back to
    /// its cells via `SpanGrid::cells_of_key`.
    /// `cargo test -p smearor-workspace-switcher dump_overview_span -- --ignored`
    /// writes /tmp/workspace_overview_span.png.
    #[test]
    #[ignore]
    fn dump_overview_span() {
        let config =
            PluginConfig::from_str(r#"{"widget":"workspace_switcher","overview":true,"span_group":"ws","span_index":0,"span_rows":2,"span_cols":2}"#).unwrap();
        let widget = WorkspaceSwitcherWidget::new(config, None).unwrap();
        *widget.workspaces.borrow_mut() = (1..=4)
            .map(|index| WorkspaceInfo {
                workspace_id: index,
                workspace_name: index.to_string().into(),
                monitor_index: 0,
                is_active: index == 3,
            })
            .collect();
        let layout = widget.config.span.grid_for(4);
        assert_eq!(layout.cell_grid(), Grid::new(2, 2));
        let member = widget.config.span.member().expect("span_index 0 is in range");
        assert_eq!(layout.cells_of_key(member).count(), 1);
        let graphic = widget.render_graphic(144, 144);
        let img: image::RgbaImage = image::ImageBuffer::from_raw(graphic.width, graphic.height, graphic.as_pixels().to_vec()).unwrap();
        img.save("/tmp/workspace_overview_span.png").unwrap();
    }
}
