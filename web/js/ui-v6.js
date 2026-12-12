/* 天演智能 UI —— 面板 / 检查器 / 图表 / 史记 / 参数 */

const UI = {
  statsCache: null,
  civsCache: [],
  chronLog: [],
  hist: { pop: [], civs: [], tech: [], well: [] },
  lossHist: [],
  inspectTab: 'geo',
  lastStatsT: 0,
  eraPrev: null,
  chartsDirty: true,
};

const EVENT_KIND_ICON = ['✦', '邑', '作', '战', '盟', '裂', '饥', '疫', '绝', '同', '民', '衢', '仓'];
const ERA_NAMES = ['洪荒', '垦拓', '聚落', '邦国', '争鸣', '典章', '大同', '陵谷'];
const POL_NAMES = ['拓', '守', '商', '祀'];

/* ============ 顶栏与指标 ============ */

function uiUpdateTopbar(stats) {
  el('yearLabel').textContent = stats.year;
  el('popLabel').textContent = fmt(stats.pop);
  el('civsLabel').textContent = stats.civs;
  el('settlesLabel').textContent = stats.settles;
  el('techLabel').textContent = stats.tech;
  el('warsLabel').textContent = stats.wars;
  el('warsLabel').classList.toggle('flash', stats.wars > 0);
  el('wellLabel').textContent = stats.well.toFixed(2);
  el('eraLabel').textContent = ERA_NAMES[stats.era] || '洪荒';
  if (stats.era !== UI.eraPrev) {
    UI.eraPrev = stats.era;
    hint(`天下入${ERA_NAMES[stats.era]}之世`, 2600);
  }
}

/* ============ 邦国列表 ============ */

function uiUpdateCivList(stats) {
  const list = el('civList');
  const rows = stats.civList || [];
  el('civCountBadge').textContent = `${rows.length}`;
  let html = '';
  for (const c of rows) {
    const col = civColor(c.color ?? c.id);
    html += `<div class="civ-row ${c.atWar ? 'war' : ''}" data-civ="${c.id}">
      <span class="civ-dot" style="background:${col};color:${col}"></span>
      <span class="civ-name">${c.name}</span>
      <span class="civ-meta">${fmt(c.pop)}民 · ${c.terr}疆<br>${c.tech}作${c.atWar ? ' <span class="civ-war">交战</span>' : ''}</span>
    </div>`;
  }
  list.innerHTML = html;
  list.querySelectorAll('.civ-row').forEach(r => {
    r.onclick = async () => {
      const id = +r.dataset.civ;
      const detail = await uiInspectCiv(id);
      if (detail && (detail.settles || []).length) {
        const s0 = detail.settles[0];
        centerOn(s0.x, s0.y, Math.max(R.cam.s, 2.5));
      }
    };
  });
}

/* ============ 史记 ============ */

function uiPushEvents(events) {
  if (!events.length) return;
  UI.chronLog.push(...events);
  if (UI.chronLog.length > 400) UI.chronLog.splice(0, UI.chronLog.length - 400);
  const inner = el('tickerInner');
  const items = UI.chronLog.slice(-40).map(e =>
    `<span class="tick-item sev${e.s}" data-x="${e.x}" data-y="${e.y}"><b>[${EVENT_KIND_ICON[e.k] || '·'}]</b>${e.text}</span>`
  ).join('');
  inner.innerHTML = items;
  inner.querySelectorAll('.tick-item').forEach(t => {
    t.onclick = () => centerOn(+t.dataset.x, +t.dataset.y, Math.max(R.cam.s, 3));
  });
  if (R.autoFocus) {
    const big = events.find(e => e.s >= 3 && e.x > 0);
    if (big) centerOn(big.x, big.y, Math.max(R.cam.s, 2.5));
  }
}

function uiRenderChronTab() {
  const body = el('inspectorBody');
  const rows = UI.chronLog.slice().reverse().slice(0, 120).map(e =>
    `<div class="chron-item"><span class="tick">${e.t}</span><span class="ev-${e.s}">${e.text}</span></div>`
  ).join('');
  body.innerHTML = rows || '<div class="kv"><i>尚无大事</i></div>';
}

/* ============ 检查器 ============ */

