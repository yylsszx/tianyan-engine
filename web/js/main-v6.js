/* 天演主循环 —— 引擎节拍 / 输入 / 智能调度 */

const MAIN = {
  speed: 4,          // 每秒 tick 数（1 tick = 一季）
  acc: 0,
  paused: false,
  fps: 0, stepMs: 0,
  lastT: 0,
  fpsAcc: 0, fpsN: 0, fpsT: 0,
  lastStats: null,
  lastStatsPollT: 0,
  settlementsCache: [],
  running: false,
};

async function boot() {
  try {
    await tyBoot('wasm/tianyan-v6.wasm');
    const base = (Math.random() * 2147483647) | 0;
    // 开局择种：3 个候选各预演 200 tick，取人丁最旺者（研究可精确指定种子复现）
    let bestSeed = base, bestPop = -1;
    for (let i = 0; i < 3; i++) {
      const cand = (base + i * 101) >>> 0;
      await tyInit(cand, 256, 160);
      tyStep(200);
      const m = tyMetrics();
      if (m.pop > bestPop) { bestPop = m.pop; bestSeed = cand; }
      el('loadingFill').style.width = `${(i + 1) / 3 * 100}%`;
    }
    await tyInit(bestSeed, 256, 160);
    el('seedInput').value = String(bestSeed);
    initRender();
    cpInit();
    bindUI();
    MAIN.running = true;
    requestAnimationFrame(loop);
    el('loading').classList.add('done');
    setTimeout(() => el('loading').style.display = 'none', 800);
    hint('滚轮缩放 · 放大近观可闻民之心声 · 点击探民/邑/地 · 空格暂停 · F 全屏 · C 司天监', 4200);
    uiInspectCiv(0);
  } catch (err) {
    document.querySelector('#loading .loading-sub').textContent = '载入失败：' + err.message;
  }
}

function loop(t) {
  requestAnimationFrame(loop);
  if (!MAIN.running) return;
  const dt = Math.min(0.1, (t - MAIN.lastT) / 1000 || 0.016);
  MAIN.lastT = t;
  // fps 统计
  MAIN.fpsAcc += dt; MAIN.fpsN++;
  if (t - MAIN.fpsT > 500) {
    MAIN.fps = MAIN.fpsN / MAIN.fpsAcc;
    MAIN.fpsAcc = 0; MAIN.fpsN = 0; MAIN.fpsT = t;
  }
  // 模拟步进（速度 = 每秒 tick 数；单帧预算 14ms）
  if (!MAIN.paused && MAIN.speed > 0) {
    MAIN.acc += MAIN.speed * dt;
    let steps = Math.floor(MAIN.acc);
    if (steps > 0) {
      MAIN.acc -= steps;
      const t0 = performance.now();
      tyStep(steps);
      MAIN.stepMs = (performance.now() - t0) / steps;
      if (MAIN.stepMs > 0.4 && steps > 4) { MAIN.acc = 0; } // 预算保护：不做积压
      // 事件与指标轮询
      const events = tyEventsDrain();
      if (events.length) { uiPushEvents(events); pushRipples(events); }
      pollStats(t);
      if (UI.inspectTab === 'low' && t % 1000 < 20) uiRenderLowTab();
      if (UI.inspectTab === 'chron') uiRenderChronTab();
    }
  }
  // 渲染
  MAIN.settlementsCache = tySettlements();
  drawFrame(dt, MAIN.lastStats, MAIN.settlementsCache);
  drawMinimap();
  if (UI.chartsDirty && t % 500 < 20) { uiDrawCharts(); UI.chartsDirty = false; }
}

function pollStats(t) {
  if (t - MAIN.lastStatsPollT < 400) return;
  MAIN.lastStatsPollT = t;
  const stats = tyMetrics();
  uiSampleHist(stats);
  MAIN.lastStats = stats;
  try {
    const s = tyQuery({ op: 'stats' });
    uiUpdateTopbar(s);
    uiUpdateCivList(s);
    R.tradeEdges = s.edges || [];
    R.settleNames = s.settleNames || {};
    UI.chartsDirty = true;
    if (UI.inspectTab === 'nn' && t % 1000 < 40) uiRenderNnTab();
    MAIN.setStats = s;
  } catch (e) {}
  // 开发者面板：fps / 每 tick 耗时实时读数
  const df = el('devFps');
  if (df) df.textContent = `${MAIN.fps.toFixed(0)} fps · ${MAIN.stepMs.toFixed(2)} ms/tick`;
  if (DEV.open && t % 2000 < 40) devRefreshProbe();
}

/* ============ 输入绑定 ============ */

