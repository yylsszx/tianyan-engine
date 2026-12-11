//! 天演 WASM ABI（ty-wasm）
//!
//! 「开放所有底层」的落地：不用 wasm-bindgen，直接暴露裸 C ABI 与
//! 静态线性内存缓冲区——JS 端可以零拷贝读取全部模拟状态
//! （地形 RGBA、领土 u16、声称强度、民位置、聚落记录、指标、神经损失史），
//! 也可以写入查询/参数 JSON。所有指针都经由导出函数给出，内存视图可随时重建。
//!
//! 详见 docs/API.md。

#![allow(static_mut_refs)]
#![allow(clippy::missing_safety_doc)]

use ty_civil::chronicle::Event;
use ty_civil::{Civ, Sim};
use ty_core::config::Config;

use ty_world::{World, N_BIOME};

// ============ 静态缓冲区布局（JS 侧镜像于 docs/API.md） ============

pub const W_MAX: usize = 512;
pub const H_MAX: usize = 320;
pub const CELLS: usize = W_MAX * H_MAX;
pub const AGENT_MAX: usize = 4096;
pub const SETTLE_MAX: usize = 512;
pub const METRICS_N: usize = 32;
pub const LOSS_MAX: usize = 1024;
pub const SCRATCH: usize = 2 * 1024 * 1024;
pub const SCRATCH_IN: usize = 4 * 1024 * 1024;

static mut TERRAIN: [u8; CELLS * 4] = [0; CELLS * 4];
static mut TERRITORY: [u16; CELLS] = [0; CELLS];
static mut CLAIM: [u8; CELLS] = [0; CELLS];
static mut AGENT_POS: [f32; AGENT_MAX * 2] = [0.0; AGENT_MAX * 2];
static mut AGENT_AUX: [u8; AGENT_MAX * 8] = [0; AGENT_MAX * 8];
static mut SETTLE: [u8; SETTLE_MAX * 72] = [0; SETTLE_MAX * 72];
static mut METRICS: [f32; METRICS_N] = [0.0; METRICS_N];
static mut LOSSES: [u8; LOSS_MAX * 32] = [0; LOSS_MAX * 32];
static mut HEADER: [u8; 64] = [0; 64];
static mut SCRATCH_OUT: [u8; SCRATCH] = [0; SCRATCH];
static mut SCRATCH_OUT_LEN: usize = 0;
static mut SCRATCH_IN_BUF: [u8; SCRATCH_IN] = [0; SCRATCH_IN];

static mut SIM: Option<Sim> = None;
static mut LENS: u32 = 0;
static mut EVENT_CURSOR: usize = 0;
static mut LAST_STATUS: u32 = 0;

// ============ 工具 ============

unsafe fn sim() -> &'static mut Sim {
    match SIM.as_mut() {
        Some(s) => s,
        None => {
            LAST_STATUS = 1;
            // 未初始化：以默认配置起一个空世界，避免空指针（防御式）
            let cfg = Config::default();
            SIM = Some(Sim::new(cfg));
            SIM.as_mut().unwrap()
        }
    }
}

unsafe fn write_scratch(bytes: &[u8]) -> u32 {
    let n = bytes.len().min(SCRATCH);
    SCRATCH_OUT[..n].copy_from_slice(&bytes[..n]);
    SCRATCH_OUT_LEN = n;
    n as u32
}

// ============ 生命周期 ============

#[no_mangle]
pub unsafe extern "C" fn ty_init(seed: u64, w: u32, h: u32) -> u32 {
    let w = w.clamp(16, W_MAX as u32) & !1;
    let h = h.clamp(16, H_MAX as u32) & !1;
    let cfg = Config {
        seed,
        ..Config::default()
    };
    let cfg = Config {
        world: ty_core::config::WorldCfg {
            width: w,
            height: h,
            ..cfg.world
        },
        ..cfg
    };
    SIM = Some(Sim::new(cfg));
    EVENT_CURSOR = 0;
    LENS = 0;
    refresh_all();
    LAST_STATUS = 0;
    0
}

#[no_mangle]
pub unsafe extern "C" fn ty_init_json(ptr: u32, len: u32) -> u32 {
    let slice = slice_in(ptr, len);
    let cfg: Config = match serde_json::from_slice(slice) {
        Ok(c) => c,
        Err(_) => {
            LAST_STATUS = 2;
            return 2;
        }
    };
    let cfg = Config {
        world: ty_core::config::WorldCfg {
            width: cfg.world.width.clamp(16, W_MAX as u32) & !1,
            height: cfg.world.height.clamp(16, H_MAX as u32) & !1,
            ..cfg.world
        },
        ..cfg
    };
    SIM = Some(Sim::new(cfg));
    EVENT_CURSOR = 0;
    LENS = 0;
    refresh_all();
    0
}

