use crate::colors::Color;
use crate::fonts::label_font;
use crate::fonts::nerd_font;
use crate::spec::draw_specs;
use crate::spec::spec_color;
use smearor_commons_drawing::Codepoint;
use smearor_commons_drawing::DrawIconOps;
use smearor_commons_drawing::DrawIndicatorOps;
use smearor_commons_drawing::DrawTextOps;
use smearor_commons_drawing::Icon;
use smearor_commons_drawing::StatusTile;
use smearor_commons_drawing::TileIcon;
use smearor_commons_drawing::TileText;
use smearor_commons_geometry::Pixels;
use smearor_commons_geometry::Rect;
use smearor_commons_geometry::Vec2;

/// Fill the entire pixel buffer with a solid background color.
pub fn fill_background(pixels: &mut [u8], width: u32, height: u32, color: Color) {
    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) * 4) as usize;
            pixels[idx..idx + 4].copy_from_slice(&color);
        }
    }
}

/// Draw a Nerd Font icon centered on the image, occupying the upper portion.
///
/// The icon name is resolved to a Nerd Font codepoint via [`crate::icons::resolve_codepoint`].
/// If the font or icon is unavailable, a circular placeholder is drawn instead.
pub fn draw_nerd_font_icon(pixels: &mut [u8], width: u32, height: u32, icon_name: &str, is_active: bool, icon_color: Option<Color>) {
    draw_specs(pixels, width, height, |target| {
        let icon = Icon::new(nerd_font(), icon_name, is_active, &crate::icons::resolve_codepoint, icon_color.map(spec_color));
        let _ = target.draw_icon(icon);
    });
}

/// Draw a simple circular placeholder when the font or icon is unavailable.
pub fn draw_icon_placeholder(pixels: &mut [u8], width: u32, height: u32, is_active: bool) {
    draw_specs(pixels, width, height, |target| {
        let _ = target.draw_icon_placeholder(is_active, None);
    });
}

/// Draw a text label at the bottom of the image using the label font.
///
/// Falls back to the Nerd Font if the label font is unavailable, and to
/// a bitmap renderer if no font is available.
pub fn draw_label_text(pixels: &mut [u8], width: u32, height: u32, text: &str, is_active: bool, text_color_override: Option<Color>) {
    let font = label_font().or_else(nerd_font);
    draw_specs(pixels, width, height, |target| {
        let _ = target.draw_label(font, text, is_active, text_color_override.map(spec_color));
    });
}

/// Draw a Nerd Font icon by its Unicode codepoint at a custom position and size.
///
/// Unlike `draw_nerd_font_icon`, this function takes a codepoint directly
/// and allows custom positioning and scaling.
pub fn draw_nerd_font_codepoint(pixels: &mut [u8], width: u32, height: u32, codepoint: char, center_x: f32, center_y: f32, icon_size: f32, color: Color) {
    let Some(font) = nerd_font() else { return };
    draw_specs(pixels, width, height, |target| {
        let spec = Codepoint::new(font, codepoint, Vec2::new(center_x, center_y), Pixels::new(icon_size), color);
        let _ = target.draw_codepoint(spec);
    });
}

/// Draw text centered horizontally at a given y-baseline with a configurable font size.
///
/// Uses the label font (JetBrains Mono) and falls back to the Nerd Font.
pub fn draw_text_centered(pixels: &mut [u8], width: u32, height: u32, text: &str, baseline_y: f32, font_size: f32, color: Color) {
    let font = label_font().or_else(nerd_font);
    draw_specs(pixels, width, height, |target| {
        let _ = target.draw_text_centered(font, text, Pixels::new(baseline_y), Pixels::new(font_size), spec_color(color));
    });
}

/// Draw a [`StatusTile`] spec into the pixel buffer — the status-button
/// composition of icon slot over main line over info line.
///
/// Returns `false` when `pixels` is malformed for `width` x `height` RGBA.
pub fn draw_status_tile(pixels: &mut [u8], width: u32, height: u32, tile: StatusTile<'_>) -> bool {
    draw_specs(pixels, width, height, |target| {
        let _ = target.draw_status_tile(tile);
    })
}