function uiSetTab(tab) {
  UI.inspectTab = tab;
  document.querySelectorAll('#inspectorTabs .itab').forEach(b => {
    b.classList.toggle('active', b.dataset.tab === tab);
  });
  if (tab === 'chron') uiRenderChronTab();
  else if (tab === 'nn') uiRenderNnTab();
  else if (tab === 'low') uiRenderLowTab();
  else if (R.selected) uiInspectSelection();
  else if (tab === 'civ') uiInspectCiv(0);
  else el('inspectorBody').innerHTML = '<div class="kv"><i>点选地图任意处</i><b>以观之</b></div>';
}

function uiInspectSelection() {
  const sel = R.selected;
  if (!sel) return;
  if (UI.inspectTab === 'geo' || sel.type === 'tile') uiInspectTile(sel.x | 0, sel.y | 0);
}

async function uiInspectTile(x, y) {
  UI.inspectTab = 'geo';
  const d = await tyQuery({ op: 'tile', x, y });
  const body = el('inspectorBody');
  const res = (d.res || []).map((v, i) =>
    `<div class="bar-row"><label>${['金', '木', '水', '火', '土'][i]}</label><div class="bar"><i style="width:${(v * 100).toFixed(0)}%"></i></div><b>${v.toFixed(2)}</b></div>`
  ).join('');
  body.innerHTML = `
    <div class="section-h">地 · ${d.biome}${d.river ? ' · 有川' : ''}</div>
    <div class="kv"><i>坐</i><b>(${d.x}, ${d.y})</b></div>
    <div class="kv"><i>高</i><b>${(d.height * 100).toFixed(0)} 仞</b></div>
    <div class="kv"><i>温</i><b>${(d.temp * 100).toFixed(0)} / 湿 ${(d.moist * 100).toFixed(0)}</b></div>
    <div class="section-h">五行</div>${res}
    ${d.owner >= 0 ? `
    <div class="section-h">属</div>
    <div class="kv"><i>邦</i><b class="gold">${d.civName}</b></div>
    <div class="kv"><i>声称</i><b>${(d.claim * 100).toFixed(0)}%</b></div>` : '<div class="kv"><i>属</i><b>化外之地</b></div>'}
  `;
}

async function uiInspectCiv(id) {
  UI.inspectTab = 'civ';
  document.querySelectorAll('#inspectorTabs .itab').forEach(b => b.classList.toggle('active', b.dataset.tab === 'civ'));
  const c = await tyQuery({ op: 'civ', id });
  const body = el('inspectorBody');
  const cult = (c.culture || []).map((v, i) =>
    `<div class="bar-row"><label>${['勇', '仁', '工', '祀', '商', '学'][i]}</label><div class="bar"><i style="width:${(v * 100).toFixed(0)}%"></i></div><b>${v.toFixed(2)}</b></div>`
  ).join('');
  const techs = (c.techs || []).map(t => `<span class="tech-chip">${t}</span>`).join('') || '<i>无</i>';
  const st = c.customs || {};
  const settles = (c.settles || []).map(s =>
    `<div class="kv" data-settle="${s.id}" style="cursor:pointer"><i>邑</i><b>${s.name} · ${s.pop}民</b></div>`
  ).join('');
  body.innerHTML = `
    <div class="section-h">邦 · ${c.name}${c.atWar ? '（交战中）' : ''}</div>
    <div class="kv"><i>民</i><b>${fmt(c.pop)}</b></div>
    <div class="kv"><i>疆</i><b>${c.terr} 格</b></div>
    <div class="kv"><i>邑</i><b>${(c.settles || []).length}</b></div>
    <div class="kv"><i>立国</i><b>天历 ${Math.max(1, (c.founded / 4) | 0 + 1)} 年</b></div>
    <div class="kv"><i>战史</i><b>${c.warsFought} 起</b></div>
    <div class="kv"><i>邦策</i><b class="gold">${POL_NAMES[c.pol]}</b></div>
    <div class="section-h">文化</div>${cult}
    <div class="section-h">发明（${(c.techs || []).length}）</div><div style="padding:2px 12px">${techs}</div>
    <div class="section-h">民俗 L0（感知键 Q 池 · THB）</div>
    <div class="kv"><i>行数</i><b>${st.rows || 0} 行 · 第 ${st.gen || 0} 代</b></div>
    <div class="kv"><i>策略损失</i><b>${(st.train?.pg ?? 0).toFixed(4)}</b></div>
    <div class="kv"><i>价值损失</i><b>${(st.train?.v ?? 0).toFixed(4)}</b></div>
    <div class="kv"><i>世界模型损失</i><b>${(st.train?.wm ?? 0).toFixed(4)}</b></div>
    <div class="kv"><i>邦国元网 L2</i><b>${(c.civNet?.params ?? 0)} 参数</b></div>
    <div class="section-h">聚落</div>${settles}
  `;
  body.querySelectorAll('[data-settle]').forEach(n => {
    n.onclick = async () => {
      const s = await tyQuery({ op: 'settle', id: +n.dataset.settle });
      centerOn(s.x, s.y, Math.max(R.cam.s, 4));
    };
  });
  return c;
}