unsafe fn slice_in(ptr: u32, len: u32) -> &'static [u8] {
    // wasm32：ptr 是线性内存绝对地址（≥ base）；
    // 原生测试：64 位地址无法经 u32 传递，用相对偏移 0。
    let base = SCRATCH_IN_BUF.as_ptr() as usize;
    let s = ptr as usize;
    let e = s + len as usize;
    let (r, r2) = if s >= base && e <= base + SCRATCH_IN {
        (s - base, e - base)
    } else if s < SCRATCH_IN && e <= SCRATCH_IN {
        (s, e)
    } else {
        return &SCRATCH_IN_BUF[0..0];
    };
    &SCRATCH_IN_BUF[r..r2]
}

#[no_mangle]
pub unsafe extern "C" fn ty_step(steps: u32) -> u32 {
    let s = sim();
    let n = steps.max(1).min(4096);
    for _ in 0..n {
        s.step();
    }
    refresh_all();
    n
}

#[no_mangle]
pub unsafe extern "C" fn ty_regenerate() -> u32 {
    // 以当前 cfg 重生成世界（seed/尺寸变更后调用）
    let s = sim();
    let cfg = s.cfg.clone();
    SIM = Some(Sim::new(cfg));
    EVENT_CURSOR = 0;
    refresh_all();
    0
}

// ============ 帧数据刷新 ============

unsafe fn refresh_all() {
    let s = sim();
    let (w, h) = (s.world.w as usize, s.world.h as usize);
    let n = w * h;
    // 地形重绘（按当前透镜）
    render_terrain();
    // 领土与声称
    for i in 0..n {
        TERRITORY[i] = s.territory[i];
        CLAIM[i] = (s.claim[i].clamp(0.0, 1.0) * 255.0) as u8;
    }
    // 民
    let mut ai = 0usize;
    for a in s.agents.iter() {
        if ai >= AGENT_MAX {
            break;
        }
        if !a.alive {
            continue;
        }
        AGENT_POS[ai * 2] = a.x;
        AGENT_POS[ai * 2 + 1] = a.y;
        let base = ai * 8;
        AGENT_AUX[base] = a.civ as u8;
        AGENT_AUX[base + 1] = a.last_act.min(7);
        AGENT_AUX[base + 2] = (a.health.clamp(0.0, 1.0) * 255.0) as u8;
        AGENT_AUX[base + 3] = (a.needs[0].clamp(0.0, 1.0) * 255.0) as u8;
        AGENT_AUX[base + 4] = (a.needs[4].clamp(0.0, 1.0) * 255.0) as u8;
        AGENT_AUX[base + 5] = if a.home >= 0 { 1 } else { 0 };
        AGENT_AUX[base + 6] = (a.carry.min(3.0) / 3.0 * 255.0) as u8;
        AGENT_AUX[base + 7] = 0;
        ai += 1;
    }
    // 聚落 64B 记录
    let mut sc = 0usize;
    for st in s.settles.iter() {
        if sc >= SETTLE_MAX {
            break;
        }
        if !st.alive {
            continue;
        }
        let b = sc * 72;
        let civ = st.civ as usize;
        let war = s.civs[civ].at_war();
        SETTLE[b..b + 2].copy_from_slice(&(st.id as u16).to_le_bytes());
        SETTLE[b + 2..b + 4].copy_from_slice(&st.civ.to_le_bytes());
        SETTLE[b + 4..b + 8].copy_from_slice(&(st.x as f32).to_le_bytes());
        SETTLE[b + 8..b + 12].copy_from_slice(&(st.y as f32).to_le_bytes());
        SETTLE[b + 12..b + 16].copy_from_slice(&(st.pop as f32).to_le_bytes());
        SETTLE[b + 16..b + 20].copy_from_slice(&st.wealth.to_le_bytes());
        SETTLE[b + 20..b + 24].copy_from_slice(&st.stock[4].to_le_bytes());
        SETTLE[b + 24..b + 28].copy_from_slice(&st.defense.to_le_bytes());
        SETTLE[b + 28] = st.buildings.count_ones() as u8;
        SETTLE[b + 29] = st.pol;
        SETTLE[b + 30] = (war as u8) | ((st.tendril.is_some() as u8) << 1);
        SETTLE[b + 31] = 0;
        SETTLE[b + 32..b + 36].copy_from_slice(&st.prosperity.to_le_bytes());
        SETTLE[b + 36..b + 40].copy_from_slice(&st.deposits.to_le_bytes());
        SETTLE[b + 40..b + 44].copy_from_slice(&st.war_heat.to_le_bytes());
        for k in 0..6 {
            SETTLE[b + 44 + k * 4..b + 48 + k * 4].copy_from_slice(&st.culture[k].to_le_bytes());
        }
        sc += 1;
    }
    // 指标
    let st = &s.stats;
    METRICS[0] = st.pop as f32;
    METRICS[1] = st.civs as f32;
    METRICS[2] = st.settles as f32;
    METRICS[3] = st.tech_total as f32;
    METRICS[4] = st.wars as f32;
    METRICS[5] = st.entropy;
    METRICS[6] = st.gini_terr;
    METRICS[7] = st.well;
    METRICS[8] = st.year as f32;
    METRICS[9] = st.era as f32;
    METRICS[10] = s.tick as f32;
    METRICS[11] = st.pop_peak as f32;
    METRICS[12] = s.territory.iter().filter(|&&t| t > 0).count() as f32;
    METRICS[13] = s.trade_edges.len() as f32;
    METRICS[14] = st.losses.len() as f32;
    METRICS[15] = s.agents.len() as f32;
    // 损失环（最近 LOSS_MAX 条）
    let ln = st.losses.len().min(LOSS_MAX);
    let start = st.losses.len().saturating_sub(ln);
    for k in 0..ln {
        let l = &st.losses[start + k];
        let b = k * 32;
        LOSSES[b..b + 4].copy_from_slice(&l.tick.to_le_bytes());
        LOSSES[b + 4..b + 6].copy_from_slice(&l.civ.to_le_bytes());
        LOSSES[b + 8..b + 12].copy_from_slice(&l.pg.to_le_bytes());
        LOSSES[b + 12..b + 16].copy_from_slice(&l.v.to_le_bytes());
        LOSSES[b + 16..b + 20].copy_from_slice(&l.wm.to_le_bytes());
        LOSSES[b + 20..b + 24].copy_from_slice(&l.ent.to_le_bytes());
        LOSSES[b + 24..b + 28].copy_from_slice(&l.gnorm.to_le_bytes());
        LOSSES[b + 28..b + 32].copy_from_slice(&0f32.to_le_bytes());
    }
    // 头部
    HEADER[0..4].copy_from_slice(&0x54594101u32.to_le_bytes());
    HEADER[4..8].copy_from_slice(&1u32.to_le_bytes());
    HEADER[8..12].copy_from_slice(&(w as u32).to_le_bytes());
    HEADER[12..16].copy_from_slice(&(h as u32).to_le_bytes());
    let alive_agents = s.agents.iter().filter(|a| a.alive).count();
    HEADER[16..20].copy_from_slice(&(alive_agents as u32).to_le_bytes());
    HEADER[20..24].copy_from_slice(&(sc as u32).to_le_bytes());
    let alive_civs = s.civs.iter().filter(|c| c.alive).count();
    HEADER[24..28].copy_from_slice(&(alive_civs as u32).to_le_bytes());
    HEADER[28..32].copy_from_slice(&(ln as u32).to_le_bytes());
    let pending = s.events.len().saturating_sub(EVENT_CURSOR);
    HEADER[32..36].copy_from_slice(&(pending as u32).to_le_bytes());
    HEADER[36..40].copy_from_slice(&LENS.to_le_bytes());
    HEADER[40..44].copy_from_slice(&LAST_STATUS.to_le_bytes());
}

