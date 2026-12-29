use crate::import::Stream;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits};
use luciveho_protocol::Resource;
use luciveho_source::SourceError;
use std::io::Cursor;

const MAX_ORIGINAL_BYTES: usize = 128 * 1024 * 1024;
const MAX_TILE_BYTES: usize = 8 * 1024 * 1024;
pub const ORIGINAL_VIEW_EDGE: u32 = 4096;
pub const SHARP_TILE_EDGE: u32 = 768;

pub fn read_original(
    source: &mut impl Stream,
    resource: &Resource,
) -> luciveho_store::Result<Vec<u8>> {
    let limit_error = SourceError::new(
        "originalTooLarge",
        "Фото больше 128 МБ. Скопируйте файл для просмотра.",
    );
    if resource
        .bytes
        .is_some_and(|size| size > MAX_ORIGINAL_BYTES as u64)
    {
        return Err(limit_error.into());
    }
    read_photo(source, resource, MAX_ORIGINAL_BYTES, limit_error)
}

pub fn read_tile(source: &mut impl Stream, resource: &Resource) -> luciveho_store::Result<Vec<u8>> {
    if !resource
        .bytes
        .is_some_and(|size| size <= MAX_TILE_BYTES as u64)
    {
        return Ok(Vec::new());
    }
    read_photo(
        source,
        resource,
        MAX_TILE_BYTES,
        SourceError::new("previewLimit", "Превышен лимит чтения фото"),
    )
}

fn read_photo(
    source: &mut impl Stream,
    resource: &Resource,
    limit: usize,
    limit_error: SourceError,
) -> luciveho_store::Result<Vec<u8>> {
    source.begin(&resource.id)?;
    let mut bytes = Vec::new();
    let mut block = Vec::new();
    let result = loop {
        match source.next(&mut block) {
            Ok(false) if !bytes.is_empty() => return Ok(bytes),
            Ok(true) if !block.is_empty() && block.len() <= limit - bytes.len() => {
                bytes.extend_from_slice(&block)
            }
            Ok(true) if block.is_empty() => break Err("Пустой блок оригинала фото".into()),
            Ok(true) => break Err(limit_error.into()),
            Ok(false) => break Err("Оригинал фото пуст".into()),
            Err(error) => break Err(error),
        }
    };
    source.cancel();
    result
}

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
