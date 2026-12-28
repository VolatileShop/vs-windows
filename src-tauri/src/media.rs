// Sistem medya kontrolü (SMTC) — Spotify, YouTube Music, VLC vb. hangi uygulamada
// müzik çalıyorsa çentikten oynat/duraklat/ileri-geri yapmayı sağlar.

use std::sync::mpsc::{self, Sender};
use std::sync::OnceLock;
use base64::Engine as _;
use serde::Serialize;
use tauri::Emitter;
use windows::core::Interface;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Media::{MediaPlaybackType};
use windows::Storage::Streams::{Buffer, InputStreamOptions};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::WinRT::IBufferByteAccess;

#[derive(Clone, Serialize)]
pub struct MediaInfo {
    pub title: String,
    pub artist: String,
    pub status: String, // playing | paused | stopped
    pub position_ms: u64,
    pub duration_ms: u64,
    pub art: Option<String>,
}

#[derive(Debug, Clone, Copy)]
enum MediaCmd {
    Toggle,
    Play,
    Pause,
    Next,
    Prev,
}

static MEDIA_CMD: OnceLock<Sender<MediaCmd>> = OnceLock::new();

pub fn start(app: tauri::AppHandle) {
    let (tx, rx) = mpsc::channel::<MediaCmd>();
    MEDIA_CMD.set(tx).ok();
    std::thread::spawn(move || {
        unsafe {
            // WinRT çağrıları için MTA
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        run(app, rx);
    });
}

fn run(app: tauri::AppHandle, rx: mpsc::Receiver<MediaCmd>) {
    unsafe {
        let manager: GlobalSystemMediaTransportControlsSessionManager =
            match GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
                .and_then(|op| op.get())
            {
                Ok(m) => m,
                Err(_) => return,
            };
        let mgr = &manager;

        let mut last_sig = String::new();
        let mut art_cache: Option<(String, String)> = None;
        let mut best: Option<GlobalSystemMediaTransportControlsSession> = None;

        loop {
            // Gelen komutları işle (varsa) — en son seçilen oturuma uygula
            while let Ok(cmd) = rx.try_recv() {
                execute_cmd(&best, cmd);
            }

            let (info, picked) = poll_session(&mgr, &mut art_cache);
            best = picked;

            let sig = format!(
                "{}|{}|{}|{}",
                info.title, info.artist, info.status, info.duration_ms
            );
            let changed = sig != last_sig;
            let playing = info.status == "playing";
            // Aynı içerik + durum olsa bile konum değişimini gönder (ilerleme çubuğu)
            if changed || playing {
                last_sig = sig;
                let _ = app.emit("media", &info);
            }

            let timeout = if playing { 1000u64 } else { 2500 };
            if rx.recv_timeout(std::time::Duration::from_millis(timeout)).is_ok() {
                // Komut geldi; üstteki döngü halleder
            }
        }
    }
}

type PollResult = (
    MediaInfo,
    Option<GlobalSystemMediaTransportControlsSession>,
);

unsafe fn poll_session(
    mgr: &GlobalSystemMediaTransportControlsSessionManager,
    art_cache: &mut Option<(String, String)>,
) -> PollResult {
    let empty = (
        MediaInfo {
            title: String::new(),
            artist: String::new(),
            status: "stopped".into(),
            position_ms: 0,
            duration_ms: 0,
            art: None,
        },
        None,
    );
    let Ok(sessions) = mgr.GetSessions() else { return empty };
    let n = sessions.Size().unwrap_or(0);
    if n == 0 {
        return empty;
    }

    // Müzik oturumunu yeğle, yoksa SMTC'nin "current" oturumu
    let mut best: Option<GlobalSystemMediaTransportControlsSession> = None;
    for i in 0..n {
        if let Ok(s) = sessions.GetAt(i) {
            let is_music = s
                .GetPlaybackInfo()
                .ok()
                .and_then(|p| p.PlaybackType().ok())
                .and_then(|r| r.Value().ok())
                .map(|t| t == MediaPlaybackType::Music)
                .unwrap_or(false);
            if is_music {
                best = Some(s);
                break;
            }
        }
    }
    let best = match best {
        Some(b) => Some(b),
        None => mgr.GetCurrentSession().ok(),
    };
    let Some(session) = best.clone() else { return empty };

    let status = session
        .GetPlaybackInfo()
        .ok()
        .and_then(|p| p.PlaybackStatus().ok())
        .map(|st| match st {
            GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing => "playing",
            GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused => "paused",
            _ => "stopped",
        })
        .unwrap_or("stopped")
        .to_string();

    let Ok(props) = session.TryGetMediaPropertiesAsync().and_then(|op| op.get()) else {
        return empty;
    };
    let title = props.Title().map(|t| t.to_string()).unwrap_or_default();
    let artist = props.Artist().map(|a| a.to_string()).unwrap_or_default();

    let (position_ms, duration_ms) = session
        .GetTimelineProperties()
        .map(|t| {
            (
                t.Position().map(|p| p.Duration).unwrap_or(0) as u64 / 10_000,
                t.EndTime().map(|p| p.Duration).unwrap_or(0) as u64 / 10_000,
            )
        })
        .unwrap_or((0, 0));

    // Kapak görseli (değişmediyse önbellekten)
    let key = format!("{title}|{artist}");
    let art = match art_cache {
        Some((k, uri)) if *k == key => Some(uri.clone()),
        _ => {
            let new_art = load_art(&props);
            if let Some(uri) = &new_art {
                *art_cache = Some((key, uri.clone()));
            }
            new_art
        }
    };

    (
        MediaInfo {
            title,
            artist,
            status,
            position_ms,
            duration_ms,
            art,
        },
        best,
    )
}

/// Kapak görselini bayt akışından okuyup data URI'ye çevirir
unsafe fn load_art(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Option<String> {
    let thumb = props.Thumbnail().ok()?;
    let stream = thumb.OpenReadAsync().ok()?.get().ok()?;
    let mime = stream
        .ContentType()
        .map(|c| c.to_string())
        .unwrap_or_else(|_| "image/png".into());
    let size = stream.Size().unwrap_or(0);
    if size == 0 || size > 8 * 1024 * 1024 {
        return None;
    }
    let buffer = Buffer::Create(size as u32).ok()?;
    let filled = stream
        .ReadAsync(&buffer, 0, InputStreamOptions::None)
        .ok()?
        .get()
        .ok()?;
    let len = filled.Length().unwrap_or(0) as usize;
    if len == 0 {
        return None;
    }
    let byte_access: IBufferByteAccess = filled.cast().ok()?;
    let ptr = byte_access.Buffer().ok()?;
    let bytes = std::slice::from_raw_parts(ptr, len);
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    let mime_out = mime.split(';').next().unwrap_or("image/png");
    Some(format!("data:{mime_out};base64,{b64}"))
}

unsafe fn execute_cmd(
    session: &Option<GlobalSystemMediaTransportControlsSession>,
    cmd: MediaCmd,
) {
    let Some(session) = session else { return };
    let result = match cmd {
        MediaCmd::Toggle => session.TryTogglePlayPauseAsync(),
        MediaCmd::Play => session.TryPlayAsync(),
        MediaCmd::Pause => session.TryPauseAsync(),
        MediaCmd::Next => session.TrySkipNextAsync(),
        MediaCmd::Prev => session.TrySkipPreviousAsync(),
    };
    if let Ok(op) = result {
        let _ = op.get();
    }
}

#[tauri::command]
pub fn media_action(action: String) {
    let cmd = match action.as_str() {
        "play" => MediaCmd::Play,
        "pause" => MediaCmd::Pause,
        "next" => MediaCmd::Next,
        "prev" => MediaCmd::Prev,
        _ => MediaCmd::Toggle,
    };
    if let Some(tx) = MEDIA_CMD.get() {
        tx.send(cmd).ok();
    }
}