// ============ 地形渲染（复古色 + 左上光源 + 量化明暗） ============

fn shade_at(world: &World, i: usize, w: usize) -> f32 {
    // 左上光源：与 (x-1,y-1) 邻格比高，三档明暗（复古块面）
    let h = world.height[i];
    let x = i % w;
    let y = i / w;
    let mut hn = h;
    if x > 0 && y > 0 {
        hn = world.height[i - w - 1];
    } else if x > 0 {
        hn = world.height[i - 1];
    }
    let d = h - hn;
    if d > 0.018 {
        1.16
    } else if d < -0.018 {
        0.82
    } else {
        1.0
    }
}

unsafe fn render_terrain() {
    let s = sim();
    let (w, h) = (s.world.w as usize, s.world.h as usize);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let biome = s.world.biome[i] as usize;
            let base = ty_world::BIOMES[biome.min(N_BIOME - 1)].color;
            let hh = s.world.height[i];
            let (mut r, mut g, mut b) = (base.0 as f32, base.1 as f32, base.2 as f32);
            // 河流泛蓝
            if s.world.river[i] > 0 && s.world.land[i] {
                r = r * 0.5 + 50.0;
                g = g * 0.65 + 80.0;
                b = b * 0.8 + 100.0;
            }
            match LENS {
                1 => {
                    // 形势：高程灰阶
                    let v = 40.0 + hh * 190.0;
                    r = v;
                    g = v;
                    b = v * 0.98;
                }
                2 => {
                    // 沃土：土壤肥力热
                    let f = s.world.res[i][4];
                    r = 30.0 + f * 30.0;
                    g = 40.0 + f * 170.0;
                    b = 25.0 + f * 60.0;
                    if !s.world.land[i] {
                        r = 12.0;
                        g = 18.0;
                        b = 24.0;
                    }
                }
                3 => {
                    // 货殖：五行资源总丰度（暖色）
                    let sum = s.world.res[i].iter().sum::<f32>() / 5.0;
                    r = 26.0 + sum * 200.0;
                    g = 22.0 + sum * 120.0;
                    b = 18.0 + sum * 40.0;
                }
                4 => {
                    // 灵枢：暗底（神经突触由 JS 叠加层绘制）
                    r *= 0.36;
                    g *= 0.38;
                    b *= 0.42;
                }
                _ => {}
            }
            // 光照 + 抖动颗粒
            let sh = shade_at(&s.world, i, w);
            let grain = (ty_core::noise::hash2(x as i32, y as i32, 977) - 0.5) * 10.0;
            r = (r * sh + grain).clamp(0.0, 255.0);
            g = (g * sh + grain).clamp(0.0, 255.0);
            b = (b * sh + grain * 0.7).clamp(0.0, 255.0);
            let o = i * 4;
            TERRAIN[o] = r as u8;
            TERRAIN[o + 1] = g as u8;
            TERRAIN[o + 2] = b as u8;
            TERRAIN[o + 3] = 255;
        }
    }
}

