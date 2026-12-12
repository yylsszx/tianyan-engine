//! 天演总编排：世界 → 部族 → 纯涌现演化循环（The Human Box 行为管线）。

use crate::agent::Agent;
use crate::behavior::{Customs, Wolf};
use crate::chronicle::Event;
use crate::civ::Civ;
use crate::culture::{INV, INV_NAMES};
use crate::metrics::{push_ring, LossSample, Stats, RING};
use crate::settle::{Settlement, BUILDING_AT, BUILDING_NAMES, B_SHRINE};
use crate::{ERA_NAMES, MAX_CIV};
use serde::{Deserialize, Serialize};
use ty_core::config::Config;
use ty_core::mathf;
use ty_core::rng::Rng;
use ty_neural::{AcNet, Hp, Trans};
use ty_world::World;

// ====== TY_PROF：分阶段耗时剖析（临时诊断插桩，常闭零开销） ======
struct Prof {
    acc: Vec<(String, (f64, u64))>,
    print_at: u32,
}
static PROF: std::sync::Mutex<Prof> = std::sync::Mutex::new(Prof { acc: Vec::new(), print_at: 0 });

pub struct Sim {
    pub cfg: Config,
    pub world: World,
    pub rng: Rng,
    pub name_rng: Rng,
    pub tick: u32,
    pub agents: Vec<Agent>,
    pub settles: Vec<Settlement>,
    pub civs: Vec<Civ>,
    /// 每格邦国归属（civ_id+1，0 = 无主）。
    pub territory: Vec<u16>,
    /// 每格所属聚落（settle_id+1）。
    pub sowner: Vec<u16>,
    /// 每格声称强度。
    pub claim: Vec<f32>,
    /// 每格可食肥度（0..1，食源被吃尽而复生）。
    pub food: Vec<f32>,
    /// 每格险度（狼袭/战乱记忆，渐衰）。
    pub danger: Vec<f32>,
    /// 每格庇护值（筑居而成，夜眠恢复之源）。
    pub shelter: Vec<f32>,
    /// 每格墓冢（0/1）。
    pub grave: Vec<u8>,
    /// 狼群。
    pub wolves: Vec<Wolf>,
    pub events: Vec<Event>,
    /// 贸易边（渲染神经突触网）。
    pub trade_edges: Vec<(u32, u32)>,
    pub stats: Stats,
    /// 半分辨率最近聚落网格（-1 无）。
    pub near_settle: Vec<i32>,
    pub near_dist: Vec<f32>,
    /// 每格民数。
    pub cell_count: Vec<u16>,
    /// 每格民索引（空间哈希，O(n) 重建，邻域查询免全表扫）。
    pub cell_agents: Vec<Vec<u32>>,
    /// 上 tick 被占的格（增量清空用）。
    pub occupied_cells: Vec<u32>,
    /// 邦国两两战意（含亡国记录位）。
    pub heat: [[f32; crate::HEAT_N]; crate::HEAT_N],
    pub era: u8,
    pub next_agent_id: u32,
    /// id→agents 下标（稠密直查，免全表线性 find；死亡置 -1）。
    pub id_to_idx: Vec<i32>,
    /// 疆界格缓存（军制巡戍用，每 64 tick 重建；不入档，重建即得）。
    pub frontiers: Vec<Vec<u32>>,
    /// 天时：世纪尺度气候周期（相位派生自种子，(tick, seed) 纯函数）。
    pub climate: crate::climate::Climate,
}

impl Sim {
    pub fn new(cfg: Config) -> Sim {
        let world = World::gen(&cfg.world, cfg.seed);
        let n = (world.w * world.h) as usize;
        let food: Vec<f32> = world
            .res
            .iter()
            .map(|r| if r[4] > 0.35 { (r[4] * 1.1).min(1.0) } else { 0.0 })
            .collect();
        let mut sim = Sim {
            rng: Rng::new(cfg.seed ^ 0xB5AD1DEA),
            name_rng: Rng::new(cfg.seed ^ 0x5EED0001),
            world,
            tick: 0,
            agents: Vec::new(),
            settles: Vec::new(),
            civs: Vec::new(),
            territory: vec![0; n],
            sowner: vec![0; n],
            claim: vec![0.0; n],
            food,
            danger: vec![0.0; n],
            shelter: vec![0.0; n],
            grave: vec![0; n],
            wolves: Vec::new(),
            events: Vec::new(),
            trade_edges: Vec::new(),
            stats: Stats::default(),
            near_settle: Vec::new(),
            near_dist: Vec::new(),
            cell_count: vec![0; n],
            cell_agents: vec![Vec::new(); n],
            occupied_cells: Vec::new(),
            heat: [[0.0; crate::HEAT_N]; crate::HEAT_N],
            era: 0,
            next_agent_id: 0,
            id_to_idx: Vec::new(),
            /// 疆界格缓存（军制巡戍用，每 64 tick 重建）。
            frontiers: Vec::new(),
            climate: crate::climate::Climate::new(cfg.seed),
            cfg,
        };
        sim.init_tribes();
        sim.init_wolves();
        sim.rebuild_id_map();
        sim.rebuild_near_grid();
        sim.recount_pop();
        sim.sample_metrics();
        sim
    }

