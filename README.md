# VS Windows

Windows için macOS tarzı **dock** ve üstte **çentik (notch)**. Şık, hafif ve tamamen ücretsiz.

![VS Windows](src-tauri/icons/128x128.png)

## Özellikler

- **macOS tarzı dock** — çalışan uygulamalar otomatik görünür; fare yaklaşınca ikonlar kavisli büyür (gerçek Mac hissi), alt tarafta çalışan uygulama noktası, üstte isim etiketi
- **Çentik (Dynamic Island tarzı)** — ekranın üst ortasında siyah pill; üzerine gelince açılır
- **Müzik kontrolü** — Spotify, YouTube Music, VLC... hangi uygulamada müzik çalıyorsa sistem medya API'si üzerinden görür; kapak görseli, ilerleme çubuğu, oynat/duraklat/ileri-geri çentikten yönetilir (hiçbir hesaba giriş gerekmez)
- **Saat** — çentiğin içinde her zaman görünür
- **Tam ekran dostu** — oyun/film açtığında dock ve çentik otomatik gizlenir, çıkınca döner
- **Otomatik güncelleme** — yeni sürüm çıktığında uygulama kendini günceller (imzalı güncellemeler)

## Kurulum

1. [Releases](https://github.com/VolatileShop/vs-windows/releases) sayfasından son sürümün `VS-Windows_x64-setup.exe` dosyasını indir
2. Kurulumu çalıştır
3. Uygulama açılınca Windows görev çubuğu gizlenir ve dock devreye girer

> İlk indirmede Windows SmartScreen "bilinmeyen uygulama" uyarısı verebilir — bu bir virüs uyarısı değil, uygulamanın henüz imza sertifikası olmamasından kaynaklı bir bilinirlik uyarısıdır. "Yine de çalıştır" deyin.

## Kullanım

- **Dock:** uygulamaya tıkla → aç/öne getir; tekrar tıkla → simge durumuna küçült
- **Çentik:** fareyle üzerine gel → müzik paneli açılır; panelin sağ altındaki güç düğmesinden çıkabilirsin
- **Görev çubuğunu geri getirmek:** çentikteki güç düğmesi veya sistem tepsisi → "VS Windows'tan Çık"
- Uygulama kapanınca Windows görev çubuğu otomatik geri gelir

### Güvenlik ağı

Görev çubuğun asla kaybolmaz:

- Uygulama hangi şekilde kapanırsa kapansın (Görev Yöneticisi'nden bile), yanındaki **nöbetçi süreç** görev çubuğunu otomatik geri getirir
- Kendi kendine gelmezse: kurulum klasöründeki `vs-windows.exe`'yi `--restore-taskbar` parametresiyle çalıştır:
  ```
  "C:\Program Files\VS Windows\vs-windows.exe" --restore-taskbar
  ```
- Son çare: Görev Yöneticisi'nden "Windows Gezgini"ni yeniden başlat

## Güvenlik

- Tüm sürümler **sadece GitHub Actions CI'da** derlenir; release'teki dosya depodaki kodun birebir ürünüdür
- Otomatik güncellemeler **minisign imzasıyla** doğrulanır; araya yabancı bir güncelleme giremez
- Bağımlılıklar **Dependabot** ile haftalık taranır
- Uygulama hiçbir veri toplamaz, hiçbir sunucuya bağlanmaz (sadece güncelleme kontrolü için GitHub'a bakar)

## Geliştirme

```bash
npm install        # bağımlılıklar
npm run dev        # geliştirme modunda çalıştır
npm run build      # kurulum paketi üret (src-tauri/target/release/bundle/)
node tools/gen-icon.mjs && npm run icon   # logoyu yeniden üret
```

### Yeni sürüm yayınlama

```bash
# 1. src-tauri/tauri.conf.json ve src-tauri/Cargo.toml içindeki version'ı yükselt
# 2. Commit + etiket:
git tag v1.0.1
git push origin main --tags
# GitHub Actions otomatik derler ve Releases'a ekler;
# açık uygulamalar birkaç saat içinde otomatik güncellenir.
```

## Teknoloji

[Tauri 2](https://tauri.app) (Rust + WebView2) — ~10 MB kurulum, düşük bellek kullanımı. Windows API erişimi: `windows` crate (Win32 + WinRT/SMTC).