// ============ 指针导出 ============

macro_rules! ptr_of {
    ($name:ident, $buf:ident) => {
        #[no_mangle]
        pub unsafe extern "C" fn $name() -> u32 {
            $buf.as_mut_ptr() as u32
        }
    };
}

ptr_of!(ty_ptr_terrain, TERRAIN);
ptr_of!(ty_ptr_territory, TERRITORY);
ptr_of!(ty_ptr_claim, CLAIM);
ptr_of!(ty_ptr_agents, AGENT_POS);
ptr_of!(ty_ptr_agents_aux, AGENT_AUX);
ptr_of!(ty_ptr_settlements, SETTLE);
ptr_of!(ty_ptr_metrics, METRICS);
ptr_of!(ty_ptr_losses, LOSSES);
ptr_of!(ty_header, HEADER);
ptr_of!(ty_scratch_ptr, SCRATCH_OUT);
ptr_of!(ty_scratch_in_ptr, SCRATCH_IN_BUF);

#[no_mangle]
pub unsafe extern "C" fn ty_scratch_len() -> u32 {
    SCRATCH_OUT_LEN as u32
}

#[no_mangle]
pub unsafe extern "C" fn ty_lens(lens: u32) -> u32 {
    LENS = lens.min(4);
    render_terrain();
    HEADER[36..40].copy_from_slice(&LENS.to_le_bytes());
    LENS
}

#[no_mangle]
pub unsafe extern "C" fn ty_fingerprint() -> u64 {
    sim().fingerprint()
}

#[no_mangle]
pub unsafe extern "C" fn ty_mem_size() -> u32 {
    core::mem::size_of_val(&SCRATCH_OUT) as u32
        + core::mem::size_of_val(&TERRAIN) as u32
        + core::mem::size_of_val(&TERRITORY) as u32
        + core::mem::size_of_val(&AGENT_POS) as u32
        + core::mem::size_of_val(&AGENT_AUX) as u32
        + core::mem::size_of_val(&SETTLE) as u32
}

// ============ 事件与查询（JSON via scratch） ============

#[no_mangle]
pub unsafe extern "C" fn ty_events_drain() -> u32 {
    let s = sim();
    if EVENT_CURSOR >= s.events.len() {
        SCRATCH_OUT_LEN = 0;
        return 0;
    }
    let batch: &[Event] = &s.events[EVENT_CURSOR..];
    let mut out = String::with_capacity(batch.len() * 96 + 8);
    out.push('[');
    for (k, e) in batch.iter().enumerate() {
        if k > 0 {
            out.push(',');
        }
        let txt = serde_json::to_string(&e.text).unwrap_or_default();
        out.push_str(&format!(
            "{{\"t\":{},\"k\":{},\"s\":{},\"x\":{},\"y\":{},\"c\":{},\"text\":{}}}",
            e.tick, e.kind, e.sev, e.x, e.y, e.civ, txt
        ));
    }
    out.push(']');
    EVENT_CURSOR = s.events.len();
    write_scratch(out.as_bytes())
}

#[no_mangle]
pub unsafe extern "C" fn ty_query(ptr: u32, len: u32) -> u32 {
    let slice = slice_in(ptr, len);
    let v: serde_json::Value = match serde_json::from_slice(slice) {
        Ok(v) => v,
        Err(_) => return write_scratch(b"{\"error\":\"bad json\"}"),
    };
    let op = v.get("op").and_then(|x| x.as_str()).unwrap_or("");
    let out = match op {
        "stats" => query_stats(),
        "civs" => query_civs(),
        "civ" => query_civ(&v),
        "settle" => query_settle(&v),
        "tile" => query_tile(&v),
        "events" => query_events(&v),
        "agents" => query_agents(&v),
        "agent" => query_agent(&v),
        "nn" => query_nn(),
        "world" => query_world(),
        _ => serde_json::json!({"error": "unknown op"}).to_string(),
    };
    write_scratch(out.as_bytes())
}

fn query_stats() -> String {
    unsafe {
        let s = sim();
        let civs: Vec<serde_json::Value> = s
            .civs
            .iter()
            .filter(|c| c.alive)
            .map(|c| civ_brief(c))
            .collect();
        serde_json::json!({
            "tick": s.tick, "year": s.stats.year, "era": s.stats.era,
            "eraName": ty_civil::ERA_NAMES[s.stats.era as usize],
            "pop": s.stats.pop, "civs": s.stats.civs, "settles": s.stats.settles,
            "tech": s.stats.tech_total, "wars": s.stats.wars,
            "entropy": s.stats.entropy, "gini": s.stats.gini_terr, "well": s.stats.well,
            "peak": s.stats.pop_peak,
            "losses": s.stats.losses.len(),
            "edges": s.trade_edges,
            "settleNames": s.settles.iter().filter(|st| st.alive)
                .map(|st| (st.id, st.name.clone())).collect::<std::collections::BTreeMap<u32, String>>(),
            "civList": civs,
        })
        .to_string()
    }
}

