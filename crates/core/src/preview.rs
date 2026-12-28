use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
use std::io::Cursor;

fn decode_image(bytes: &[u8], limit: u32) -> luciveho_store::Result<Vec<u8>> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    limits.max_alloc = Some(100 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut photo = DynamicImage::from_decoder(decoder)?;
    photo.apply_orientation(orientation);
    if photo.width() > limit || photo.height() > limit {
        photo = photo.thumbnail(limit, limit);
    }
    let mut output = Cursor::new(Vec::new());
    photo.write_to(&mut output, image::ImageFormat::Jpeg)?;
    Ok(output.into_inner())
}

pub fn decode(bytes: &[u8], limit: u32) -> luciveho_store::Result<Vec<u8>> {
    #[cfg(windows)]
    if let Ok(pixels) = luciveho_platform_windows::decode(bytes, limit) {
        let rgba = image::RgbaImage::from_raw(pixels.width, pixels.height, pixels.rgba)
            .ok_or("Недопустимый размер декодированного изображения")?;
        let mut photo = DynamicImage::ImageRgba8(rgba);
        if let Some(orientation) = image::metadata::Orientation::from_exif(pixels.orientation) {
            photo.apply_orientation(orientation);
        }
        let mut output = Cursor::new(Vec::new());
        photo.write_to(&mut output, image::ImageFormat::Jpeg)?;
        return Ok(output.into_inner());
    }
    decode_image(bytes, limit)
}
