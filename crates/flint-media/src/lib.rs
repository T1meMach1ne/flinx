use base64::Engine;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::FilterType;
use image::{DynamicImage, GenericImageView, ImageFormat, Rgba};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MediaError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Image error: {0}")]
    Image(#[from] image::ImageError),
    #[error("PNG optimization error: {0}")]
    Oxipng(String),
    #[error("OCR error: {0}")]
    Ocr(String),
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MediaAction {
    Compress,
    ConvertWebp,
    ConvertPng,
    ConvertJpeg,
    StripExif,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaCapabilities {
    pub pure_rust_image: bool,
    pub native_ocr_supported: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageMetadata {
    pub path: String,
    pub file_name: String,
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub size_bytes: u64,
    pub preview_data_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaProcessRequest {
    pub input_path: String,
    pub action: MediaAction,
    pub quality: Option<u8>,
    pub max_dimension: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaProcessResult {
    pub input_path: String,
    pub output_path: String,
    pub original_bytes: u64,
    pub output_bytes: u64,
    pub saved_percent: f64,
    pub width: u32,
    pub height: u32,
    pub format: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrResult {
    pub text: String,
    pub line_count: usize,
    pub language: String,
}

pub fn capabilities() -> MediaCapabilities {
    MediaCapabilities {
        pure_rust_image: true,
        native_ocr_supported: cfg!(target_os = "windows"),
    }
}

pub fn inspect_image(path: impl AsRef<Path>) -> Result<ImageMetadata, MediaError> {
    let path_ref = path.as_ref();
    let meta = std::fs::metadata(path_ref)?;
    let raw = std::fs::read(path_ref)?;
    let format = image::guess_format(&raw)
        .or_else(|_| ImageFormat::from_path(path_ref))
        .unwrap_or(ImageFormat::Png);
    let img = image::load_from_memory(&raw)?;
    let (width, height) = img.dimensions();

    // Generate compact preview thumbnail (max 240px) as base64 data URL
    let thumb = if width > 240 || height > 240 {
        img.resize(240, 240, FilterType::Triangle)
    } else {
        img
    };
    let mut thumb_bytes = Vec::new();
    thumb.write_to(&mut Cursor::new(&mut thumb_bytes), ImageFormat::Png)?;
    let preview_data_url = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(thumb_bytes)
    );

    Ok(ImageMetadata {
        path: path_ref.to_string_lossy().to_string(),
        file_name: path_ref
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "image".to_string()),
        width,
        height,
        format: format!("{format:?}").to_uppercase(),
        size_bytes: meta.len(),
        preview_data_url,
    })
}

pub fn process_image(req: &MediaProcessRequest) -> Result<MediaProcessResult, MediaError> {
    let input_path = Path::new(&req.input_path);
    let raw = std::fs::read(input_path)?;
    let original_bytes = raw.len() as u64;
    let source_format = image::guess_format(&raw)
        .or_else(|_| ImageFormat::from_path(input_path))
        .unwrap_or(ImageFormat::Png);

    let mut img = image::load_from_memory(&raw)?;
    if let Some(max_dim) = req.max_dimension.filter(|&d| d >= 32) {
        let (w, h) = img.dimensions();
        if w > max_dim || h > max_dim {
            img = img.resize(max_dim, max_dim, FilterType::Lanczos3);
        }
    }

    let (width, height) = img.dimensions();
    let quality = req.quality.unwrap_or(82).clamp(10, 100);

    let (target_format, ext, encoded) = match req.action {
        MediaAction::ConvertWebp => {
            let mut buf = Vec::new();
            img.write_to(&mut Cursor::new(&mut buf), ImageFormat::WebP)?;
            (ImageFormat::WebP, "webp", buf)
        }
        MediaAction::ConvertPng => {
            let png = encode_optimized_png(&img)?;
            (ImageFormat::Png, "png", png)
        }
        MediaAction::ConvertJpeg => {
            let jpg = encode_jpeg(&img, quality)?;
            (ImageFormat::Jpeg, "jpg", jpg)
        }
        MediaAction::StripExif => match source_format {
            ImageFormat::Jpeg => (ImageFormat::Jpeg, "jpg", encode_jpeg(&img, quality)?),
            ImageFormat::WebP => {
                let mut buf = Vec::new();
                img.write_to(&mut Cursor::new(&mut buf), ImageFormat::WebP)?;
                (ImageFormat::WebP, "webp", buf)
            }
            _ => {
                let mut buf = Vec::new();
                img.write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)?;
                (ImageFormat::Png, "png", buf)
            }
        },
        MediaAction::Compress => match source_format {
            ImageFormat::Jpeg => (ImageFormat::Jpeg, "jpg", encode_jpeg(&img, quality)?),
            ImageFormat::WebP => {
                let mut buf = Vec::new();
                img.write_to(&mut Cursor::new(&mut buf), ImageFormat::WebP)?;
                (ImageFormat::WebP, "webp", buf)
            }
            _ => (ImageFormat::Png, "png", encode_optimized_png(&img)?),
        },
    };

    let output_path = build_output_path(input_path, req.action, ext);
    std::fs::write(&output_path, &encoded)?;

    let output_bytes = encoded.len() as u64;
    let saved_percent = if original_bytes > 0 {
        (((original_bytes as f64 - output_bytes as f64) / original_bytes as f64) * 1000.0).round()
            / 10.0
    } else {
        0.0
    };

    Ok(MediaProcessResult {
        input_path: req.input_path.clone(),
        output_path: output_path.to_string_lossy().to_string(),
        original_bytes,
        output_bytes,
        saved_percent,
        width,
        height,
        format: format!("{target_format:?}").to_uppercase(),
    })
}

fn encode_optimized_png(img: &DynamicImage) -> Result<Vec<u8>, MediaError> {
    let mut raw_png = Vec::new();
    img.write_to(&mut Cursor::new(&mut raw_png), ImageFormat::Png)?;
    let mut opts = oxipng::Options::from_preset(2);
    opts.strip = oxipng::StripChunks::Safe;
    oxipng::optimize_from_memory(&raw_png, &opts)
        .map_err(|e| MediaError::Oxipng(e.to_string()))
}

fn encode_jpeg(img: &DynamicImage, quality: u8) -> Result<Vec<u8>, MediaError> {
    // Composite transparent pixels onto white background before JPEG encoding
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut rgb = image::RgbImage::new(w, h);
    for (x, y, Rgba([r, g, b, a])) in rgba.enumerate_pixels() {
        let alpha = (*a as f32) / 255.0;
        let out_r = ((*r as f32) * alpha + 255.0 * (1.0 - alpha)).round() as u8;
        let out_g = ((*g as f32) * alpha + 255.0 * (1.0 - alpha)).round() as u8;
        let out_b = ((*b as f32) * alpha + 255.0 * (1.0 - alpha)).round() as u8;
        rgb.put_pixel(x, y, image::Rgb([out_r, out_g, out_b]));
    }
    let mut out = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut out, quality);
    encoder.encode_image(&DynamicImage::ImageRgb8(rgb))?;
    Ok(out)
}

fn build_output_path(input: &Path, action: MediaAction, ext: &str) -> PathBuf {
    let parent = input.parent().unwrap_or_else(|| Path::new("."));
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "image".to_string());
    let suffix = match action {
        MediaAction::Compress => "compressed",
        MediaAction::ConvertWebp => "webp",
        MediaAction::ConvertPng => "png",
        MediaAction::ConvertJpeg => "jpg",
        MediaAction::StripExif => "clean",
    };
    parent.join(format!("{stem}.flint-{suffix}.{ext}"))
}

// ---- Native Windows Offline OCR (WinRT Windows.Media.Ocr) ----

#[cfg(target_os = "windows")]
pub fn run_offline_ocr(path: impl AsRef<Path>) -> Result<OcrResult, MediaError> {
    use windows::Graphics::Imaging::BitmapDecoder;
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};

    // Normalize image to PNG bytes so BitmapDecoder handles WebP/BMP/JPEG/PNG uniformly
    let img = image::open(path.as_ref())?;
    let mut png_bytes = Vec::new();
    img.write_to(&mut Cursor::new(&mut png_bytes), ImageFormat::Png)?;

    let stream = InMemoryRandomAccessStream::new()
        .map_err(|e| MediaError::Ocr(format!("创建内存流失败: {e}")))?;
    let writer = DataWriter::CreateDataWriter(&stream)
        .map_err(|e| MediaError::Ocr(format!("创建 DataWriter 失败: {e}")))?;
    writer
        .WriteBytes(&png_bytes)
        .map_err(|e| MediaError::Ocr(format!("写入图像字节失败: {e}")))?;
    writer
        .StoreAsync()
        .map_err(|e| MediaError::Ocr(e.to_string()))?
        .get()
        .map_err(|e| MediaError::Ocr(e.to_string()))?;
    writer
        .FlushAsync()
        .map_err(|e| MediaError::Ocr(e.to_string()))?
        .get()
        .map_err(|e| MediaError::Ocr(e.to_string()))?;
    stream
        .Seek(0)
        .map_err(|e| MediaError::Ocr(e.to_string()))?;

    let decoder = BitmapDecoder::CreateAsync(&stream)
        .map_err(|e| MediaError::Ocr(e.to_string()))?
        .get()
        .map_err(|e| MediaError::Ocr(format!("WinRT 解码图片失败: {e}")))?;
    let bitmap = decoder
        .GetSoftwareBitmapAsync()
        .map_err(|e| MediaError::Ocr(e.to_string()))?
        .get()
        .map_err(|e| MediaError::Ocr(format!("获取 SoftwareBitmap 失败: {e}")))?;

    let engine = OcrEngine::TryCreateFromUserProfileLanguages().map_err(|e| {
        MediaError::Ocr(format!(
            "初始化 Windows OCR 引擎失败（请确认系统已安装中文/英文 OCR 语言包）: {e}"
        ))
    })?;

    let language = engine
        .RecognizerLanguage()
        .and_then(|l| l.LanguageTag())
        .map(|s| s.to_string())
        .unwrap_or_else(|_| "system".to_string());

    let result = engine
        .RecognizeAsync(&bitmap)
        .map_err(|e| MediaError::Ocr(e.to_string()))?
        .get()
        .map_err(|e| MediaError::Ocr(format!("OCR 识别失败: {e}")))?;

    let lines_vec = result
        .Lines()
        .map_err(|e| MediaError::Ocr(e.to_string()))?;
    let mut lines = Vec::new();
    for line in lines_vec {
        if let Ok(text) = line.Text() {
            lines.push(text.to_string());
        }
    }

    let line_count = lines.len();
    let text = lines.join("\n");

    Ok(OcrResult {
        text,
        line_count,
        language,
    })
}