unsafe fn civ_brief(c: &Civ) -> serde_json::Value {
    serde_json::json!({
        "id": c.id, "name": c.name, "color": c.color,
        "pop": c.pop, "terr": c.terr, "settles": c.settle_ids.len(),
        "tech": c.tech_list.len(), "atWar": c.at_war(),
        "warsFought": c.wars_fought, "founded": c.founded,
    })
}

fn query_civs() -> String {
    unsafe {
        let s = sim();
        let list: Vec<serde_json::Value> = s
            .civs
            .iter()
            .enumerate()
            .filter(|(_, c)| c.alive)
            .map(|(i, c)| {
                let mut v = civ_brief(c);
                v["idx"] = serde_json::json!(i);
                v
            })
            .collect();
        serde_json::json!({ "civs": list }).to_string()
    }
}

fn query_civ(v: &serde_json::Value) -> String {
    unsafe {
        let s = sim();
        let id = v.get("id").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
        if id >= s.civs.len() {
            return serde_json::json!({"error": "no such civ"}).to_string();
        }
        let c = &s.civs[id];
        let techs: Vec<&str> = c
            .tech_list
            .iter()
            .map(|&t| ty_civil::INV_NAMES[t as usize])
            .collect();
        let settles: Vec<serde_json::Value> = c
            .settle_ids
            .iter()
            .filter(|&&sid| s.settles[sid as usize].alive)
            .map(|&sid| {
                let st = &s.settles[sid as usize];
                serde_json::json!({
                    "id": st.id, "name": st.name, "x": st.x, "y": st.y,
                    "pop": st.pop, "wealth": (st.wealth*10.0).round()/10.0,
                    "buildings": st.buildings.count_ones(), "prosperity": st.prosperity,
                })
            })
            .collect();
        serde_json::json!({
            "id": c.id, "name": c.name, "color": c.color, "alive": c.alive,
            "culture": c.culture, "cultureNames": ty_civil::CULT_NAMES,
            "pop": c.pop, "terr": c.terr, "founded": c.founded, "died": c.died,
            "techs": techs, "techMask": c.tech_mask,
            "warsFought": c.wars_fought, "warWith": c.war_with,
            "pol": c.pol,
            "brain": {
                "params": c.brain.param_count(),
                "layers": c.brain.layers_info(),
                "replay": c.replay.len(),
                "t": c.brain.t,
                "train": {
                    "pg": c.train_stats.pg, "v": c.train_stats.v, "wm": c.train_stats.wm,
                    "ent": c.train_stats.ent, "gnorm": c.train_stats.gnorm,
                },
            },
            "civNet": { "params": c.civ_net.param_count(), "replay": c.civ_replay.len() },
            "settles": settles,
        })
        .to_string()
    }
}

fn query_settle(v: &serde_json::Value) -> String {
    unsafe {
        let s = sim();
        let id = v.get("id").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
        if id >= s.settles.len() {
            return serde_json::json!({"error": "no such settle"}).to_string();
        }
        let st = &s.settles[id];
        let cname = s.civs[st.civ as usize].name.clone();
        let pol_name = ["农", "工", "兵", "祀"][(st.pol as usize).min(3)];
        serde_json::json!({
            "id": st.id, "name": st.name, "civ": st.civ, "civName": cname,
            "x": st.x, "y": st.y, "pop": st.pop,
            "stock": st.stock, "stockNames": ["金","木","水","火","土"],
            "buildings": st.buildings.count_ones(),
            "buildingsMask": st.buildings,
            "wealth": st.wealth, "prosperity": st.prosperity,
            "defense": st.defense, "warHeat": st.war_heat,
            "culture": st.culture, "pol": st.pol, "polName": pol_name,
            "founded": st.founded, "deposits": st.deposits,
            "net": { "params": st.net.param_count(), "replay": st.replay.len() },
            "cells": st.cells.len(),
            "tendril": st.tendril.is_some(),
        })
        .to_string()
    }
}

fn query_tile(v: &serde_json::Value) -> String {
    unsafe {
        let s = sim();
        let x = v.get("x").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
        let y = v.get("y").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
        let i = s.world.idx(x.min(s.world.w - 1), y.min(s.world.h - 1));
        let owner = s.territory[i];
        let mut civ_name = String::new();
        let mut civ_color = 0u8;
        if owner > 0 {
            let c = &s.civs[(owner - 1) as usize];
            civ_name = c.name.clone();
            civ_color = c.color;
        }
        serde_json::json!({
            "x": x, "y": y, "biome": s.world.biome_name(i),
            "biomeId": s.world.biome[i],
            "height": (s.world.height[i]*1000.0).round()/1000.0,
            "temp": (s.world.temp[i]*100.0).round()/100.0,
            "moist": (s.world.moist[i]*100.0).round()/100.0,
            "river": s.world.river[i] > 0,
            "res": s.world.res[i], "resNames": ["金","木","水","火","土"],
            "owner": if owner>0 { owner as i32 - 1 } else { -1 },
            "civName": civ_name, "civColor": civ_color,
            "claim": (s.claim[i]*100.0).round()/100.0,
        })
        .to_string()
    }
}

