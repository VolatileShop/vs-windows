// VS Windows — macOS tarzı dock ve çentik
// Tauri 2 çekirdeği: pencere yönetimi, tepsi simgesi ve arka plan iş parçacıkları

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod apps;
mod hook;
mod media;
mod taskbar;

use std::sync::OnceLock;
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    Emitter, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindowBuilder,
};

pub static APP_HANDLE: OnceLock<tauri::AppHandle> = OnceLock::new();

fn main() {
    // --- Kurtarma modları (uygulamanın kendisi açılmadan çalışır) ---
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--restore-taskbar") {
        taskbar::show_taskbars();
        return;
    }
    // Nöbetçi mod: --watchdog <pid> — ana süreç ne şekilde ölürse ölsün
    // görev çubuğunu geri getirir ve çıkar.
    if let Some(pid_arg) = args.iter().position(|a| a == "--watchdog") {
        if let Some(Ok(pid)) = args.get(pid_arg + 1).map(|s| s.parse::<u32>()) {
            watchdog(pid);
            return;
        }
    }

    // Nöbetçiyi başlat (kendi pid'imizle)
    spawn_watchdog();

    tauri::Builder::default()
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            apps::list_apps,
            apps::activate_app,
            media::media_action,
            taskbar::set_taskbar_hidden,
            center_dock,
            update_dock_hot,
            set_notch_hot,
            quit_app,
        ])
        .setup(|app| {
            let app = app.handle().clone();
            APP_HANDLE.set(app.clone()).ok();

            let (mw, mh, _sf) = primary_screen(&app);

            // --- Dock penceresi (alt ortada; bar altta, üstte tooltip boşluğu) ---
            let dock_w = 520.0_f64;
            let dock_h = 124.0_f64; // bar 64 + üstte tooltip bandı
            let dock = WebviewWindowBuilder::new(
                &app,
                "dock",
                WebviewUrl::App("index.html".into()),
            )
            .title("VS Windows Dock")
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .shadow(false)
            .focused(false)
            .inner_size(dock_w, dock_h)
            .position((mw - dock_w) / 2.0, mh - dock_h - 6.0)
            .build()?;

            // --- Çentik penceresi (üst ortada) ---
            let notch_w = 520.0_f64;
            let notch_h = 240.0_f64;
            let notch = WebviewWindowBuilder::new(
                &app,
                "notch",
                WebviewUrl::App("notch.html".into()),
            )
            .title("VS Windows Notch")
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .shadow(false)
            .focused(false)
            .inner_size(notch_w, notch_h)
            .position((mw - notch_w) / 2.0, 0.0)
            .build()?;

            // Pencereler başlangıçta tıklamaları geçer; fare kancası (hook.rs)
            // pill/bar alanına girişte tıklanabilirliği açar.
            let _ = notch.set_ignore_cursor_events(true);
            let _ = dock.set_ignore_cursor_events(true);

            // Fare kancası: pill/bar alanına girip çıkmayı izler
            hook::start(app.clone(), &notch, &dock);

            // Görev çubuğunu gizle ve öyle tut
            taskbar::set_taskbar_hidden(true);
            taskbar::start_monitor();

            // Çalışan uygulamalar + müzik + tam ekran takibi
            apps::start_polling(app.clone());
            media::start(app.clone());
            spawn_fullscreen_watcher(app.clone());

            // --- Tepsi simgesi ---
            let quit = MenuItem::with_id(&app, "quit", "VS Windows'tan Çık", true, None::<&str>)?;
            let menu = Menu::with_items(&app, &[&quit])?;
            let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))?;
            let _tray = TrayIconBuilder::with_id("vs-windows")
                .icon(icon)
                .tooltip("VS Windows")
                .menu(&menu)
                .build(&app)?;

            let _ = dock;
            Ok(())
        })
        .on_menu_event(|app, event| {
            if event.id() == "quit" {
                taskbar::restore_all();
                app.exit(0);
            }
        })
        .on_window_event(|window, event| {
            // Kullanıcı pencereyi kapatırsa uygulama kapanmasın, sadece gizlensin
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .build(tauri::generate_context!())
        .expect("VS Windows başlatılamadı")
        .run(|_app, event| {
            if matches!(event, tauri::RunEvent::ExitRequested { .. }) {
                taskbar::restore_all();
            }
        });
}

/// Ana süreci izleyen nöbetçi: süreç ölünce görev çubuğunu geri getirir.
fn watchdog(parent_pid: u32) {
    use windows::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, INFINITE, PROCESS_ACCESS_RIGHTS, PROCESS_SYNCHRONIZE,
    };
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_ACCESS_RIGHTS(PROCESS_SYNCHRONIZE.0), false, parent_pid) {
            let _ = WaitForSingleObject(h, INFINITE);
        }
    }
    taskbar::show_taskbars();
    std::process::exit(0);
}

