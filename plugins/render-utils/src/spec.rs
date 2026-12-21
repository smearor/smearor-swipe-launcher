//! `smearor-commons-drawing` control specs rasterized into headless
//! button buffers — zero-copy: the button's own RGBA pixel memory is
//! the draw target.
//!
//! Specs (`Slider`, `Dial`, `Wheel`, ...) carry both their render
//! parameters and their hit-test geometry, so the visuals drawn here
//! stay identical to the GTK controls. The raster backend is
//! infallible and blends straight-alpha onto whatever the button
//! already contains — draw the background first, then the spec.

use smearor_commons_buffer::BufferViewMut;
use smearor_commons_buffer::Rgba;
use smearor_commons_color::Color;
use smearor_commons_geometry::Size;

/// Views `pixels` (packed RGBA, `width * height * 4` bytes) as a
/// commons-drawing raster target and runs `draw` against it.
///
/// Returns `false` when the buffer does not cover the given extent so
/// the widget can fall back to its own rendering — draw failures
/// cannot happen (the raster backend is infallible).
pub fn draw_specs(pixels: &mut [u8], width: u32, height: u32, draw: impl FnOnce(&mut BufferViewMut<Rgba>)) -> bool {
    let Ok(mut view) = BufferViewMut::<Rgba>::from_packed(pixels, Size::new(width, height)) else {
        return false;
    };
    draw(&mut view);
    true
}

