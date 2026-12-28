// VS Windows Dock — macOS tarzı büyüme efekti, çalışan uygulamalar
(() => {
  const { invoke } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;

  const dock = document.getElementById("dock");
  const itemsEl = document.getElementById("items");
  const tooltip = document.getElementById("tooltip");

  const BASE = 46; // ikon taban boyutu
  const GAP = 4; // ikonlar arası boşluk
  const PAD_X = 18; // bar iç yan boşluk
  const MARGIN = 70; // büyüme için pencere kenarında şeffaf boşluk (tıklamaları geçer)

  let apps = [];
  let els = []; // {el, img, baseCenter}
  let mouseX = -9999;
  let scales = [];
  let tooltipFor = null;
  let renderedSig = null;

  function fallbackIcon(name) {
    // ikonu olmayan uygulamalar için harfli rozet
    const letter = (name || "?").trim().charAt(0).toUpperCase() || "?";
    const c = document.createElement("canvas");
    c.width = c.height = 64;
    const g = c.getContext("2d");
    const grad = g.createLinearGradient(0, 0, 64, 64);
    grad.addColorStop(0, "#3a3f8f");
    grad.addColorStop(1, "#171a2e");
    g.fillStyle = grad;
    g.beginPath();
    g.roundRect(2, 2, 60, 60, 14);
    g.fill();
    g.fillStyle = "rgba(255,255,255,.92)";
    g.font = "600 32px 'Segoe UI', system-ui, sans-serif";
    g.textAlign = "center";
    g.textBaseline = "middle";
    g.fillText(letter, 32, 35);
    return c.toDataURL("image/png");
  }

  function render() {
    itemsEl.innerHTML = "";
    els = [];
    if (!apps.length) {
      const empty = document.createElement("div");
      empty.className = "dock-empty";
      empty.textContent = "Çalışan uygulamalar burada görünür";
      itemsEl.appendChild(empty);
      scales = [];
      layout();
      return;
    }
    apps.forEach((app, i) => {
      const item = document.createElement("div");
      item.className = "dock-item";
      const img = document.createElement("img");
      img.src = app.icon || fallbackIcon(app.name);
      img.draggable = false;
      img.alt = app.name;
      const dot = document.createElement("span");
      dot.className = "dot" + (app.focused ? " focused" : "");
      item.appendChild(img);
      item.appendChild(dot);
      item.addEventListener("click", () => {
        invoke("activate_app", { id: app.id });
      });
      item.addEventListener("mouseenter", () => showTooltip(i));
      item.addEventListener("mouseleave", hideTooltip);
      itemsEl.appendChild(item);
      els.push({ el: item, img });
    });
    // taban merkez konumlarını ölç (ölçek 1 iken) ve pencereyicontent'e göre kur
    requestAnimationFrame(() => {
      const dl = dock.getBoundingClientRect().left;
      els.forEach((e) => {
        const r = e.el.getBoundingClientRect();
        e.baseCenter = r.left + r.width / 2 - dl;
      });
      scales = els.map(() => 1);
      layout();
    });
  }

  // Bar genişliği = içerik; pencere = bar + iki yanda büyüme boşluğu.
  // Pencere sabit kalır (titreme olmaz), bar içindeki ikonlar büyür.
  function layout() {
    const n = els.length;
    const barW = n > 0 ? n * BASE + (n - 1) * GAP + PAD_X * 2 : 180;
    const winW = barW + MARGIN * 2;
    invoke("center_dock", {
      width: Math.ceil(winW),
      height: 124,
      barX: MARGIN,
      barW: Math.ceil(barW),
    });
  }

  // Büyüme sırasında barın yeni sınırını Rust'a bildir (tıklama alanı)
  let hotTimer = null;
  function updateHot() {
    if (hotTimer) return;
    hotTimer = setTimeout(() => {
      hotTimer = null;
      const n = els.length;
      if (!n) return;
      let w = 0;
      els.forEach((e) => (w += parseFloat(e.el.style.width) || BASE));
      const barW = w + (n - 1) * GAP + PAD_X * 2;
      invoke("update_dock_hot", { barW: Math.ceil(barW) });
    }, 120);
  }

  function showTooltip(i) {
    const app = apps[i];
    if (!app) return;
    tooltipFor = i;
    tooltip.textContent = app.name;
    positionTooltip(i);
    tooltip.classList.add("show");
  }

  function hideTooltip() {
    tooltipFor = null;
    tooltip.classList.remove("show");
  }

  function positionTooltip(i) {
    const e = els[i];
    if (!e) return;
    const r = e.el.getBoundingClientRect();
    tooltip.style.left = r.left + r.width / 2 + "px";
    tooltip.style.top = dock.getBoundingClientRect().top - 34 + "px";
  }

  // --- Büyüme efekti ---
  dock.addEventListener("mousemove", (e) => {
    mouseX = e.clientX;
  });
  dock.addEventListener("mouseleave", () => {
    mouseX = -9999;
    hideTooltip();
  });

  function tick() {
    if (els.length && scales.length === els.length) {
      const dockRect = dock.getBoundingClientRect();
      const rel = mouseX - dockRect.left;
      let changed = false;
      els.forEach((e, i) => {
        const d = (e.baseCenter ?? 0) - rel;
        const fall = Math.exp(-(d * d) / (2 * 72 * 72));
        const target = 1 + 0.42 * fall;
        const cur = scales[i] + (target - scales[i]) * 0.3;
        if (Math.abs(target - scales[i]) > 0.002) changed = true;
        scales[i] = cur;
        e.el.style.width = BASE * cur + "px";
        e.img.style.transform = `scale(${cur.toFixed(3)})`;
      });
      if (changed) {
        updateHot();
        if (tooltipFor != null) positionTooltip(tooltipFor);
      }
    }
    requestAnimationFrame(tick);
  }

  // Sıra + ikonlar değişmediyse DOM'u yeniden çizme (ikonların yer değiştirmesini
  // ve animasyon sıfırlanmasını önler); yalnızca odak noktalarını güncelle.
  function onApps(newApps) {
    apps = newApps || [];
    const sig = apps.map((a) => `${a.id}|${a.icon ? "i" : "n"}`).join(",");
    if (sig !== renderedSig) {
      renderedSig = sig;
      render();
    } else {
      els.forEach((e, i) => {
        const app = apps[i];
        if (!app) return;
        const dot = e.el.querySelector(".dot");
        if (dot) dot.classList.toggle("focused", !!app.focused);
      });
    }
  }

  listen("apps", (ev) => {
    onApps(ev.payload);
  });

  listen("fullscreen", (ev) => {
    document.body.classList.toggle("fsdock", !!ev.payload);
    if (ev.payload) hideTooltip();
  });

  // Çubuğa giriş/çıkış anında imlecin bar içi konumu Rust'tan bildirilir (mousemove kaçağı)
  listen("dock-cursor", (ev) => {
    if (ev.payload == null) {
      mouseX = -9999;
      hideTooltip();
      return;
    }
    mouseX = ev.payload;
    // Tooltip'i de konumdan türet (mouseover olayı da giriş anında kaçabilir)
    let best = -1;
    let bestD = Infinity;
    els.forEach((e, i) => {
      const d = Math.abs((e.baseCenter ?? 0) - (mouseX - dock.getBoundingClientRect().left));
      if (d < bestD) { bestD = d; best = i; }
    });
    if (best >= 0 && bestD < 34) showTooltip(best);
    else hideTooltip();
  });

  invoke("list_apps").then((initial) => {
    onApps(initial);
    requestAnimationFrame(tick);
  });
})();
