// Düşük seviye fare kancası: çentiğin pill ve dock bar alanına girip çıkışı izler.
// Alan dışında pencereler tıklamaları geçer (click-through), içinde tıklanabilir olur.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use tauri::{Emitter, Manager};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, SetWindowsHookExW, MSG, WH_MOUSE_LL, WM_MOUSEMOVE,
};

static NOTCH_RECT: Mutex<(i32, i32, i32, i32)> = Mutex::new((0, 0, 0, 0)); // x, y, w, h (fiziksel px)
static DOCK_RECT: Mutex<(i32, i32, i32, i32)> = Mutex::new((-1, -1, 0, 0));
static NOTCH_HOVER: AtomicBool = AtomicBool::new(false);
static DOCK_HOVER: AtomicBool = AtomicBool::new(false);
static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

/// Çentiğin aktif alanını günceller (fiziksel piksel)
pub fn set_hot_rect(x: i32, y: i32, w: i32, h: i32) {
    *NOTCH_RECT.lock().unwrap_or_else(|e| e.into_inner()) = (x, y, w, h);
}

/// Dock'un aktif alanını günceller (fiziksel piksel)
pub fn set_dock_rect(x: i32, y: i32, w: i32, h: i32) {
    *DOCK_RECT.lock().unwrap_or_else(|e| e.into_inner()) = (x, y, w, h);
}

/// Fare kancasını arka planda başlatır
pub fn start(app: tauri::AppHandle, notch: &tauri::WebviewWindow, dock: &tauri::WebviewWindow) {
    APP.set(app).ok();

    // Başlangıç rect'i: varsayılan pill 200x32 mantıksal px
    let sf = notch.scale_factor().unwrap_or(1.0);
    let pos = notch.outer_position().unwrap_or_default();
    let size = notch.outer_size().unwrap_or_default();
    let pw = (200.0 * sf).round() as i32;
    let ph = (32.0 * sf).round() as i32;
    let x = pos.x + ((size.width as i32 - pw) / 2);
    set_hot_rect(x, pos.y, pw, ph);

    // Dock başlangıç rect'i: alttaki bar kısmı
    let dsf = dock.scale_factor().unwrap_or(1.0);
    let dpos = dock.outer_position().unwrap_or_default();
    let dsize = dock.outer_size().unwrap_or_default();
    let bar_h = (70.0 * dsf).round() as i32;
    set_dock_rect(
        dpos.x,
        dpos.y + dsize.height as i32 - bar_h,
        dsize.width as i32,
        bar_h,
    );

    std::thread::spawn(move || unsafe {
        if SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0).is_err() {
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {}
    });
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && wparam.0 as u32 == WM_MOUSEMOVE {
        let info = &*(lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::MSLLHOOKSTRUCT);
        let pt = info.pt;
        let inside_notch = in_rect(pt.x, pt.y, &NOTCH_RECT);
        let inside_dock = in_rect(pt.x, pt.y, &DOCK_RECT);

        let was_n = NOTCH_HOVER.swap(inside_notch, Ordering::SeqCst);
        if inside_notch != was_n {
            if let Some(app) = APP.get() {
                if let Some(notch) = app.get_webview_window("notch") {
                    let _ = notch.set_ignore_cursor_events(inside_notch);
                }
                let _ = app.emit("notch-hover", inside_notch);
            }
        }

        let was_d = DOCK_HOVER.swap(inside_dock, Ordering::SeqCst);
        if inside_dock != was_d {
            if let Some(app) = APP.get() {
                if let Some(dock) = app.get_webview_window("dock") {
                    let _ = dock.set_ignore_cursor_events(inside_dock);
                    // Tıklanabilirlik açıldığı ANDAKI mousemove kaybolur; imlecin
                    // bar içi mantıksal x konumunu doğrudan gönder.
                    let p = dock.outer_position().unwrap_or_default();
                    let sf = dock.scale_factor().unwrap_or(1.0);
                    let rel = (pt.x - p.x) as f64 / sf;
                    let _ = app.emit("dock-cursor", if inside_dock { Some(rel) } else { None });
                }
            }
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

fn in_rect(x: i32, y: i32, rect: &Mutex<(i32, i32, i32, i32)>) -> bool {
    let (rx, ry, rw, rh) = *rect.lock().unwrap_or_else(|e| e.into_inner());
    rw > 0 && rh > 0 && x >= rx && x < rx + rw && y >= ry && y < ry + rh
}
