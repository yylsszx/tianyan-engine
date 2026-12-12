/* 天演 WASM 桥 —— 裸 ABI 零拷贝视图
   规则：wasm 内存可能增长，视图必须在每次 wasm 调用后重建。 */

const TY = {
  exports: null,
  memory: null,
  views: {},
  w: 0, h: 0,
};

async function tyBoot(wasmPath) {
  const resp = await fetch(wasmPath);
  const bytes = await resp.arrayBuffer();
  const { instance } = await WebAssembly.instantiate(bytes, {});
  TY.exports = instance.exports;
  TY.memory = instance.exports.memory;
  return TY.exports;
}

/* 重建全部视图（每次 wasm 调用后调用；开销极低） */
function tyRefresh() {
  const e = TY.exports, mem = TY.memory.buffer;
  const hdr = new DataView(mem, e.ty_header(), 64);
  TY.w = hdr.getUint32(8, true);
  TY.h = hdr.getUint32(12, true);
  const n = TY.w * TY.h;
  TY.views = {
    header: hdr,
    terrain: new Uint8ClampedArray(mem, e.ty_ptr_terrain(), n * 4),
    territory: new Uint16Array(mem, e.ty_ptr_territory(), n),
    claim: new Uint8Array(mem, e.ty_ptr_claim(), n),
    agentPos: new Float32Array(mem, e.ty_ptr_agents(), 4096 * 2),
    agentAux: new Uint8Array(mem, e.ty_ptr_agents_aux(), 4096 * 8),
    settleRaw: new Uint8Array(mem, e.ty_ptr_settlements(), 512 * 72),
    metrics: new Float32Array(mem, e.ty_ptr_metrics(), 32),
    lossesRaw: new Uint8Array(mem, e.ty_ptr_losses(), 1024 * 32),
    thoughtsRaw: new Uint8Array(mem, e.ty_ptr_thoughts(), 256 * 40),
    wolfPos: new Float32Array(mem, e.ty_ptr_wolves(), 256 * 2),
  };
}

function tyHeader() {
  const h = TY.views.header;
  return {
    magic: h.getUint32(0, true),
    version: h.getUint32(4, true),
    w: h.getUint32(8, true),
    h: h.getUint32(12, true),
    agents: h.getUint32(16, true),
    settleCount: h.getUint32(20, true),
    civCount: h.getUint32(24, true),
    lossCount: h.getUint32(28, true),
    pendingEvents: h.getUint32(32, true),
    lens: h.getUint32(36, true),
    status: h.getUint32(40, true),
    wolfCount: h.getUint32(44, true),
    thoughtCount: h.getUint32(48, true),
    tick: h.getUint32(52, true),
  };
}

/* 心声（40B 记录：id u32 + x f32 + y f32 + 24B utf8 + len u8） */
function tyThoughts() {
  const raw = TY.views.thoughtsRaw;
  const dv = new DataView(raw.buffer, raw.byteOffset, raw.byteLength);
  const n = tyHeader().thoughtCount;
  const dec = new TextDecoder();
  const out = [];
  for (let i = 0; i < Math.min(n, 256); i++) {
    const b = i * 40;
    const len = raw[b + 36];
    out.push({
      id: dv.getUint32(b, true),
      x: dv.getFloat32(b + 4, true),
      y: dv.getFloat32(b + 8, true),
      text: dec.decode(raw.subarray(b + 12, b + 12 + len)),
    });
  }
  return out;
}

function tyWolves() {
  const w = TY.views.wolfPos;
  const n = tyHeader().wolfCount;
  const out = [];
  for (let i = 0; i < Math.min(n, 256); i++) {
    out.push({ x: w[i * 2], y: w[i * 2 + 1] });
  }
  return out;
}

async function tyInit(seed, w, h) {
  TY.exports.ty_init(BigInt(seed >>> 0), w, h);
  tyRefresh();
  return tyHeader();
}

function tyStep(n) {
  TY.exports.ty_step(n | 0);
  tyRefresh();
}

function tyLens(i) {
  TY.exports.ty_lens(i | 0);
  tyRefresh();
}

function tyRegenerate() {
  TY.exports.ty_regenerate();
  tyRefresh();
}

function tyFingerprint() {
  return TY.exports.ty_fingerprint().toString(16);
}

/* —— JSON 通道（查询/参数/存档共用 scratch） —— */
const _enc = new TextEncoder();
const _dec = new TextDecoder();

function tyJsonCall(fnName, obj) {
  const json = typeof obj === 'string' ? obj : JSON.stringify(obj);
  const bytes = _enc.encode(json);
  const inPtr = TY.exports.ty_scratch_in_ptr();
  const mem = new Uint8Array(TY.memory.buffer, inPtr, bytes.length);
  mem.set(bytes);
  const len = TY.exports[fnName](inPtr, bytes.length);
  const outLen = TY.exports.ty_scratch_len() | 0;
  const outPtr = TY.exports.ty_scratch_ptr();
  const outBytes = new Uint8Array(TY.memory.buffer, outPtr, outLen);
  const text = _dec.decode(outBytes.subarray(0, Math.min(outLen, len)));
  tyRefresh();
  return text;
}

