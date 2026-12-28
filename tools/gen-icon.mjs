// VS Windows uygulama logosu üretici — saf Node.js (zlib ile PNG yazar)
// Tasarım: koyu gece-mor gradyan kare, üstte çentik pili, ortada kalın beyaz "VS"
// Kullanım: node tools/gen-icon.mjs  →  src-tauri/icons/app-icon.png (1024x1024)

import { deflateSync } from "node:zlib";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const OUT = join(ROOT, "src-tauri", "icons", "app-icon.png");

const S = 1024; // çıktı boyutu
const SS = 2; // süperörnekleme (anti-aliasing)

// --- yardımcılar ---
const lerp = (a, b, t) => a + (b - a) * t;

function pxColor(x, y) {
  // diyagonal gece → indigo gradyan
  const t = Math.min(1, Math.max(0, (x + y) / (2 * S)));
  let r = lerp(18, 56, t);
  let g = lerp(18, 52, t);
  let b = lerp(26, 190, t);
  // üst-sol hafif parlaklık
  const glow = Math.exp(-((x - S * 0.28) ** 2 + (y - S * 0.22) ** 2) / (2 * (S * 0.42) ** 2));
  r = lerp(r, 120, glow * 0.25);
  g = lerp(g, 120, glow * 0.25);
  b = lerp(b, 255, glow * 0.25);
  return [r, g, b];
}

// yuvarlatılmış kare maskesi
function insideRoundedRect(x, y, rx, ry, w, h, r) {
  if (x < rx || x >= rx + w || y < ry || y >= ry + h) return false;
  const cx = Math.max(rx + r, Math.min(x, rx + w - r));
  const cy = Math.max(ry + r, Math.min(y, ry + h - r));
  return (x - cx) ** 2 + (y - cy) ** 2 <= r * r;
}

// kalın yuvarlak uçlu çizgi damgalama (damga alfa birikir)
function stampLine(buf, size, x0, y0, x1, y1, radius) {
  const len = Math.hypot(x1 - x0, y1 - y0);
  const steps = Math.max(1, Math.ceil(len));
  for (let i = 0; i <= steps; i++) {
    const t = i / steps;
    stampDisc(buf, size, lerp(x0, x1, t), lerp(y0, y1, t), radius);
  }
}

function stampDisc(buf, size, cx, cy, radius) {
  const x0 = Math.max(0, Math.floor(cx - radius));
  const x1 = Math.min(size - 1, Math.ceil(cx + radius));
  const y0 = Math.max(0, Math.floor(cy - radius));
  const y1 = Math.min(size - 1, Math.ceil(cy + radius));
  for (let y = y0; y <= y1; y++) {
    for (let x = x0; x <= x1; x++) {
      const d = Math.hypot(x - cx, y - cy);
      const alpha = Math.min(1, Math.max(0, radius - d)) * 255;
      if (alpha > 0) {
        const i = y * size + x;
        buf[i] = Math.max(buf[i], Math.round(alpha));
      }
    }
  }
}

// Catmull-Rom spline ile polilineayı yumuşak örnekle
function spline(pts, per = 24) {
  const out = [];
  const p = [pts[0], ...pts, pts[pts.length - 1]];
  for (let i = 1; i < p.length - 2; i++) {
    for (let t = 0; t < per; t++) {
      const u = t / per;
      const u2 = u * u;
      const u3 = u2 * u;
      const f = (a, b, c, d) =>
        0.5 * (2 * b + (-a + c) * u + (2 * a - 5 * b + 4 * c - d) * u2 + (-a + 3 * b - 3 * c + d) * u3);
      out.push([f(p[i - 1][0], p[i][0], p[i + 1][0], p[i + 2][0]), f(p[i - 1][1], p[i][1], p[i + 1][1], p[i + 2][1])]);
    }
  }
  out.push(pts[pts.length - 1]);
  return out;
}

function strokePath(buf, size, pts, radius) {
  const path = spline(pts);
  for (let i = 0; i < path.length - 1; i++) {
    stampLine(buf, size, path[i][0] * SS, path[i][1] * SS, path[i + 1][0] * SS, path[i + 1][1] * SS, radius);
  }
}

