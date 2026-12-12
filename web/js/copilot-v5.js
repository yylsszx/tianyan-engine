/* 司天监 Copilot —— 标准工具调用智能体
   - Provider 可插拔：任意 OpenAI 兼容接口（GLM/DeepSeek/Moonshot/OpenAI/Ollama…）
   - 未接入时由内建离线分析师基于真实引擎数据工作（规则引擎，不假装是 LLM）
   - 工具集直接绑定 WASM ABI —— 每一次工具调用都是对真实模拟的读取或操作 */

const CP = {
  cfg: { mode: 'offline', baseUrl: '', apiKey: '', model: '' },
  history: [],           // LLM 对话历史
  busy: false,
};


/* ============ 工具定义（对 LLM 暴露的函数清单） ============ */

const TOOLS = [
  {
    type: 'function', function: {
      name: 'get_stats', description: '获取世界总览：年代/纪元/人口/邦国数/聚落数/发明数/战争数/熵/基尼/幸福度/各邦国列表',
      parameters: { type: 'object', properties: {}, required: [] },
    }
  },
  {
    type: 'function', function: {
      name: 'get_civ', description: '获取某邦国详情：文化/发明列表/聚落列表/民智神经网络训练状态',
      parameters: { type: 'object', properties: { id: { type: 'number', description: '邦国 id' } }, required: ['id'] },
    }
  },
  {
    type: 'function', function: {
      name: 'get_tile', description: '查询地图格子：生境/高度/温湿/五行资源/归属邦国与声称强度',
      parameters: { type: 'object', properties: { x: { type: 'number' }, y: { type: 'number' } }, required: ['x', 'y'] },
    }
  },
  {
    type: 'function', function: {
      name: 'get_events', description: '获取最近编年史事件',
      parameters: { type: 'object', properties: { n: { type: 'number', description: '条数，默认 12' } }, required: [] },
    }
  },
  {
    type: 'function', function: {
      name: 'get_nn', description: '获取三层联邦神经网络总览：各邦民智参数量/损失(策略/价值/世界模型)/梯度范数/经验数',
      parameters: { type: 'object', properties: {}, required: [] },
    }
  },
  {
    type: 'function', function: {
      name: 'sim_control', description: '控制模拟：暂停/继续/调速/单步',
      parameters: { type: 'object', properties: { action: { type: 'string', enum: ['pause', 'resume', 'speed', 'step'] }, value: { type: 'number', description: 'speed 时为倍率(0.5-64)，step 时为步数' } }, required: ['action'] },
    }
  },
  {
    type: 'function', function: {
      name: 'lens', description: '切换地图透镜：0地势 1形势 2沃土 3货殖 4灵枢(神经网络视图)',
      parameters: { type: 'object', properties: { id: { type: 'number' } }, required: ['id'] },
    }
  },
  {
    type: 'function', function: {
      name: 'focus', description: '把镜头移到世界坐标',
      parameters: { type: 'object', properties: { x: { type: 'number' }, y: { type: 'number' } }, required: ['x', 'y'] },
    }
  },
];

/* ============ 工具实现（真实 ABI 绑定） ============ */

async function toolExec(name, args) {
  switch (name) {
    case 'get_stats': return tyQuery({ op: 'stats' });
    case 'get_civ': return tyQuery({ op: 'civ', id: args.id ?? 0 });
    case 'get_tile': return tyQuery({ op: 'tile', x: args.x ?? 0, y: args.y ?? 0 });
    case 'get_events': return tyQuery({ op: 'events', n: args.n ?? 12 });
    case 'get_nn': return tyQuery({ op: 'nn' });
    case 'sim_control': {
      if (args.action === 'pause') { MAIN.setPaused(true); return { ok: true, paused: true }; }
      if (args.action === 'resume') { MAIN.setPaused(false); return { ok: true, paused: false }; }
      if (args.action === 'speed') { MAIN.setSpeed(args.value ?? 4); return { ok: true, speed: MAIN.speed }; }
      if (args.action === 'step') { tyStep(args.value ?? 32); return { ok: true }; }
      return { error: 'unknown action' };
    }
    case 'lens': { setLens(args.id ?? 0); return { ok: true, lens: args.id ?? 0 }; }
    case 'focus': { centerOn(args.x ?? 0, args.y ?? 0, Math.max(R.cam.s, 2.5)); return { ok: true }; }
    default: return { error: 'unknown tool' };
  }
}

