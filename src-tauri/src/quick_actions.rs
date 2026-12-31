use crate::{
    get_foreground_app_name, read_system_clipboard, show_main_window, AppState, CapturedClipboard,
};
use tauri::{AppHandle, Emitter, Manager};
use windows::{
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::{
        System::{
            Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
            WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED},
        },
        UI::{
            Accessibility::{
                CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTextPattern,
                UIA_TextPatternId,
            },
            WindowsAndMessaging::GetForegroundWindow,
        },
    },
};

struct Apartment;
impl Apartment {
    fn enter() -> Result<Self, String> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|e| e.to_string())?;
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

fn selection() -> Result<String, String> {
    let _apartment = Apartment::enter()?;
    let unavailable = "当前应用没有提供选中文字，可复制后从剪贴板操作";
    unsafe {
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                .map_err(|_| unavailable)?;
        let element = automation.GetFocusedElement().map_err(|_| unavailable)?;
        selected_text(&element)
    }
}

fn selected_text(element: &IUIAutomationElement) -> Result<String, String> {
    let unavailable = "当前应用没有提供选中文字，可复制后从剪贴板操作";
    unsafe {
        if element
            .CurrentIsPassword()
            .map_err(|_| unavailable)?
            .as_bool()
        {
            return Err("密码框不支持划词".into());
        }
        let pattern: IUIAutomationTextPattern = element
            .GetCurrentPatternAs(UIA_TextPatternId)
            .map_err(|_| unavailable)?;
        let ranges = pattern.GetSelection().map_err(|_| unavailable)?;
        let n = ranges.Length().map_err(|_| unavailable)?;
        if n > 64 {
            return Err("选区过多".into());
        }
        let mut parts = Vec::new();
        let mut size = 0;
        for index in 0..n {
            let text = ranges
                .GetElement(index)
                .and_then(|r| r.GetText(65537))
                .map_err(|_| unavailable)?;
            size += text.len();
            if size > 65536 {
                return Err("选中文字过长".into());
            }
            if !text.is_empty() {
                parts.push(text.to_string());
            }
        }
        if parts.is_empty() {
            return Err("没有选中文字".into());
        }
        Ok(parts.join("\n"))
    }
}

fn recognize(png: &[u8]) -> Result<String, String> {
    let _apartment = Apartment::enter()?;
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .map_err(|_| "Windows OCR 不可用，请检查系统语言包中的文字识别组件")?;
    let max = OcrEngine::MaxImageDimension().map_err(|e| e.to_string())?;
    let mut image = image::load_from_memory(png).map_err(|e| e.to_string())?;
    if image.width() > max || image.height() > max {
        image = image.resize(max, max, image::imageops::FilterType::Triangle);
    }
    let gray = image.into_luma8();
    let run = || -> windows::core::Result<String> {
        let writer = DataWriter::new()?;
        writer.WriteBytes(gray.as_raw())?;
        let bitmap = SoftwareBitmap::CreateCopyFromBuffer(
            &writer.DetachBuffer()?,
            BitmapPixelFormat::Gray8,
            gray.width() as i32,
            gray.height() as i32,
        )?;
        let lines = engine.RecognizeAsync(&bitmap)?.get()?.Lines()?;
        let mut text = Vec::new();
        for i in 0..lines.Size()? {
            text.push(lines.GetAt(i)?.Text()?.to_string());
        }
        Ok(text.join("\n"))
    };
    let result = run().map_err(|e| format!("文字识别失败 · {e}"))?;
    if result.trim().is_empty() {
        return Err("未识别到文字".into());
    }
    Ok(result)
}