function bindUI() {
  const vp = el('viewport');
  let dragging = false, lx = 0, ly = 0, moved = 0;
  vp.addEventListener('mousedown', e => { dragging = true; lx = e.clientX; ly = e.clientY; moved = 0; });
  window.addEventListener('mousemove', e => {
    if (!dragging) return;
    const dx = e.clientX - lx, dy = e.clientY - ly;
    moved += Math.abs(dx) + Math.abs(dy);
    panBy(dx, dy);
    lx = e.clientX; ly = e.clientY;
  });
  window.addEventListener('mouseup', e => {
    if (dragging && moved < 5) clickProbe(e.clientX, e.clientY);
    dragging = false;
  });
  vp.addEventListener('wheel', e => {
    e.preventDefault();
    zoomAt(e.clientX, e.clientY, e.deltaY < 0 ? 1.18 : 1 / 1.18);
  }, { passive: false });

  // 触屏
  let touch = null;
  vp.addEventListener('touchstart', e => {
    if (e.touches.length === 1) touch = { x: e.touches[0].clientX, y: e.touches[0].clientY, moved: 0 };
    else if (e.touches.length === 2) touch = null;
  }, { passive: true });
  vp.addEventListener('touchmove', e => {
    if (touch && e.touches.length === 1) {
      const t0 = e.touches[0];
      panBy(t0.clientX - touch.x, t0.clientY - touch.y);
      touch.moved += 8;
      touch.x = t0.clientX; touch.y = t0.clientY;
    }
  }, { passive: true });
  vp.addEventListener('touchend', e => {
    if (touch && touch.moved < 10) clickProbe(touch.x, touch.y);
    touch = null;
  });

  // 顶栏
  el('btnPause').onclick = () => MAIN.setPaused(!MAIN.paused);
  el('btnStep').onclick = () => { tyStep(8); const ev = tyEventsDrain(); if (ev.length) uiPushEvents(ev); };
  document.querySelectorAll('#speedRow .seg-btn').forEach(b => {
    b.onclick = () => MAIN.setSpeed(parseFloat(b.dataset.speed));
  });
  document.querySelectorAll('#lensRow .lens-btn').forEach(b => {
    b.onclick = () => setLens(+b.dataset.lens);
  });
  el('btnFull').onclick = () => {
    if (!document.fullscreenElement) document.documentElement.requestFullscreen();
    else document.exitFullscreen();
  };
  el('btnShot').onclick = screenshot;
  el('btnRegen').onclick = regenWorld;
  el('seedInput').onkeydown = e => { if (e.key === 'Enter') regenWorld(); };
  el('btnDev').onclick = () => devToggle();
  el('btnDevClose').onclick = () => devToggle(false);
  el('btnCopilot').onclick = () => {
    const p = el('copilotPanel');
    p.classList.toggle('hidden');
    el('btnCopilot').classList.toggle('on', !p.classList.contains('hidden'));
  };
  document.querySelectorAll('#inspectorTabs .itab').forEach(b => {
    b.onclick = () => uiSetTab(b.dataset.tab);
  });
  document.querySelectorAll('#devTabs .dtab').forEach(b => {
    b.onclick = () => devSetTab(b.dataset.dtab);
  });
  el('minimap').onclick = minimapJump;
  // 存档
  el('btnSaveWorld').onclick = () => {
    const text = tySave();
    const blob = new Blob([text], { type: 'application/json' });
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = `tianyan-${MAIN.lastStats?.year ?? 1}年.json`;
    a.click();
    hint('世界已存档', 1600);
  };
  el('fileLoad').onchange = async e => {
    const f = e.target.files[0];
    if (!f) return;
    const text = await f.text();
    const r = tyLoad(text);
    el('saveModal').classList.add('hidden');
    if (r === 0) { initRender(); setLens(0); hint('世界已载入', 1600); }
    else hint('载入失败', 2000);
  };
  el('saveClose').onclick = () => el('saveModal').classList.add('hidden');
  window.addEventListener('keydown', e => {
    if (e.key === 'v' || e.key === 'V') el('saveModal').classList.remove('hidden');
  });

  // 快捷键
  window.addEventListener('keydown', e => {
    if (e.target.tagName === 'INPUT' || e.target.tagName === 'SELECT') return;
    switch (e.key) {
      case ' ': e.preventDefault(); MAIN.setPaused(!MAIN.paused); break;
      case '.': tyStep(8); break;
      case 'f': case 'F': el('btnFull').click(); break;
      case 's': case 'S': screenshot(); break;
      case 'c': case 'C': el('btnCopilot').click(); break;
      case 'd': case 'D': devToggle(); break;
      case 'h': case 'H': document.body.classList.toggle('hide-left'); document.body.classList.toggle('hide-right'); break;
      case 'l': case 'L': { const cur = (R.lens + 1) % 5; setLens(cur); break; }
      case '+': case '=': zoomAt(innerWidth / 2, innerHeight / 2, 1.25); break;
      case '-': zoomAt(innerWidth / 2, innerHeight / 2, 1 / 1.25); break;
      case 'ArrowLeft': panBy(80, 0); break;
      case 'ArrowRight': panBy(-80, 0); break;
      case 'ArrowUp': panBy(0, 80); break;
      case 'ArrowDown': panBy(0, -80); break;
    }
  });
  window.addEventListener('resize', () => { resizeFx(); applyCamera(); });
  window.addEventListener('visibilitychange', () => {
    if (document.hidden) { MAIN._wasPaused = MAIN.paused; MAIN.setPaused(true); }
    else if (MAIN._wasPaused === false) MAIN.setPaused(false);
  });
  // 智能自适应折叠
  document.body.classList.add('auto-fold');
}