/* ============ 界面 ============ */

function cpInit() {
  const saved = localStorage.getItem('ty-copilot');
  if (saved) { try { CP.cfg = { ...CP.cfg, ...JSON.parse(saved) }; } catch (e) {} }
  el('copilotMode').textContent = CP.cfg.mode === 'openai' ? (CP.cfg.model || '在线') : '离线';
  el('btnCopilotCfg').onclick = cpOpenCfg;
  el('btnCopilotClose').onclick = () => el('copilotPanel').classList.add('hidden');
  el('chatSend').onclick = cpSend;
  el('chatInput').onkeydown = e => { if (e.key === 'Enter') cpSend(); };
  el('cpSave').onclick = () => {
    CP.cfg = {
      mode: el('cpMode').value,
      baseUrl: el('cpBase').value.trim(),
      apiKey: el('cpKey').value.trim(),
      model: el('cpModel').value.trim(),
    };
    localStorage.setItem('ty-copilot', JSON.stringify(CP.cfg));
    el('copilotCfgModal').classList.add('hidden');
    el('copilotMode').textContent = CP.cfg.mode === 'openai' ? (CP.cfg.model || '在线') : '离线';
    cpMsg('sys', `已接入${CP.cfg.mode === 'openai' ? ' ' + CP.cfg.model : '内建离线分析师'}。`);
  };
  el('cpClose').onclick = () => el('copilotCfgModal').classList.add('hidden');
  // 快捷提问
  const quick = ['分析当前局势', '谁最可能崛起', '神经学习状况', '近期大事', '给我研究建议'];
  el('copilotToolRow').innerHTML = quick.map(q => `<button class="tool-quick" data-q="${q}">${q}</button>`).join('');
  el('copilotToolRow').querySelectorAll('.tool-quick').forEach(b => {
    b.onclick = () => { el('chatInput').value = b.dataset.q; cpSend(); };
  });
  cpMsg('sys', '司天监既位。可问局势、邦国、战争、神经网络学习之事；亦可命我调速、换透镜、聚焦某处。');
}

function cpOpenCfg() {
  el('cpMode').value = CP.cfg.mode;
  el('cpBase').value = CP.cfg.baseUrl;
  el('cpKey').value = CP.cfg.apiKey;
  el('cpModel').value = CP.cfg.model;
  el('copilotCfgModal').classList.remove('hidden');
}

function cpMsg(role, text, tools) {
  const log = el('chatLog');
  const div = document.createElement('div');
  div.className = `msg ${role}`;
  div.textContent = text;
  if (tools && tools.length) {
    const chips = document.createElement('div');
    chips.innerHTML = tools.map(t => `<span class="tool-chip" data-tool="${t.name}" data-args='${JSON.stringify(t.args).replace(/'/g, '&#39;')}'>${t.name}()</span>`).join('');
    chips.querySelectorAll('.tool-chip').forEach(c => {
      c.onclick = async () => {
        const r = await toolExec(c.dataset.tool, JSON.parse(c.dataset.args || '{}'));
        cpMsg('sys', `→ ${c.dataset.tool}：${JSON.stringify(r).slice(0, 220)}…`);
      };
    });
    div.appendChild(chips);
  }
  log.appendChild(div);
  log.scrollTop = log.scrollHeight;
  if (role === 'user' || role === 'ai') CP.history.push({ role, content: text });
}

/* ============ 主入口 ============ */

async function cpSend() {
  const input = el('chatInput');
  const q = input.value.trim();
  if (!q || CP.busy) return;
  input.value = '';
  cpMsg('user', q);
  CP.busy = true;
  try {
    if (CP.cfg.mode === 'openai' && CP.cfg.baseUrl) await cpLlm(q);
    else await cpOffline(q);
  } catch (err) {
    cpMsg('sys', `接口异常：${err.message}。已回退离线分析师。`);
    await cpOffline(q);
  }
  CP.busy = false;
}