// --- çizim (süperörneklenmiş koordinatlarda, SS*S kanvas) ---
const C = S * SS;
const mark = new Uint8Array(C * C); // beyaz VS maskesi

// "V" — kalın, yuvarlak uçlu
const strokeW = 46 * SS;
strokePath(mark, C, [
  [322, 345],
  [432, 705],
  [542, 345],
], strokeW);

// "S" — spline ile yumuşatılmış geometrik S
strokePath(mark, C, [
  [786, 362],
  [726, 332],
  [660, 352],
  [638, 404],
  [668, 450],
  [734, 478],
  [778, 512],
  [798, 574],
  [772, 646],
  [710, 678],
  [648, 660],
  [634, 612],
], strokeW);

// üstteki çentik pili (siyah, alttan yuvarlak)
function insidePill(x, y) {
  const w = 340 * SS;
  const h = 74 * SS;
  const x0 = (C - w) / 2;
  const r = 37 * SS;
  if (x < x0 || x >= x0 + w || y < 0 || y >= h) return false;
  const cx = Math.max(x0 + r, Math.min(x, x0 + w - r));
  const cy = Math.max(0, Math.min(y, h - r));
  return (x - cx) ** 2 + (y - cy) ** 2 <= r * r;
}

// --- render + süperörnek birleştirme ---
const img = Buffer.alloc(S * S * 4);
for (let y = 0; y < S; y++) {
  for (let x = 0; x < S; x++) {
    // 2x2 örneğin ortalaması
    let accR = 0, accG = 0, accB = 0, accA = 0;
    for (let sy = 0; sy < SS; sy++) {
      for (let sx = 0; sx < SS; sx++) {
        const X = x * SS + sx;
        const Y = y * SS + sy;
        let r, g, b, a;
        if (!insideRoundedRect(X, Y, 0, 0, C, C, 224 * SS)) {
          r = g = b = a = 0;
        } else if (insidePill(X, Y)) {
          [r, g, b] = [8, 8, 10];
          a = 255;
        } else {
          const m = mark[Y * C + X] / 255;
          const [br, bg, bb] = pxColor(X / SS, Y / SS);
          r = lerp(br, 255, m);
          g = lerp(bg, 255, m);
          b = lerp(bb, 255, m);
          a = 255;
        }
        accR += r; accG += g; accB += b; accA += a;
      }
    }
    const n = SS * SS;
    const i = (y * S + x) * 4;
    img[i] = Math.round(accR / n);
    img[i + 1] = Math.round(accG / n);
    img[i + 2] = Math.round(accB / n);
    img[i + 3] = Math.round(accA / n);
  }
}

// --- PNG yazıcı ---
function crc32(buf) {
  let table = crc32.table;
  if (!table) {
    table = crc32.table = new Int32Array(256);
    for (let n = 0; n < 256; n++) {
      let c = n;
      for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
      table[n] = c;
    }
  }
  let c = 0xffffffff;
  for (const byte of buf) c = table[(c ^ byte) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body));
  return Buffer.concat([len, body, crc]);
}

const ihdr = Buffer.alloc(13);
ihdr.writeUInt32BE(S, 0);
ihdr.writeUInt32BE(S, 4);
ihdr[8] = 8; // bit derinliği
ihdr[9] = 6; // RGBA
// her satırın başına filtre baytı 0
const raw = Buffer.alloc(S * (S * 4 + 1));
for (let y = 0; y < S; y++) {
  raw[y * (S * 4 + 1)] = 0;
  img.copy(raw, y * (S * 4 + 1) + 1, y * S * 4, (y + 1) * S * 4);
}
const png = Buffer.concat([
  Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
  chunk("IHDR", ihdr),
  chunk("IDAT", deflateSync(raw, { level: 9 })),
  chunk("IEND", Buffer.alloc(0)),
]);

mkdirSync(dirname(OUT), { recursive: true });
writeFileSync(OUT, png);
console.log("Logo yazıldı:", OUT, `(${png.length} bayt)`);
