// VS Windows Dock — macOS tarzı büyüme efekti, çalışan uygulamalar
(() => {
  const { invoke } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;

  const dock = document.getElementById("dock");
  const itemsEl = document.getElementById("items");
  const tooltip = document.getElementById("tooltip");

  const BASE = 46; // ikon taban boyutu
  let apps = [];
  let els = []; // {el, img, baseCenter}
  let mouseX = -9999;
  let scales = []; // yumuşatılmış mevcut ölçekler
  let tooltipFor = null;

  function render() {
    itemsEl.innerHTML = "";
    els = [];
    if (!apps.length) {
      const empty = document.createElement("div");
      empty.className = "dock-empty";
      empty.textContent = "Çalışan uygulamalar burada görünür";
      itemsEl.appendChild(empty);
      scales = [];
      requestAnimationFrame(fit);
      return;
    }
    apps.forEach((app, i) => {
      const item = document.createElement("div");
      item.className = "dock-item";
      const img = document.createElement("img");
      img.src = app.icon;
      img.draggable = false;
      if (app.icon) img.alt = app.name;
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
    // taban merkez konumlarını ölç (ölçek 1 iken)
    requestAnimationFrame(() => {
      els.forEach((e) => {
        const r = e.el.offsetLeft + e.el.offsetWidth / 2;
        e.baseCenter = r;
      });
      scales = els.map(() => 1);
      fit();
    });
  }

  // Dock genişliğini içeriğe göre ayarla ve ortala
  function fit() {
    const w = Math.ceil(dock.offsetWidth) + 20; // yan padding payı
    invoke("center_dock", { width: Math.max(w, 140), height: 124 });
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
        if (Math.abs(target - cur) > 0.002 || Math.abs(scales[i] - cur) > 0.002) {
          changed = true;
        }
        scales[i] = cur;
        const w = BASE * cur;
        e.el.style.width = w + "px";
        e.img.style.transform = `scale(${cur.toFixed(3)})`;
      });
      if (changed && tooltipFor != null) positionTooltip(tooltipFor);
      // genişlik değişiminde pencereyi ortala (merkez sabit kalır)
      fitThrottled();
    }
    requestAnimationFrame(tick);
  }

  let fitTimer = null;
  function fitThrottled() {
    if (fitTimer) return;
    fitTimer = setTimeout(() => {
      fitTimer = null;
      fit();
    }, 120);
  }

  listen("apps", (ev) => {
    apps = ev.payload || [];
    render();
  });

  listen("fullscreen", (ev) => {
    document.body.classList.toggle("fsdock", !!ev.payload);
    if (ev.payload) hideTooltip();
  });

  invoke("list_apps").then((initial) => {
    apps = initial || [];
    render();
    requestAnimationFrame(tick);
  });
})();