/// Build the [`StatusTile`] for the shared status-button idiom:
/// `icon_char` over `main_text` over `info_text`, fonts and layout
/// defaults resolved here — plugins supply only content and colors.
pub fn status_tile<'a>(width: u32, height: u32, icon_char: char, icon_color: Option<Color>, main: (&'a str, Color), info: (&'a str, Color)) -> StatusTile<'a> {
    let text_font = label_font().or_else(nerd_font);
    let mut icon = TileIcon::new(icon_char);
    icon.font = nerd_font();
    icon.color = icon_color.map(spec_color);
    let mut main_slot = TileText::new(main.0, spec_color(main.1));
    main_slot.font = text_font;
    let mut info_slot = TileText::new(info.0, spec_color(info.1));
    info_slot.font = text_font;
    StatusTile::new(Rect::new(Vec2::<Pixels>::new(0.0, 0.0), Vec2::<Pixels>::new(width as f64, height as f64)))
        .with_icon(icon)
        .with_lines([main_slot, info_slot])
}

/// Load an image file (PNG, JPEG, or SVG) and draw it centered onto the pixel buffer.
///
/// The image is resized to fit within `(max_width, max_height)` while preserving
/// aspect ratio. If the image has an alpha channel, it is alpha-composited onto
/// the existing background.
///
/// Returns `true` if the image was successfully loaded and drawn, `false` otherwise.
pub fn draw_image_centered(pixels: &mut [u8], width: u32, height: u32, image_path: &str, max_width: u32, max_height: u32) -> bool {
    let path = std::path::Path::new(image_path);
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();

    let rgba = if ext == "svg" {
        match load_svg(image_path, max_width, max_height) {
            Some(img) => img,
            None => return false,
        }
    } else {
        match load_raster(image_path) {
            Some(img) => img,
            None => return false,
        }
    };

    let img_w = rgba.width();
    let img_h = rgba.height();
    let raw = rgba.as_raw();

    let scale = (max_width as f32 / img_w as f32).min(max_height as f32 / img_h as f32).min(1.0);
    let target_w = (img_w as f32 * scale).round() as u32;
    let target_h = (img_h as f32 * scale).round() as u32;

    let offset_x = ((width - target_w) / 2) as i32;
    let offset_y = ((height - target_h) / 2) as i32;

    for y in 0..target_h {
        for x in 0..target_w {
            let src_x = (x as f32 / scale) as u32;
            let src_y = (y as f32 / scale) as u32;
            if src_x >= img_w || src_y >= img_h {
                continue;
            }
            let px = offset_x + x as i32;
            let py = offset_y + y as i32;
            if px < 0 || py < 0 || px >= width as i32 || py >= height as i32 {
                continue;
            }
            let src_idx = ((src_y * img_w + src_x) * 4) as usize;
            let dst_idx = ((py as u32 * width + px as u32) * 4) as usize;
            let r = raw[src_idx];
            let g = raw[src_idx + 1];
            let b = raw[src_idx + 2];
            let a = raw[src_idx + 3];
            if a == 0 {
                continue;
            }
            if a == 255 {
                pixels[dst_idx] = r;
                pixels[dst_idx + 1] = g;
                pixels[dst_idx + 2] = b;
                pixels[dst_idx + 3] = a;
            } else {
                let alpha = a as f32 / 255.0;
                pixels[dst_idx] = (r as f32 * alpha + pixels[dst_idx] as f32 * (1.0 - alpha)) as u8;
                pixels[dst_idx + 1] = (g as f32 * alpha + pixels[dst_idx + 1] as f32 * (1.0 - alpha)) as u8;
                pixels[dst_idx + 2] = (b as f32 * alpha + pixels[dst_idx + 2] as f32 * (1.0 - alpha)) as u8;
                pixels[dst_idx + 3] = 255;
            }
        }
    }

    true
}

/// Convert a `file://` URI to a filesystem path, decoding percent-encoded
/// characters. Returns the input unchanged if it is already a plain path.
pub fn resolve_file_uri(uri: &str) -> String {
    if let Some(path) = uri.strip_prefix("file://") {
        percent_decode_path(path)
    } else {
        uri.to_string()
    }
}

/// Decode percent-encoded characters in a file path (e.g. `%20` → space).
fn percent_decode_path(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hi = hex_val(bytes[i + 1]);
            let lo = hex_val(bytes[i + 2]);
            if let (Some(h), Some(l)) = (hi, lo) {
                result.push((h * 16 + l) as char);
                i += 3;
                continue;
            }
        }
        result.push(bytes[i] as char);
        i += 1;
    }
    result
}

