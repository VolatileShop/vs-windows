// VS Windows Çentik — saat, müzik kontrolü, Dynamic Island tarzı açılma
(() => {
  const { invoke } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;

  const island = document.getElementById("island");
  const eq = document.getElementById("eq");
  const clock = document.getElementById("clock");
  const art = document.getElementById("art");
  const mtitle = document.getElementById("mtitle");
  const martist = document.getElementById("martist");
  const fill = document.getElementById("fill");
  const tcur = document.getElementById("tcur");
  const tdur = document.getElementById("tdur");
  const icPlay = document.getElementById("ic-play");
  const icPause = document.getElementById("ic-pause");

  const IDLE = { w: 200, h: 34 };
  const OPEN = { w: 400, h: 216 };

  let media = { title: "", artist: "", status: "stopped", position_ms: 0, duration_ms: 0, art: null };
  let posBase = 0;
  let posAt = 0; // Date.now() of last update

  function setHot(w, h) {
    invoke("set_notch_hot", { width: w, height: h });
  }

  // --- Saat ---
  function tickClock() {
    const d = new Date();
    clock.textContent =
      String(d.getHours()).padStart(2, "0") + ":" + String(d.getMinutes()).padStart(2, "0");
  }
  tickClock();
  setInterval(tickClock, 1000);

  // --- Medya ---
  function fmt(ms) {
    const s = Math.max(0, Math.floor(ms / 1000));
    return Math.floor(s / 60) + ":" + String(s % 60).padStart(2, "0");
  }

  function renderMedia() {
    const playing = media.status === "playing";
    eq.classList.toggle("on", playing);
    icPlay.style.display = playing ? "none" : "";
    icPause.style.display = playing ? "" : "none";
    document.body.classList.toggle("no-media", !media.title);
    mtitle.textContent = media.title || "Müzik çalmıyor";
    martist.textContent = media.artist || "";
    if (media.art) {
      if (art.src !== media.art) art.src = media.art;
      art.classList.remove("hidden");
    } else {
      art.removeAttribute("src");
      art.classList.add("hidden");
    }
    tdur.textContent = fmt(media.duration_ms);
    posBase = media.position_ms;
    posAt = Date.now();
  }

  function tickProgress() {
    if (media.status === "playing") {
      const pos = posBase + (Date.now() - posAt);
      const pct = media.duration_ms > 0 ? Math.min(100, (pos / media.duration_ms) * 100) : 0;
      fill.style.width = pct + "%";
      tcur.textContent = fmt(pos);
    } else {
      fill.style.width = media.duration_ms > 0 ? (media.position_ms / media.duration_ms) * 100 + "%" : "0%";
      tcur.textContent = fmt(media.position_ms);
    }
    requestAnimationFrame(tickProgress);
  }
  requestAnimationFrame(tickProgress);

  // --- Açılma / kapanma ---
  let closeTimer = null;
  function open() {
    clearTimeout(closeTimer);
    island.classList.add("open");
    setHot(OPEN.w, OPEN.h);
  }
  function close() {
    closeTimer = setTimeout(() => {
      island.classList.remove("open");
      setHot(IDLE.w, IDLE.h);
    }, 260);
  }

  listen("notch-hover", (ev) => {
    if (ev.payload) open();
    else close();
  });

  listen("media", (ev) => {
    media = ev.payload || media;
    renderMedia();
  });

  listen("fullscreen", (ev) => {
    document.body.classList.toggle("fsnotch", !!ev.payload);
  });

  document.getElementById("btn-prev").addEventListener("click", () => invoke("media_action", { action: "prev" }));
  document.getElementById("btn-next").addEventListener("click", () => invoke("media_action", { action: "next" }));
  document.getElementById("btn-play").addEventListener("click", () => invoke("media_action", { action: "toggle" }));
  document.getElementById("btn-quit").addEventListener("click", () => invoke("quit_app"));

  setHot(IDLE.w, IDLE.h);
})();
