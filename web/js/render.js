/* 天演渲染器 —— 复古像素：地图分辨率覆盖层（像素化放大）+ 全分辨率光效层 */

const R = {
  cam: { s: 4, ox: 0, oy: 0 },
  lens: 0,
  time: 0,
  selected: null,          // {type:'tile'|'settle'|'agent', x,y,id}
  autoFocus: true,
  ripples: [],             // 事件涟漪
  dirtyTerrain: true,
};

let terrainCtx, overlayCtx, fxCtx, minimapCtx;
let overlayImg = null;     // ImageData 缓冲

function initRender() {
  const terrain = document.getElementById('terrain');
  const overlay = document.getElementById('overlay');
  const fx = document.getElementById('fx');
  const minimap = document.getElementById('minimap');
  terrain.width = TY.w; terrain.height = TY.h;
  overlay.width = TY.w; overlay.height = TY.h;
  terrainCtx = terrain.getContext('2d');
  overlayCtx = overlay.getContext('2d');
  fxCtx = fx.getContext('2d');
  minimapCtx = minimap.getContext('2d');
  overlayImg = overlayCtx.createImageData(TY.w, TY.h);
  resizeFx();
  fitCamera();
}

function fitCamera() {
  const vw = innerWidth, vh = innerHeight;
  R.cam.s = Math.max(1, Math.min(vw / TY.w, vh / TY.h) * 0.92);
  R.cam.ox = (vw - TY.w * R.cam.s) / 2;
  R.cam.oy = (vh - TY.h * R.cam.s) / 2;
  applyCamera();
}

function applyCamera() {
  const world = document.getElementById('world');
  world.style.transform = `translate(${R.cam.ox}px, ${R.cam.oy}px) scale(${R.cam.s})`;
}

function screenToWorld(sx, sy) {
  return { x: (sx - R.cam.ox) / R.cam.s, y: (sy - R.cam.oy) / R.cam.s };
}
function worldToScreen(wx, wy) {
  return { x: wx * R.cam.s + R.cam.ox, y: wy * R.cam.s + R.cam.oy };
}

function zoomAt(sx, sy, factor) {
  const before = screenToWorld(sx, sy);
  R.cam.s = Math.min(24, Math.max(0.5, R.cam.s * factor));
  R.cam.ox = sx - before.x * R.cam.s;
  R.cam.oy = sy - before.y * R.cam.s;
  applyCamera();
}

function panBy(dx, dy) {
  R.cam.ox += dx; R.cam.oy += dy;
  applyCamera();
}

function centerOn(wx, wy, s) {
  if (s) R.cam.s = s;
  R.cam.ox = innerWidth / 2 - wx * R.cam.s;
  R.cam.oy = innerHeight / 2 - wy * R.cam.s;
  applyCamera();
}

/* ============ 主绘制 ============ */

function drawFrame(dt, stats, settlements) {
  R.time += dt;
  drawTerrainIfDirty();
  drawOverlay(settlements);
  drawFx(settlements, stats);
}

function drawTerrainIfDirty() {
  if (!R.dirtyTerrain) return;
  terrainCtx.putImageData(new ImageData(TY.views.terrain, TY.w, TY.h), 0, 0);
  R.dirtyTerrain = false;
}