fn hex_val(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Draw an image scaled to cover the entire button area (cover-fit).
///
/// The image is scaled so it completely fills the `width` x `height` area,
/// cropping overflow. Returns `true` if the image was successfully loaded and drawn.
pub fn draw_image_cover(pixels: &mut [u8], width: u32, height: u32, image_path: &str) -> bool {
    let path = std::path::Path::new(image_path);
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();

    let rgba = if ext == "svg" {
        match load_svg(image_path, width, height) {
            Some(img) => img,
            None => return false,
        }
    } else {
        match load_raster(image_path) {
            Some(img) => img,
            None => return false,
        }
    };

    let img_w = rgba.width();
    let img_h = rgba.height();
    let raw = rgba.as_raw();

    let scale_x = width as f32 / img_w as f32;
    let scale_y = height as f32 / img_h as f32;
    let scale = scale_x.max(scale_y);

    let scaled_w = (img_w as f32 * scale).round() as u32;
    let scaled_h = (img_h as f32 * scale).round() as u32;

    let offset_x = ((scaled_w - width) / 2) as i32;
    let offset_y = ((scaled_h - height) / 2) as i32;

    for y in 0..height {
        for x in 0..width {
            let src_x = ((x as i32 + offset_x) as f32 / scale) as u32;
            let src_y = ((y as i32 + offset_y) as f32 / scale) as u32;
            if src_x >= img_w || src_y >= img_h {
                continue;
            }
            let src_idx = ((src_y * img_w + src_x) * 4) as usize;
            let dst_idx = ((y * width + x) * 4) as usize;
            let r = raw[src_idx];
            let g = raw[src_idx + 1];
            let b = raw[src_idx + 2];
            let a = raw[src_idx + 3];
            if a == 0 {
                continue;
            }
            if a == 255 {
                pixels[dst_idx] = r;
                pixels[dst_idx + 1] = g;
                pixels[dst_idx + 2] = b;
                pixels[dst_idx + 3] = a;
            } else {
                let alpha = a as f32 / 255.0;
                pixels[dst_idx] = (r as f32 * alpha + pixels[dst_idx] as f32 * (1.0 - alpha)) as u8;
                pixels[dst_idx + 1] = (g as f32 * alpha + pixels[dst_idx + 1] as f32 * (1.0 - alpha)) as u8;
                pixels[dst_idx + 2] = (b as f32 * alpha + pixels[dst_idx + 2] as f32 * (1.0 - alpha)) as u8;
                pixels[dst_idx + 3] = 255;
            }
        }
    }

    true
}

/// Load a raster image (PNG, JPEG) from disk.
pub fn load_raster(image_path: &str) -> Option<image::RgbaImage> {
    use image::ImageReader;

    let reader = ImageReader::open(image_path).ok()?;
    let reader = reader.with_guessed_format().ok()?;
    let img = reader.decode().ok()?;
    Some(img.to_rgba8())
}

/// Load and rasterize an SVG file at the given target size.
pub fn load_svg(image_path: &str, target_width: u32, target_height: u32) -> Option<image::RgbaImage> {
    let svg_data = std::fs::read(image_path).ok()?;
    let tree = usvg::Tree::from_data(&svg_data, &usvg::Options::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(target_width, target_height)?;
    let transform = resvg::tiny_skia::Transform::from_scale(target_width as f32 / tree.size().width(), target_height as f32 / tree.size().height());
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let data = pixmap.take();
    image::RgbaImage::from_raw(target_width, target_height, data)
}