/// Converts a render-utils RGBA color into the drawing crate's `Color`.
pub fn spec_color(color: crate::Color) -> Color<f64> {
    Color::<f64>::new_rgba(
        f64::from(color[0]) / 255.0,
        f64::from(color[1]) / 255.0,
        f64::from(color[2]) / 255.0,
        f64::from(color[3]) / 255.0,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use smearor_commons_drawing::ControlState;
    use smearor_commons_drawing::DrawControlOps;
    use smearor_commons_drawing::Orientation;
    use smearor_commons_drawing::Slider;
    use smearor_commons_geometry::Fraction;
    use smearor_commons_geometry::Rect;
    use smearor_commons_geometry::Vec2;

    /// A spec drawn through `draw_specs` must land in the button's own
    /// pixel memory — accent fill on the value side, track elsewhere.
    #[test]
    fn slider_spec_rasterizes_into_the_button_buffer() {
        let (width, height) = (200u32, 72u32);
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let drawn = draw_specs(&mut pixels, width, height, |target| {
            let bounds = Rect::new(Vec2::new(10.0, 26.0), Vec2::new(180.0, 20.0));
            let accent = Color::<f64>::new(1.0, 0.4, 0.1);
            let track = Color::<f64>::new(0.2, 0.2, 0.2);
            let slider = Slider::new(bounds, Orientation::Horizontal, Fraction::new(0.5), ControlState::Normal, accent, track);
            let _ = target.draw_slider(slider);
        });
        assert!(drawn);

        let pixel = |x: u32, y: u32| {
            let i = ((y * width + x) * 4) as usize;
            [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
        };
        // Inside the value fill (left of the center knob).
        let fill = pixel(40, 36);
        assert!(fill[0] > 200 && fill[1] < 150, "expected accent fill, got {fill:?}");
        // Past the knob: dim track, not accent.
        let track_px = pixel(160, 36);
        assert!(track_px[0] < 200 && track_px[0] > 20, "expected dim track, got {track_px:?}");
    }

    /// A buffer too small for the extent refuses the draw so the
    /// caller falls back instead of rasterizing out of bounds.
    #[test]
    fn malformed_buffer_returns_false() {
        let mut pixels = vec![0u8; 16];
        assert!(!draw_specs(&mut pixels, 200, 72, |_| {}));
    }
}

#[cfg(test)]
mod png_debug {
    use super::*;
    use smearor_commons_drawing::ControlState;
    use smearor_commons_drawing::Dial;
    use smearor_commons_drawing::DrawControlOps;
    use smearor_commons_drawing::DrawIconOps;
    use smearor_commons_drawing::IconGrid;
    use smearor_commons_drawing::Orientation;
    use smearor_commons_drawing::Slider;
    use smearor_commons_drawing::StatusTile;
    use smearor_commons_drawing::TileIcon;
    use smearor_commons_drawing::TileText;
    use smearor_commons_drawing::Wheel;
    use smearor_commons_geometry::Arc;
    use smearor_commons_geometry::Circle;
    use smearor_commons_geometry::Fraction;
    use smearor_commons_geometry::Grid;
    use smearor_commons_geometry::Rect;
    use smearor_commons_geometry::RotationRad;
    use smearor_commons_geometry::Vec2;

    /// Visual sanity: one contact sheet of spec-drawn controls in the
    /// button's own RGBA format — `cargo test -p smearor-render-utils
    /// png_debug -- --ignored` writes /tmp/spec_controls.png.
    #[test]
    #[ignore]
    fn dump() {
        let (width, height) = (420u32, 150u32);
        let mut pixels = vec![30u8; (width * height * 4) as usize];
        for i in (0..pixels.len()).step_by(4) {
            pixels[i + 1] = 30;
            pixels[i + 2] = 30;
            pixels[i + 3] = 255;
        }
        let accent = Color::<f64>::new(0.4, 0.7, 1.0);
        let track = Color::<f64>::new(0.25, 0.28, 0.33);
        draw_specs(&mut pixels, width, height, |t| {
            let slider = Slider::new(
                Rect::new(Vec2::new(10.0, 110.0), Vec2::new(260.0, 14.0)),
                Orientation::Horizontal,
                Fraction::new(0.6),
                ControlState::Normal,
                accent,
                track,
            );
            let _ = t.draw_slider(slider);
            let dial = Dial::new(
                Circle::new(Vec2::new(60.0, 55.0), 42.0),
                Arc::new(RotationRad::new(2.36), RotationRad::new(4.4)),
                Fraction::new(0.6),
                ControlState::Normal,
                accent,
                track,
                smearor_commons_geometry::Pixels::new(5.0f32),
            );
            let _ = t.draw_dial(dial);
            let wheel = Wheel::new(
                Rect::new(Vec2::new(320.0, 10.0), Vec2::new(36.0, 128.0)),
                Fraction::new(0.55),
                ControlState::Normal,
                accent,
                track,
            );
            let _ = t.draw_wheel(wheel.with_detent(true));
        });
        let img: image::RgbaImage = image::ImageBuffer::from_raw(width, height, pixels).unwrap();
        img.save("/tmp/spec_controls.png").unwrap();

        // The render-utils helper adapters on a second sheet: each
        // helper owns a full canvas (no sub-rect drawing), so the
        // cells are rendered separately and blitted into the sheet.
        let mut helpers = vec![30u8; (width * height * 4) as usize];
        for i in (0..helpers.len()).step_by(4) {
            helpers[i + 1] = 30;
            helpers[i + 2] = 30;
            helpers[i + 3] = 255;
        }
        let cell = |w: u32, h: u32| vec![30u8; (w * h * 4) as usize];
        let blit = |sheet: &mut [u8], cell: &[u8], cw: u32, ch: u32, ox: u32, oy: u32| {
            for y in 0..ch {
                for x in 0..cw {
                    let src = ((y * cw + x) * 4) as usize;
                    let dst = (((oy + y) * width + ox + x) * 4) as usize;
                    sheet[dst..dst + 4].copy_from_slice(&cell[src..src + 4]);
                }
            }
        };

        let mut c1 = cell(72, 72);
        crate::drawing::draw_nerd_font_icon(&mut c1, 72, 72, "nf-md-monitor", false, None);
        blit(&mut helpers, &c1, 72, 72, 0, 0);

        let mut c2 = cell(72, 72);
        crate::drawing::draw_nerd_font_codepoint(&mut c2, 72, 72, '\u{f0f3}', 36.0, 25.0, 30.0, [240, 240, 240, 255]);
        crate::drawing::draw_text_centered(&mut c2, 72, 72, "72", 58.0, 14.0, [240, 240, 240, 255]);
        blit(&mut helpers, &c2, 72, 72, 80, 0);

        let mut c3 = cell(150, 150);
        let icons: [&str; 4] = ["nf-md-power", "nf-md-restart", "nf-md-sleep", "nf-md-logout"];
        draw_specs(&mut c3, 150, 150, |target| {
            let font = crate::nerd_font().unwrap();
            let _ = target.draw_icon_grid(IconGrid::new(font, &icons, Grid::new(2, 2), false, &crate::icons::resolve_codepoint));
        });
        blit(&mut helpers, &c3, 150, 150, 160, 0);

        let mut c4 = cell(72, 72);
        crate::drawing::draw_icon_placeholder(&mut c4, 72, 72, false);
        blit(&mut helpers, &c4, 72, 72, 320, 0);

        crate::drawing::draw_text_centered(&mut helpers, width, height, "centered text", 100.0, 14.0, [240, 240, 240, 255]);
        crate::drawing::draw_label_text(&mut helpers, width, height, "label text", false, Some([100, 180, 255, 255]));

        crate::drawing::draw_status_tile(
            &mut helpers,
            width,
            height,
            StatusTile::new(Rect::new(Vec2::new(80.0, 74.0), Vec2::new(72.0, 72.0)))
                .with_icon(
                    TileIcon::new('\u{f0f3}')
                        .with_font(crate::fonts::nerd_font().unwrap())
                        .with_color(Color::<f64>::new(0.4, 0.7, 1.0)),
                )
                .with_line(TileText::new("3", spec_color([240, 240, 240, 255])).with_font(crate::fonts::label_font().unwrap()))
                .with_line(TileText::new("desk", spec_color([160, 160, 160, 255])).with_font(crate::fonts::label_font().unwrap())),
        );
        let img: image::RgbaImage = image::ImageBuffer::from_raw(width, height, helpers).unwrap();
        img.save("/tmp/spec_helpers.png").unwrap();
    }
}