fn decode_qr(bytes: &[u8]) -> Result<String, String> {
    let image = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let gray = if image.width().max(image.height()) > 4096 {
        image
            .resize(4096, 4096, image::imageops::FilterType::Triangle)
            .into_luma8()
    } else {
        image.into_luma8()
    };
    if gray.width().min(gray.height()) < 21 {
        return Err("图片过小，无法识别二维码".into());
    }
    let mut prepared = rqrr::PreparedImage::prepare(gray);
    let mut decoded = Vec::new();
    for grid in prepared.detect_grids() {
        if let Ok((_, value)) = grid.decode() {
            if !value.is_empty() && !decoded.contains(&value) {
                decoded.push(value);
            }
        }
    }
    if decoded.is_empty() {
        return Err("未识别到可读的二维码".into());
    }
    Ok(decoded.join("\n"))
}

pub(super) fn read_image(bytes: &[u8], qr: bool) -> Result<String, String> {
    if qr {
        decode_qr(bytes)
    } else {
        recognize(bytes)
    }
}

#[tauri::command]
pub(crate) async fn recognize_image(
    app: AppHandle,
    id: i64,
    qr: Option<bool>,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let item = state
            .db
            .lock()
            .map_err(|e| e.to_string())?
            .get_clipboard_item(id)
            .map_err(|e| e.to_string())?
            .filter(|i| i.kind == "image")
            .ok_or("图片记录已失效")?;
        let bytes = state
            .images_dir
            .preview(|| std::fs::read(item.content))
            .map_err(|e| e.to_string())?;
        read_image(&bytes, qr.unwrap_or(false))
    })
    .await
    .map_err(|e| e.to_string())?
}

const SCREEN_CAPTURE_PS: &str = r#"
param([string]$OutPath)
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
$bounds = [System.Windows.Forms.SystemInformation]::VirtualScreen
$bmp = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($bounds.Left, $bounds.Top, 0, 0, $bmp.Size)
$g.Dispose()

$form = New-Object System.Windows.Forms.Form
$form.FormBorderStyle = 'None'
$form.StartPosition = 'Manual'
$form.Bounds = $bounds
$form.TopMost = $true
$form.Cursor = [System.Windows.Forms.Cursors]::Cross
$form.KeyPreview = $true
$form.ShowInTaskbar = $false
$form.GetType().GetProperty('DoubleBuffered', [System.Reflection.BindingFlags]'Instance,NonPublic').SetValue($form, $true, $null)

$script:dragging = $false
$script:startPt = [System.Drawing.Point]::Empty
$script:currPt = [System.Drawing.Point]::Empty
$script:rect = [System.Drawing.Rectangle]::Empty
$script:captured = $false

$form.Add_KeyDown({
    if ($_.KeyCode -eq 'Escape') { $form.Close() }
})
$form.Add_MouseDown({
    if ($_.Button -eq 'Left') {
        $script:dragging = $true
        $script:startPt = $_.Location
        $script:currPt = $_.Location
        $form.Invalidate()
    } elseif ($_.Button -eq 'Right') {
        $form.Close()
    }
})
$form.Add_MouseMove({
    if ($script:dragging) {
        $script:currPt = $_.Location
        $x = [Math]::Min($script:startPt.X, $script:currPt.X)
        $y = [Math]::Min($script:startPt.Y, $script:currPt.Y)
        $w = [Math]::Abs($script:currPt.X - $script:startPt.X)
        $h = [Math]::Abs($script:currPt.Y - $script:startPt.Y)
        $script:rect = New-Object System.Drawing.Rectangle $x, $y, $w, $h
        $form.Invalidate()
    }
})
$form.Add_MouseUp({
    if ($script:dragging -and $_.Button -eq 'Left') {
        $script:dragging = $false
        if ($script:rect.Width -ge 8 -and $script:rect.Height -ge 8) {
            $script:captured = $true
        }
        $form.Close()
    }
})
$form.Add_Paint({
    $gr = $_.Graphics
    $gr.DrawImageUnscaled($bmp, 0, 0)
    $dim = New-Object System.Drawing.SolidBrush ([System.Drawing.Color]::FromArgb(115, 0, 0, 0))
    $gr.FillRectangle($dim, 0, 0, $bounds.Width, $bounds.Height)
    $dim.Dispose()
    if ($script:rect.Width -gt 0 -and $script:rect.Height -gt 0) {
        $gr.DrawImage($bmp, $script:rect, $script:rect, [System.Drawing.GraphicsUnit]::Pixel)
        $pen = New-Object System.Drawing.Pen ([System.Drawing.Color]::FromArgb(255, 245, 158, 11)), 2
        $gr.DrawRectangle($pen, $script:rect)
        $pen.Dispose()
    }
})