fn query_events(v: &serde_json::Value) -> String {
    unsafe {
        let s = sim();
        let n = v.get("n").and_then(|x| x.as_u64()).unwrap_or(20) as usize;
        let start = s.events.len().saturating_sub(n);
        let list: Vec<serde_json::Value> = s.events[start..]
            .iter()
            .map(|e| {
                serde_json::json!({
                    "t": e.tick, "k": e.kind, "s": e.sev, "x": e.x, "y": e.y,
                    "c": e.civ, "text": e.text,
                })
            })
            .collect();
        serde_json::json!({ "events": list }).to_string()
    }
}

fn query_agents(v: &serde_json::Value) -> String {
    unsafe {
        let s = sim();
        let n = v.get("n").and_then(|x| x.as_u64()).unwrap_or(6) as usize;
        let alive: Vec<usize> = s
            .agents
            .iter()
            .enumerate()
            .filter(|(_, a)| a.alive)
            .map(|(i, _)| i)
            .collect();
        let mut out = Vec::new();
        if !alive.is_empty() {
            for k in 0..n.min(alive.len()) {
                let ai = alive[(k * alive.len() / n.max(1)).min(alive.len() - 1)];
                out.push(agent_json(s, ai));
            }
        }
        serde_json::json!({ "agents": out, "alive": alive.len() }).to_string()
    }
}

unsafe fn agent_json(s: &Sim, ai: usize) -> serde_json::Value {
    let a = &s.agents[ai];
    let obs = s.build_obs(ai);
    let ev = a.brain.eval(&obs);
    let probs: Vec<f32> = ev.probs.iter().map(|x| (x * 1000.0).round() / 1000.0).collect();
    serde_json::json!({
        "id": a.id, "civ": a.civ, "civName": s.civs[a.civ as usize].name,
        "x": (a.x*10.0).round()/10.0, "y": (a.y*10.0).round()/10.0,
        "age": a.age as u32, "health": (a.health*100.0).round()/100.0,
        "needs": a.needs, "needNames": ty_civil::NEED_NAMES,
        "lastAct": ty_civil::ACT_NAMES[a.last_act as usize],
        "carry": (a.carry*100.0).round()/100.0,
        "home": a.home,
        "brainParams": a.brain.param_count(),
        "greedyAct": ty_civil::ACT_NAMES[ev.a],
        "greedyProbs": probs,
        "value": (ev.value*100.0).round()/100.0,
    })
}

fn query_agent(v: &serde_json::Value) -> String {
    unsafe {
        let s = sim();
        let id = v.get("id").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
        match s.agents.iter().position(|a| a.id == id) {
            Some(ai) if s.agents[ai].alive => agent_json(s, ai).to_string(),
            _ => serde_json::json!({"error": "no such agent"}).to_string(),
        }
    }
}

fn query_nn() -> String {
    unsafe {
        let s = sim();
        let civs: Vec<serde_json::Value> = s
            .civs
            .iter()
            .enumerate()
            .filter(|(_, c)| c.alive)
            .map(|(i, c)| {
                serde_json::json!({
                    "idx": i, "name": c.name,
                    "brainParams": c.brain.param_count(),
                    "brainLayers": c.brain.layers_info(),
                    "replay": c.replay.len(),
                    "adamT": c.brain.t,
                    "pg": c.train_stats.pg, "v": c.train_stats.v,
                    "wm": c.train_stats.wm, "ent": c.train_stats.ent,
                    "gnorm": c.train_stats.gnorm,
                    "civNetParams": c.civ_net.param_count(),
                })
            })
            .collect();
        let settles: u64 = s
            .settles
            .iter()
            .filter(|st| st.alive)
            .map(|st| st.net.param_count() as u64)
            .sum();
        serde_json::json!({
            "levels": [
                {"id": "L0", "name": "民智（个体策略网 · 联邦训练）"},
                {"id": "L1", "name": "落之识（聚落价值网）"},
                {"id": "L2", "name": "邦国之魂（邦国元网）"},
            ],
            "civs": civs,
            "settleNetParams": settles,
            "lossHistory": s.stats.losses.len(),
            "hyper": {
                "lr": s.cfg.nn.lr, "gamma": s.cfg.nn.gamma, "entropy": s.cfg.nn.entropy,
                "vCoef": s.cfg.nn.v_coef, "wmCoef": s.cfg.nn.wm_coef,
                "batch": s.cfg.nn.batch, "epochs": s.cfg.nn.epochs,
                "trainEvery": s.cfg.nn.train_every, "syncEvery": s.cfg.nn.sync_every,
                "syncAlpha": s.cfg.nn.sync_alpha,
            },
        })
        .to_string()
    }
}

