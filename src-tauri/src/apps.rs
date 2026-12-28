// Çalışan uygulama pencerelerini tespit etme, ikonlarını çekme ve dock'a gönderme

use std::collections::HashMap;
use std::sync::Mutex;
use base64::Engine as _;
use tauri::Emitter;
use serde::Serialize;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, GetMonitorInfoW,
    MonitorFromWindow, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HDC, HMONITOR,
    MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetIconInfo, GetWindowLongPtrW,
    GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    SetForegroundWindow, ShowWindowAsync, GWL_EXSTYLE, ICONINFO, SW_MINIMIZE, SW_RESTORE,
    WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

#[derive(Clone, Serialize)]
pub struct AppInfo {
    pub id: isize,
    pub name: String,
    pub path: String,
    pub icon: String,
    pub focused: bool,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

static ICON_CACHE: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);
static ENUM_OUT: Mutex<Vec<isize>> = Mutex::new(Vec::new());

const SKIP_CLASSES: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "XamlExplorerHostIslandWindow",
    "Windows.UI.Core.CoreWindow",
    "Shell_ChromeWindow",
    "Tooltips_class32",
    "SysShadow",
    "MSCTFIME UI",
    "TopLevelWindowForOverflowXamlIsland",
    "Windows.UI.Composition.DesktopWindowContentBridge",
];

/// Görünür, dock'a layık tüm uygulama pencereleri (z sırasına göre).
/// Sıra kararlı olmalı: HashMap rastgele sıraladığı için Vec + seen set
/// kullanıyoruz — yoksa dock ikonları her saniye yer değiştirir.
pub fn running_apps() -> Vec<AppInfo> {
    let hwnds = enum_top_level_windows();

    let my_pid = std::process::id();
    let my_exe = std::env::current_exe().ok().map(|p| p.to_string_lossy().to_lowercase());
    let mut apps: Vec<AppInfo> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let fg = unsafe { GetForegroundWindow() };
    let fg_id = fg.0 as isize;

    for hwnd in hwnds {
        let id = hwnd.0 as isize;
        if is_skipped(hwnd, my_pid) {
            continue;
        }
        let Some(path) = process_path(hwnd) else { continue };
        let pl = path.to_lowercase();
        if Some(&pl) == my_exe.as_ref() {
            continue;
        }
        if seen.contains(&pl) {
            // Aynı uygulamanın ikinci penceresi: odak durumunu yansıt
            if id == fg_id {
                if let Some(e) = apps.iter_mut().find(|a| a.path.to_lowercase() == pl) {
                    e.focused = true;
                }
            }
            continue;
        }
        let name = window_title(hwnd);
        if name.is_empty() {
            continue;
        }
        let icon = icon_for(&path);
        seen.insert(pl);
        apps.push(AppInfo {
            id,
            name: shorten_title(&name),
            path,
            icon,
            focused: id == fg_id,
        });
    }

    apps
}

fn enum_top_level_windows() -> Vec<HWND> {
    {
        let mut out = ENUM_OUT.lock().unwrap_or_else(|e| e.into_inner());
        out.clear();
    }
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(0));
    }
    let snapshot: Vec<isize> = ENUM_OUT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    snapshot
        .into_iter()
        .map(|v| HWND((v as usize) as *mut core::ffi::c_void))
        .collect()
}

unsafe extern "system" fn enum_proc(hwnd: HWND, _lparam: LPARAM) -> BOOL {
    if IsWindowVisible(hwnd).as_bool() {
        ENUM_OUT
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(hwnd.0 as isize);
    }
    BOOL(1)
}

fn is_skipped(hwnd: HWND, my_pid: u32) -> bool {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == my_pid {
            return true;
        }
        let style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let is_tool = (style & WS_EX_TOOLWINDOW.0 as isize) != 0;
        let is_app = (style & WS_EX_APPWINDOW.0 as isize) != 0;
        if is_tool && !is_app {
            return true;
        }
        // UWP askıya alınmış / gizli pencereler
        let mut cloaked = 0u32;
        let hr = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut core::ffi::c_void,
            std::mem::size_of::<u32>() as u32,
        );
        if hr.is_ok() && cloaked != 0 {
            return true;
        }
        let mut buf = [0u16; 256];
        let len = GetClassNameW(hwnd, &mut buf);
        let class = from_wide(&buf[..len.max(0) as usize]);
        if SKIP_CLASSES.iter().any(|s| *s == class.as_str()) {
            return true;
        }
        false
    }
}

fn window_title(hwnd: HWND) -> String {
    unsafe {
        let mut buf = [0u16; 512];
        let len = GetWindowTextW(hwnd, &mut buf);
        from_wide(&buf[..len.max(0) as usize])
    }
}

fn shorten_title(t: &str) -> String {
    let t = t.trim();
    if t.chars().count() > 40 {
        let mut s: String = t.chars().take(38).collect();
        s.push('…');
        s
    } else {
        t.to_string()
    }
}

fn process_path(hwnd: HWND) -> Option<String> {
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        let handle: windows::Win32::Foundation::HANDLE =
            OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_FORMAT(0),
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = windows::Win32::Foundation::CloseHandle(handle);
        if ok && len > 0 {
            Some(from_wide(&buf[..len as usize]))
        } else {
            None
        }
    }
}