[void]$form.ShowDialog()
if ($script:captured) {
    $crop = $bmp.Clone($script:rect, $bmp.PixelFormat)
    $crop.Save($OutPath, [System.Drawing.Imaging.ImageFormat]::Png)
    $crop.Dispose()
    Write-Output "OK"
} else {
    Write-Output "CANCELLED"
}
$bmp.Dispose()
"#;

pub(crate) fn capture_screen_region_png() -> Result<Option<Vec<u8>>, String> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    let tmp_path = std::env::temp_dir().join(format!("flinx-cap-{}.png", uuid::Uuid::new_v4()));
    let out_arg = tmp_path.to_string_lossy().to_string();
    let output = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-STA",
            "-Command",
            SCREEN_CAPTURE_PS,
            "-OutPath",
            &out_arg,
        ])
        .creation_flags(0x08000000)
        .output()
        .map_err(|e| format!("启动截图选区失败: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    if !stdout.contains("OK") || !tmp_path.exists() {
        let _ = std::fs::remove_file(&tmp_path);
        return Ok(None);
    }
    let bytes = std::fs::read(&tmp_path).map_err(|e| format!("读取截图失败: {e}"))?;
    let _ = std::fs::remove_file(&tmp_path);
    Ok(Some(bytes))
}

#[tauri::command]
pub(crate) async fn capture_screen_quick_action(
    app: AppHandle,
    qr: Option<bool>,
) -> Result<(), String> {
    let is_qr = qr.unwrap_or(false);
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
    std::thread::sleep(std::time::Duration::from_millis(160));
    let app_clone = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        match capture_screen_region_png() {
            Ok(Some(png)) => {
                let res = read_image(&png, is_qr);
                show_main_window(&app_clone, None);
                match res {
                    Ok(text) => {
                        let action = if is_qr { "qr" } else { "ocr" };
                        let _ = app_clone.emit_to("main", "flinx://quick-action", (action, text));
                    }
                    Err(msg) => {
                        let _ = app_clone.emit("flinx://notice", msg);
                    }
                }
            }
            Ok(None) => {
                show_main_window(&app_clone, None);
            }
            Err(msg) => {
                show_main_window(&app_clone, None);
                let _ = app_clone.emit("flinx://notice", msg);
            }
        }
    })
    .await
    .map_err(|e| e.to_string())
}