/* ============ 离线分析师（规则引擎 · 真实数据） ============ */

async function cpOffline(q) {
  const stats = await toolExec('get_stats', {});
  const nn = await toolExec('get_nn', {});
  const events = (await toolExec('get_events', { n: 24 })).events || [];
  const s = q.toLowerCase();
  const usedTools = [
    { name: 'get_stats', args: {} },
    { name: 'get_nn', args: {} },
    { name: 'get_events', args: { n: 24 } },
  ];

  // 局势总览
  const trend = (arr, k = 40) => {
    if (arr.length < k + 4) return 0;
    const now = arr.slice(-k).reduce((a, b) => a + b, 0) / k;
    const old = arr.slice(-k * 2, -k).reduce((a, b) => a + b, 0) / k || now;
    return (now - old) / Math.max(old, 1);
  };
  const popT = trend(UI.hist.pop);
  const wellT = trend(UI.hist.well);
  const techT = trend(UI.hist.tech);
  const civs = stats.civList || [];
  const top = civs.slice().sort((a, b) => b.pop - a.pop)[0] || { name: '无', pop: 0 };
  const wars = events.filter(e => e.k === 3);
  const innovations = events.filter(e => e.k === 2);
  const founds = events.filter(e => e.k === 1);
  const ext = events.filter(e => e.k === 8);
  const nnCivs = nn.civs || [];
  const wm = nnCivs.length ? (nnCivs.reduce((a, c) => a + c.wm, 0) / nnCivs.length) : 0;
  const ent = nnCivs.length ? (nnCivs.reduce((a, c) => a + c.ent, 0) / nnCivs.length) : 0;

  let reply;
  const isAtWar = stats.wars > 0;
  if (s.includes('神经') || s.includes('学习') || s.includes('网络')) {
    reply = [
      `【神经总览】三层联邦网络俱在运转：`,
      `· 民智 L0：${nnCivs.map(c => `${c.name} ${c.brainParams}参数(策略损失${c.pg.toFixed(3)})`).join('；')}`,
      `· 落之识 L1 合计 ${nn.settleNetParams} 参数；邦国之魂 L2 各邦 ${nnCivs.length} 份。`,
      `· 世界模型平均损失 ${wm.toFixed(4)}（回归：预测下一观测与回报）；平均策略熵 ${ent.toFixed(3)}（探索保留）。`,
      `· 训练节奏：每 ${nn.hyper.trainEvery} tick 真实反传一批（${nn.hyper.batch}×${nn.hyper.epochs}），每 ${nn.hyper.syncEvery} tick 文化灌注（α=${nn.hyper.syncAlpha}）。`,
      popT < -0.08 ? `· 注意：人口下行期，策略正被生存压力筛选。` : `· 损失曲线见左下图表——策略/价值/世界模型三线皆真实梯度。`,
    ].join('\n');
  } else if (s.includes('战') || isAtWar && s.includes('局')) {
    reply = [
      `【兵事】当前 ${stats.wars} 起战争在进行。近事：`,
      wars.slice(-5).map(e => `· ${e.text}`).join('\n') || '· 近期无战事。',
      `· 战意由边境摩擦累积（文化距离放大），野战折损与夺地见编年史。`,
    ].join('\n');
  } else if (s.includes('崛起') || s.includes('最强') || s.includes('谁')) {
    const civ = await toolExec('get_civ', { id: top.id });
    reply = [
      `【鼎甲】当前以 ${top.name} 为盛：${top.pop}民、${top.terr}疆、${top.tech}作。`,
      `· 文化：勇${civ.culture[0].toFixed(2)} 仁${civ.culture[1].toFixed(2)} 工${civ.culture[2].toFixed(2)} 祀${civ.culture[3].toFixed(2)} 商${civ.culture[4].toFixed(2)} 学${civ.culture[5].toFixed(2)}。`,
      `· 发明：${(civ.techs || []).slice(-8).join('、') || '尚无'}。`,
      `· 民智网络 ${civ.brain.params} 参数，经验 ${civ.brain.replay} 条，${civ.atWar ? '交战中' : '承平'}。`,
      top.terr > stats.terrCells * 0.4 ? `· 领土已逾天下四成，若续则入「大同」。` : `· 疆域占天下 ${((top.terr / Math.max(stats.terrCells, 1)) * 100).toFixed(0)}%。`,
    ].join('\n');
  } else if (s.includes('建议') || s.includes('研究')) {
    const suggestions = [
      `其一：增速调至 8× 观察百年尺度兴衰；用「灵枢」透镜看贸易突触网。`,
      `其二：改 sim.war_heat 或 sim.fertility 再重演，比较演化路径差异（种子确定可复现）。`,
      `其三：在「底层」页取状态指纹做回归对照；导出 JSONL 做批量扫描（ty-cli --jsonl）。`,
      `其四：观察神经损失：世界模型 wm 应随文明延续而下降——那是真实学习。`,
    ].join('\n');
    reply = `【献策】${suggestions}`;
  } else {
    // 总览
    reply = [
      `【观复】天历 ${stats.year} 年，天下入${ERA_NAMES[stats.era]}之世。`,
      `· 民 ${stats.pop}（峰值 ${stats.peak}），邦国 ${stats.civs}，邑 ${stats.settles}，作 ${stats.tech}，战 ${stats.wars}。`,
      `· 稔度（平均幸福）${stats.well.toFixed(2)}${wellT < -0.05 ? '（趋降，恐有生计之艰）' : ''}；人口${popT > 0.03 ? `增（${(popT * 100).toFixed(1)}%/样本窗）` : popT < -0.03 ? `减（${(popT * 100).toFixed(1)}%）` : '平'}。`,
      `· 邦国分布熵 ${stats.entropy.toFixed(2)}（${stats.entropy < 0.3 ? '一家独大之势' : '群雄并立'}）；疆域基尼 ${stats.gini.toFixed(2)}。`,
      `· 近 ${innovations.length} 项发明、${founds.length} 筑邑、${wars.length} 战、${ext.length} 亡国。`,
      `· 贸易突触 ${stats.edges ? stats.edges.length : 0} 条，联邦训练记录 ${stats.losses} 条。`,
      `如欲细究，可再问：「${(civs[0] || { name: '某邦' }).name} 近况」「神经学习状况」「谁最可能崛起」。`,
    ].join('\n');
  }
  cpMsg('ai', reply, usedTools);
}