async function uiInspectSettle(id) {
  const s = await tyQuery({ op: 'settle', id });
  centerOn(s.x, s.y, Math.max(R.cam.s, 3));
  const body = el('inspectorBody');
  const stock = (s.stock || []).map((v, i) =>
    `<div class="bar-row"><label>${['金', '木', '水', '火', '土'][i]}</label><div class="bar"><i style="width:${Math.min(100, v * 4)}%"></i></div><b>${v.toFixed(1)}</b></div>`
  ).join('');
  body.innerHTML = `
    <div class="section-h">邑 · ${s.name}（${s.civName}）</div>
    <div class="kv"><i>民</i><b>${s.pop}</b></div>
    <div class="kv"><i>富</i><b>${s.wealth.toFixed(1)}</b></div>
    <div class="kv"><i>防</i><b>${s.defense.toFixed(1)}</b></div>
    <div class="kv"><i>繁荣</i><b class="gold">${s.prosperity.toFixed(2)}</b></div>
    <div class="kv"><i>邑策</i><b>${s.polName}</b></div>
    <div class="kv"><i>建筑</i><b>${s.buildings} 座</b></div>
    <div class="kv"><i>疆格</i><b>${s.cells}</b></div>
    <div class="section-h">五行库</div>${stock}
    <div class="kv"><i>落之识 L1</i><b>${s.net.params} 参数 · ${s.net.replay} 经验</b></div>
  `;
}

async function uiRenderNnTab() {
  const nn = await tyQuery({ op: 'nn' });
  const body = el('inspectorBody');
  const civs = (nn.civs || []).map(c => `
    <div class="section-h">${c.name} · 民俗</div>
    <div class="kv"><i>民俗池</i><b>${c.customsRows} 行（第 ${c.customsGen} 代）</b></div>
    <div class="kv"><i>成员 Q 行</i><b>${c.memberQRows} 行</b></div>
    <div class="kv"><i>策略损失</i><b>${(c.pg ?? 0).toFixed(4)}</b></div>
    <div class="kv"><i>价值损失</i><b>${(c.v ?? 0).toFixed(4)}</b></div>
    <div class="kv"><i>世界模型</i><b>${(c.wm ?? 0).toFixed(4)}</b></div>
    <div class="kv"><i>邦国元网 L2</i><b>${c.civNetParams} 参数 · ${c.civReplay} 经验</b></div>
  `).join('');
  body.innerHTML = `
    <div class="section-h">三层联邦神经网络</div>
    ${(nn.levels || []).map(l => `<div class="kv"><i>${l.id}</i><b>${l.name}</b></div>`).join('')}
    <div class="kv"><i>聚落网 L1 合计</i><b class="gold">${nn.settleNetParams} 参数</b></div>
    <div class="kv"><i>损失记录</i><b>${nn.lossHistory} 条</b></div>
    <div class="section-h">超参数</div>
    <div class="kv"><i>lr / γ</i><b>${nn.hyper.lr} / ${nn.hyper.gamma}</b></div>
    <div class="kv"><i>批 / 轮</i><b>${nn.hyper.batch} / ${nn.hyper.epochs}</b></div>
    <div class="kv"><i>训练每 / 灌注每</i><b>${nn.hyper.trainEvery} / ${nn.hyper.syncEvery} tick</b></div>
    <div class="kv"><i>狼群 / 慢轮</i><b>${nn.hyper.wolves ?? 0} 狼 / ${nn.hyper.rota ?? 64} tick</b></div>
    <div class="kv"><i>心声</i><b>${nn.thoughts ?? 0} 条</b></div>
    ${civs}
  `;
}