function tyQuery(op) { return JSON.parse(tyJsonCall('ty_query', op)); }

function tyEventsDrain() {
  const n = TY.exports.ty_events_drain();
  if (n === 0) return [];
  const outLen = TY.exports.ty_scratch_len() | 0;
  const outPtr = TY.exports.ty_scratch_ptr();
  const outBytes = new Uint8Array(TY.memory.buffer, outPtr, outLen);
  const text = _dec.decode(outBytes.subarray(0, Math.min(outLen, n)));
  tyRefresh();
  try { return JSON.parse(text); } catch (e) { return []; }
}

function tyParamsGet() { return JSON.parse(tyJsonCall('ty_get_params', '')); }

function tyParamSet(path, value) {
  const obj = {}; obj[path] = value;
  const r = tyJsonCall('ty_set_param', obj);
  tyRefresh();
  return parseInt(r, 10) || 0;
}

function tySave() { return tyJsonCall('ty_save', ''); }

function tyLoad(text) {
  const bytes = _enc.encode(text);
  const inPtr = TY.exports.ty_scratch_in_ptr();
  const mem = new Uint8Array(TY.memory.buffer, inPtr, bytes.length);
  mem.set(bytes);
  const r = TY.exports.ty_load(inPtr, bytes.length) | 0;
  tyRefresh();
  return r;
}

function tyNnWeights(civIdx) { return JSON.parse(tyJsonCall('ty_nn_weights', civIdx)); }

/* —— 开发者指令（宣战/议和/注战意/放狼/大饥/大疫） —— */
function tyDevCmd(cmd) { return JSON.parse(tyJsonCall('ty_dev_cmd', cmd)); }

/* —— 职业分野常量（与 Rust 端一致） —— */
const ROLE_NAMES = ['民', '工', '商', '使', '戍', '征'];
const ROLE_ABROAD = [false, false, true, true, false, true];
const ROLE_COLORS = ['#8a8f9c', '#c07a2f', '#d4a531', '#4f9494', '#3a6ea5', '#d05a45'];

/* —— 结构化读取 —— */
function tyMetrics() {
  const m = TY.views.metrics;
  return {
    pop: m[0] | 0, civs: m[1] | 0, settles: m[2] | 0, tech: m[3] | 0,
    wars: m[4] | 0, entropy: m[5], gini: m[6], well: m[7],
    year: m[8] | 0, era: m[9] | 0, tick: m[10] | 0, peak: m[11] | 0,
    terrCells: m[12] | 0, tradeEdges: m[13] | 0, losses: m[14] | 0,
  };
}

function tySettlements() {
  const raw = TY.views.settleRaw;
  const dv = new DataView(raw.buffer, raw.byteOffset, raw.byteLength);
  const n = tyHeader().settleCount;
  const out = [];
  for (let i = 0; i < n; i++) {
    const b = i * 72;
    out.push({
      id: dv.getUint16(b, true),
      civ: dv.getUint16(b + 2, true),
      x: dv.getFloat32(b + 4, true),
      y: dv.getFloat32(b + 8, true),
      pop: dv.getFloat32(b + 12, true),
      wealth: dv.getFloat32(b + 16, true),
      food: dv.getFloat32(b + 20, true),
      defense: dv.getFloat32(b + 24, true),
      nBuildings: dv.getUint8(b + 28),
      pol: dv.getUint8(b + 29),
      flags: dv.getUint8(b + 30),
      prosperity: dv.getFloat32(b + 32, true),
      deposits: dv.getFloat32(b + 36, true),
      warHeat: dv.getFloat32(b + 40, true),
      culture: [0, 0, 0, 0, 0, 0].map((_, k) => dv.getFloat32(b + 44 + k * 4, true)),
    });
  }
  return out;
}

function tyLosses() {
  const raw = TY.views.lossesRaw;
  const dv = new DataView(raw.buffer, raw.byteOffset, raw.byteLength);
  const n = tyHeader().lossCount;
  const out = [];
  for (let i = 0; i < n; i++) {
    const b = i * 32;
    out.push({
      tick: dv.getUint32(b, true),
      civ: dv.getUint16(b + 4, true),
      pg: dv.getFloat32(b + 8, true),
      v: dv.getFloat32(b + 12, true),
      wm: dv.getFloat32(b + 16, true),
      ent: dv.getFloat32(b + 20, true),
      gnorm: dv.getFloat32(b + 24, true),
    });
  }
  return out;
}

/* 邦国 12 色与中国古典名（与 Rust 端 color 索引一致） */
const CIV_COLORS = [
  ['#c14b3a', '朱砂'], ['#3a6ea5', '群青'], ['#d4a531', '鎏金'], ['#2f8f6b', '松绿'],
  ['#745c9c', '紫藤'], ['#a63a5e', '胭脂'], ['#4f9494', '青碧'], ['#c07a2f', '橘火'],
  ['#9c6b3f', '赭石'], ['#8a8f9c', '玄墨'], ['#b85c76', '玫红'], ['#6c8eb5', '岱蓝'],
];
function civColor(i) { return CIV_COLORS[(i | 0) % 12][0]; }
function civColorName(i) { return CIV_COLORS[(i | 0) % 12][1]; }