function drawOverlay(settlements) {
  const d = overlayImg.data;
  const territory = TY.views.territory;
  const claim = TY.views.claim;
  const n = TY.w * TY.h;
  const civsAlive = new Set();
  const header = tyHeader();
  // 邦国色缓存
  for (let i = 0; i < n; i++) {
    const o = i * 4;
    const t = territory[i];
    if (t === 0) {
      d[o + 3] = 0;
      continue;
    }
    const civ = t - 1;
    civsAlive.add(civ);
    const c = civColorRGBA(civ);
    const cl = claim[i] / 255;
    let alpha = 0.14 + cl * 0.34;
    // 边界暗线（像素化描边）
    const x = i % TY.w, y = (i / TY.w) | 0;
    const border =
      (x > 0 && territory[i - 1] !== t) ||
      (y > 0 && territory[i - TY.w] !== t) ||
      (x < TY.w - 1 && territory[i + 1] !== t) ||
      (y < TY.h - 1 && territory[i + TY.w] !== t);
    if (border) {
      d[o] = (c[0] * 0.55) | 0; d[o + 1] = (c[1] * 0.55) | 0; d[o + 2] = (c[2] * 0.55) | 0;
      d[o + 3] = 216;
      continue;
    }
    d[o] = c[0]; d[o + 1] = c[1]; d[o + 2] = c[2];
    d[o + 3] = (alpha * 255) | 0;
  }
  // 民（闪烁微光：醒者亮、眠者暗、携物者白描）
  const agentCount = header.agents;
  const pos = TY.views.agentPos;
  const aux = TY.views.agentAux;
  const blink = ((R.time * 6) | 0) % 2 === 0;
  for (let i = 0; i < agentCount; i++) {
    const px = pos[i * 2] | 0, py = pos[i * 2 + 1] | 0;
    if (px < 0 || py < 0 || px >= TY.w || py >= TY.h) continue;
    const civ = aux[i * 8];
    const flags = aux[i * 8 + 5];
    const c = civColorRGBA(civ);
    const o = (py * TY.w + px) * 4;
    const awake = flags & 1;
    const boost = awake ? (blink ? 46 : 16) : 0;
    d[o] = Math.min(255, c[0] + boost);
    d[o + 1] = Math.min(255, c[1] + boost);
    d[o + 2] = Math.min(255, c[2] + boost);
    d[o + 3] = awake ? 235 : 170;
  }
  // 聚落（地图分辨率方点）
  for (const s of settlements) {
    const c = civColorRGBA(s.civ);
    const x0 = s.x | 0, y0 = s.y | 0;
    for (let dy = -1; dy <= 1; dy++) {
      for (let dx = -1; dx <= 1; dx++) {
        const xx = x0 + dx, yy = y0 + dy;
        if (xx < 0 || yy < 0 || xx >= TY.w || yy >= TY.h) continue;
        const o = (yy * TY.w + xx) * 4;
        const center = dx === 0 && dy === 0;
        d[o] = center ? 242 : c[0];
        d[o + 1] = center ? 234 : c[1];
        d[o + 2] = center ? 208 : c[2];
        d[o + 3] = 255;
      }
    }
  }
  overlayCtx.putImageData(overlayImg, 0, 0);
}

const _rgbaCache = {};
function civColorRGBA(civ) {
  if (!_rgbaCache[civ]) {
    const hex = civColor(civ);
    _rgbaCache[civ] = [
      parseInt(hex.slice(1, 3), 16),
      parseInt(hex.slice(3, 5), 16),
      parseInt(hex.slice(5, 7), 16),
    ];
  }
  return _rgbaCache[civ];
}

/* ============ 光效层（全分辨率） ============ */