function heat(vals) {
  const max = Math.max(...vals, 1);
  return vals.map(v => {
    const t = v / max;
    const r = (40 + t * 180) | 0, g = (60 + t * 120) | 0, b = (70 + t * 60) | 0;
    return `<span style="background:rgb(${r},${g},${b})"></span>`;
  }).join('');
}

function uiRenderLowTab() {
  const body = el('inspectorBody');
  const exports = Object.keys(TY.exports || {}).filter(k => k.startsWith('ty_')).join(' ');
  const fps = MAIN.fps.toFixed(0);
  body.innerHTML = `
    <div class="section-h">底层 · 全部开放</div>
    <div class="kv"><i>WASM</i><b>${(513736 / 1024).toFixed(0)} KiB</b></div>
    <div class="kv"><i>线性内存</i><b>${(TY.memory.buffer.byteLength / 1048576).toFixed(1)} MiB</b></div>
    <div class="kv"><i>帧率</i><b>${fps} fps</b></div>
    <div class="kv"><i>tick 耗时</i><b>${MAIN.stepMs.toFixed(2)} ms/tick</b></div>
    <div class="kv"><i>状态指纹</i><b>${tyFingerprint()}</b></div>
    <div class="section-h">导出函数</div>
    <div style="padding:4px 12px;font-family:var(--font-mono);font-size:9px;color:var(--paper-faint);word-break:break-all">${exports}</div>
    <div class="section-h">缓冲区指针</div>
    <div class="kv"><i>terrain</i><b>0x${(TY.exports.ty_ptr_terrain() | 0).toString(16)}</b></div>
    <div class="kv"><i>territory</i><b>0x${(TY.exports.ty_ptr_territory() | 0).toString(16)}</b></div>
    <div class="kv"><i>agents</i><b>0x${(TY.exports.ty_ptr_agents() | 0).toString(16)}</b></div>
    <div class="kv"><i>settlements</i><b>0x${(TY.exports.ty_ptr_settlements() | 0).toString(16)}</b></div>
  `;
}

/* ============ 民之检视（The Human Box 档） ============ */

let _agentPollId = 0;

async function uiInspectAgent(id) {
  _agentPollId = id;
  const body = el('inspectorBody');
  const a = await tyQuery({ op: 'agent', id });
  if (!a || a.error) {
    body.innerHTML = '<div class="kv"><i>斯人已逝</i></div>';
    return;
  }
  centerOn(a.x, a.y, Math.max(R.cam.s, 8));
  const vit = (label, v, color) =>
    `<div class="bar-row"><label>${label}</label><div class="bar"><i style="width:${Math.max(0, v * 100).toFixed(0)}%;background:${color}"></i></div><b>${(v * 100).toFixed(0)}</b></div>`;
  const traits = (a.traits || { names: [], vals: [] });
  const traitRows = (traits.names || []).map((n, i) =>
    `<div class="bar-row"><label>${n}</label><div class="bar"><i style="width:${(traits.vals[i] * 100).toFixed(0)}%;background:#745c9c"></i></div><b>${traits.vals[i].toFixed(2)}</b></div>`
  ).join('');
  const skills = (a.skills || []).map((v, i) =>
    `<div class="bar-row"><label>${(a.skillNames || ['采','斫','圃','渔','兵','医'])[i]}</label><div class="bar"><i style="width:${(v * 100).toFixed(0)}%;background:#2f8f6b"></i></div><b>${v.toFixed(2)}</b></div>`
  ).join('');
  const kin = a.kin || {};
  body.innerHTML = `
    <div class="section-h">民 · ${a.civName}${a.female ? ' ♀' : ' ♂'}${a.pregnant ? ' · 有孕' : ''}${a.awake ? '' : ' · 入眠'}</div>
    <div class="kv thought-kv"><i>心声</i><b class="gold">${a.thought || '—'}</b></div>
    <div class="kv"><i>方今</i><b>${a.lastAct || '—'}</b></div>
    ${a.intent ? `<div class="kv"><i>意图</i><b>${a.intent.purpose} → ${a.intent.arrive}</b></div>` : ''}
    <div class="section-h">体液（The Human Box）</div>
    ${vit('饥', a.energy / 100, '#c17a2f')}
    ${vit('渴', a.hydration / 100, '#3a6ea5')}
    ${vit('健', a.health / 100, '#2f8f6b')}
    ${vit('眠债', 1 - a.sleepDebt / 100, '#8a8f9c')}
    ${vit('惧', a.fear / 100, '#a63a5e')}
    ${vit('疫', 1 - a.infection / 100, '#6c8eb5')}
    <div class="section-h">天演三需</div>
    ${(a.needs || []).map((v, i) => vit((a.needNames || ['归','尊','道'])[i], v, '#d4a531')).join('')}
    <div class="section-h">秉性（六维）</div>${traitRows}
    <div class="section-h">手艺（六门）</div>${skills}
    <div class="section-h">行囊</div>
    <div class="kv"><i>粮</i><b>${a.inventory?.food ?? 0} · 水 ${a.inventory?.water ?? 0} · 薪 ${a.inventory?.wood ?? 0} · 石 ${a.inventory?.stone ?? 0}</b></div>
    <div class="section-h">血缘</div>
    <div class="kv"><i>亲</i><b>母 ${kin.mother || '无'} · 偶 ${kin.partner || '无'} · 子 ${kin.children ?? 0} · 友 ${kin.friends ?? 0}</b></div>
    <div class="kv"><i>孤独</i><b>${a.loneliness}%</b>${a.grief ? ' <span class="civ-war">居丧</span>' : ''}</div>
    <div class="section-h">心智（感知键 Q 表）</div>
    <div class="kv"><i>行数</i><b>${a.qRows} 行 · 试 ${a.qTried} 次</b></div>
    <div class="kv"><i>极值</i><b>${(a.qMax ?? 0).toFixed(3)}</b></div>
    <div class="kv"><i>年齿</i><b>${Math.floor(a.age / 300)} 昼 ${Math.floor((a.age % 300) / 12)} 时 / 寿 ${Math.floor(a.maxAge / 300)} 昼</b></div>
  `;
  // 心声轮询刷新
  setTimeout(async () => {
    if (_agentPollId !== id || UI.inspectTab !== 'agent') return;
    try { await uiInspectAgentRefresh(id); } catch (e) {}
  }, 1200);
}