/// EXE ikonunu PNG data URI'sine çevirir (önbellekli)
fn icon_for(path: &str) -> String {
    let mut cache = ICON_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let cache = cache.get_or_insert_with(HashMap::new);
    if let Some(hit) = cache.get(path) {
        return hit.clone();
    }
    let uri = extract_icon_png(path).unwrap_or_default();
    cache.insert(path.to_string(), uri.clone());
    uri
}

fn extract_icon_png(path: &str) -> Option<String> {
    unsafe {
        let wpath = wide(path);
        let mut sfi = SHFILEINFOW::default();
        let ok = SHGetFileInfoW(
            PCWSTR::from_raw(wpath.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut sfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if ok == 0 || sfi.hIcon.is_invalid() {
            return None;
        }
        let hicon = sfi.hIcon;
        let result = hicon_to_png(hicon);
        let _ = windows::Win32::UI::WindowsAndMessaging::DestroyIcon(hicon);
        result
    }
}

unsafe fn hicon_to_png(hicon: windows::Win32::UI::WindowsAndMessaging::HICON) -> Option<String> {
    let mut info = ICONINFO::default();
    if GetIconInfo(hicon, &mut info).is_err() {
        return None;
    }
    let mut bmp = BITMAP::default();
    if GetObjectW(
        info.hbmColor,
        std::mem::size_of::<BITMAP>() as i32,
        Some(&mut bmp as *mut _ as *mut core::ffi::c_void),
    ) == 0
    {
        let _ = DeleteObject(info.hbmColor);
        let _ = DeleteObject(info.hbmMask);
        return None;
    }
    let (w, h) = (bmp.bmWidth as i32, bmp.bmHeight as i32);
    if w <= 0 || h <= 0 {
        let _ = DeleteObject(info.hbmColor);
        let _ = DeleteObject(info.hbmMask);
        return None;
    }

    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // üstten alta
            biPlanes: 1,
            biBitCount: 32,
            biCompression: 0, // BI_RGB
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    let dc: HDC = CreateCompatibleDC(None);
    let copied = GetDIBits(
        dc,
        info.hbmColor,
        0,
        h as u32,
        Some(pixels.as_mut_ptr() as *mut core::ffi::c_void),
        &mut bmi,
        DIB_RGB_COLORS,
    );
    let _ = DeleteObject(info.hbmColor);
    let _ = DeleteObject(info.hbmMask);
    let _ = DeleteDC(dc);
    if copied == 0 {
        return None;
    }

    // BGRA -> RGBA; alfasız eski ikonlar için opak yap
    let mut any_alpha = false;
    for px in pixels.chunks_exact_mut(4) {
        px.swap(0, 2);
        if px[3] != 0 {
            any_alpha = true;
        }
    }
    if !any_alpha {
        for px in pixels.chunks_exact_mut(4) {
            px[3] = 255;
        }
    }

    let img = image::RgbaImage::from_raw(w as u32, h as u32, pixels)?;
    let mut png = std::io::Cursor::new(Vec::new());
    img.write_to(&mut png, image::ImageFormat::Png).ok()?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(png.get_ref());
    Some(format!("data:image/png;base64,{b64}"))
}

/// Dock'a tıklandığında pencereyi öne getir / simge durumuna al
#[tauri::command]
pub fn activate_app(id: isize) {
    unsafe {
        let hwnd = HWND((id as usize) as *mut core::ffi::c_void);
        let fg = GetForegroundWindow();
        if fg.0 as isize == id {
            let _ = ShowWindowAsync(hwnd, SW_MINIMIZE);
        } else {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindowAsync(hwnd, SW_RESTORE);
            }
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

#[tauri::command]
pub fn list_apps() -> Vec<AppInfo> {
    running_apps()
}

/// Dock listesi değişince ön yüze "apps" olayı gönderir
pub fn start_polling(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let mut last_sig = String::new();
        loop {
            let apps = running_apps();
            let sig: String = apps
                .iter()
                .map(|a| format!("{}|{}|{};", a.id, a.name, a.focused))
                .collect();
            if sig != last_sig {
                last_sig = sig;
                let _ = app.emit("apps", &apps);
            }
            std::thread::sleep(std::time::Duration::from_millis(900));
        }
    });
}

/// Ön plandaki pencere tüm monitörü kaplıyor mu (tam ekran oyun/film)?
pub fn foreground_is_fullscreen() -> bool {
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() {
            return false;
        }
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return false;
        }
        let hmon: HMONITOR = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if hmon.is_invalid() {
            return false;
        }
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            rect.left == mi.rcMonitor.left
                && rect.top == mi.rcMonitor.top
                && rect.right == mi.rcMonitor.right
                && rect.bottom == mi.rcMonitor.bottom
        } else {
            false
        }
    }
}

/// Ön plandaki pencere bizim dock/çentik penceremiz mi?
pub fn foreground_is_ours() -> bool {
    let title = unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_invalid() {
            return false;
        }
        let mut buf = [0u16; 64];
        let len = GetWindowTextW(hwnd, &mut buf);
        from_wide(&buf[..len.max(0) as usize])
    };
    title == "VS Windows Dock" || title == "VS Windows Notch"
}