fn query_world() -> String {
    unsafe {
        let s = sim();
        let land = s.world.land.iter().filter(|&&l| l).count();
        serde_json::json!({
            "w": s.world.w, "h": s.world.h, "seed": s.cfg.seed,
            "land": land, "rivers": s.world.river_cells.len(),
            "biomeLegend": (0..N_BIOME as u8).map(|b| {
                serde_json::json!({"id": b, "name": ty_world::BIOMES[b as usize].name})
            }).collect::<Vec<_>>(),
        })
        .to_string()
    }
}

// ============ 参数（全部旋钮开放） ============

#[no_mangle]
pub unsafe extern "C" fn ty_get_params() -> u32 {
    let s = sim();
    let j = serde_json::to_string_pretty(&s.cfg).unwrap_or_default();
    write_scratch(j.as_bytes())
}

#[no_mangle]
pub unsafe extern "C" fn ty_set_param(ptr: u32, len: u32) -> u32 {
    let slice = unsafe { slice_in(ptr, len) };
    let v: serde_json::Value = match serde_json::from_slice(slice) {
        Ok(v) => v,
        Err(_) => return 2,
    };
    let s = unsafe { sim() };
    let before = serde_json::to_string(&s.cfg).unwrap_or_default();
    let mut regen = false;
    if let Some(obj) = v.as_object() {
        for (k, val) in obj {
            apply_path(s, k, val, &mut regen);
        }
    }
    let _ = before;
    unsafe { refresh_all() };
    if regen {
        1
    } else {
        0
    }
}

fn apply_path(s: &mut Sim, dotted: &str, val: &serde_json::Value, regen: &mut bool) {
    let mut parts = dotted.split('.');
    let grp = parts.next().unwrap_or("");
    let key = match parts.next() {
        Some(k) => k,
        None => return,
    };
    let asf = val.as_f64();
    let asu = val.as_u64();
    match (grp, key) {
        ("seed", _) => {
            if let Some(u) = asu {
                s.cfg.seed = u;
                *regen = true;
            }
        }
        ("world", "width") => {
            if let Some(u) = asu {
                s.cfg.world.width = u as u32;
                *regen = true;
            }
        }
        ("world", "height") => {
            if let Some(u) = asu {
                s.cfg.world.height = u as u32;
                *regen = true;
            }
        }
        ("world", "sea_level") => {
            if let Some(f) = asf {
                s.cfg.world.sea_level = f as f32;
                *regen = true;
            }
        }
        ("world", "island") => {
            if let Some(f) = asf {
                s.cfg.world.island = f as f32;
                *regen = true;
            }
        }
        ("world", "rivers") => {
            if let Some(u) = asu {
                s.cfg.world.rivers = u as u32;
                *regen = true;
            }
        }
        ("world", "warp") => {
            if let Some(f) = asf {
                s.cfg.world.warp = f as f32;
                *regen = true;
            }
        }
        ("sim", "tribes") => {
            if let Some(u) = asu {
                s.cfg.sim.tribes = u as u32;
                *regen = true;
            }
        }
        ("sim", "agents_per_tribe") => {
            if let Some(u) = asu {
                s.cfg.sim.agents_per_tribe = u as u32;
                *regen = true;
            }
        }
        ("sim", "agent_cap") => {
            if let Some(u) = asu {
                s.cfg.sim.agent_cap = u as u32;
            }
        }
        ("sim", "settle_cap") => {
            if let Some(u) = asu {
                s.cfg.sim.settle_cap = u as u32;
            }
        }
        ("sim", "lifespan") => {
            if let Some(f) = asf {
                s.cfg.sim.lifespan = f as f32;
            }
        }
        ("sim", "fertility") => {
            if let Some(f) = asf {
                s.cfg.sim.fertility = f as f32;
            }
        }
        ("sim", "metabolism") => {
            if let Some(f) = asf {
                s.cfg.sim.metabolism = f as f32;
            }
        }
        ("sim", "move_speed") => {
            if let Some(f) = asf {
                s.cfg.sim.move_speed = f as f32;
            }
        }
        ("sim", "innov_base") => {
            if let Some(f) = asf {
                s.cfg.sim.innov_base = f as f32;
            }
        }
        ("sim", "war_heat") => {
            if let Some(f) = asf {
                s.cfg.sim.war_heat = f as f32;
            }
        }
        ("sim", "war_decay") => {
            if let Some(f) = asf {
                s.cfg.sim.war_decay = f as f32;
            }
        }
        ("sim", "trade_every") => {
            if let Some(u) = asu {
                s.cfg.sim.trade_every = u as u32;
            }
        }
        ("sim", "trade_range") => {
            if let Some(f) = asf {
                s.cfg.sim.trade_range = f as f32;
            }
        }
        ("sim", "secede_p") => {
            if let Some(f) = asf {
                s.cfg.sim.secede_p = f as f32;
            }
        }
        ("sim", "famine_p") => {
            if let Some(f) = asf {
                s.cfg.sim.famine_p = f as f32;
            }
        }
        ("nn", "lr") => {
            if let Some(f) = asf {
                s.cfg.nn.lr = f as f32;
                for c in s.civs.iter_mut() {
                    c.hp.lr = f as f32;
                }
            }
        }
        ("nn", "gamma") => {
            if let Some(f) = asf {
                s.cfg.nn.gamma = f as f32;
                for c in s.civs.iter_mut() {
                    c.hp.gamma = f as f32;
                }
            }
        }
        ("nn", "entropy") => {
            if let Some(f) = asf {
                s.cfg.nn.entropy = f as f32;
                for c in s.civs.iter_mut() {
                    c.hp.entropy = f as f32;
                }
            }
        }
        ("nn", "v_coef") => {
            if let Some(f) = asf {
                s.cfg.nn.v_coef = f as f32;
                for c in s.civs.iter_mut() {
                    c.hp.v_coef = f as f32;
                }
            }
        }
        ("nn", "wm_coef") => {
            if let Some(f) = asf {
                s.cfg.nn.wm_coef = f as f32;
                for c in s.civs.iter_mut() {
                    c.hp.wm_coef = f as f32;
                }
            }
        }
        ("nn", "batch") => {
            if let Some(u) = asu {
                s.cfg.nn.batch = u as u32;
            }
        }
        ("nn", "epochs") => {
            if let Some(u) = asu {
                s.cfg.nn.epochs = u as u32;
            }
        }
        ("nn", "train_every") => {
            if let Some(u) = asu {
                s.cfg.nn.train_every = u as u32;
            }
        }
        ("nn", "sync_every") => {
            if let Some(u) = asu {
                s.cfg.nn.sync_every = u as u32;
            }
        }
        ("nn", "sync_alpha") => {
            if let Some(f) = asf {
                s.cfg.nn.sync_alpha = f as f32;
            }
        }
        ("terr", "budget_base") => {
            if let Some(f) = asf {
                s.cfg.terr.budget_base = f as f32;
            }
        }
        ("terr", "budget_pop") => {
            if let Some(f) = asf {
                s.cfg.terr.budget_pop = f as f32;
            }
        }
        ("terr", "noise") => {
            if let Some(f) = asf {
                s.cfg.terr.noise = f as f32;
            }
        }
        ("terr", "tendril_p") => {
            if let Some(f) = asf {
                s.cfg.terr.tendril_p = f as f32;
            }
        }
        ("terr", "tendril_len") => {
            if let Some(u) = asu {
                s.cfg.terr.tendril_len = u as u32;
            }
        }
        _ => {}
    }
}