    fn init_tribes(&mut self) {
        let (w, _) = (self.world.w, self.world.h);
        let n_cells = (self.world.w * self.world.h) as usize;
        let mut cands: Vec<u32> = (0..n_cells as u32)
            .filter(|&i| self.world.spawn_score(i as usize) > 0.2)
            .collect();
        cands.sort_by(|a, b| {
            self.world
                .spawn_score(*b as usize)
                .partial_cmp(&self.world.spawn_score(*a as usize))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        cands.truncate(240);
        let tribes = (self.cfg.sim.tribes as usize).min(MAX_CIV).max(1);
        let mut chosen: Vec<u32> = Vec::new();
        for _ in 0..tribes {
            if cands.is_empty() {
                break;
            }
            let mut best = cands[0];
            let mut bd = -1.0f32;
            for &c in &cands {
                let cx = c % w;
                let cy = c / w;
                let mut md = f32::MAX;
                for &o in &chosen {
                    let d = (cx as i32 - (o % w) as i32).abs()
                        + (cy as i32 - (o / w) as i32).abs();
                    md = md.min(d as f32);
                }
                if md > bd {
                    bd = md;
                    best = c;
                }
            }
            chosen.push(best);
        }
        for &cell in &chosen {
            let (x, y) = (cell % w, cell / w);
            let civ_idx = self.civs.len();
            let mut culture = [0.0f32; crate::CULT_DIM];
            for k in culture.iter_mut() {
                *k = 0.15 + self.rng.f01() * 0.3;
            }
            let civ_net = AcNet::new(
                self.cfg.nn.civ_in,
                &[self.cfg.nn.civ_hid],
                4,
                0,
                &mut self.rng,
            );
            let hp = Hp {
                lr: self.cfg.nn.lr,
                gamma: self.cfg.nn.gamma,
                entropy: self.cfg.nn.entropy,
                v_coef: self.cfg.nn.v_coef,
                wm_coef: self.cfg.nn.wm_coef,
                sigma: self.cfg.nn.sigma,
            };
            let taken: Vec<String> = self.civs.iter().map(|c| c.name.clone()).collect();
            let civ = Civ::new(
                civ_idx as u32,
                civ_idx as u8,
                culture,
                civ_net,
                hp,
                &mut self.name_rng,
                &taken,
                0,
            );
            self.civs.push(civ);
            // 初始营地
            let net = AcNet::new(
                self.cfg.nn.settle_in,
                &[self.cfg.nn.settle_hid],
                4,
                0,
                &mut self.rng,
            );
            let taken2: Vec<String> = self.settles.iter().map(|s| s.name.clone()).collect();
            let mut s = Settlement::new(
                self.settles.len() as u32,
                civ_idx as u16,
                x as u16,
                y as u16,
                &culture,
                net,
                &mut self.name_rng,
                &taken2,
                0,
            );
            s.cells.push(cell);
            let i = cell as usize;
            self.territory[i] = civ_idx as u16 + 1;
            // 关键修复：各初始邑须挂己号（此前硬编码 1 → 七邑永无领土，文明无从兴起）
            self.sowner[i] = self.settles.len() as u16 + 1;
            self.claim[i] = 0.5;
            let sid = self.settles.len();
            self.settles.push(s);
            self.civs[civ_idx].settle_ids.push(sid as u32);
            self.civs[civ_idx].terr += 1;
            let biome = self.world.biome_name(i);
            let name = self.civs[civ_idx].name.clone();
            chronicle!(
                self,
                0,
                3,
                x as u16,
                y as u16,
                civ_idx as i16,
                "{} 之民起于{}。",
                name,
                biome
            );
            // 民（The Human Box 个体：秉性/手艺/Q 心灵）
            for _ in 0..self.cfg.sim.agents_per_tribe {
                let px = x as f32 + self.rng.range(-3.0, 3.0);
                let py = y as f32 + self.rng.range(-3.0, 3.0);
                let traits = crate::behavior::Traits::roll(&mut self.rng);
                let id = self.next_agent_id;
                self.next_agent_id += 1;
                let max_age =
                    (4000.0 + traits.resilience * 5000.0) * self.rng.range(0.85, 1.25);
                self.agents.push(Agent {
                    id,
                    civ: civ_idx as u16,
                    alive: true,
                    female: self.rng.f01() < 0.5,
                    x: px,
                    y: py,
                    age: self.rng.range(0.0, 400.0),
                    max_age,
                    energy: 0.8,
                    hydration: 0.8,
                    health: 1.0,
                    sleep_debt: 0.0,
                    infection: 0.0,
                    fear: 0.2,
                    needs: [0.4, 0.2, 0.2],
                    role: 0,
                    traits,
                    skills: [0.0; 6],
                    mind: crate::behavior::Mind::default(),
                    memories: crate::behavior::memory::Memories::default(),
                    dread: 0,
                    partner: 0,
                    mother: 0,
                    father: 0,
                    children: Vec::new(),
                    friends: Vec::new(),
                    pregnant: 0,
                    birth_cd: self.rng.int(400) as u32,
                    attracted_to: 0,
                    inv_food: 0.0,
                    inv_water: 2,
                    inv_wood: 0,
                    inv_stone: 0,
                    home: -1,
                    home_tile: -1,
                    last_act: 0,
                    thought: crate::behavior::ThoughtBuf::default(),
                    awake: true,
                    grief_ticks: 0,
                    joy_ticks: 0,
                    loneliness: self.rng.range(0.1, 0.3),
                    vx: 0.0,
                    vy: 0.0,
                    work_plan: None,
                });
            }
        }
    }

    #[inline]
    pub fn year(&self) -> u32 {
        self.tick / 4 + 1
    }

    fn cell_idx_f(&self, x: f32, y: f32) -> usize {
        let xi = (x.max(0.0).floor() as u32).min(self.world.w - 1);
        let yi = (y.max(0.0).floor() as u32).min(self.world.h - 1);
        self.world.idx(xi, yi)
    }

    // —— 网格缓存 ——

    pub fn rebuild_near_grid(&mut self) {
        let gw = (self.world.w as usize / 2).max(1);
        let gh = (self.world.h as usize / 2).max(1);
        if self.near_settle.len() != gw * gh {
            self.near_settle = vec![-1; gw * gh];
            self.near_dist = vec![99.0; gw * gh];
        }
        for gy in 0..gh {
            for gx in 0..gw {
                let x = gx as f32 * 2.0 + 1.0;
                let y = gy as f32 * 2.0 + 1.0;
                let mut best = -1i32;
                let mut bd = f32::MAX;
                for (si, s) in self.settles.iter().enumerate() {
                    if !s.alive {
                        continue;
                    }
                    let d = (s.x as f32 - x) * (s.x as f32 - x) + (s.y as f32 - y) * (s.y as f32 - y);
                    if d < bd {
                        bd = d;
                        best = si as i32;
                    }
                }
                let i = gy * gw + gx;
                self.near_settle[i] = best;
                self.near_dist[i] = if best >= 0 { bd.sqrt() } else { 99.0 };
            }
        }
    }

    pub fn near_settle_at(&self, x: u32, y: u32) -> (i32, f32) {
        let gw = (self.world.w as usize / 2).max(1);
        let gh = (self.world.h as usize / 2).max(1);
        let gx = ((x as usize / 2) as usize).min(gw - 1);
        let gy = ((y as usize / 2) as usize).min(gh - 1);
        let i = gy * gw + gx;
        (self.near_settle[i], self.near_dist[i])
    }

    pub fn near_settle_id(&self, x: u32, y: u32) -> Option<usize> {
        let (sid, _) = self.near_settle_at(x, y);
        if sid >= 0 {
            Some(sid as usize)
        } else {
            None
        }
    }

    pub fn enemy_near(&self, x: u32, y: u32, civ: u16) -> bool {
        let w = self.world.w as i32;
        let h = self.world.h as i32;
        for oy in -3..=3 {
            for ox in -3..=3 {
                let nx = x as i32 + ox;
                let ny = y as i32 + oy;
                if nx < 0 || ny < 0 || nx >= w || ny >= h {
                    continue;
                }
                let t = self.territory[(ny * w + nx) as usize];
                if t != 0 && t != civ + 1 && self.civs[(t - 1) as usize].alive {
                    return true;
                }
            }
        }
        false
    }

    pub fn build_obs(&self, ai: usize) -> Vec<f32> {
        let a = &self.agents[ai];
        let x = a.x.max(0.0).floor() as u32;
        let y = a.y.max(0.0).floor() as u32;
        let ci = self.world.idx(x, y);
        let (sid, _sdist) = self.near_settle_at(x, y);
        let civ_idx = a.civ as usize;
        let threat = if self.civs[civ_idx].at_war() && self.enemy_near(x, y, a.civ) {
            1.0
        } else {
            0.0
        };
        let crowd = (self.cell_count[ci] as f32 / 4.0).min(1.0);
        let (dxh, dyh) = if sid >= 0 {
            let s = &self.settles[sid as usize];
            let dx = (s.x as f32 - a.x) / 16.0;
            let dy = (s.y as f32 - a.y) / 16.0;
            (dx.clamp(-1.0, 1.0), dy.clamp(-1.0, 1.0))
        } else {
            (0.0, 0.0)
        };
        let mut obs = vec![0.0f32; 14];
        obs[0] = a.energy;
        obs[1] = a.hydration;
        obs[2] = a.needs[0];
        obs[3] = a.needs[1];
        obs[4] = a.needs[2];
        obs[5] = a.health.min(1.0);
        obs[6] = self.world.res[ci][4]; // 土（食）
        obs[7] = self.world.res[ci][2]; // 水
        obs[8] = if sid >= 0 { 1.0 } else { 0.0 };
        obs[9] = dxh;
        obs[10] = dyh;
        obs[11] = threat;
        obs[12] = crowd;
        obs[13] = (a.inv_food / 2.0).min(1.0);
        for v in obs.iter_mut() {
            if v.is_finite() {
                *v = v.clamp(-1.0, 1.0);
            }
        }
        obs
    }

    // —— 主循环（The Human Box 管线：世界 → 聚落 → 民十段 → 狼 → 领土 → 邦国 → 战）——

    // ====== TY_PROF：分阶段耗时剖析入口 ======
    fn prof(&mut self, name: &str, f: impl FnOnce(&mut Self)) {
        let enable = std::env::var_os("TY_PROF").is_some();
        let t = if enable { Some(std::time::Instant::now()) } else { None };
        f(self);
        if let Some(t0) = t {
            let dt = t0.elapsed().as_secs_f64();
            let mut p = PROF.lock().unwrap();
            let e = p.acc.iter_mut().find(|(k, _)| k == name);
            match e {
                Some((_, v)) => {
                    v.0 += dt;
                    v.1 += 1;
                }
                None => p.acc.push((name.to_string(), (dt, 1))),
            }
            let base = if p.print_at == 0 { p.print_at = self.tick; self.tick } else { p.print_at };
            if self.tick - base >= 2000 {
                let total: f64 = p.acc.iter().map(|(_, v)| v.0).sum();
                if total > 0.0 {
                    let mut rows: Vec<(&String, &(f64, u64))> = p.acc.iter().map(|(k, v)| (k, v)).collect();
                    rows.sort_by(|a, b| b.1 .0.partial_cmp(&a.1 .0).unwrap());
                    eprintln!("=== PROF @tick {}..{}（{:.2}s/tick）===", base, self.tick, total / (self.tick - base) as f64);
                    for (k, v) in rows.iter().take(12) {
                        eprintln!("  {:<10} {:>7.2}s  {:>5.1}%  n={}", k, v.0, v.0 / total * 100.0, v.1);
                    }
                }
                p.acc.clear();
                p.print_at = self.tick;
            }
        }
    }

    pub fn step(&mut self) {
        self.tick += 1;
        self.prof("grid", |s| {
            s.cell_count.fill(0);
            // 增量清空：只清上 tick 之占格（典型 < 2k 格而非 41k）
            for &c in &s.occupied_cells {
                s.cell_agents[c as usize].clear();
            }
            s.occupied_cells.clear();
            for (ai, a) in s.agents.iter().enumerate() {
                if a.alive {
                    let i = s.cell_idx_f(a.x, a.y) as u32;
                    s.cell_count[i as usize] += 1;
                    s.cell_agents[i as usize].push(ai as u32);
                    s.occupied_cells.push(i);
                }
            }
            if s.tick % 8 == 0 {
                s.rebuild_near_grid();
            }
        });
        if self.tick % self.cfg.sim.trade_every == 0 {
            self.prof("trade", |s| s.trade_pass());
        }
        self.prof("settle", |s| s.settle_tick());
        self.prof("agents", |s| s.agent_tick());
        self.prof("wolves", |s| s.wolves_tick());
        self.recount_pop();
        self.prof("world", |s| s.world_tick());
        // —— 天时：纪元更替检测（每 32 tick） ——
        if self.tick % 32 == 0 {
            self.climate_tick();
        }
        // —— 王朝：天命演化与甲子大验（每 16 tick） ——
        if self.tick % 16 == 0 {
            self.dynasty_tick();
        }
        self.prof("territory", |s| s.territory_tick());
        self.prof("civ", |s| s.civ_tick());
        self.prof("war", |s| s.war_tick());
        // —— 军制：职业分野 / 边防管控 / 远征吞并 ——
        if self.tick % 64 == 1 {
            self.prof("roles", |s| s.roles_tick());
        }
        if self.tick % 4 == 2 {
            self.prof("border", |s| s.border_tick());
        }
        if self.tick % 8 == 3 {
            self.prof("exped", |s| s.expedition_tick());
        }
        if self.tick % self.cfg.nn.train_every == 0 {
            self.prof("train", |s| s.train_pass());
        }
        if self.tick % self.cfg.nn.sync_every == 0 {
            self.prof("customs", |s| s.customs_pass());
        }
        if self.tick % 4 == 0 {
            self.prof("metrics", |s| s.sample_metrics());
        }
    }

    /// 世界微循环：食源复生（天时调制）、险度衰减、墓草。
    fn world_tick(&mut self) {
        if self.tick % 4 == 0 {
            // 食源复生（向生物肥力上限；寒迟暖丰，天时驱动）
            let regen = 0.0016 * self.climate.regen_mult(self.tick);
            let n = self.food.len();
            for i in 0..n {
                let cap = (self.world.res[i][4] * 1.1).min(1.0);
                if self.food[i] < cap {
                    self.food[i] = (self.food[i] + regen).min(cap);
                }
            }
        }
        if self.tick % 2 == 0 {
            let n = self.danger.len();
            let d = 0.995f32.powi(2);
            for v in self.danger.iter_mut().take(n) {
                *v *= d;
            }
        }
    }

    // —— 民的一日（The Human Box 十段管线，休眠者仅体液） ——

    fn agent_tick(&mut self) {
        let n_agents = self.agents.len();
        for ai in 0..n_agents {
            if !self.agents[ai].alive {
                continue;
            }
            // ① setup：年齿
            self.agents[ai].age += 1.0;

            // ② vitals：体液（全部存活者每 tick 计）
            self.vitals_tick(ai);

            // ③ 醒来判定（THB awake triggers）
            let (x, y) = {
                let a = &self.agents[ai];
                (a.x.floor() as i32, a.y.floor() as i32)
            };
            let wolf_d = self.nearest_wolf_dist(x, y);
            let t_day = self.tick % crate::behavior::DAY;
            let evening = t_day >= crate::behavior::EVENING_FROM && t_day < crate::behavior::EVENING_TO;
            let awake = {
                let a = &self.agents[ai];
                a.energy < 0.35
                    || a.hydration < 0.35
                    || a.health < 0.6
                    || a.infection > 0.3
                    || a.mind.intent.is_some()
                    || wolf_d >= 0 && wolf_d < 14
                    || self.civs[a.civ as usize].at_war() && self.enemy_near(x.max(0) as u32, y.max(0) as u32, a.civ)
                    || (self.tick + a.id) % self.cfg.behav.rota == 0
                    || a.pregnant > 0
                    || evening
            };
            self.agents[ai].awake = awake;

            // ④ 记忆衰减（醒者）
            if awake {
                let m = &mut self.agents[ai].memories;
                m.decay();
            }

            // ⑤ decide + act（醒者）：先结算上笔 Q，再走级联
            if awake {
                self.q_settle(ai, wolf_d);
                let (act, thought) = self.choose(ai, wolf_d);
                let key = self.perception_key(ai, wolf_d >= 0 && wolf_d < 6);
                {
                    let a = &mut self.agents[ai];
                    a.mind.last_key = key;
                    a.mind.last_a = act;
                    a.thought.set(&thought);
                }
                self.exec_action(ai, act);
            }

            // ⑥ bonds/social（醒者）
            if awake {
                self.social_tick(ai);
            }

            // ⑦ pairing / pregnancy（醒者 + 孕者恒醒）
            if awake {
                self.courtship_tick(ai);
                self.pairing_tick(ai);
                self.cooldown_tick(ai);
            }
            self.pregnancy_tick(ai);
            if self.agents[ai].pregnant > 0 && !awake {
                // 孕者补一次社交（哺育）
                self.nurse_tick(ai);
            }

            // ⑧ 归属聚落（醒者每 16 tick 或无家者每 tick）
            if awake && (self.tick + ai as u32) % 16 == 0 || self.agents[ai].home < 0 {
                let cx = self.agents[ai].x.max(0.0).floor() as u32;
                let cy = self.agents[ai].y.max(0.0).floor() as u32;
                let (sid, sdist) = self.near_settle_at(cx, cy);
                if sid >= 0 && sdist <= 8.0 {
                    self.agents[ai].home = sid;
                } else if self.agents[ai].home_tile < 0 {
                    self.agents[ai].home = -1;
                }
            }

            // ⑨ mortality：死亡（终局 Q 更新由 mortality_tick 内完成）
            if self.tick % 2 == 0 || self.agents[ai].health < 0.2 {
                self.mortality_tick(ai);
            }

            // ⑩ 指迹（供渲染层心声与轨迹）
            // （thought 已在 ⑤ 内联更新）
        }
    }

    /// Q 结算：上笔 (key, act) 的 TD 更新（真实表格式强化学习）。
    /// 超级 Q 表深化：count-based 新颖度 + 两时间尺度学习率 + 值域护栏（长程防发散）。
    fn q_settle(&mut self, ai: usize, wolf_dist: i32) {
        let key = self.agents[ai].mind.last_key;
        if key == 0 {
            return;
        }
        let la = self.agents[ai].mind.last_a as usize;
        let next_key = self.perception_key(ai, wolf_dist >= 0 && wolf_dist < 6);
        let best_next = self.agents[ai].mind.q.best_value(next_key);
        // 懒惰惩罚校准（THB calibrated laziness penalty）
        let mut r = self.agents[ai].mind.pending_r;
        if r > 0.0 && r < 0.006 {
            r -= 0.006;
        }
        let alpha0 = (0.08 + self.agents[ai].traits.memory_strength * 0.14).clamp(0.08, 0.22);
        let gamma = (0.82 + self.agents[ai].traits.curiosity * 0.12).clamp(0.82, 0.94);
        let curiosity = self.agents[ai].traits.curiosity;
        // —— 超级 Q 表深化 ——
        // ① 两时间尺度学习率：行访问越多越保守（早期快适应，晚期防漂移），下限 0.05。
        let tried = self.agents[ai].mind.q.row(key).map(|row| row.tried).unwrap_or(0);
        let alpha = (alpha0 / (1.0 + tried as f32 * 0.02)).max(0.05);
        // ② count-based 新颖度：β/√(1+tried) 随经验衰减（MBIE-EB 式探索奖励，
        //    替代旧布尔首试；非惩罚性经验才享新颖度）。
        let novelty = if r >= 0.0 {
            (0.006 + curiosity * 0.012) / (1.0 + tried as f32).sqrt()
        } else {
            0.0
        };
        let td = r + novelty + gamma * best_next;
        {
            let mind = &mut self.agents[ai].mind;
            let row = mind.q.row_mut(key);
            if la < row.q.len() {
                row.q[la] += alpha * (td - row.q[la]);
                // ③ 值域护栏：Q 有界（长程不发散，联邦聚合数值稳）
                row.q[la] = row.q[la].clamp(-1.2, 1.2);
            }
        }
        self.agents[ai].mind.pending_r = 0.0;
    }


    /// 重建 id→下标映射（初始化/读档后用；出生增量 push，死亡置 -1）。
    pub fn rebuild_id_map(&mut self) {
        self.id_to_idx.clear();
        self.id_to_idx.resize(self.next_agent_id as usize, -1);
        for (i, a) in self.agents.iter().enumerate() {
            if a.alive {
                self.id_to_idx[a.id as usize] = i as i32;
            }
        }
    }

    /// 按 id 直查活着的 agent 下标。
    pub fn agent_idx_of(&self, id: u32) -> Option<usize> {
        let i = *self.id_to_idx.get(id as usize)?;
        if i < 0 {
            return None;
        }
        let i = i as usize;
        // 防御：映射失真时回退线性查（保正确性）
        if self.agents.get(i).map(|a| a.alive && a.id == id) != Some(true) {
            return self.agents.iter().position(|a| a.alive && a.id == id);
        }
        Some(i)
    }

    /// 死亡登记（含 id 映射失效；mortality/war 共用）。
    pub fn mark_dead(&mut self, ai: usize) {
        if let Some(id) = self.agents.get(ai).map(|a| a.id) {
            if (id as usize) < self.id_to_idx.len() {
                self.id_to_idx[id as usize] = -1;
            }
        }
        self.agents[ai].alive = false;
    }

    pub fn recount_pop(&mut self) {
        for s in self.settles.iter_mut() {
            s.pop = 0;
        }
        for c in self.civs.iter_mut() {
            c.pop = 0;
        }
        for a in self.agents.iter() {
            if !a.alive {
                continue;
            }
            self.civs[a.civ as usize].pop += 1;
            if a.home >= 0 {
                self.settles[a.home as usize].pop += 1;
            }
        }
    }

    // —— 聚落 ——

    fn settle_tick(&mut self) {
        let n = self.settles.len();
        for si in 0..n {
            if !self.settles[si].alive {
                continue;
            }
            let civ_idx = self.settles[si].civ as usize;
            // 领地食物产出（土壤 × 焦点 × 技术）
            {
                let focus0 = self.settles[si].focus[0];
                let fx_food = self.civs[civ_idx].fx.food;
                let cells: Vec<u32> = self.settles[si].cells.iter().rev().take(400).copied().collect();
                let mut gain = 0.0f32;
                for &c in &cells {
                    let soil = self.world.res[c as usize][4];
                    gain += soil;
                }
                gain *= 0.05 * focus0 * fx_food;
                self.settles[si].stock[4] = (self.settles[si].stock[4] + gain).min(60.0);
            }
            // 口粮
            let need = self.settles[si].pop as f32 * 0.003;
            self.settles[si].stock[4] -= need;
            if self.settles[si].stock[4] < 0.0 {
                self.settles[si].stock[4] = 0.0;
                self.settles[si].famine = self.settles[si].famine.saturating_add(1);
                if self.settles[si].famine > 32 {
                    self.settles[si].famine = 16;
                    // 饥荒：成员健康受损
                    for a in self.agents.iter_mut() {
                        if a.alive && a.home == si as i32 {
                            a.health -= 0.08;
                        }
                    }
                    let s = &self.settles[si];
                    let y = self.year();
                    let cname = self.civs[civ_idx].name.clone();
                    chronicle!(self, 6, 2, s.x, s.y, civ_idx as i16, "{} 年，{} 之{} 大饥。", y, cname, s.name);
                }
            } else if self.settles[si].famine > 0 {
                self.settles[si].famine = self.settles[si].famine.saturating_sub(1);
            }
            // 防御衰减与繁荣（地板 0.15：围城可破至陷落线以下）
            self.settles[si].defense = (self.settles[si].defense - 0.008).max(0.15);
            let (pros, s_pop, s_founded, s_name, s_x, s_y) = {
                let s = &self.settles[si];
                (
                    s.pop as f32 * 0.02 + s.wealth * 0.02
                        + s.stock.iter().sum::<f32>() * 0.01
                        + s.buildings.count_ones() as f32 * 0.1,
                    s.pop,
                    s.founded,
                    s.name.clone(),
                    s.x,
                    s.y,
                )
            };
            self.settles[si].prosperity = pros;
            // 荒废
            if s_pop == 0 && self.tick - s_founded > 300 {
                self.settles[si].alive = false;
                chronicle!(self, 1, 1, s_x, s_y, civ_idx as i16, "{} 遂墟，无人居之。", s_name);
            }
            // 文化向邦国收敛
            if self.tick % 32 == 0 {
                let cc = self.civs[civ_idx].culture;
                let sc = &mut self.settles[si].culture;
                for k in 0..crate::CULT_DIM {
                    sc[k] += (cc[k] - sc[k]) * 0.15;
                    sc[k] = sc[k].clamp(0.0, 1.0);
                }
            }
            // L1 决策
            if self.tick % 32 == 1 {
                self.l1_decide(si);
            }
        }
    }

    fn settle_obs(&self, si: usize) -> Vec<f32> {
        let s = &self.settles[si];
        let mut obs = vec![0.0f32; self.cfg.nn.settle_in];
        obs[0] = (s.pop as f32 / 64.0).min(1.0);
        for k in 0..5 {
            obs[1 + k] = (s.stock[k] / 10.0).min(1.0);
        }
        obs[6] = s.buildings.count_ones() as f32 / 6.0;
        obs[7] = (s.defense / 3.0).min(1.0);
        obs[8] = s.war_heat.min(1.0);
        obs[9] = (s.prosperity / 2.0).min(1.0);
        obs[10] = (s.deposits / 100.0).min(1.0);
        obs[11] = (s.culture.iter().sum::<f32>() / 3.0).min(1.0);
        obs
    }

    fn l1_decide(&mut self, si: usize) {
        let obs = self.settle_obs(si);
        // 完成上一决策转移（奖励=繁荣度增量）
        if let Some((pobs, pact, plogp)) = self.settles[si].pend.take() {
            let rew = self.settles[si].prosperity - self.settles[si].prosperity_prev;
            self.settles[si].replay.push(Trans {
                obs: pobs,
                act: pact,
                cont: vec![],
                logp: plogp,
                rew,
                next: obs.clone(),
                done: 0.0,
            });
        }
        self.settles[si].prosperity_prev = self.settles[si].prosperity;
        let out = self.settles[si].net.act(&obs, &mut self.rng);
        let pol = out.a as u8;
        self.settles[si].pol = pol;
        self.settles[si].focus = match pol {
            0 => [1.28, 1.0, 1.0, 1.0], // 农
            1 => [1.0, 1.3, 1.0, 1.0],  // 工
            2 => [1.0, 1.0, 1.5, 1.0],  // 兵
            _ => [1.0, 1.0, 1.0, 1.35], // 祀
        };
        self.settles[si].pend = Some((obs, out.a, out.logp));
    }

    // —— 邦国 ——

    fn civ_tick(&mut self) {
        let n_civ = self.civs.len();
        for ci in 0..n_civ {
            if !self.civs[ci].alive {
                continue;
            }
            // 净化已墟之邑
            self.civs[ci]
                .settle_ids
                .retain(|&s| self.settles[s as usize].alive);
            if self.tick % 32 == 1 {
                self.l2_decide(ci);
            }
            // 发明涌现
            let pop = self.civs[ci].pop as f32;
            let cult5 = self.civs[ci].culture[5];
            let fx_innov = self.civs[ci].fx.innov;
            let trade_deg = self
                .trade_edges
                .iter()
                .filter(|&&(a, b)| {
                    self.settles[a as usize].civ as usize == ci
                        || self.settles[b as usize].civ as usize == ci
                })
                .count() as f32;
            let p = if pop > 0.0 {
                self.cfg.sim.innov_base * fx_innov
                    * (1.0 + cult5 * 2.2 + trade_deg * 0.04 + pop / 90.0)
            } else {
                0.0
            };
            if self.rng.chance(p) {
                self.invention(ci);
            }
            // 天灾饥荒
            if self.rng.chance(self.cfg.sim.famine_p) && !self.civs[ci].settle_ids.is_empty() {
                let ids = self.civs[ci].settle_ids.clone();
                let s = ids[self.rng.int(ids.len())] as usize;
                self.settles[s].stock[4] = 0.0;
                let cname = self.civs[ci].name.clone();
                let (sx, sy) = (self.settles[s].x, self.settles[s].y);
                let y = self.year();
                chronicle!(self, 6, 2, sx, sy, ci as i16, "{} 年，{} 岁大饥。", y, cname);
            }
            // 大疫
            if self.rng.chance(self.cfg.sim.famine_p * 0.6) && pop > 40.0 {
                let mut hit = 0;
                for a in self.agents.iter_mut() {
                    if a.alive && a.civ as usize == ci && self.rng.f01() < 0.08 {
                        a.health -= 0.5;
                        hit += 1;
                    }
                }
                if hit > 3 {
                    let cname = self.civs[ci].name.clone();
                    let y = self.year();
                    chronicle!(self, 7, 2, 0, 0, ci as i16, "{} 年，{} 大疫，染者{}人。", y, cname, hit);
                }
            }
            // 分裂
            if self.tick % 64 == 1 {
                self.secession_check(ci);
            }
            // 亡国（民归于最近的活邦——征服同化，避免民变僵尸）
            if self.civs[ci].settle_ids.is_empty() && self.civs[ci].pop == 0 {
                // 有活民而无邑者：择邻邦依归
                let orphan_agents: Vec<usize> = self
                    .agents
                    .iter()
                    .enumerate()
                    .filter(|&(_, a)| a.alive && a.civ as usize == ci)
                    .map(|(i, _)| i)
                    .collect();
                if !orphan_agents.is_empty() {
                    let donor: Option<usize> = self
                        .civs
                        .iter()
                        .enumerate()
                        .filter(|&(j, c)| c.alive && j != ci && !c.settle_ids.is_empty())
                        .map(|(j, c)| {
                            (
                                j,
                                c.settle_ids
                                    .iter()
                                    .map(|&s| self.settles[s as usize].x as i64 + self.settles[s as usize].y as i64)
                                    .sum::<i64>(),
                            )
                        })
                        .min_by_key(|_| 0i64) // 占位，下面按最近邦国处理
                        .map(|(j, _)| j);
                    let _ = donor;
                    // 找一个活邦（第一个）
                    let taker = self
                        .civs
                        .iter()
                        .position(|c| c.alive && !c.settle_ids.is_empty() && c.id as usize != ci);
                    if let Some(t) = taker {
                        for i in orphan_agents {
                            self.agents[i].civ = t as u16;
                        }
                        let cname = self.civs[ci].name.clone();
                        let tname = self.civs[t].name.clone();
                        let y = self.year();
                        chronicle!(
                            self,
                            8,
                            2,
                            0,
                            0,
                            t as i16,
                            "{} 年，{} 绝祀，其民归于{}。",
                            y,
                            cname,
                            tname
                        );
                        self.civs[ci].alive = false;
                        self.civs[ci].died = self.tick;
                        continue;
                    }
                }
                self.civs[ci].alive = false;
                self.civs[ci].died = self.tick;
                let cname = self.civs[ci].name.clone();
                let y = self.year();
                chronicle!(self, 8, 3, 0, 0, ci as i16, "{} 年，{} 绝祀，为史所黜。", y, cname);
            }
        }
        if self.tick % 32 == 1 {
            self.culture_pass();
        }
    }

    fn invention(&mut self, ci: usize) {
        let mask = self.civs[ci].tech_mask;
        let avail: Vec<u8> = (0..crate::culture::N_INV as u8)
            .filter(|&i| {
                mask & (1 << i) == 0
                    && INV[i as usize].1.iter().all(|&p| mask & (1 << p) != 0)
            })
            .collect();
        if avail.is_empty() {
            return;
        }
        let pick = avail[self.rng.int(avail.len())];
        self.civs[ci].tech_mask |= 1 << pick;
        self.civs[ci].tech_list.push(pick);
        self.civs[ci].refresh_tech();
        self.civs[ci].last_innov = self.tick;
        self.civs[ci].culture[2] += 0.01; // 工
        let y = self.year();
        let cname = self.civs[ci].name.clone();
        let inv = INV_NAMES[pick as usize];
        let mut sx = 0u16;
        let mut sy = 0u16;
        if let Some(&s) = self.civs[ci].settle_ids.first() {
            sx = self.settles[s as usize].x;
            sy = self.settles[s as usize].y;
        }
        chronicle!(
            self,
            2,
            2,
            sx,
            sy,
            ci as i16,
            "{} 年，{} 作「{}」，百工蒙利。",
            y,
            cname,
            inv
        );
    }

    fn l2_decide(&mut self, ci: usize) {
        // 观测 10 维
        let c = &self.civs[ci];
        let mut obs = vec![0.0f32; self.cfg.nn.civ_in];
        obs[0] = (c.pop as f32 / 2048.0).min(1.0);
        obs[1] = (c.terr as f32 / 2500.0).min(1.0);
        obs[2] = (c.tech_list.len() as f32 / 20.0).min(1.0);
        obs[3] = (c.settle_ids.len() as f32 / 20.0).min(1.0);
        obs[4] = if c.at_war() { 1.0 } else { 0.0 };
        let mut food = 0.0f32;
        let mut n_alive = 0.0f32;
        for &s in &c.settle_ids {
            let st = &self.settles[s as usize];
            if st.alive {
                food += st.stock[4];
                n_alive += 1.0;
            }
        }
        obs[5] = ((food / n_alive.max(1.0)) / 10.0).min(1.0);
        obs[6] = (c.culture.iter().sum::<f32>() / 3.0).min(1.0);
        let mut threat = 0.0f32;
        for h in self.heat[ci].iter() {
            threat = threat.max(*h);
        }
        obs[7] = threat.min(1.0);
        obs[8] = (self.tick as f32 / 4000.0).min(1.0);
        obs[9] = (c.wars_fought as f32 / 30.0).min(1.0);
        let obs = obs.to_vec();
        // 完成上一转移
        if let Some((pobs, pact, plogp)) = self.civs[ci].pend.take() {
            let score = self.civs[ci].score();
            let rew = score - self.civs[ci].score_prev;
            self.civs[ci].civ_replay.push(Trans {
                obs: pobs,
                act: pact,
                cont: vec![],
                logp: plogp,
                rew,
                next: obs.clone(),
                done: 0.0,
            });
        }
        self.civs[ci].score_prev = self.civs[ci].score();
        let out = self.civs[ci].civ_net.act(&obs, &mut self.rng);
        self.civs[ci].apply_pol(out.a as u8);
        self.civs[ci].pend = Some((obs, out.a, out.logp));
    }

    fn secession_check(&mut self, ci: usize) {
        let alive_civs = self.civs.iter().filter(|c| c.alive).count();
        if alive_civs >= MAX_CIV || self.civs.len() >= crate::HEAT_N {
            return;
        }
        let ids = self.civs[ci].settle_ids.clone();
        for &s in ids.iter() {
            let st = &self.settles[s as usize];
            if !st.alive || st.pop < 6 || st.prosperity < 1.4 {
                continue;
            }
            let dist = crate::culture::culture_dist(&st.culture, &self.civs[ci].culture);
            // 王朝：低天命 → 藩邑离心（分裂阈值放宽）
            let dist_th = 0.22 * (0.72 + 0.56 * self.civs[ci].mandate);
            if dist <= dist_th {
                continue;
            }
            let p = self.cfg.sim.secede_p * 128.0 * (dist - 0.2).max(0.0);
            if !self.rng.chance(p) {
                continue;
            }
            // 立国
            let culture = st.culture;
            let civ_net = AcNet::new(
                self.cfg.nn.civ_in,
                &[self.cfg.nn.civ_hid],
                4,
                0,
                &mut self.rng,
            );
            let mut name_rng = Rng::new(self.tick as u64 ^ 0x5ECE55E0 ^ (s as u64));
            let taken: Vec<String> = self.civs.iter().map(|c| c.name.clone()).collect();
            let hp = self.civs[ci].hp.clone();
            let new_id = self.civs.len();
            let mut color_used = [0u8; MAX_CIV];
            for c in self.civs.iter().filter(|c| c.alive) {
                color_used[c.color as usize] += 1;
            }
            let color = Civ::next_color(&color_used);
            // 分歧：母邦民俗池带噪声遗传（神经分化 → 文化分化）
            let mut nc = Civ::new(
                new_id as u32,
                color,
                culture,
                civ_net,
                hp,
                &mut name_rng,
                &taken,
                self.tick,
            );
            nc.customs = self.civs[ci].customs.clone();
            for (_, row) in nc.customs.pool.iter_mut() {
                for v in row.iter_mut() {
                    *v += (self.rng.f01() - 0.5) * 0.06;
                }
            }
            self.civs.push(nc);
            // 邑改宗
            let (sx, sy) = (st.x, st.y);
            let sname = st.name.clone();
            let oldname = self.civs[ci].name.clone();
            let newname = self.civs[new_id].name.clone();
            let switch = |sim: &mut Sim, sid: u32| {
                let s = &mut sim.settles[sid as usize];
                let old = s.civ as usize;
                s.civ = new_id as u16;
                if let Some(pos) = sim.civs[old].settle_ids.iter().position(|&x| x == sid) {
                    sim.civs[old].settle_ids.remove(pos);
                }
                sim.civs[new_id].settle_ids.push(sid);
                for &cell in s.cells.iter() {
                    if sim.territory[cell as usize] == (old + 1) as u16 {
                        sim.territory[cell as usize] = (new_id + 1) as u16;
                        let o = sim.civs[old].terr;
                        sim.civs[old].terr = o.saturating_sub(1);
                        sim.civs[new_id].terr += 1;
                    }
                }
            };
            switch(self, s);
            // 邻近文化更近者亦随之
            let neighbors: Vec<u32> = self
                .settles
                .iter()
                .enumerate()
                .filter(|&(i2, st2)| {
                    i2 != s as usize
                        && st2.alive
                        && st2.civ as usize == ci
                        && (st2.x as i32 - sx as i32).abs() + (st2.y as i32 - sy as i32).abs() <= 12
                })
                .map(|(i2, _)| i2 as u32)
                .collect();
            for nb in neighbors {
                let closer = crate::culture::culture_dist(&self.settles[nb as usize].culture, &culture)
                    < crate::culture::culture_dist(&self.settles[nb as usize].culture, &self.civs[ci].culture);
                if closer {
                    switch(self, nb);
                }
            }
            let y = self.year();
            chronicle!(
                self,
                5,
                3,
                sx,
                sy,
                new_id as i16,
                "{} 年，{} 背 {} 而自立，是为{}。",
                y,
                sname,
                oldname,
                newname
            );
            return; // 每 tick 至多一次分裂
        }
    }

    fn culture_pass(&mut self) {
        for ci in 0..self.civs.len() {
            if !self.civs[ci].alive {
                continue;
            }
            let ids = self.civs[ci].settle_ids.clone();
            let mut acc = [0.0f32; crate::CULT_DIM];
            let mut wsum = 0.0f32;
            for &s in &ids {
                let st = &self.settles[s as usize];
                if st.alive {
                    let w = st.pop as f32 + 1.0;
                    for k in 0..crate::CULT_DIM {
                        acc[k] += st.culture[k] * w;
                    }
                    wsum += w;
                }
            }
            if wsum > 0.0 {
                for k in 0..crate::CULT_DIM {
                    let target = acc[k] / wsum;
                    self.civs[ci].culture[k] = self.civs[ci].culture[k] * 0.6 + target * 0.4;
                }
            }
        }
    }

    // —— 联邦学习（L1 落之识 / L2 邦国之魂：真实反向传播） ——

    fn train_pass(&mut self) {
        let n_civ = self.civs.len();
        for ci in 0..n_civ {
            if !self.civs[ci].alive {
                continue;
            }
            // L1 / L2 训练（60 tick 一轮；60 ≡ 0 mod 12，与 train_pass 调用门相容）
            if self.tick % 60 == 0 {
                let ids = self.civs[ci].settle_ids.clone();
                let mut pushed = false;
                for s in ids {
                    let replay_len = self.settles[s as usize].replay.len();
                    if !self.settles[s as usize].alive || replay_len < 12 {
                        continue;
                    }
                    let hp = Hp { lr: 0.01, gamma: 0.85, entropy: 0.01, v_coef: 0.5, wm_coef: 0.25, sigma: 0.5 };
                    let mut last = None;
                    for _ in 0..2 {
                        let b = self.settles[s as usize].replay.sample(&mut self.rng, 16);
                        let st = self.settles[s as usize].net.train(&b, &hp);
                        last = Some(st);
                    }
                    if let Some(st) = last {
                        self.stats.losses.push(LossSample {
                            tick: self.tick,
                            civ: ci as u16,
                            pg: st.pg,
                            v: st.v,
                            wm: st.wm,
                            ent: st.ent,
                            gnorm: st.gnorm,
                        });
                        pushed = true;
                    }
                }
                if self.civs[ci].civ_replay.len() >= 12 {
                    let hp = self.civs[ci].hp.clone();
                    for _ in 0..2 {
                        let b = self.civs[ci].civ_replay.sample(&mut self.rng, 16);
                        self.civs[ci].civ_net.train(&b, &hp);
                    }
                }
                if self.stats.losses.len() > RING {
                    let overflow = self.stats.losses.len() - RING;
                    self.stats.losses.drain(0..overflow);
                }
                let _ = pushed;
            }
        }
    }

    /// L0 民俗联邦：个体 Q 自下而上汇聚，民俗自上而下扩散（THB tribal customs）。
    pub fn customs_pass(&mut self) {
        for ci in 0..self.civs.len() {
            if !self.civs[ci].alive {
                continue;
            }
            let members: Vec<&crate::behavior::Mind> = self
                .agents
                .iter()
                .filter(|a| a.alive && a.civ as usize == ci)
                .map(|a| &a.mind)
                .collect();
            self.civs[ci].customs.pool_from(&members);
            let customs = self.civs[ci].customs.clone();
            for a in self.agents.iter_mut() {
                if a.alive && a.civ as usize == ci {
                    customs.diffuse(&mut a.mind);
                }
            }
        }
    }

    // —— 度量 ——

    pub fn sample_metrics(&mut self) {
        let mut pop = 0u32;
        let mut well = 0.0f32;
        let mut well_n = 0u32;
        for a in self.agents.iter() {
            if a.alive {
                pop += 1;
                well += crate::wellbeing(a);
                well_n += 1;
            }
        }
        let wellb = if well_n > 0 { well / well_n as f32 } else { 0.0 };
        let civs_alive = self.civs.iter().filter(|c| c.alive).count() as u16;
        let settles_alive = self.settles.iter().filter(|s| s.alive).count() as u16;
        // 远征军在役人数
        self.stats.expedition = self
            .agents
            .iter()
            .filter(|a| a.alive && a.role == 5)
            .count() as u32;
        let tech_total: u16 = self
            .civs
            .iter()
            .filter(|c| c.alive)
            .map(|c| c.tech_list.len() as u16)
            .sum();
        let wars: u16 = (self
            .civs
            .iter()
            .filter(|c| c.alive)
            .map(|c| c.war_with.len())
            .sum::<usize>()
            / 2) as u16;
        let pops: Vec<f32> = self
            .civs
            .iter()
            .filter(|c| c.alive)
            .map(|c| c.pop as f32)
            .collect();
        let terrs: Vec<f32> = self
            .civs
            .iter()
            .filter(|c| c.alive)
            .map(|c| c.terr as f32)
            .collect();
        let entropy = mathf::norm_entropy(&pops);
        let gini_terr = mathf::gini(&terrs);
        self.stats.pop = pop;
        self.stats.civs = civs_alive;
        self.stats.settles = settles_alive;
        self.stats.tech_total = tech_total;
        self.stats.wars = wars;
        self.stats.entropy = entropy;
        self.stats.gini_terr = gini_terr;
        self.stats.well = wellb;
        self.stats.year = self.year();
        if pop > self.stats.pop_peak {
            self.stats.pop_peak = pop;
            if pop == 256 || pop == 512 || pop == 1024 || pop == 2048 {
                let y = self.year();
                chronicle!(self, 10, 2, 0, 0, -1, "{} 年，天下之民逾{}。", y, pop);
            }
        }
        push_ring(&mut self.stats.hist_pop, pop as f32);
        push_ring(&mut self.stats.hist_civ, civs_alive as f32);
        push_ring(&mut self.stats.hist_tech, tech_total as f32);
        push_ring(&mut self.stats.hist_war, wars as f32);
        push_ring(&mut self.stats.hist_well, wellb);
        // 纪元
        let land_total = self.world.land.iter().filter(|&&l| l).count() as f32;
        let era = if pop == 0 {
            7
        } else if self.stats.pop_peak > 200 && (pop as f32) < self.stats.pop_peak as f32 * 0.45 {
            7 // 陵谷（崩溃）
        } else {
            let mut e = 0u8;
            if settles_alive >= 2 {
                e = 1;
            }
            if settles_alive >= 8 {
                e = 2;
            }
            if civs_alive >= 3
                && self.civs.iter().any(|c| c.alive && c.settle_ids.len() >= 2)
            {
                e = 3;
            }
            if tech_total >= 20 {
                e = 4;
            }
            if self.civs.iter().any(|c| c.alive && c.settle_ids.len() >= 8) {
                e = 5;
            }
            if let Some(m) = self
                .civs
                .iter()
                .filter(|c| c.alive)
                .map(|c| c.terr)
                .max()
            {
                if m as f32 > land_total * 0.35 {
                    e = 6;
                }
            }
            e
        };
        if era != self.stats.era {
            let y = self.year();
            chronicle!(
                self,
                10,
                2,
                0,
                0,
                -1,
                "{} 年，天下入{}之世。",
                y,
                ERA_NAMES[era as usize]
            );
            self.stats.era = era;
        }
        self.era = era;
    }

pub fn fingerprint(&self) -> u64 {
        let mut parts = vec![
            self.tick as f32,
            self.stats.pop as f32,
            self.stats.settles as f32,
            self.stats.tech_total as f32,
        ];
        let claim_sum: f32 = self.claim.iter().sum();
        let wealth: f32 = self.settles.iter().filter(|s| s.alive).map(|s| s.wealth).sum();
        let food_sum: f32 = self.food.iter().sum();
        let wolves = self.wolves.len() as f32;
        parts.push(claim_sum);
        parts.push(wealth);
        parts.push(food_sum);
        parts.push(wolves);
        ty_core::fingerprint(&parts)
    }

    // —— 存档（v2：体液/秉性/血缘/孕产；Q 心灵由反射级联保底，重载后自然复学）——

    pub fn save_json(&self) -> String {
        let sv = SaveV1 {
            version: 2,
            tick: self.tick,
            cfg: self.cfg.clone(),
            territory: self.territory.clone(),
            claim: self.claim.clone(),
            sowner: self.sowner.clone(),
            shelter: self.shelter.clone(),
            grave: self.grave.clone(),
            food: self.food.clone(),
            wolves: self
                .wolves
                .iter()
                .map(|w| WolfSave { x: w.x, y: w.y, hp: w.hp, cd: w.cd })
                .collect(),
            agents: self
                .agents
                .iter()
                .map(|a| AgentSave {
                    id: a.id,
                    civ: a.civ,
                    female: a.female,
                    x: a.x,
                    y: a.y,
                    age: a.age,
                    max_age: a.max_age,
                    energy: a.energy,
                    hydration: a.hydration,
                    health: a.health,
                    sleep_debt: a.sleep_debt,
                    infection: a.infection,
                    fear: a.fear,
                    needs: a.needs,
                    role: a.role,
                    traits: a.traits.clone(),
                    skills: a.skills,
                    partner: a.partner,
                    mother: a.mother,
                    father: a.father,
                    children: a.children.clone(),
                    pregnant: a.pregnant,
                    birth_cd: a.birth_cd,
                    inv_food: a.inv_food,
                    inv_water: a.inv_water,
                    inv_wood: a.inv_wood,
                    inv_stone: a.inv_stone,
                    home: a.home,
                    home_tile: a.home_tile,
                    last_act: a.last_act,
                    alive: a.alive,
                })
                .collect(),
            settles: self
                .settles
                .iter()
                .map(|s| SettleSave {
                    civ: s.civ,
                    x: s.x,
                    y: s.y,
                    pop: s.pop,
                    stock: s.stock,
                    buildings: s.buildings,
                    culture: s.culture,
                    wealth: s.wealth,
                    prosperity: s.prosperity,
                    name: s.name.clone(),
                    founded: s.founded,
                    war_heat: s.war_heat,
                    defense: s.defense,
                    budget_acc: s.budget_acc,
                    cells: s.cells.clone(),
                    deposits: s.deposits,
                    pol: s.pol,
                    focus: s.focus,
                })
                .collect(),
            civs: self
                .civs
                .iter()
                .map(|c| CivSave {
                    name: c.name.clone(),
                    color: c.color,
                    culture: c.culture,
                    civ_net: c.civ_net.export_params(),
                    tech_mask: c.tech_mask,
                    tech_list: c.tech_list.clone(),
                    settle_ids: c.settle_ids.clone(),
                    founded: c.founded,
                    died: c.died,
                    pol: c.pol,
                    pol_eff: c.pol_eff,
                    war_with: c.war_with.clone(),
                    score_prev: c.score_prev,
                    pop: c.pop,
                    terr: c.terr,
                    wars_fought: c.wars_fought,
                    last_innov: c.last_innov,
                    customs: c
                        .customs
                        .pool
                        .iter()
                        .map(|(k, v)| QRowSave { key: *k, q: v.clone() })
                        .collect(),
                    mandate: c.mandate,
                    dynasty: c.dynasty,
                    dynasty_at: c.dynasty_at,
                    dynasty_mark: c.dynasty_mark,
                })
                .collect(),
            events: self.events.clone(),
            hist_pop: self.stats.hist_pop.clone(),
            hist_civ: self.stats.hist_civ.clone(),
            hist_tech: self.stats.hist_tech.clone(),
            hist_war: self.stats.hist_war.clone(),
            hist_well: self.stats.hist_well.clone(),
            losses: self.stats.losses.clone(),
            next_agent_id: self.next_agent_id,
            pop_peak: self.stats.pop_peak,
            era: self.era,
        };
        serde_json::to_string(&sv).unwrap_or_default()
    }

    pub fn load_json(text: &str) -> Result<Sim, String> {
        let sv: SaveV1 = serde_json::from_str(text).map_err(|e| e.to_string())?;
        if sv.version < 2 {
            return Err("存档版本过旧（v1 神经民档不兼容行为层 v2）".into());
        }
        let mut sim = Sim::new(sv.cfg.clone());
        sim.tick = sv.tick;
        sim.territory = sv.territory;
        sim.claim = sv.claim;
        sim.sowner = sv.sowner;
        if sv.shelter.len() == sim.shelter.len() {
            sim.shelter = sv.shelter;
        }
        if sv.grave.len() == sim.grave.len() {
            sim.grave = sv.grave;
        }
        if sv.food.len() == sim.food.len() {
            sim.food = sv.food;
        }
        sim.wolves = sv
            .wolves
            .into_iter()
            .map(|w| crate::behavior::Wolf { x: w.x, y: w.y, hp: w.hp, cd: w.cd })
            .collect();
        sim.events = sv.events;
        sim.stats.hist_pop = sv.hist_pop;
        sim.stats.hist_civ = sv.hist_civ;
        sim.stats.hist_tech = sv.hist_tech;
        sim.stats.hist_war = sv.hist_war;
        sim.stats.hist_well = sv.hist_well;
        sim.stats.losses = sv.losses;
        sim.stats.pop_peak = sv.pop_peak;
        sim.era = sv.era;
        sim.next_agent_id = sv.next_agent_id;
        // 恢复邦国
        for (i, cs) in sv.civs.iter().enumerate() {
            let taken: Vec<String> = sim.civs.iter().map(|c| c.name.clone()).collect();
            let civ_net = AcNet::new(
                sim.cfg.nn.civ_in,
                &[sim.cfg.nn.civ_hid],
                4,
                0,
                &mut sim.rng,
            );
            let hp = Hp {
                lr: sim.cfg.nn.lr,
                gamma: sim.cfg.nn.gamma,
                entropy: sim.cfg.nn.entropy,
                v_coef: sim.cfg.nn.v_coef,
                wm_coef: sim.cfg.nn.wm_coef,
                sigma: sim.cfg.nn.sigma,
            };
            let mut civ = Civ::new(
                i as u32,
                cs.color,
                cs.culture,
                civ_net,
                hp,
                &mut sim.name_rng,
                &taken,
                cs.founded,
            );
            civ.name = cs.name.clone();
            civ.civ_net.import_params(&cs.civ_net);
            civ.tech_mask = cs.tech_mask;
            civ.tech_list = cs.tech_list.clone();
            civ.settle_ids = cs.settle_ids.clone();
            civ.founded = cs.founded;
            civ.died = cs.died;
            civ.pol = cs.pol;
            civ.pol_eff = cs.pol_eff;
            civ.war_with = cs.war_with.clone();
            civ.score_prev = cs.score_prev;
            civ.pop = cs.pop;
            civ.terr = cs.terr;
            civ.wars_fought = cs.wars_fought;
            civ.last_innov = cs.last_innov;
            // 王朝：天命恢复（旧档缺省 → MANDATE_INIT）
            civ.mandate = cs.mandate;
            civ.dynasty = cs.dynasty;
            civ.dynasty_at = cs.dynasty_at;
            civ.dynasty_mark = cs.dynasty_mark;
            for row in &cs.customs {
                civ.customs.pool.insert(row.key, row.q.clone());
            }
            civ.refresh_tech();
            sim.civs.push(civ);
        }
        // 恢复聚落
        for (i, ss) in sv.settles.iter().enumerate() {
            let civ_idx = ss.civ as usize;
            let culture = if civ_idx < sim.civs.len() {
                sim.civs[civ_idx].culture
            } else {
                [0.2; crate::CULT_DIM]
            };
            let net = AcNet::new(
                sim.cfg.nn.settle_in,
                &[sim.cfg.nn.settle_hid],
                4,
                0,
                &mut sim.rng,
            );
            let taken: Vec<String> = sim.settles.iter().map(|s| s.name.clone()).collect();
            let mut s = Settlement::new(
                i as u32,
                ss.civ,
                ss.x,
                ss.y,
                &culture,
                net,
                &mut sim.name_rng,
                &taken,
                ss.founded,
            );
            s.name = ss.name.clone();
            s.pop = ss.pop;
            s.stock = ss.stock;
            s.buildings = ss.buildings;
            s.culture = ss.culture;
            s.wealth = ss.wealth;
            s.prosperity = ss.prosperity;
            s.war_heat = ss.war_heat;
            s.defense = ss.defense;
            s.budget_acc = ss.budget_acc;
            s.cells = ss.cells.clone();
            s.deposits = ss.deposits;
            s.pol = ss.pol;
            s.focus = ss.focus;
            sim.settles.push(s);
        }
        // 恢复民（Q 心灵不序列化：反射级联保底，重载后自然复学）
        for asv in sv.agents.iter() {
            let civ_idx = asv.civ as usize;
            let mut traits = asv.traits.clone();
            if civ_idx < sim.civs.len() {
                // 民俗池注一行作初始心识
                if let Some(row) = sim.civs[civ_idx].customs.pool.values().next() {
                    let mut mind = crate::behavior::Mind::default();
                    if let Some(k) = sim.civs[civ_idx].customs.pool.keys().next() {
                        let m = mind.q.row_mut(*k);
                        for (i, v) in row.iter().enumerate() {
                            if i < m.q.len() {
                                m.q[i] = *v;
                            }
                        }
                        sim.agents.push(Agent {
                            id: asv.id,
                            civ: asv.civ,
                            alive: asv.alive,
                            female: asv.female,
                            x: asv.x,
                            y: asv.y,
                            age: asv.age,
                            max_age: asv.max_age,
                            energy: asv.energy,
                            hydration: asv.hydration,
                            health: asv.health,
                            sleep_debt: asv.sleep_debt,
                            infection: asv.infection,
                            fear: asv.fear,
                            needs: asv.needs,
                            role: asv.role,
                            traits,
                            skills: asv.skills,
                            mind,
                            memories: crate::behavior::memory::Memories::default(),
                            dread: 0,
                            partner: asv.partner,
                            mother: asv.mother,
                            father: asv.father,
                            children: asv.children.clone(),
                            friends: Vec::new(),
                            pregnant: asv.pregnant,
                            birth_cd: asv.birth_cd,
                            attracted_to: 0,
                            inv_food: asv.inv_food,
                            inv_water: asv.inv_water,
                            inv_wood: asv.inv_wood,
                            inv_stone: asv.inv_stone,
                            home: asv.home,
                            home_tile: asv.home_tile,
                            last_act: asv.last_act,
                            thought: crate::behavior::ThoughtBuf::default(),
                            awake: false,
                            grief_ticks: 0,
                            joy_ticks: 0,
                            loneliness: 0.2,
                            vx: 0.0,
                            vy: 0.0,
                            work_plan: None,
                        });
                        continue;
                    }
                }
            }
            traits = traits;
            sim.agents.push(Agent {
                id: asv.id,
                civ: asv.civ,
                alive: asv.alive,
                female: asv.female,
                x: asv.x,
                y: asv.y,
                age: asv.age,
                max_age: asv.max_age,
                energy: asv.energy,
                hydration: asv.hydration,
                health: asv.health,
                sleep_debt: asv.sleep_debt,
                infection: asv.infection,
                fear: asv.fear,
                needs: asv.needs,
                role: asv.role,
                traits,
                skills: asv.skills,
                mind: crate::behavior::Mind::default(),
                memories: crate::behavior::memory::Memories::default(),
                dread: 0,
                partner: asv.partner,
                mother: asv.mother,
                father: asv.father,
                children: asv.children.clone(),
                friends: Vec::new(),
                pregnant: asv.pregnant,
                birth_cd: asv.birth_cd,
                attracted_to: 0,
                inv_food: asv.inv_food,
                inv_water: asv.inv_water,
                inv_wood: asv.inv_wood,
                inv_stone: asv.inv_stone,
                home: asv.home,
                home_tile: asv.home_tile,
                last_act: asv.last_act,
                thought: crate::behavior::ThoughtBuf::default(),
                awake: false,
                grief_ticks: 0,
                joy_ticks: 0,
                loneliness: 0.2,
                vx: 0.0,
                vy: 0.0,
                work_plan: None,
            });
        }
        sim.rebuild_near_grid();
        sim.rebuild_id_map();
        sim.recount_pop();
        Ok(sim)
    }
}

// —— 存档结构 ——

#[derive(Serialize, Deserialize)]
struct WolfSave {
    x: f32,
    y: f32,
    hp: f32,
    cd: u32,
}

#[derive(Serialize, Deserialize)]
struct QRowSave {
    key: u64,
    q: Vec<f32>,
}

#[derive(Serialize, Deserialize)]
struct AgentSave {
    id: u32,
    civ: u16,
    female: bool,
    x: f32,
    y: f32,
    age: f32,
    max_age: f32,
    energy: f32,
    hydration: f32,
    health: f32,
    sleep_debt: f32,
    infection: f32,
    fear: f32,
    needs: [f32; 3],
    /// 职业分野（0..5；旧档无此字段 → 0 民）。
    #[serde(default)]
    role: u8,
    traits: crate::behavior::Traits,
    skills: [f32; 6],
    partner: u32,
    mother: u32,
    father: u32,
    children: Vec<u32>,
    pregnant: u32,
    birth_cd: u32,
    inv_food: f32,
    inv_water: u8,
    inv_wood: u8,
    inv_stone: u8,
    home: i32,
    home_tile: i32,
    last_act: u8,
    alive: bool,
}

#[derive(Serialize, Deserialize)]
struct SettleSave {
    civ: u16,
    x: u16,
    y: u16,
    pop: u32,
    stock: [f32; 5],
    buildings: u16,
    culture: [f32; 6],
    wealth: f32,
    prosperity: f32,
    name: String,
    founded: u32,
    war_heat: f32,
    defense: f32,
    budget_acc: f32,
    cells: Vec<u32>,
    deposits: f32,
    pol: u8,
    focus: [f32; 4],
}

#[derive(Serialize, Deserialize)]
struct CivSave {
    name: String,
    color: u8,
    culture: [f32; 6],
    civ_net: Vec<f32>,
    tech_mask: u64,
    tech_list: Vec<u8>,
    settle_ids: Vec<u32>,
    founded: u32,
    died: u32,
    pol: u8,
    pol_eff: [f32; 4],
    war_with: Vec<u16>,
    score_prev: f32,
    pop: u32,
    terr: u32,
    wars_fought: u32,
    last_innov: u32,
    customs: Vec<QRowSave>,
    #[serde(default = "mandate_default")]
    mandate: f32,
    #[serde(default)]
    dynasty: u32,
    #[serde(default)]
    dynasty_at: u32,
    #[serde(default = "mark_default")]
    dynasty_mark: bool,
}

fn mandate_default() -> f32 {
    crate::dynasty::MANDATE_INIT
}
fn mark_default() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
struct SaveV1 {
    version: u32,
    tick: u32,
    cfg: Config,
    territory: Vec<u16>,
    claim: Vec<f32>,
    sowner: Vec<u16>,
    shelter: Vec<f32>,
    grave: Vec<u8>,
    food: Vec<f32>,
    wolves: Vec<WolfSave>,
    agents: Vec<AgentSave>,
    settles: Vec<SettleSave>,
    civs: Vec<CivSave>,
    events: Vec<Event>,
    hist_pop: Vec<f32>,
    hist_civ: Vec<f32>,
    hist_tech: Vec<f32>,
    hist_war: Vec<f32>,
    hist_well: Vec<f32>,
    losses: Vec<LossSample>,
    next_agent_id: u32,
    pop_peak: u32,
    era: u8,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_determinism() {
        let cfg = Config::default();
        let mut a = Sim::new(cfg.clone());
        let mut b = Sim::new(cfg);
        for _ in 0..300 {
            a.step();
            b.step();
        }
        assert_eq!(a.fingerprint(), b.fingerprint(), "同一 seed 必须产生同一世界");
    }

    #[test]
    fn test_thoughts_and_intents() {
        let mut sim = Sim::new(Config::default());
        for _ in 0..400 {
            sim.step();
        }
        // 心声应已产生（The Human Box 之魂）
        let with_thought = sim.agents.iter().filter(|a| a.alive && !a.thought.is_empty()).count();
        assert!(with_thought > 10, "心声应大量出现，实际 {}", with_thought);
        let with_intent = sim
            .agents
            .iter()
            .filter(|a| a.alive && a.mind.intent.is_some())
            .count();
        assert!(with_intent > 0, "意图状态机应运转");
    }

    #[test]
    fn test_emergence_survival() {
        let mut sim = Sim::new(Config::default());
        for _ in 0..800 {
            sim.step();
        }
        assert!(sim.stats.pop >= 100, "人口应存活并增长，实际 {}", sim.stats.pop);
        assert!(sim.stats.settles >= 2, "新聚落应涌现，实际 {}", sim.stats.settles);
        assert!(sim.stats.tech_total >= 1, "发明应涌现");
        let claimed = sim.territory.iter().filter(|&&t| t > 0).count();
        assert!(claimed >= 60, "领土应扩张，实际 {} 格", claimed);
        assert!(!sim.stats.losses.is_empty(), "L1/L2 训练应发生");
        assert!(sim.stats.losses.iter().all(|l| l.pg.is_finite() && l.wm.is_finite()));
    }

    #[test]
    fn test_territory_connected() {
        let mut sim = Sim::new(Config::default());
        for _ in 0..300 {
            sim.step();
        }
        // 每个聚落：BFS 从首格遍历同属格，应可达全部己格
        for si in 0..sim.settles.len() {
            let s = &sim.settles[si];
            if !s.alive || s.cells.is_empty() {
                continue;
            }
            let w = sim.world.w as usize;
            // 分量分析：战争飞地允许，但孤立单格与碎片过多视为异常
            let n_all = (sim.world.w * sim.world.h) as usize;
            let mut seen = vec![0u8; n_all];
            let mut comps: Vec<usize> = Vec::new();
            for &c0 in &s.cells {
                let c0 = c0 as usize;
                if seen[c0] != 0 || sim.sowner[c0] != (si as u16 + 1) {
                    continue;
                }
                let mut size = 0usize;
                let mut stack = vec![c0];
                seen[c0] = 1;
                while let Some(c) = stack.pop() {
                    size += 1;
                    let (cx, cy) = (c % w, c / w);
                    for (ox, oy) in [
                        (-1, 0), (1, 0), (0, -1), (0, 1),
                        (-1, -1), (1, 1), (-1, 1), (1, -1),
                    ] {
                        let nx = cx as i32 + ox;
                        let ny = cy as i32 + oy;
                        if nx < 0 || ny < 0 || nx >= w as i32 || ny >= sim.world.h as i32 {
                            continue;
                        }
                        let n = (ny as usize) * w + nx as usize;
                        if seen[n] == 0 && sim.sowner[n] == (si as u16 + 1) {
                            seen[n] = 1;
                            stack.push(n);
                        }
                    }
                }
                comps.push(size);
            }
            let live: usize = s
                .cells
                .iter()
                .filter(|&&c| sim.sowner[c as usize] == (si as u16 + 1))
                .count();
            let singletons = comps.iter().filter(|&&x| x == 1).count();
            let biggest = comps.iter().cloned().max().unwrap_or(0);
            assert!(
                comps.len() <= 5,
                "聚落 {} 碎片过多：{:?}",
                s.name,
                comps
            );
            assert!(
                singletons == 0,
                "聚落 {} 存在孤立单格（{}个），territory 视觉异常",
                s.name,
                singletons
            );
            // 战争/触须交叉可产生飞地，但主体应过半
            assert!(
                biggest as f32 >= live as f32 * 0.5,
                "聚落 {} 主体过碎：最大分量 {} / {}",
                s.name,
                biggest,
                live
            );
        }
    }
}

