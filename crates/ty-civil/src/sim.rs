//! 天演总编排：世界 → 部族 → 纯涌现演化循环。

use crate::agent::Agent;
use crate::chronicle::Event;
use crate::civ::Civ;
use crate::culture::{INV, INV_NAMES};
use crate::metrics::{push_ring, LossSample, Stats, RING};
use crate::settle::{Settlement, BUILDING_AT, BUILDING_NAMES, B_SHRINE};
use crate::{ERA_NAMES, MAX_CIV, N_ACT, N_CONT, OBS_DIM, wellbeing};
use serde::{Deserialize, Serialize};
use ty_core::config::Config;
use ty_core::mathf;
use ty_core::rng::Rng;
use ty_neural::{AcNet, Hp, Trans};
use ty_world::World;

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
    pub events: Vec<Event>,
    /// 贸易边（渲染神经突触网）。
    pub trade_edges: Vec<(u32, u32)>,
    pub stats: Stats,
    /// 半分辨率最近聚落网格（-1 无）。
    pub near_settle: Vec<i32>,
    pub near_dist: Vec<f32>,
    /// 每格民数。
    pub cell_count: Vec<u16>,
    /// 邦国两两战意（含亡国记录位）。
    pub heat: [[f32; crate::HEAT_N]; crate::HEAT_N],
    pub era: u8,
    pub next_agent_id: u32,
}

