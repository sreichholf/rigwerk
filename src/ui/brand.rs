//! The RigWerk icon from `assets`, for the About window and the window
//! icon.

use eframe::egui;
use egui::{ColorImage, TextureHandle, TextureOptions};

const FULL: &[u8] = include_bytes!("../../assets/rigwerk.ico");

const NAME: &str = "rigwerk-mark";

pub(crate) fn texture(ctx: &egui::Context) -> TextureHandle {
    let id = egui::Id::unique(("rigwerk-icon", NAME));
    if let Some(texture) = ctx.data(|data| data.get_temp::<TextureHandle>(id)) {
        return texture;
    }
    let texture = ctx.load_texture(NAME, color_image(), TextureOptions::LINEAR);
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    texture
}

pub(crate) fn window_icon() -> egui::IconData {
    let rgba = decode(FULL);
    egui::IconData {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    }
}

fn color_image() -> ColorImage {
    let rgba = decode(FULL);
    ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    )
}

/// An `.ico` load returns the largest frame.
fn decode(bytes: &[u8]) -> image::RgbaImage {
    image::load_from_memory_with_format(bytes, image::ImageFormat::Ico)
        .expect("the embedded RigWerk icon decodes")
        .to_rgba8()
}

#[cfg(test)]
mod tests;