async function uiInspectAgentRefresh(id) {
  const a = await tyQuery({ op: 'agent', id });
  if (!a || a.error) return;
  const body = el('inspectorBody');
  const tk = body.querySelector('.thought-kv b');
  if (tk) tk.textContent = a.thought || '—';
}

/* ============ 图表 ============ */

function uiDrawCharts() {
  const draw = (canvas, data, color, fill) => {
    const ctx = canvas.getContext('2d');
    const w = canvas.width, h = canvas.height;
    ctx.clearRect(0, 0, w, h);
    if (data.length < 2) return;
    const max = Math.max(...data, 1);
    const min = 0;
    ctx.beginPath();
    for (let i = 0; i < data.length; i++) {
      const x = i / (data.length - 1) * (w - 4) + 2;
      const y = h - 3 - (data[i] - min) / (max - min) * (h - 6);
      if (i === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
    }
    ctx.strokeStyle = color; ctx.lineWidth = 1; ctx.stroke();
    if (fill) {
      ctx.lineTo(w - 2, h - 2); ctx.lineTo(2, h - 2); ctx.closePath();
      ctx.fillStyle = fill; ctx.globalAlpha = 0.18; ctx.fill(); ctx.globalAlpha = 1;
    }
  };
  draw(el('chartPop'), UI.hist.pop.slice(-160), '#c14b3a', '#c14b3a');
  draw(el('chartCiv'), UI.hist.civs.slice(-160), '#3a6ea5', '#3a6ea5');
  draw(el('chartTech'), UI.hist.tech.slice(-160), '#d4a531', '#d4a531');
  draw(el('chartWell'), UI.hist.well.slice(-160), '#2f8f6b', '#2f8f6b');
  // 损失三线
  const lc = el('chartLoss');
  const ctx = lc.getContext('2d');
  const w = lc.width, h = lc.height;
  ctx.clearRect(0, 0, w, h);
  const L = UI.lossHist.slice(-240);
  if (L.length < 2) return;
  const maxV = Math.max(...L.map(l => Math.max(Math.abs(l.pg), Math.abs(l.v), l.wm)), 1e-4);
  const series = [['pg', '#d05a45'], ['v', '#3a6ea5'], ['wm', '#d4a531']];
  for (const [key, color] of series) {
    ctx.beginPath();
    for (let i = 0; i < L.length; i++) {
      const x = i / (L.length - 1) * (w - 4) + 2;
      const y = h - 3 - Math.abs(L[i][key]) / maxV * (h - 6);
      if (i === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
    }
    ctx.strokeStyle = color; ctx.lineWidth = 1; ctx.stroke();
  }
}

function uiSampleHist(stats) {
  UI.hist.pop.push(stats.pop);
  UI.hist.civs.push(stats.civs);
  UI.hist.tech.push(stats.tech);
  UI.hist.well.push(stats.well);
  for (const k in UI.hist) if (UI.hist[k].length > 600) UI.hist[k].shift();
}

/* ============ 参数面板 ============ */

const PARAM_DEFS = {
  sim: [
    ['lifespan', '寿命', 50, 500], ['fertility', '生育率', 0, 0.1],
    ['metabolism', '代谢', 0, 0.05], ['move_speed', '移速', 0.2, 4],
    ['agent_cap', '民上限', 128, 4096], ['innov_base', '发明率', 0, 0.005],
    ['war_heat', '战意增速', 0, 0.3], ['war_decay', '战意衰减', 0.9, 1],
    ['trade_range', '贸易距离', 4, 64], ['famine_p', '天灾率', 0, 0.003],
    ['secede_p', '分裂率', 0, 0.005],
  ],
  nn: [
    ['lr', '学习率', 0.0005, 0.05], ['gamma', '折扣 γ', 0.5, 0.99],
    ['entropy', '熵正则', 0, 0.1], ['batch', '批大小', 8, 128],
    ['epochs', '训练轮', 1, 8], ['train_every', '训练周期', 4, 64],
    ['sync_every', '灌注周期', 4, 128], ['sync_alpha', '灌注强度', 0.05, 1],
  ],
  terr: [
    ['budget_base', '扩张基速', 0, 4], ['budget_pop', '人丁扩张', 0, 0.2],
    ['noise', '边界噪声', 0, 2], ['tendril_p', '触须率', 0, 0.5],
    ['tendril_len', '触须长', 4, 64],
  ],
  world: [
    ['width', '宽', 64, 512], ['height', '高', 64, 320],
    ['sea_level', '海平面', 0.2, 0.7], ['island', '岛屿度', 0, 1],
    ['rivers', '河流数', 0, 80], ['warp', '地形扭曲', 0, 1],
  ],
  sys: [],
};

/* ============ 开发者模式（底层全开） ============ */

const DEV = {
  open: false,
  tab: 'cmd',
  group: 'sim',
  log: [],
};

function devToggle(force) {
  DEV.open = typeof force === 'boolean' ? force : !DEV.open;
  el('devPanel').classList.toggle('hidden', !DEV.open);
  el('btnDev').classList.toggle('on', DEV.open);
  if (DEV.open) devSetTab(DEV.tab);
}

function devSetTab(tab) {
  DEV.tab = tab;
  document.querySelectorAll('#devTabs .dtab').forEach(b => {
    b.classList.toggle('active', b.dataset.dtab === tab);
  });
  ({ cmd: devRenderCmd, params: devRenderParams, probe: devRenderProbe, sys: devRenderSys })[tab]();
}

function devLog(msg, ok = true) {
  const y = (MAIN.lastStats && MAIN.lastStats.year) || 1;
  DEV.log.unshift(`[${y}年] ${msg}`);
  if (DEV.log.length > 30) DEV.log.length = 30;
  const box = el('devLog');
  box.innerHTML = DEV.log.map((m, i) =>
    `<div class="dev-log-line ${i === 0 ? 'new' : ''}">${m}</div>`).join('');
}

function devRun(payload, label) {
  const r = tyDevCmd(JSON.stringify(payload));
  devLog(`${label} → ${r.msg}`, !!r.ok);
  hint(`${label}：${r.msg}`, 2200);
}

/** 指令 tab：六术（宣战/议和/注战意/放狼/降大饥/降大疫）。 */
function devRenderCmd() {
  const body = el('devBody');
  const civs = (MAIN.setStats && MAIN.setStats.civList) || [];
  if (!civs.length) { body.innerHTML = '<div class="hint" style="padding:10px">邦国未成，无从施令。</div>'; return; }
  const opts = civs.map(c => `<option value="${c.idx}">${c.name}</option>`).join('');
  const sel = id => `<select id="${id}" class="dev-sel">${opts}</select>`;
  body.innerHTML = `
    <div class="dev-cmd-grid">
      <div class="dev-cmd-row">
        <span class="dev-cmd-name">宣战</span>${sel('warA')}${sel('warB')}
        <button id="devWar" class="dev-btn red">兴师</button>
      </div>
      <div class="dev-cmd-row">
        <span class="dev-cmd-name">议和</span>${sel('peaceA')}${sel('peaceB')}
        <button id="devPeace" class="dev-btn jade">会盟</button>
      </div>
      <div class="dev-cmd-row">
        <span class="dev-cmd-name">战意</span>${sel('heatA')}${sel('heatB')}
        <input id="heatV" type="number" value="0.5" min="0" max="1" step="0.05" class="dev-num">
        <button id="devHeat" class="dev-btn">注入</button>
      </div>
      <div class="dev-cmd-row">
        <span class="dev-cmd-name">纵狼</span>
        <input id="wolfN" type="number" value="5" min="1" max="40" step="1" class="dev-num">
        <button id="devWolves" class="dev-btn">放狼</button>
      </div>
      <div class="dev-cmd-row">
        <span class="dev-cmd-name">大饥</span>${sel('famCiv')}
        <button id="devFamine" class="dev-btn red">降饥</button>
      </div>
      <div class="dev-cmd-row">
        <span class="dev-cmd-name">大疫</span>${sel('plgCiv')}
        <button id="devPlague" class="dev-btn red">降疫</button>
      </div>
    </div>
    <div class="hint" style="padding:6px 10px">六术皆「天演旨意」：不改规则，只注入事件，史册如实记之。快捷键 D 开关此面板。</div>`;
  const v = id => parseFloat(el(id).value) || 0;
  const u = id => parseInt(el(id).value, 10) || 0;
  el('devWar').onclick = () => devRun({ cmd: 'war', a: u('warA'), b: u('warB') }, '宣战');
  el('devPeace').onclick = () => devRun({ cmd: 'peace', a: u('peaceA'), b: u('peaceB') }, '议和');
  el('devHeat').onclick = () => devRun({ cmd: 'heat', a: u('heatA'), b: u('heatB'), v: v('heatV') }, '注战意');
  el('devWolves').onclick = () => devRun({ cmd: 'wolves', n: u('wolfN') }, '放狼');
  el('devFamine').onclick = () => devRun({ cmd: 'famine', civ: u('famCiv') }, '大饥');
  el('devPlague').onclick = () => devRun({ cmd: 'plague', civ: u('plgCiv') }, '大疫');
}

/** 参数 tab：模拟/灵枢/疆域/世界四组，tyParamSet 即时生效。 */
async function devRenderParams() {
  const body = el('devBody');
  const GROUP_NAMES = { sim: '模拟', nn: '灵枢', terr: '疆域', world: '世界' };
  body.innerHTML = `
    <div class="dev-sub">${Object.keys(GROUP_NAMES).map(g =>
      `<button class="dsub ${g === DEV.group ? 'active' : ''}" data-g="${g}">${GROUP_NAMES[g]}</button>`).join('')}</div>
    <div id="devParamsBody" class="dev-params"></div>`;
  body.querySelectorAll('.dsub').forEach(b => b.onclick = () => { DEV.group = b.dataset.g; devRenderParams(); });
  const cfg = await tyParamsGet();
  const stab = DEV.group;
  const defs = PARAM_DEFS[stab] || [];
  const holder = el('devParamsBody');
  let html = '';
  for (const [key, name, lo, hi] of defs) {
    const val = cfg[stab][key];
    html += `<div class="param-row"><label>${name} <span style="color:var(--paper-faint)">${stab}.${key}</span></label>
      <input type="number" data-key="${stab}.${key}" value="${val}" step="${(hi - lo) / 100}" min="${lo}" max="${hi}"></div>`;
  }
  holder.innerHTML = html;
  holder.querySelectorAll('input').forEach(inp => {
    inp.onchange = () => {
      const val = parseFloat(inp.value);
      if (isNaN(val)) return;
      inp.classList.add('dirty');
      const r = tyParamSet(inp.dataset.key, val);
      inp.classList.remove('dirty');
      if (r === 1) hint('世界类参数已记，点「重演 ⟳」生效', 3000);
      else { hint('已生效', 1200); devLog(`参数 ${inp.dataset.key} = ${val}`, true); }
    };
  });
}

/** 侦查 tab：引擎底层数据实时读数。 */
function devRenderProbe() {
  const body = el('devBody');
  if (!MAIN.lastStats) { body.innerHTML = '<div class="hint" style="padding:10px">引擎未起。</div>'; return; }
  const m = MAIN.lastStats, s = MAIN.setStats || {};
  const wolves = tyWolves().length;
  const fp = tyFingerprint();
  const losses = tyLosses();
  const last = losses.length ? losses[losses.length - 1] : null;
  const rows = [
    ['天历', `${m.year} 年 · tick ${m.tick}`],
    ['天时', `${s.climateName ?? '平纪'}（相位 ${(s.climatePhase ?? 0.5).toFixed(2)}）`],
    ['世界指纹', fp.slice(0, 16)],
    ['民数', `${fmt(m.pop)}（峰值 ${fmt(m.peak)}）`],
    ['邦 / 邑', `${m.civs} / ${m.settles}`],
    ['狼', `${wolves} 匹`],
    ['贸易边', `${m.tradeEdges} 条`],
    ['领土格', `${fmt(m.terrCells)}`],
    ['边防 / 远征', `${s.roleCounts ? s.roleCounts[4] || 0 : 0} 戍 · ${s.expedition ?? 0} 征`],
    ['边防击杀 / 陷邑', `${s.borderKills ?? 0} / ${s.annexations ?? 0}`],
    ['灵枢训练', `${m.losses} 批${last ? `（pg ${last.pg.toFixed(4)} · v ${last.v.toFixed(4)} · gnorm ${last.gnorm.toFixed(3)}）` : ''}`],
    ['邦国天命', (s.civList || []).map(c => `${c.name} ${(c.mandate ?? 0).toFixed(2)}${(c.dynasty ?? 0) > 0 ? `·${c.dynasty}世` : ''}`).join('　') || '—'],
  ];
  body.innerHTML = `<table class="dev-kv">${rows.map(([k, v]) =>
    `<tr><td>${k}</td><td>${v}</td></tr>`).join('')}</table>`;
}

function devRefreshProbe() { if (DEV.open && DEV.tab === 'probe') devRenderProbe(); }

/** 系统 tab：观感开关 + ABI 说明。 */
function devRenderSys() {
  const body = el('devBody');
  body.innerHTML = `
    <div class="dev-params">
    <label class="field"><span>复古滤镜</span><select id="sysFx"><option value="on">开</option><option value="off">关</option></select></label>
    <label class="field"><span>事件自动聚焦</span><select id="sysFocus"><option value="on">开</option><option value="off">关</option></select></label>
    <label class="field"><span>面板自适应折叠</span><select id="sysFold"><option value="on">开</option><option value="off">关</option></select></label>
    <label class="field"><span>天演历上限</span><select id="sysSpeed"><option value="4">1×</option><option value="16">4×</option><option value="64">16×</option><option value="256">⚡64×</option></select></label>
    </div>
    <div class="hint" style="padding:8px 10px">天演是研究引擎：全部状态可经 WASM ABI 读取（见「底层」页与 docs/API.md）。六术指令经 ty_dev_cmd 注入；参数经 ty_get_params / ty_param_set 直改引擎；种子确定可复现。</div>`;
  body.querySelector('#sysFx').value = document.body.classList.contains('no-fx') ? 'off' : 'on';
  body.querySelector('#sysFx').onchange = e => document.body.classList.toggle('no-fx', e.target.value === 'off');
  body.querySelector('#sysFocus').value = R.autoFocus ? 'on' : 'off';
  body.querySelector('#sysFocus').onchange = e => R.autoFocus = e.target.value === 'on';
  body.querySelector('#sysFold').onchange = e => document.body.classList.toggle('auto-fold', e.target.value === 'on');
  body.querySelector('#sysSpeed').onchange = e => MAIN.setSpeed(parseFloat(e.target.value));
}

/* ============ 提示 toast ============ */

let _hintTimer = null;
function hint(text, ms = 1800) {
  const t = el('hintToast');
  t.textContent = text;
  t.classList.add('show');
  clearTimeout(_hintTimer);
  _hintTimer = setTimeout(() => t.classList.remove('show'), ms);
}

function el(id) { return document.getElementById(id); }
function fmt(n) { return n >= 10000 ? (n / 1000).toFixed(1) + '万' : n >= 1000 ? (n / 1000).toFixed(1) + 'k' : String(n | 0); }