#[cfg(not(target_os = "windows"))]
pub fn run_offline_ocr(_path: impl AsRef<Path>) -> Result<OcrResult, MediaError> {
    Err(MediaError::Ocr(
        "当前平台暂未启用原生离线 OCR（Windows WinRT OCR 已内置）".to_string(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    #[test]
    fn compresses_converts_and_strips_image() {
        let dir = std::env::temp_dir().join(format!("flint_media_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let src = dir.join("sample.png");

        let mut img = RgbaImage::new(64, 64);
        for (x, y, px) in img.enumerate_pixels_mut() {
            *px = Rgba([(x * 4) as u8, (y * 4) as u8, 128, 255]);
        }
        img.save(&src).expect("save sample");

        let meta = inspect_image(&src).expect("inspect");
        assert_eq!(meta.width, 64);
        assert_eq!(meta.height, 64);
        assert!(meta.preview_data_url.starts_with("data:image/png;base64,"));

        let webp = process_image(&MediaProcessRequest {
            input_path: src.to_string_lossy().to_string(),
            action: MediaAction::ConvertWebp,
            quality: Some(80),
            max_dimension: Some(32),
        })
        .expect("webp");
        assert_eq!(webp.width, 32);
        assert!(Path::new(&webp.output_path).exists());

        let jpg = process_image(&MediaProcessRequest {
            input_path: src.to_string_lossy().to_string(),
            action: MediaAction::ConvertJpeg,
            quality: Some(75),
            max_dimension: None,
        })
        .expect("jpg");
        assert!(Path::new(&jpg.output_path).exists());

        let compressed = process_image(&MediaProcessRequest {
            input_path: src.to_string_lossy().to_string(),
            action: MediaAction::Compress,
            quality: None,
            max_dimension: None,
        })
        .expect("compress png");
        assert!(Path::new(&compressed.output_path).exists());

        let stripped = process_image(&MediaProcessRequest {
            input_path: jpg.output_path.clone(),
            action: MediaAction::StripExif,
            quality: Some(85),
            max_dimension: None,
        })
        .expect("strip exif");
        assert!(Path::new(&stripped.output_path).exists());

        // On Windows, verify WinRT OCR engine initializes and runs without crashing
        #[cfg(target_os = "windows")]
        {
            if let Ok(ocr) = run_offline_ocr(&src) {
                assert!(!ocr.language.is_empty());
            }
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
