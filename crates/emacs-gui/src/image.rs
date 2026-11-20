//! Decoding image files for the GUI frontends.

use std::fs;
use std::io::Cursor;
use std::path::Path;

use anyhow::{bail, Context, Result};
use image::{DynamicImage, ImageFormat, ImageReader, Limits};

/// Largest encoded file we will read.
pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// Largest source image dimension accepted from the decoder.
pub const MAX_SOURCE_DIMENSION: u32 = 8192;
/// Largest number of source pixels accepted from the decoder.
pub const MAX_SOURCE_PIXELS: u64 = 64 * 1024 * 1024;
/// Largest dimension uploaded to the GPU.
pub const MAX_TEXTURE_DIMENSION: u32 = 4096;

/// An image decoded to the RGBA layout rat-wgpu expects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedImage {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

impl DecodedImage {
    /// Decode an image file, enforcing the shared size and memory limits.
    pub fn from_file(path: &Path) -> Result<Self> {
        let metadata = fs::metadata(path)
            .with_context(|| format!("reading image metadata from {}", path.display()))?;
        if !metadata.is_file() {
            bail!("not a regular file: {}", path.display());
        }
        if metadata.len() > MAX_FILE_BYTES {
            bail!(
                "{} is too large to preview ({} bytes; limit {})",
                path.display(),
                metadata.len(),
                MAX_FILE_BYTES
            );
        }
        let bytes =
            fs::read(path).with_context(|| format!("reading image file {}", path.display()))?;
        Self::from_bytes(&bytes).with_context(|| format!("decoding image file {}", path.display()))
    }

    /// Decode encoded image bytes, enforcing the shared limits.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.len() as u64 > MAX_FILE_BYTES {
            bail!("encoded image is too large ({} bytes)", bytes.len());
        }
        let mut reader = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .context("guessing the image format")?;
        let mut limits = Limits::default();
        limits.max_image_width = Some(MAX_SOURCE_DIMENSION);
        limits.max_image_height = Some(MAX_SOURCE_DIMENSION);
        limits.max_alloc = Some(MAX_SOURCE_PIXELS * 4);
        reader.limits(limits);
        let image = reader.decode().context("decoding the image")?;
        Self::from_dynamic(image)
    }

    fn from_dynamic(image: DynamicImage) -> Result<Self> {
        let (width, height) = (image.width(), image.height());
        if width == 0 || height == 0 {
            bail!("image has no pixels");
        }
        if u64::from(width) * u64::from(height) > MAX_SOURCE_PIXELS {
            bail!("image is too large ({}x{})", width, height);
        }
        let image = fit_texture(image);
        let rgba = image.to_rgba8();
        let (width, height) = rgba.dimensions();
        let expected = u64::from(width) * u64::from(height) * 4;
        if rgba.len() as u64 != expected {
            bail!("decoded image has an unexpected RGBA size");
        }
        Ok(Self {
            rgba: rgba.into_raw(),
            width,
            height,
        })
    }
}

/// Downscale only when the image exceeds the largest texture we upload.
fn fit_texture(image: DynamicImage) -> DynamicImage {
    let (width, height) = (image.width(), image.height());
    if width <= MAX_TEXTURE_DIMENSION && height <= MAX_TEXTURE_DIMENSION {
        return image;
    }
    let scale = (MAX_TEXTURE_DIMENSION as f64 / width as f64)
        .min(MAX_TEXTURE_DIMENSION as f64 / height as f64);
    let width = ((width as f64 * scale).round() as u32).max(1);
    let height = ((height as f64 * scale).round() as u32).max(1);
    image.thumbnail(width, height)
}

/// A best-effort format name for status text.
pub fn format_name(bytes: &[u8]) -> Option<&'static str> {
    ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()
        .and_then(|reader| reader.format())
        .map(format_label)
}

fn format_label(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Png => "PNG",
        ImageFormat::Jpeg => "JPEG",
        ImageFormat::Gif => "GIF",
        ImageFormat::WebP => "WebP",
        ImageFormat::Bmp => "BMP",
        ImageFormat::Ico => "ICO",
        ImageFormat::Tiff => "TIFF",
        ImageFormat::Tga => "TGA",
        _ => "image",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageEncoder, Rgba, RgbaImage};

    fn png_bytes(width: u32, height: u32) -> Vec<u8> {
        let image = RgbaImage::from_pixel(width, height, Rgba([255, 0, 0, 255]));
        let mut bytes = Vec::new();
        image::codecs::png::PngEncoder::new(&mut bytes)
            .write_image(
                image.as_raw(),
                width,
                height,
                image::ExtendedColorType::Rgba8,
            )
            .unwrap();
        bytes
    }

    #[test]
    fn decodes_png_to_rgba() {
        let decoded = DecodedImage::from_bytes(&png_bytes(2, 3)).unwrap();
        assert_eq!((decoded.width, decoded.height), (2, 3));
        assert_eq!(decoded.rgba.len(), 2 * 3 * 4);
        assert_eq!(&decoded.rgba[..4], &[255, 0, 0, 255]);
    }

    #[test]
    fn rejects_non_images() {
        assert!(DecodedImage::from_bytes(b"not an image").is_err());
    }

    #[test]
    fn names_known_formats() {
        assert_eq!(format_name(&png_bytes(1, 1)), Some("PNG"));
    }
}
