use sha2::{Digest, Sha256};
use std::{fs::File, io::Read, path::Path};

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Action {
    Text,
    Sha256,
    #[cfg(windows)]
    Ocr,
    #[cfg(windows)]
    Qr,
}

fn read_limited(reader: impl Read, max: u64) -> Result<Vec<u8>, String> {
    let mut data = Vec::new();
    reader
        .take(max + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() as u64 > max {
        return Err(format!("文件超过 {} KiB 的处理上限", max / 1024));
    }
    Ok(data)
}

fn process(file: impl Read, action: Action) -> Result<String, String> {
    match action {
        Action::Sha256 => {
            let mut hash = Sha256::new();
            let mut file = file;
            let mut buffer = [0; 65536];
            loop {
                let n = file.read(&mut buffer).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                hash.update(&buffer[..n]);
            }
            Ok(format!("{:x}", hash.finalize()))
        }
        Action::Text => {
            let data = read_limited(file, 512 * 1024)?;
            let text = String::from_utf8(data).map_err(|_| "仅支持 UTF-8 文本")?;
            if text.contains('\0') {
                return Err("文件含二进制内容".into());
            }
            let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
            if text.is_empty() {
                return Err("文件内容为空".into());
            }
            Ok(text.to_string())
        }
        #[cfg(windows)]
        Action::Ocr | Action::Qr => {
            let bytes = read_limited(file, 15 * 1024 * 1024)?;
            let (width, height) = image::ImageReader::new(std::io::Cursor::new(&bytes))
                .with_guessed_format()
                .map_err(|e| e.to_string())?
                .into_dimensions()
                .map_err(|e| e.to_string())?;
            if width as u64 * height as u64 > 32_000_000 {
                return Err("图片超过 3200 万像素".into());
            }
            crate::quick_actions::read_image(&bytes, matches!(action, Action::Qr))
        }
    }
}

#[tauri::command]
pub(crate) async fn file_action(path: String, action: Action) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = Path::new(&path);
        if !path.is_absolute() || !path.is_file() {
            return Err("请选择有效的本地文件".into());
        }
        process(File::open(path).map_err(|e| e.to_string())?, action)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn complete_text_only() {
        let text = "\u{feff}第一行\r\nsecond\r\n";
        assert_eq!(
            process(text.as_bytes(), Action::Text).unwrap(),
            "第一行\r\nsecond\r\n"
        );
        assert!(process(&b"a\0b"[..], Action::Text).is_err());
        assert!(process(&[0xff][..], Action::Text).is_err());
        assert!(process(std::io::repeat(b'a'), Action::Text).is_err());
        assert!(read_limited(std::io::empty(), 0).unwrap().is_empty());
    }
    #[test]
    fn streaming_digest() {
        let data = vec![0x42; 131073];
        assert_eq!(
            process(data.as_slice(), Action::Sha256).unwrap(),
            flinx_clipboard::sha256_hex(&data)
        );
    }
    #[cfg(windows)]
    #[test]
    fn invalid_image() {
        assert!(process(&b"invalid"[..], Action::Qr).is_err());
    }
}
