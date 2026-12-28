// Windows görev çubuğunu gizleme / geri getirme
// Shell_TrayWnd (ana çubuk) ve Shell_SecondaryTrayWnd (ikincil monitörler)

use std::sync::atomic::{AtomicBool, Ordering};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, ShowWindow, SW_HIDE, SW_SHOW};

static HIDDEN: AtomicBool = AtomicBool::new(false);

/// Geniş null-bitirilmiş UTF-16 dizesi
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn find_window(class: &str) -> Option<HWND> {
    let w = wide(class);
    unsafe { FindWindowW(PCWSTR::from_raw(w.as_ptr()), PCWSTR::null()).ok() }
}

/// Tüm görev çubuklarını gizle (explorer bazen geri açtığı için döngüde çağrılır)
pub fn hide_all() {
    if !HIDDEN.load(Ordering::Relaxed) {
        return;
    }
    for class in ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"] {
        if let Some(hwnd) = find_window(class) {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }
}

/// Görev çubuklarını geri getir
pub fn restore_all() {
    HIDDEN.store(false, Ordering::Relaxed);
    for class in ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"] {
        if let Some(hwnd) = find_window(class) {
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
        }
    }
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
            std::thread::sleep(std::time::Duration::from_millis(1500));
        }
    });
}