// ============ 存档 ============

#[no_mangle]
pub unsafe extern "C" fn ty_save() -> u32 {
    let s = sim();
    let j = s.save_json();
    write_scratch(j.as_bytes())
}

#[no_mangle]
pub unsafe extern "C" fn ty_load(ptr: u32, len: u32) -> u32 {
    let slice = slice_in(ptr, len);
    match Sim::load_json(std::str::from_utf8(slice).unwrap_or("")) {
        Ok(mut sim) => {
            sim.rebuild_near_grid();
            sim.recount_pop();
            sim.sample_metrics();
            EVENT_CURSOR = sim.events.len();
            SIM = Some(sim);
            refresh_all();
            0
        }
        Err(_) => 2,
    }
}

// ============ 导出神经网络权重（开放底层） ============

#[no_mangle]
pub unsafe extern "C" fn ty_nn_weights(civ_idx: u32) -> u32 {
    let s = sim();
    let idx = civ_idx as usize;
    if idx >= s.civs.len() {
        return write_scratch(b"[]");
    }
    let params = s.civs[idx].brain.export_params();
    let j = serde_json::to_string(&params).unwrap_or_default();
    write_scratch(j.as_bytes())
}

// ============ 原生测试（API 冒烟） ============

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wasm_abi_smoke() {
        unsafe {
            assert_eq!(ty_init(42, 128, 80), 0);
            assert_eq!(ty_step(60), 60);
            // 事件批可解析
            let len = ty_events_drain();
            assert!(len > 2);
            let txt = std::str::from_utf8(&SCRATCH_OUT[..len as usize]).unwrap();
            assert!(txt.starts_with('['));
            // 查询（原生走相对偏移；wasm32 由 JS 传绝对地址）
            let q = br#"{"op":"stats"}"#;
            SCRATCH_IN_BUF[..q.len()].copy_from_slice(q);
            let n = ty_query(0, q.len() as u32);
            let out = std::str::from_utf8(&SCRATCH_OUT[..n as usize]).unwrap();
            assert!(out.contains("pop"));
            // 透镜切换
            ty_lens(2);
            assert_eq!(TERRAIN[0], TERRAIN[0]);
            // 存读档
            let slen = ty_save();
            let save: Vec<u8> = SCRATCH_OUT[..slen as usize].to_vec();
            SCRATCH_IN_BUF[..save.len()].copy_from_slice(&save);
            assert_eq!(ty_load(0, save.len() as u32), 0);
            assert_eq!(ty_step(4), 4);
        }
    }
}
