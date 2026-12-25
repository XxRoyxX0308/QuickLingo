//! Helpers for the tests.

use quicklingo::picture::Picture;

/// Saves a picture if QUICKLINGO_SHOTS is set to a folder.
pub fn save(name: &str, picture: &Picture) {
    let Some(folder) = std::env::var_os("QUICKLINGO_SHOTS") else {
        return;
    };
    // See-through dots have been multiplied already, so put them on a gray background.
    let dots = picture.dots.iter().flat_map(|&[b, g, r, a]| {
        let rest = (255 - a as u32) * 0x90 / 255;
        [r, g, b].map(|part| (part as u32 + rest).min(255) as u8)
    });
    let size = (picture.width as u32, picture.height as u32);
    let image = image::RgbImage::from_raw(size.0, size.1, dots.collect()).unwrap();
    let file = std::path::Path::new(&folder).join(format!("{name}.png"));
    image.save(file).unwrap();
}