/* ============ LLM 智能体（tool-use 循环） ============ */

async function cpLlm(q) {
  const sys = `你是「天演」涌现文明研究引擎的司天监：基于工具返回的真实模拟数据作答，用中文，言简而具数。可调用工具读取世界。天历 ${MAIN.lastStats?.year ?? '?'} 年。数据之外不臆造。`;
  const msgs = [{ role: 'system', content: sys }, ...CP.history.slice(-10)];
  const tools = [];
  for (let round = 0; round < 7; round++) {
    const res = await fetch(CP.cfg.baseUrl.replace(/\/$/, '') + '/chat/completions', {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        ...(CP.cfg.apiKey ? { Authorization: `Bearer ${CP.cfg.apiKey}` } : {}),
      },
      body: JSON.stringify({ model: CP.cfg.model, messages: msgs, tools: TOOLS, temperature: 0.6 }),
    });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const data = await res.json();
    const m = data.choices[0].message;
    if (m.tool_calls && m.tool_calls.length) {
      msgs.push(m);
      for (const tc of m.tool_calls) {
        const fn = tc.function.name;
        const args = JSON.parse(tc.function.arguments || '{}');
        const out = await toolExec(fn, args);
        tools.push({ name: fn, args });
        msgs.push({ role: 'tool', tool_call_id: tc.id, content: JSON.stringify(out).slice(0, 3000) });
      }
      continue;
    }
    cpMsg('ai', m.content || '（无言）', tools);
    return;
  }
  cpMsg('sys', '工具轮次已尽。');
}