/// Nöbetçi süreci kendi kopyamızdan ayrık olarak başlatır
fn spawn_watchdog() {
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(_) => return,
    };
    let pid = std::process::id();
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = std::process::Command::new(exe)
        .arg("--watchdog")
        .arg(pid.to_string())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

/// Çentikten/kısayoldan çıkış: görev çubuğunu geri getir ve kapan
#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    taskbar::restore_all();
    app.exit(0);
}

/// Birincil monitörün mantıksal boyutları ve ölçek çarpanı
fn primary_screen(app: &tauri::AppHandle) -> (f64, f64, f64) {
    if let Some(m) = app.primary_monitor().ok().flatten() {
        let s = m.size();
        let sf = m.scale_factor();
        (s.width as f64 / sf, s.height as f64 / sf, sf)
    } else {
        (1920.0, 1080.0, 1.0)
    }
}

/// Dock içeriğe göre kurulur ve ortalanır (JS'ten çağrılır).
/// Pencere: bar + iki yanda büyüme boşluğu (MARGIN). Sadece bar alanı tıklanabilir.
#[tauri::command]
fn center_dock(app: tauri::AppHandle, width: f64, height: f64, bar_x: f64, bar_w: f64) {
    let Some(win) = app.get_webview_window("dock") else { return };
    let (mw, mh, _sf) = primary_screen(&app);
    let _ = win.set_size(LogicalSize::new(width, height));
    let _ = win.set_position(LogicalPosition::new((mw - width) / 2.0, mh - height - 6.0));
    set_dock_bar_rect(&app, bar_x, bar_w);
}

/// Büyüme sırasında barın genişleyen sınırını günceller (JS'ten çağrılır).
/// Bar pencerede yatay ortalanmıştır.
#[tauri::command]
fn update_dock_hot(app: tauri::AppHandle, bar_w: f64) {
    let Some(win) = app.get_webview_window("dock") else { return };
    let size = win.outer_size().unwrap_or_default();
    let sf = win.scale_factor().unwrap_or(1.0);
    let pos = win.outer_position().unwrap_or_default();
    let bw = (bar_w * sf).round() as i32;
    let bar_h = (70.0 * sf).round() as i32;
    let x = pos.x + (size.width as i32 - bw) / 2;
    hook::set_dock_rect(x, pos.y + size.height as i32 - bar_h, bw, bar_h);
}

/// Dock bar alanının tıklanabilir rect'ini fiziksel pikselde hesaplar
fn set_dock_bar_rect(app: &tauri::AppHandle, bar_x: f64, bar_w: f64) {
    let Some(win) = app.get_webview_window("dock") else { return };
    let sf = win.scale_factor().unwrap_or(1.0);
    let pos = win.outer_position().unwrap_or_default();
    let size = win.outer_size().unwrap_or_default();
    let bar_h = (70.0 * sf).round() as i32;
    let bx = pos.x + (bar_x * sf).round() as i32;
    let bw = (bar_w * sf).round() as i32;
    hook::set_dock_rect(bx, pos.y + size.height as i32 - bar_h, bw, bar_h);
}

/// Çentiğin aktif (tıklanabilir) alan boyutunu günceller (JS'ten çağrılır, mantıksal px)
#[tauri::command]
fn set_notch_hot(app: tauri::AppHandle, width: f64, height: f64) {
    let Some(win) = app.get_webview_window("notch") else { return };
    let sf = win.scale_factor().unwrap_or(1.0);
    let pos = win.outer_position().unwrap_or_default();
    let size = win.outer_size().unwrap_or_default();
    let hw = (width * sf).round() as i32;
    let hh = (height * sf).round() as i32;
    let x = pos.x + ((size.width as i32 - hw) / 2);
    hook::set_hot_rect(x, pos.y, hw, hh);
}

/// Tam ekran uygulama açıkken dock ve çentik gizlenir (macOS davranışı)
fn spawn_fullscreen_watcher(app: tauri::AppHandle) {
    std::thread::spawn(move || {
        let mut was_full = false;
        loop {
            let full = apps::foreground_is_fullscreen()
                && !apps::foreground_is_ours();
            if full != was_full {
                was_full = full;
                if let (Some(dock), Some(notch)) = (
                    app.get_webview_window("dock"),
                    app.get_webview_window("notch"),
                ) {
                    if full {
                        let _ = dock.hide();
                        let _ = notch.hide();
                    } else {
                        let _ = dock.show();
                        let _ = notch.show();
                    }
                }
                let _ = app.emit("fullscreen", full);
            }
            std::thread::sleep(std::time::Duration::from_millis(800));
        }
    });
}