function drawFx(settlements, stats) {
  const fx = document.getElementById('fx');
  const w = fx.width, h = fx.height;
  fxCtx.clearRect(0, 0, w, h);
  const lens4 = R.lens === 4;

  // —— 贸易突触（神经网意象）：R.tradeEdges 由 ui.js 轮询缓存 ——
  if (R.tradeEdges) {
    for (const [a, b] of R.tradeEdges) {
      const sa = settlements.find(s => s.id === a);
      const sb = settlements.find(s => s.id === b);
      if (!sa || !sb) continue;
      const pa = worldToScreen(sa.x, sa.y);
      const pb = worldToScreen(sb.x, sb.y);
      const col = sa.civ === sb.civ ? civColor(sa.civ) : '#d4a531';
      const boost = lens4 ? 2.2 : 1;
      fxCtx.strokeStyle = col;
      fxCtx.globalAlpha = 0.14 * boost;
      fxCtx.lineWidth = Math.max(2.5, R.cam.s * 0.6) * boost;
      fxCtx.beginPath(); fxCtx.moveTo(pa.x, pa.y); fxCtx.lineTo(pb.x, pb.y); fxCtx.stroke();
      fxCtx.globalAlpha = 0.55;
      fxCtx.lineWidth = 1.2;
      fxCtx.stroke();
      fxCtx.globalAlpha = 1;
      // 脉冲光点沿突触移动
      const t = (R.time * 0.35 + (a * 31 + b * 17) % 100 / 100) % 1;
      const px = pa.x + (pb.x - pa.x) * t;
      const py = pa.y + (pb.y - pa.y) * t;
      fxCtx.globalAlpha = 0.9;
      fxCtx.fillStyle = '#d4a531';
      fxCtx.fillRect(px - 1.5, py - 1.5, 3, 3);
      fxCtx.globalAlpha = 1;
    }
  }

  // —— 狼（暗色四足小点，近民时泛红） ——
  const wolves = tyWolves();
  for (const w of wolves) {
    const p = worldToScreen(w.x, w.y);
    const size = Math.max(2, R.cam.s * 0.55);
    fxCtx.fillStyle = '#3a3d42';
    fxCtx.fillRect(p.x - size / 2, p.y - size * 0.35, size, size * 0.7);
    // 狂眼（遇袭警示色）
    if ((R.time * 3 | 0) % 3 === 0) {
      fxCtx.fillStyle = '#c14b3a';
      fxCtx.fillRect(p.x - size * 0.35, p.y - size * 0.2, Math.max(1, size * 0.22), Math.max(1, size * 0.22));
    }
  }

  // —— 心声浮签（The Human Box 之魂：放大到 cam.s ≥ 6 时浮现） ——
  if (R.cam.s >= 6) {
    const thoughts = tyThoughts();
    fxCtx.font = `${Math.max(10, Math.min(13, 8 + R.cam.s * 0.5))}px "STKaiti","KaiTi","Noto Serif SC",serif`;
    fxCtx.textBaseline = 'bottom';
    for (const t of thoughts) {
      const p = worldToScreen(t.x, t.y);
      if (p.x < -60 || p.x > w + 60 || p.y < -20 || p.y > h + 20) continue;
      const tw = fxCtx.measureText(t.text).width;
      fxCtx.globalAlpha = Math.min(1, (R.cam.s - 6) / 3) * 0.88;
      fxCtx.fillStyle = 'rgba(12,14,18,0.66)';
      fxCtx.fillRect(p.x - tw / 2 - 3, p.y - 16, tw + 6, 15);
      fxCtx.fillStyle = '#e8dcc0';
      fxCtx.fillText(t.text, p.x - tw / 2, p.y - 3);
      fxCtx.globalAlpha = 1;
    }
  }

  // —— 聚落标记与名 ——
  const labelOn = R.cam.s >= 2.2;
  for (const s of settlements) {
    const p = worldToScreen(s.x, s.y);
    const size = Math.max(3, Math.min(2 + s.pop / 18, 9));
    const col = civColor(s.civ);
    // 繁荣微光
    if (s.prosperity > 0.5) {
      fxCtx.globalAlpha = Math.min(0.35, s.prosperity / 8);
      fxCtx.fillStyle = col;
      fxCtx.fillRect(p.x - size * 1.8, p.y - size * 1.8, size * 3.6, size * 3.6);
    }
    fxCtx.globalAlpha = 1;
    fxCtx.fillStyle = col;
    fxCtx.fillRect(p.x - size / 2, p.y - size / 2, size, size);
    fxCtx.strokeStyle = 'rgba(232,220,192,0.85)';
    fxCtx.lineWidth = 1;
    fxCtx.strokeRect(p.x - size / 2 - 0.5, p.y - size / 2 - 0.5, size + 1, size + 1);
    // 战争标记
    if (s.flags & 1) {
      fxCtx.fillStyle = '#d05a45';
      fxCtx.fillRect(p.x + size / 2, p.y - size, Math.max(2, size / 2), Math.max(2, size / 2));
    }
    if (labelOn) {
      fxCtx.globalAlpha = 0.92;
      fxCtx.font = `${Math.max(10, Math.min(14, R.cam.s * 3.2))}px "STKaiti","KaiTi","Noto Serif SC",serif`;
      fxCtx.fillStyle = 'rgba(12,14,18,0.72)';
      const txt = R.settleNames ? (R.settleNames[s.id] || '') : '';
      const tw = fxCtx.measureText(txt).width;
      fxCtx.fillRect(p.x - tw / 2 - 3, p.y - size - 14, tw + 6, 15);
      fxCtx.fillStyle = '#e8dcc0';
      fxCtx.fillText(txt, p.x - tw / 2, p.y - size - 3);
      fxCtx.globalAlpha = 1;
    }
  }

  // —— 事件涟漪 ——
  const now = performance.now() / 1000;
  R.ripples = R.ripples.filter(r => now - r.at < 2.4);
  for (const r of R.ripples) {
    const age = now - r.at;
    const p = worldToScreen(r.x, r.y);
    const radius = (3 + age * 26) * Math.max(0.6, R.cam.s / 3);
    fxCtx.globalAlpha = Math.max(0, (1 - age / 2.4)) * 0.8;
    fxCtx.strokeStyle = r.sev >= 3 ? '#d05a45' : r.sev === 2 ? '#d4a531' : '#e8dcc0';
    fxCtx.lineWidth = 1.5;
    fxCtx.beginPath();
    fxCtx.arc(p.x, p.y, radius, 0, Math.PI * 2);
    fxCtx.stroke();
    fxCtx.globalAlpha = 1;
  }

  // —— 选中标记 ——
  if (R.selected) {
    const p = worldToScreen(R.selected.x + 0.5, R.selected.y + 0.5);
    const pulse = 6 + Math.sin(R.time * 5) * 2;
    fxCtx.strokeStyle = '#d4a531';
    fxCtx.lineWidth = 2;
    fxCtx.strokeRect(p.x - pulse / 2, p.y - pulse / 2, pulse, pulse);
  }

  // —— 灵枢透镜角标 ——
  if (lens4) {
    fxCtx.font = '12px "STKaiti","KaiTi",serif';
    fxCtx.fillStyle = 'rgba(212,165,49,0.8)';
    fxCtx.fillText('灵枢 · 贸易为突，聚落为元', 14, innerHeight - 130);
  }
}