impl Sim {
    pub fn new(cfg: Config) -> Sim {
        let world = World::gen(&cfg.world, cfg.seed);
        let n = (world.w * world.h) as usize;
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
            events: Vec::new(),
            trade_edges: Vec::new(),
            stats: Stats::default(),
            near_settle: Vec::new(),
            near_dist: Vec::new(),
            cell_count: vec![0; n],
            heat: [[0.0; crate::HEAT_N]; crate::HEAT_N],
            era: 0,
            next_agent_id: 0,
            cfg,
        };
        sim.init_tribes();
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
            let brain = AcNet::new(
                OBS_DIM,
                &[self.cfg.nn.hid1, self.cfg.nn.hid2],
                N_ACT,
                N_CONT,
                &mut self.rng,
            );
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
                brain,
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
            self.sowner[i] = 1;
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
            // 民
            for _ in 0..self.cfg.sim.agents_per_tribe {
                let px = x as f32 + self.rng.range(-3.0, 3.0);
                let py = y as f32 + self.rng.range(-3.0, 3.0);
                let mut brain = self.civs[civ_idx].brain.clone();
                brain.perturb(&mut self.rng, 0.05);
                let id = self.next_agent_id;
                self.next_agent_id += 1;
                self.agents.push(Agent {
                    id,
                    civ: civ_idx as u16,
                    alive: true,
                    x: px,
                    y: py,
                    needs: [0.5, 0.5, 0.5, 0.3, 0.3],
                    health: 1.0,
                    age: self.rng.range(0.0, 60.0),
                    brain,
                    last_act: 0,
                    home: -1,
                    carry: 0.0,
                    well_prev: 0.0,
                    life_roll: self.rng.range(0.85, 1.25),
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

    fn enemy_near(&self, x: u32, y: u32, civ: u16) -> bool {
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
        // 归巢方向（带符号）：网络可据此学会归返
        let (dxh, dyh) = if sid >= 0 {
            let s = &self.settles[sid as usize];
            let dx = (s.x as f32 - a.x) / 16.0;
            let dy = (s.y as f32 - a.y) / 16.0;
            (dx.clamp(-1.0, 1.0), dy.clamp(-1.0, 1.0))
        } else {
            (0.0, 0.0)
        };
        let mut obs = vec![0.0f32; OBS_DIM];
        obs[0] = a.needs[0];
        obs[1] = a.needs[1];
        obs[2] = a.needs[2];
        obs[3] = a.needs[3];
        obs[4] = a.needs[4];
        obs[5] = a.health.min(1.0);
        obs[6] = self.world.res[ci][4]; // 土（食）
        obs[7] = self.world.res[ci][2]; // 水
        obs[8] = if sid >= 0 { 1.0 } else { 0.0 };
        obs[9] = dxh;
        obs[10] = dyh;
        obs[11] = threat;
        obs[12] = crowd;
        obs[13] = (a.carry / 3.0).min(1.0);
        for v in obs.iter_mut() {
            if v.is_finite() {
                *v = v.clamp(-1.0, 1.0);
            }
        }
        obs
    }

    // —— 主循环 ——

    pub fn step(&mut self) {
        self.tick += 1;
        self.cell_count.fill(0);
        for a in self.agents.iter() {
            if a.alive {
                let i = self.cell_idx_f(a.x, a.y);
                self.cell_count[i] += 1;
            }
        }
        if self.tick % 8 == 0 {
            self.rebuild_near_grid();
        }
        if self.tick % self.cfg.sim.trade_every == 0 {
            self.trade_pass();
        }
        self.settle_tick();
        self.agent_tick();
        self.recount_pop();
        self.births();
        self.territory_tick();
        self.civ_tick();
        self.war_tick();
        if self.tick % self.cfg.nn.train_every == 0 {
            self.train_pass();
        }
        if self.tick % self.cfg.nn.sync_every == 0 {
            self.culture_sync();
        }
        if self.tick % 4 == 0 {
            self.sample_metrics();
        }
    }

    // —— 民的一日 ——

    fn agent_tick(&mut self) {
        let n_agents = self.agents.len();
        for ai in 0..n_agents {
            if !self.agents[ai].alive {
                continue;
            }
            // 需求衰减与健康
            let (hregen, mdecay) = {
                let civ_idx = self.agents[ai].civ as usize;
                let fx = &self.civs[civ_idx].fx;
                (fx.health, fx.meaning_decay)
            };
            {
                let a = &mut self.agents[ai];
                a.age += 1.0;
                a.needs[0] -= self.cfg.sim.metabolism;
                a.needs[1] -= 0.010;
                a.needs[2] -= 0.006;
                a.needs[3] -= 0.006;
                a.needs[4] -= 0.007 * mdecay;
                for k in a.needs.iter_mut() {
                    if *k < 0.0 {
                        *k = 0.0;
                    }
                }
                let avg = (a.needs[0] + a.needs[1] + a.needs[2] + a.needs[3] + a.needs[4]) / 5.0;
                if a.needs[0] < 0.02 {
                    a.health -= 0.06;
                } else if a.needs[0] > 0.5 && avg > 0.45 {
                    a.health = (a.health + 0.012 * hregen).min(1.0);
                }
            }
            // 死亡（终局转移，真实强化信号）
            let dying = {
                let a = &self.agents[ai];
                a.health <= 0.0 || a.age > self.cfg.sim.lifespan * a.life_roll
            };
            if dying {
                let obs = self.build_obs(ai);
                let civ_us = self.agents[ai].civ as usize;
                self.civs[civ_us].replay.push(Trans {
                    obs: obs.clone(),
                    act: self.agents[ai].last_act as usize,
                    cont: vec![],
                    logp: 0.0,
                    rew: -2.0,
                    next: obs,
                    done: 1.0,
                });
                self.agents[ai].alive = false;
                continue;
            }
            // 观测 → 大脑 → 动作
            let obs = self.build_obs(ai);
            let out = self.agents[ai].brain.act(&obs, &mut self.rng);
            let rew = self.exec_act(ai, out.a, &out.cont);
            // 移动（连续动作）
            {
                let spd = self.cfg.sim.move_speed;
                let (ox, oy) = (self.agents[ai].x, self.agents[ai].y);
                let mut nx = ox + out.cont[0] * spd + (self.rng.f01() - 0.5) * 0.3;
                let mut ny = oy + out.cont[1] * spd + (self.rng.f01() - 0.5) * 0.3;
                nx = nx.clamp(0.5, (self.world.w - 1) as f32 - 0.5);
                ny = ny.clamp(0.5, (self.world.h - 1) as f32 - 0.5);
                if self.world.passable(self.cell_idx_f(nx, ny)) {
                    self.agents[ai].x = nx;
                    self.agents[ai].y = ny;
                } else if self.world.passable(self.cell_idx_f(nx, oy)) {
                    self.agents[ai].x = nx;
                    if self.world.passable(self.cell_idx_f(nx, ny)) {
                        self.agents[ai].y = ny;
                    }
                } else if self.world.passable(self.cell_idx_f(ox, ny)) {
                    self.agents[ai].y = ny;
                }
            }
            // 归属聚落
            {
                let cx = self.agents[ai].x.max(0.0).floor() as u32;
                let cy = self.agents[ai].y.max(0.0).floor() as u32;
                let (sid, sdist) = self.near_settle_at(cx, cy);
                if sid >= 0 && sdist <= 8.0 {
                    self.agents[ai].home = sid;
                } else {
                    self.agents[ai].home = -1;
                }
            }
            // 幸福度差分奖励
            let well_now = wellbeing(&self.agents[ai].needs);
            let r = rew + (well_now - self.agents[ai].well_prev) * 2.0;
            self.agents[ai].well_prev = well_now;
            self.agents[ai].last_act = out.a as u8;
            let next = self.build_obs(ai);
            let civ_us = self.agents[ai].civ as usize;
            self.civs[civ_us].replay.push(Trans {
                obs,
                act: out.a,
                cont: out.cont.clone(),
                logp: out.logp,
                rew: r,
                next,
                done: 0.0,
            });
        }
    }

    fn home_focus(&self, ai: usize) -> [f32; 4] {
        let h = self.agents[ai].home;
        if h >= 0 {
            self.settles[h as usize].focus
        } else {
            [1.0; 4]
        }
    }

    fn exec_act(&mut self, ai: usize, act: usize, cont: &[f32]) -> f32 {
        let civ_idx = self.agents[ai].civ as usize;
        let x = self.agents[ai].x.max(0.0).floor() as u32;
        let y = self.agents[ai].y.max(0.0).floor() as u32;
        let ci = self.world.idx(x, y);
        match act {
            0 => {
                // 觅食
                let food_mult = self.civs[civ_idx].fx.food;
                let focus = self.home_focus(ai);
                let gain = self.world.res[ci][4] * 0.5 * food_mult * focus[0];
                let a = &mut self.agents[ai];
                a.needs[0] = (a.needs[0] + gain * 0.7).min(1.0);
                a.carry = (a.carry + gain * 0.3).min(3.0);
                gain * 1.8
            }
            1 => {
                // 汲水
                let gain = self.world.res[ci][2] * 0.5;
                let a = &mut self.agents[ai];
                a.needs[1] = (a.needs[1] + 0.03).min(1.0);
                a.health = (a.health + 0.01 * self.civs[civ_idx].fx.health).min(1.0);
                0.15 * gain
            }
            2 => {
                // 筑居：远方立邑，或归家营建
                if self.agents[ai].carry >= 2.2 {
                    self.try_found_settle(ai)
                } else if self.agents[ai].home >= 0 {
                    self.deposit(ai)
                } else {
                    -0.08
                }
            }
            3 => {
                // 迁徙（奖励=新地水土更好；远行而归巢亦有微酬）
                let tx = (self.agents[ai].x + cont[0] * 2.0).max(0.0).floor() as u32;
                let ty = (self.agents[ai].y + cont[1] * 2.0).max(0.0).floor() as u32;
                let ni = self.world.idx(tx, ty);
                let better =
                    self.world.res[ni][4] + self.world.res[ni][2] * 0.5 > self.world.res[ci][4] + self.world.res[ci][2] * 0.5;
                let mut r = 0.02 + if better { 0.08 } else { 0.0 };
                let home = self.agents[ai].home;
                if home >= 0 {
                    let s = &self.settles[home as usize];
                    let d0 = (s.x as f32 - self.agents[ai].x).abs()
                        + (s.y as f32 - self.agents[ai].y).abs();
                    let d1 = (s.x as f32 - tx as f32).abs() + (s.y as f32 - ty as f32).abs();
                    if d0 > 6.0 && d1 < d0 {
                        r += 0.06;
                    }
                }
                r
            }
            4 => {
                // 交易
                if self.agents[ai].home >= 0 {
                    self.deposit(ai)
                } else {
                    -0.05
                }
            }
            5 => {
                // 礼祀（在邑倍之，野祭亦可安魂）
                let home = self.agents[ai].home;
                let shrine = home >= 0
                    && self.settles[home as usize].buildings & B_SHRINE != 0;
                if home >= 0 {
                    let m = if shrine { 0.09 } else { 0.05 };
                    {
                        let a = &mut self.agents[ai];
                        a.needs[4] = (a.needs[4] + m).min(1.0);
                        a.needs[2] = (a.needs[2] + 0.03).min(1.0);
                    }
                    self.settles[home as usize].culture[3] += 0.004;
                    if shrine { 0.14 } else { 0.07 }
                } else {
                    let a = &mut self.agents[ai];
                    a.needs[4] = (a.needs[4] + 0.03).min(1.0);
                    a.needs[2] = (a.needs[2] + 0.01).min(1.0);
                    0.05
                }
            }
            6 => {
                // 探赜
                let a = &mut self.agents[ai];
                a.needs[4] = (a.needs[4] + 0.015).min(1.0);
                a.needs[3] = (a.needs[3] + 0.02).min(1.0);
                0.06 + self.rng.f01() * 0.05
            }
            _ => {
                // 戍守
                let a = &mut self.agents[ai];
                a.needs[1] = (a.needs[1] + 0.08).min(1.0);
                let home = a.home;
                if home >= 0 {
                    let s = &mut self.settles[home as usize];
                    s.defense = (s.defense + 0.02).min(4.0);
                    s.culture[0] += 0.003;
                }
                if self.civs[civ_idx].at_war() {
                    0.3
                } else {
                    0.03
                }
            }
        }
    }

    /// 投放/营建（交易与筑居共用）。
    fn deposit(&mut self, ai: usize) -> f32 {
        let home = self.agents[ai].home as usize;
        let carry = self.agents[ai].carry;
        let y = self.year();
        {
            let a = &mut self.agents[ai];
            a.needs[2] = (a.needs[2] + 0.06).min(1.0);
            a.needs[3] = (a.needs[3] + 0.03).min(1.0);
            a.carry = 0.0;
        }
        let mut unlock: Option<u16> = None;
        let (name, sx, sy, civ) = {
            let s = &mut self.settles[home];
            s.stock[4] += carry * 0.8;
            s.wealth += carry * 0.4;
            s.deposits += carry;
            for k in 0..6u16 {
                if s.deposits >= BUILDING_AT[k as usize] && s.buildings & (1 << k) == 0 {
                    s.buildings |= 1 << k;
                    unlock = Some(k);
                }
            }
            (s.name.clone(), s.x, s.y, s.civ)
        };
        if let Some(k) = unlock {
            chronicle!(
                self,
                12,
                1,
                sx,
                sy,
                civ as i16,
                "{} 年，{} 立{}。",
                y,
                name,
                BUILDING_NAMES[k as usize]
            );
        }
        0.12 + carry * 0.3
    }

    fn try_found_settle(&mut self, ai: usize) -> f32 {
        let x = self.agents[ai].x.max(0.0).floor() as u32;
        let y = self.agents[ai].y.max(0.0).floor() as u32;
        let i = self.world.idx(x, y);
        let (sid, dist) = self.near_settle_at(x, y);
        if sid >= 0 && dist < 11.0 {
            return -0.05;
        }
        if !(self.world.land[i]
            && self.world.res[i][4] + self.world.res[i][2] > 0.75)
        {
            return -0.1;
        }
        let live_settles = self.settles.iter().filter(|s| s.alive).count();
        if live_settles >= self.cfg.sim.settle_cap as usize {
            return -0.1;
        }
        let civ_idx = self.agents[ai].civ as usize;
        let culture = self.civs[civ_idx].culture;
        let net = AcNet::new(
            self.cfg.nn.settle_in,
            &[self.cfg.nn.settle_hid],
            4,
            0,
            &mut self.rng,
        );
        let taken: Vec<String> = self
            .settles
            .iter()
            .filter(|s| s.alive)
            .map(|s| s.name.clone())
            .collect();
        let mut s = Settlement::new(
            self.settles.len() as u32,
            civ_idx as u16,
            x as u16,
            y as u16,
            &culture,
            net,
            &mut self.name_rng,
            &taken,
            self.tick,
        );
        s.cells.push(i as u32);
        self.territory[i] = civ_idx as u16 + 1;
        self.sowner[i] = self.settles.len() as u16 + 1;
        self.claim[i] = 0.5;
        let sid_new = self.settles.len() as u32;
        self.settles.push(s);
        self.civs[civ_idx].settle_ids.push(sid_new);
        self.civs[civ_idx].terr += 1;
        self.agents[ai].carry -= 2.2;
        let name = self.settles[sid_new as usize].name.clone();
        let cname = self.civs[civ_idx].name.clone();
        let biome = self.world.biome_name(i);
        let year = self.year();
        chronicle!(
            self,
            1,
            2,
            x as u16,
            y as u16,
            civ_idx as i16,
            "{} 年，{} 之民筑邑于{}，名曰{}。",
            year,
            cname,
            biome,
            name
        );
        2.2
    }

    fn births(&mut self) {
        let cap = self.cfg.sim.agent_cap;
        let mut alive = self.agents.iter().filter(|a| a.alive).count();
        if alive >= cap as usize {
            return;
        }
        let n_settles = self.settles.len();
        for si in 0..n_settles {
            if !self.settles[si].alive {
                continue;
            }
            let civ_idx = self.settles[si].civ as usize;
            if !self.civs[civ_idx].alive {
                continue;
            }
            let s_pop = self.settles[si].pop;
            if s_pop < 2 {
                continue;
            }
            let food = self.settles[si].stock[4];
            let need_food = s_pop as f32 * 0.08 + 0.5;
            if food > need_food {
                let surplus = ((food / need_food) - 1.0).min(1.0);
                let rate = self.cfg.sim.fertility * s_pop as f32 * (0.5 + surplus);
                let mut n = rate.floor() as u32;
                if self.rng.chance(rate - n as f32) {
                    n += 1;
                }
                n = n.min(3);
                for _ in 0..n {
                    if alive >= cap as usize {
                        break;
                    }
                    alive += 1;
                    let px = self.settles[si].x as f32 + self.rng.range(-2.0, 2.0);
                    let py = self.settles[si].y as f32 + self.rng.range(-2.0, 2.0);
                    let mut brain = self.civs[civ_idx].brain.clone();
                    brain.perturb(&mut self.rng, self.cfg.nn.perturb);
                    let id = self.next_agent_id;
                    self.next_agent_id += 1;
                    self.agents.push(Agent {
                        id,
                        civ: civ_idx as u16,
                        alive: true,
                        x: px,
                        y: py,
                        needs: [0.5, 0.5, 0.5, 0.3, 0.3],
                        health: 1.0,
                        age: 0.0,
                        brain,
                        last_act: 0,
                        home: si as i32,
                        carry: 0.0,
                        well_prev: 0.0,
                        life_roll: self.rng.range(0.85, 1.25),
                    });
                }
            }
        }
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
                gain *= 0.03 * focus0 * fx_food;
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
            // 防御衰减与繁荣
            self.settles[si].defense = (self.settles[si].defense - 0.008).max(0.5);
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
            if dist <= 0.22 {
                continue;
            }
            let p = self.cfg.sim.secede_p * 128.0 * (dist - 0.2).max(0.0);
            if !self.rng.chance(p) {
                continue;
            }
            // 立国
            let culture = st.culture;
            let brain = self.civs[ci].brain.clone();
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
            let mut nc = Civ::new(
                new_id as u32,
                color,
                culture,
                brain,
                civ_net,
                hp,
                &mut name_rng,
                &taken,
                self.tick,
            );
            nc.brain.perturb(&mut self.rng, 0.06); // 分歧：神经与文化双重分化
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

    // —— 联邦学习 ——

    fn train_pass(&mut self) {
        let batch = self.cfg.nn.batch as usize;
        let epochs = self.cfg.nn.epochs as usize;
        let n_civ = self.civs.len();
        for ci in 0..n_civ {
            if !self.civs[ci].alive {
                continue;
            }
            if self.civs[ci].replay.len() >= 16.min(batch) {
                let hp = self.civs[ci].hp.clone();
                let mut last = None;
                for _ in 0..epochs {
                    let b = self.civs[ci].replay.sample(&mut self.rng, batch);
                    let st = self.civs[ci].brain.train(&b, &hp);
                    last = Some(st);
                }
                if let Some(st) = last {
                    self.civs[ci].train_stats = st.clone();
                    if self.stats.losses.len() >= RING {
                        self.stats.losses.remove(0);
                    }
                    self.stats.losses.push(LossSample {
                        tick: self.tick,
                        civ: ci as u16,
                        pg: st.pg,
                        v: st.v,
                        wm: st.wm,
                        ent: st.ent,
                        gnorm: st.gnorm,
                    });
                }
            }
            // L1 / L2 训练（60 tick 一轮）
            if self.tick % 60 == 1 {
                let ids = self.civs[ci].settle_ids.clone();
                for s in ids {
                    let st = &mut self.settles[s as usize];
                    if !st.alive || st.replay.len() < 12 {
                        continue;
                    }
                    let hp = Hp { lr: 0.01, gamma: 0.85, entropy: 0.01, v_coef: 0.5, wm_coef: 0.25, sigma: 0.5 };
                    for _ in 0..2 {
                        let b = st.replay.sample(&mut self.rng, 16);
                        st.net.train(&b, &hp);
                    }
                }
                if self.civs[ci].civ_replay.len() >= 12 {
                    let hp = self.civs[ci].hp.clone();
                    for _ in 0..2 {
                        let b = self.civs[ci].civ_replay.sample(&mut self.rng, 16);
                        self.civs[ci].civ_net.train(&b, &hp);
                    }
                }
            }
        }
    }

    /// 文化灌注：个体神经向文明脑收敛（L0 联邦下渗）。
    pub fn culture_sync(&mut self) {
        let alpha = self.cfg.nn.sync_alpha;
        for ci in 0..self.civs.len() {
            if !self.civs[ci].alive {
                continue;
            }
            let brain = self.civs[ci].brain.clone();
            for a in self.agents.iter_mut() {
                if a.alive && a.civ as usize == ci {
                    a.brain.lerp_from(&brain, alpha);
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
                well += wellbeing(&a.needs);
                well_n += 1;
            }
        }
        let wellb = if well_n > 0 { well / well_n as f32 } else { 0.0 };
        let civs_alive = self.civs.iter().filter(|c| c.alive).count() as u16;
        let settles_alive = self.settles.iter().filter(|s| s.alive).count() as u16;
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

    /// 状态指纹（研究复现校验）。
    pub fn fingerprint(&self) -> u64 {
        let mut parts = vec![
            self.tick as f32,
            self.stats.pop as f32,
            self.stats.settles as f32,
            self.stats.tech_total as f32,
        ];
        let claim_sum: f32 = self.claim.iter().sum();
        let wealth: f32 = self.settles.iter().filter(|s| s.alive).map(|s| s.wealth).sum();
        parts.push(claim_sum);
        parts.push(wealth);
        ty_core::fingerprint(&parts)
    }

    // —— 存档 ——

    pub fn save_json(&self) -> String {
        let sv = SaveV1 {
            version: 1,
            tick: self.tick,
            cfg: self.cfg.clone(),
            territory: self.territory.clone(),
            claim: self.claim.clone(),
            sowner: self.sowner.clone(),
            agents: self
                .agents
                .iter()
                .map(|a| AgentSave {
                    civ: a.civ,
                    x: a.x,
                    y: a.y,
                    needs: a.needs,
                    health: a.health,
                    age: a.age,
                    last_act: a.last_act,
                    home: a.home,
                    carry: a.carry,
                    well_prev: a.well_prev,
                    life_roll: a.life_roll,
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
                    brain: c.brain.export_params(),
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
        let mut sim = Sim::new(sv.cfg.clone());
        sim.tick = sv.tick;
        sim.territory = sv.territory;
        sim.claim = sv.claim;
        sim.sowner = sv.sowner;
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
            let brain = AcNet::new(
                OBS_DIM,
                &[sim.cfg.nn.hid1, sim.cfg.nn.hid2],
                N_ACT,
                N_CONT,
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
                brain,
                civ_net,
                hp,
                &mut sim.name_rng,
                &taken,
                cs.founded,
            );
            civ.name = cs.name.clone();
            civ.brain.import_params(&cs.brain);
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
        // 恢复民（大脑由文明脑 + 确定性扰动重建）
        for (i, asv) in sv.agents.iter().enumerate() {
            let civ_idx = asv.civ as usize;
            let mut brain = sim.civs[civ_idx].brain.clone();
            let mut r = Rng::new(sv.cfg.seed ^ (i as u64).wrapping_mul(2654435761));
            brain.perturb(&mut r, sim.cfg.nn.perturb * 2.0);
            sim.agents.push(Agent {
                id: i as u32,
                civ: asv.civ,
                alive: asv.health > 0.0,
                x: asv.x,
                y: asv.y,
                needs: asv.needs,
                health: asv.health,
                age: asv.age,
                brain,
                last_act: asv.last_act,
                home: asv.home,
                carry: asv.carry,
                well_prev: asv.well_prev,
                life_roll: asv.life_roll,
            });
        }
        sim.rebuild_near_grid();
        sim.recount_pop();
        Ok(sim)
    }
}

// —— 存档结构 ——

#[derive(Serialize, Deserialize)]
struct AgentSave {
    civ: u16,
    x: f32,
    y: f32,
    needs: [f32; 5],
    health: f32,
    age: f32,
    last_act: u8,
    home: i32,
    carry: f32,
    well_prev: f32,
    life_roll: f32,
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
    brain: Vec<f32>,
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
}

#[derive(Serialize, Deserialize)]
struct SaveV1 {
    version: u32,
    tick: u32,
    cfg: Config,
    territory: Vec<u16>,
    claim: Vec<f32>,
    sowner: Vec<u16>,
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
        assert!(!sim.stats.losses.is_empty(), "联邦训练应发生");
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