MAIN.setPaused = function (p) {
  MAIN.paused = p;
  el('btnPause').textContent = p ? '▶' : '⏸';
};
MAIN.setSpeed = function (sp) {
  MAIN.speed = sp;
  document.querySelectorAll('#speedRow .seg-btn').forEach(b => {
    b.classList.toggle('active', parseFloat(b.dataset.speed) === sp);
  });
};

function setLens(i) {
  tyLens(i);
  R.lens = i;
  R.dirtyTerrain = true;
  document.querySelectorAll('#lensRow .lens-btn').forEach(b => {
    b.classList.toggle('active', +b.dataset.lens === i);
  });
}

function clickProbe(sx, sy) {
  const w = screenToWorld(sx, sy);
  const x = Math.floor(w.x), y = Math.floor(w.y);
  if (x < 0 || y < 0 || x >= TY.w || y >= TY.h) return;
  R.selected = { type: 'tile', x, y };
  uiInspectTile(x, y);
  // 放大时优先探民（The Human Box 之民可直接点选）
  if (R.cam.s >= 5) {
    const a = tyQuery({ op: 'agent_at', x: w.x, y: w.y });
    if (a && a.id !== undefined && !a.error) {
      R.selected = { type: 'agent', x: a.x, y: a.y, id: a.id };
      uiInspectAgent(a.id);
      return;
    }
  }
  // 点击聚落则观邑
  for (const s of MAIN.settlementsCache) {
    if (Math.abs(s.x - x) <= 2 && Math.abs(s.y - y) <= 2) {
      R.selected = { type: 'settle', x: s.x, y: s.y, id: s.id };
      uiInspectSettle(s.id);
      return;
    }
  }
}

function regenWorld() {
  let seed = parseInt(el('seedInput').value, 10);
  if (isNaN(seed)) seed = (Math.random() * 2147483647) | 0;
  el('seedInput').value = String(seed);
  tyInit(seed, TY.w || 256, TY.h || 160);
  initRender();
  setLens(0);
  UI.chronLog = [];
  UI.hist = { pop: [], civs: [], tech: [], well: [] };
  el('tickerInner').innerHTML = '';
  hint('天演重开 · 万物并作', 1600);
}

function screenshot() {
  const c = document.createElement('canvas');
  c.width = innerWidth * devicePixelRatio;
  c.height = innerHeight * devicePixelRatio;
  const ctx = c.getContext('2d');
  ctx.fillStyle = '#0c0e12';
  ctx.fillRect(0, 0, c.width, c.height);
  const world = el('world');
  const wc = document.createElement('canvas');
  wc.width = TY.w * 2; wc.height = TY.h * 2;
  const wctx = wc.getContext('2d');
  wctx.imageSmoothingEnabled = false;
  wctx.drawImage(el('terrain'), 0, 0, wc.width, wc.height);
  wctx.drawImage(el('overlay'), 0, 0, wc.width, wc.height);
  ctx.drawImage(wc,
    R.cam.ox * devicePixelRatio, R.cam.oy * devicePixelRatio,
    TY.w * R.cam.s * devicePixelRatio, TY.h * R.cam.s * devicePixelRatio);
  ctx.drawImage(el('fx'), 0, 0);
  // 印章
  ctx.fillStyle = 'rgba(179,64,47,0.9)';
  ctx.fillRect(c.width - 140, c.height - 140, 90, 90);
  ctx.fillStyle = '#e8dcc0';
  ctx.font = `${44 * devicePixelRatio}px "STKaiti","KaiTi",serif`;
  ctx.fillText('天演', c.width - 132, c.height - 82);
  ctx.font = `${15 * devicePixelRatio}px "STKaiti","KaiTi",serif`;
  ctx.fillText(`天历 ${MAIN.lastStats?.year ?? 1} 年 · ${tyFingerprint().slice(0, 12)}`, c.width - 132, c.height - 52);
  const a = document.createElement('a');
  a.download = `tianyan-${MAIN.lastStats?.year ?? 1}年.png`;
  a.href = c.toDataURL('image/png');
  a.click();
  hint('快照已存', 1400);
}

boot();