/* ============ 小地图 ============ */

let _miniDirtyT = 0;
let _miniImg = null;
function drawMinimap() {
  const now = performance.now();
  if (now - _miniDirtyT < 400) { drawMinimapViewport(); return; }
  _miniDirtyT = now;
  const mw = minimapCtx.canvas.width, mh = minimapCtx.canvas.height;
  const img = minimapCtx.createImageData(mw, mh);
  const d = img.data;
  const territory = TY.views.territory;
  const step = TY.w / mw;
  for (let y = 0; y < mh; y++) {
    for (let x = 0; x < mw; x++) {
      const sx = (x * step) | 0, sy = (y * step) | 0;
      const t = territory[sy * TY.w + sx];
      const o = (y * mw + x) * 4;
      if (t) {
        const c = civColorRGBA(t - 1);
        d[o] = c[0]; d[o + 1] = c[1]; d[o + 2] = c[2]; d[o + 3] = 255;
      } else {
        d[o] = 22; d[o + 1] = 26; d[o + 2] = 30; d[o + 3] = 255;
      }
    }
  }
  _miniImg = img;
  minimapCtx.putImageData(img, 0, 0);
  drawMinimapViewport();
}

function drawMinimapViewport() {
  if (_miniImg) minimapCtx.putImageData(_miniImg, 0, 0);
  const mw = minimapCtx.canvas.width, mh = minimapCtx.canvas.height;
  const scale = mw / TY.w;
  minimapCtx.strokeStyle = 'rgba(232,220,192,0.9)';
  minimapCtx.lineWidth = 1;
  const vx = -R.cam.ox / R.cam.s * scale;
  const vy = -R.cam.oy / R.cam.s * scale;
  const vw = innerWidth / R.cam.s * scale;
  const vh = innerHeight / R.cam.s * scale;
  minimapCtx.strokeRect(vx, vy, vw, vh);
}

function minimapJump(e) {
  const rect = e.target.getBoundingClientRect();
  const mx = (e.clientX - rect.left) / rect.width * TY.w;
  const my = (e.clientY - rect.top) / rect.height * TY.h;
  centerOn(mx, my, Math.max(R.cam.s, 3));
}

function pushRipples(events) {
  const now = performance.now() / 1000;
  for (const e of events) {
    R.ripples.push({ x: e.x, y: e.y, sev: e.s, at: now });
    if (R.ripples.length > 60) R.ripples.shift();
  }
}

function resizeFx() {
  const fx = document.getElementById('fx');
  fx.width = innerWidth * devicePixelRatio;
  fx.height = innerHeight * devicePixelRatio;
  fxCtx.setTransform(devicePixelRatio, 0, 0, devicePixelRatio, 0, 0);
}