pub(crate) fn hotkey(app: &AppHandle, action: &'static str) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    let app = app.clone();
    let original = unsafe { GetForegroundWindow() }.0 as usize;
    std::thread::spawn(move || {
        let mut used_region_capture = false;
        let result = if matches!(action, "ocr" | "qr") {
            match read_system_clipboard() {
                Ok(Some(CapturedClipboard::Image { png_bytes, .. })) => {
                    read_image(&png_bytes, action == "qr")
                }
                _ => {
                    used_region_capture = true;
                    match capture_screen_region_png() {
                        Ok(Some(png)) => read_image(&png, action == "qr"),
                        Ok(None) => {
                            BUSY.store(false, Ordering::Release);
                            return;
                        }
                        Err(e) => Err(e),
                    }
                }
            }
        } else {
            let ignored = get_foreground_app_name().is_some_and(|name| {
                app.state::<AppState>()
                    .settings
                    .lock()
                    .map(|s| s.ignored_apps.iter().any(|v| v.eq_ignore_ascii_case(&name)))
                    .unwrap_or(true)
            });
            if ignored {
                Err("当前应用已设置为忽略".into())
            } else {
                selection()
            }
        };
        BUSY.store(false, Ordering::Release);
        if !used_region_capture && unsafe { GetForegroundWindow() }.0 as usize != original {
            return;
        }
        show_main_window(&app, None);
        match result {
            Ok(text) => {
                let _ = app.emit_to("main", "flinx://quick-action", (action, text));
            }
            Err(message) => {
                let _ = app.emit("flinx://notice", message);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "requires Windows desktop and Windows PowerShell"]
    fn external_text_controls() {
        use super::*;
        use std::io::{BufRead, BufReader};
        use std::os::windows::process::CommandExt;
        use std::process::{Child, Command, Stdio};
        use windows::Win32::Foundation::HWND;
        struct Fixture(Child);
        impl Drop for Fixture {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        let mut fixture = Fixture(
            Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-STA",
                    "-Command",
                    include_str!("../tests/selection.ps1"),
                ])
                .stdout(Stdio::piped())
                .creation_flags(0x08000000)
                .spawn()
                .unwrap(),
        );
        let mut stdout = BufReader::new(fixture.0.stdout.take().unwrap());
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        let hwnd = HWND(line.trim().parse::<usize>().unwrap() as *mut _);
        let _apartment = Apartment::enter().unwrap();
        unsafe {
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
            let window = automation.ElementFromHandle(hwnd).unwrap();
            assert_eq!(window.CurrentProcessId().unwrap() as u32, fixture.0.id());
            let walker = automation.ControlViewWalker().unwrap();
            let first = walker.GetFirstChildElement(&window).unwrap();
            let empty = walker.GetNextSiblingElement(&first).unwrap();
            let password = walker.GetNextSiblingElement(&empty).unwrap();
            assert_eq!(selected_text(&first).unwrap(), "中文 Flinx");
            assert_eq!(selected_text(&empty).unwrap_err(), "没有选中文字");
            assert_eq!(selected_text(&password).unwrap_err(), "密码框不支持划词");
        }
    }

    #[test]
    fn legacy_shortcuts() {
        let shortcuts: crate::ShortcutConfig =
            serde_json::from_str(r#"{"launcher":"Alt+Q","clipboard":"Ctrl+Y"}"#).unwrap();
        assert_eq!(shortcuts.launcher, "Alt+Q");
        assert_eq!(shortcuts.selection, "Alt+Shift+A");
        assert_eq!(shortcuts.ocr, "Alt+Shift+O");
        assert_eq!(shortcuts.qr, "Alt+Shift+Q");
    }

    #[test]
    fn qr_text_and_empty_image() {
        let rows: Vec<_> = include_str!("../tests/qr.txt").lines().collect();
        let mut image = image::GrayImage::from_pixel(380, 180, image::Luma([255]));
        let encode = |img: &image::GrayImage| {
            let mut buf = std::io::Cursor::new(Vec::new());
            img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
            buf.into_inner()
        };
        assert!(super::decode_qr(&encode(&image)).is_err());
        for offset in [20, 210] {
            for (y, row) in rows.iter().enumerate() {
                for (x, b) in row.bytes().enumerate() {
                    if b == b'1' {
                        for i in 0..36 {
                            image.put_pixel(
                                offset + x as u32 * 6 + i % 6,
                                15 + y as u32 * 6 + i / 6,
                                image::Luma([0]),
                            );
                        }
                    }
                }
            }
        }
        assert_eq!(
            super::read_image(&encode(&image), true).unwrap(),
            "https://example.org/flinx"
        );
    }

    #[test]
    #[ignore = "requires installed Windows OCR language pack"]
    fn local_ocr() {
        use base64::Engine;
        // Arial 42pt, generated locally with System.Drawing.
        let input = base64::engine::general_purpose::STANDARD
            .decode(include_str!("../tests/ocr_digits.b64").trim())
            .unwrap();
        let text = super::recognize(&input).unwrap();
        assert!(text.replace(' ', "").contains("12345"), "{text}");
    }
}
