// Windows görev çubuğunu gizleme / geri getirme
//
// Win11'in yeni sürümlerinde (22H2+) çubuğun XAML kısmı
// "XamlExplorerHostIslandWindow" penceresinde barınır; eski "Shell_TrayWnd"
// ile birlikte ikisini de gizleriz, aksi halde ince bir şerit görünür kalır.
//
// Not: Auto-hide ile karıştırmıyoruz — o Windows'un çubuğu geri kaydırmasına
// neden olup flaş yapar. Süreç her koşulda ölürse nöbetçi süreç (watchdog,
// main.rs'te başlatılır) çubuğu geri getirir.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetWindowRect, SetWindowPos, ShowWindow, SW_HIDE, SW_RESTORE, SW_SHOW,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
};

static HIDDEN: AtomicBool = AtomicBool::new(false);
// Özgün konumlar (geri getirmek için)
static ORIG_RECTS: Mutex<Option<HashMap<String, RECT>>> = Mutex::new(None);

const TASKBAR_CLASSES: &[&str] = &[
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "XamlExplorerHostIslandWindow",
];

/// Geniş null-bitirilmiş UTF-16 dizesi
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn find_window(class: &str) -> Option<HWND> {
    let w = wide(class);
    unsafe { FindWindowW(PCWSTR::from_raw(w.as_ptr()), PCWSTR::null()).ok() }
}

/// Tüm görev çubuklarını göster (auto-hide ayarına dokunmadan)
pub fn show_taskbars() {
    let rects = ORIG_RECTS.lock().unwrap_or_else(|e| e.into_inner()).take();
    for class in TASKBAR_CLASSES {
        if let Some(hwnd) = find_window(class) {
            unsafe {
                // Özgün konumuna geri taşı
                if let Some(rects) = &rects {
                    if let Some(r) = rects.get(*class) {
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            r.left,
                            r.top,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                }
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
        }
    }
}

/// Tüm görev çubuklarını gizle: pencereyi gizler VE ekranın dışına taşır.
/// (Bu Windows yapısı pencereyi sürekli yeniden gösterdiği için gizleme
/// tek başına yetmez; ekran dışındayken explorer geri taşımaz.)
pub fn hide_all() {
    if !HIDDEN.load(Ordering::Relaxed) {
        return;
    }
    {
        let mut orig = ORIG_RECTS.lock().unwrap_or_else(|e| e.into_inner());
        if orig.is_none() {
            let mut map = HashMap::new();
            for class in TASKBAR_CLASSES {
                if let Some(hwnd) = find_window(class) {
                    unsafe {
                        let mut r = RECT::default();
                        if GetWindowRect(hwnd, &mut r).is_ok() {
                            map.insert(class.to_string(), r);
                        }
                    }
                }
            }
            *orig = Some(map);
        }
    }
    let rects = ORIG_RECTS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    for class in TASKBAR_CLASSES {
        if let Some(hwnd) = find_window(class) {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
                if let Some(r) = rects.as_ref().and_then(|m| m.get(*class).copied()) {
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        r.left,
                        r.bottom + 80,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
            }
        }
    }
}

/// Görev çubuklarını geri getir
pub fn restore_all() {
    HIDDEN.store(false, Ordering::Relaxed);
    show_taskbars();
}

#[tauri::command]
pub fn set_taskbar_hidden(hidden: bool) {
    HIDDEN.store(hidden, Ordering::Relaxed);
    if hidden {
        hide_all();
    } else {
        restore_all();
    }
}

/// Explorer'ın çubuğu geri açmasını yakalamak için arka plan döngüsü
pub fn start_monitor() {
    std::thread::spawn(|| {
        loop {
            hide_all();
            std::thread::sleep(std::time::Duration::from_millis(600));
        }
    });
}
