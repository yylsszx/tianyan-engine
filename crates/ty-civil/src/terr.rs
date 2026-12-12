//! 领土：一格格向外扩张（带噪声的不规则边界）+ 先驱触须（神经丝线连接远方）。

use crate::sim::Sim;
use crate::settle::Tendril;

impl Sim {
    /// 每 tick：各聚落按预算扩张 + 触须推进。
    pub fn territory_tick(&mut self) {
        // 声称衰减（每 16 tick 批量）：让前沿争夺区随岁月重新开放，
        // 否则边界一旦固化（claim≥0.30 永不衰减）战意恒 0，世界僵死。
        // 有效 ~0.99993/tick：新声称 0.34 衰至争夺线 0.30 约 2k tick（约 7 年），
        // 前沿数十年一换主，兼保稳定与活性。
        if self.tick % 16 == 0 {
            let d = 0.99993f32.powi(16);
            for v in self.claim.iter_mut() {
                *v *= d;
            }
        }
        let n = self.settles.len();
        for si in 0..n {
            if !self.settles[si].alive {
                continue;
            }
            if self.settles[si].tendril.is_some() {
                self.advance_tendril(si);
            }
            let civ_idx = self.settles[si].civ as usize;
            let pol0 = self.civs[civ_idx].pol_eff[0];
            let budget = (self.cfg.terr.budget_base
                + self.settles[si].pop as f32 * self.cfg.terr.budget_pop)
                * pol0;
            self.settles[si].budget_acc += budget;
            let mut steps = 0;
            while self.settles[si].budget_acc >= 1.0 && steps < 8 {
                self.settles[si].budget_acc -= 1.0;
                if !self.claim_one(si) {
                    break;
                }
                steps += 1;
            }
            // 无地可扩时尝试伸出触须
            if self.settles[si].tendril.is_none()
                && self.settles[si].cells.len() > 10
                && self.rng.chance(self.cfg.terr.tendril_p)
            {
                self.start_tendril(si);
            }
        }
    }

    /// 找一个邻接己方领土的最优候选格并声索。不规则边界来自噪声评分。
    fn claim_one(&mut self, si: usize) -> bool {
        let civ_idx = self.settles[si].civ as usize;
        let civ_tag = (civ_idx + 1) as u16;
        let (w, h) = (self.world.w as i32, self.world.h as i32);
        let noise = self.cfg.terr.noise;
        let mut best_cell = u32::MAX;
        let mut best_score = f32::MIN;
        for &cell in self.settles[si].cells.iter().rev().take(256) {
            if self.sowner[cell as usize] != (si as u16 + 1) {
                continue;
            }
            let cx = (cell as i32) % w;
            let cy = (cell as i32) / w;
            for (ox, oy) in [
                (-1, 0),
                (1, 0),
                (0, -1),
                (0, 1),
                (-1, -1),
                (1, 1),
                (-1, 1),
                (1, -1),
            ] {
                let nx = cx + ox;
                let ny = cy + oy;
                if nx < 0 || ny < 0 || nx >= w || ny >= h {
                    continue;
                }
                let n = (ny * w + nx) as usize;
                if !self.world.land[n] {
                    continue;
                }
                let owner = self.territory[n];
                if owner == civ_tag {
                    continue; // 已属本邦
                }
                let ok = if owner == 0 {
                    true
                } else {
                    let oc = (owner - 1) as usize;
                    if !self.civs[oc].alive {
                        self.claim[n] < 0.55 // 亡邦故土可自由兼并
                    } else {
                        self.claim[n] < 0.30 // 他邦弱声称区（争夺）
                    }
                };
                if !ok {
                    continue;
                }
                let hh = self.world.height[n];
                let mut sc = self.world.res[n][4] + 0.3 * self.world.res[n][2]
                    + 0.35 * self.rng.f01() * noise;
                if hh > 0.68 {
                    sc -= 0.35;
                }
                if sc > best_score {
                    best_score = sc;
                    best_cell = n as u32;
                }
            }
        }
        if best_cell == u32::MAX {
            return false;
        }
        self.take_cell(best_cell as usize, civ_idx, si, 0.34);
        true
    }

    /// 声索/攻占一格的统一入口（含连通性锚定）。
    pub fn take_cell(&mut self, n: usize, civ_idx: usize, si: usize, strength: f32) {
        let civ_tag = (civ_idx + 1) as u16;
        // 连通性保障：新格应 8-邻接己方聚落已有格；
        // 否则改挂同邦邻接聚落；再否则仅作邦有格（sowner=0）。
        let mut target: usize = si;
        let empty_seed = self
            .settles
            .get(si)
            .map(|s| s.cells.is_empty())
            .unwrap_or(true);
        if !empty_seed {
            let w = self.world.w as i32;
            let nx = (n as i32) % w;
            let ny = (n as i32) / w;
            let mut adjacent = false;
            let mut alt: Option<usize> = None;
            for (ox, oy) in [
                (-1, 0),
                (1, 0),
                (0, -1),
                (0, 1),
                (-1, -1),
                (1, 1),
                (-1, 1),
                (1, -1),
            ] {
                let ax = nx + ox;
                let ay = ny + oy;
                if ax < 0 || ay < 0 || ax >= w || ay >= self.world.h as i32 {
                    continue;
                }
                let a = (ay * w + ax) as usize;
                let own = self.sowner[a];
                if own == (si as u16 + 1) {
                    adjacent = true;
                    break;
                }
                if own != 0 {
                    let os = (own - 1) as usize;
                    if self.settles[os].civ as usize == civ_idx {
                        alt = Some(os);
                    }
                }
            }
            if !adjacent {
                target = match alt {
                    Some(a) => a,
                    None => usize::MAX,
                };
            }
        }
        // 声称强度与归属
        let prev = self.territory[n];
        if prev == civ_tag && self.sowner[n] != 0 {
            // 同邦他邑之格：仅补强声称，不改归属（防止切断同胞走廊）
            self.claim[n] = (self.claim[n] + strength).min(self.cfg.terr.claim_cap);
            return;
        }
        if prev != 0 && prev != civ_tag {
            let oc = (prev - 1) as usize;
            if self.civs[oc].alive {
                let cd =
                    crate::culture::culture_dist(&self.civs[oc].culture, &self.civs[civ_idx].culture);
                let amount = self.cfg.sim.war_heat * (0.5 + cd * 2.0);
                self.add_heat(civ_idx, oc, amount);
                self.civs[oc].terr = self.civs[oc].terr.saturating_sub(1);
                self.claim[n] = strength;
            } else {
                self.claim[n] = (self.claim[n] * 0.5 + strength).min(1.0);
            }
        } else {
            self.claim[n] = (self.claim[n] + strength).min(self.cfg.terr.claim_cap);
        }
        self.territory[n] = civ_tag;
        if target == usize::MAX {
            self.sowner[n] = 0; // 邦有格（无聚落锚）
        } else {
            self.sowner[n] = target as u16 + 1;
            if let Some(s) = self.settles.get_mut(target) {
                s.cells.push(n as u32);
            }
        }
        self.civs[civ_idx].terr += 1;
    }

    /// 发出先驱触须：向远方的资源点或他邑铺设一格格相连的领土丝线。
    fn start_tendril(&mut self, si: usize) {
        let (w, h) = (self.world.w as i32, self.world.h as i32);
        let (sx, sy) = (self.settles[si].x as i32, self.settles[si].y as i32);
        let mut best: Option<(i32, i32)> = None;
        let mut bs = f32::MIN;
        for _ in 0..60 {
            let nx = sx + self.rng.range(-40.0, 40.0) as i32;
            let ny = sy + self.rng.range(-40.0, 40.0) as i32;
            if nx < 1 || ny < 1 || nx >= w - 1 || ny >= h - 1 {
                continue;
            }
            let n = (ny * w + nx) as usize;
            if !self.world.land[n] {
                continue;
            }
            let mut sc =
                self.world.res[n][4] + self.world.res[n][0] * 0.4 + self.rng.f01() * 0.3;
            if let Some(sid) = self.near_settle_id(nx as u32, ny as u32) {
                if sid as usize != si {
                    sc += 1.5; // 连接他邑：神经突触意象
                }
            }
            if sc > bs {
                bs = sc;
                best = Some((nx, ny));
            }
        }
        let (tx, ty) = match best {
            Some(v) => v,
            None => return,
        };
        // 贪心走线（每步向目标靠近）
        let mut path = Vec::new();
        let (mut cx, mut cy) = (sx, sy);
        for _ in 0..self.cfg.terr.tendril_len {
            if (cx - tx).abs() + (cy - ty).abs() <= 1 {
                break;
            }
            let dx = (tx - cx).signum();
            let dy = (ty - cy).signum();
            let mut moved = false;
            for (mx, my) in [(dx, 0), (0, dy), (dx, dy)] {
                if mx == 0 && my == 0 {
                    continue;
                }
                let nx = cx + mx;
                let ny = cy + my;
                if nx < 0 || ny < 0 || nx >= w || ny >= h {
                    continue;
                }
                let n = (ny * w + nx) as usize;
                if self.world.passable(n) {
                    cx = nx;
                    cy = ny;
                    moved = true;
                    break;
                }
            }
            if !moved {
                break;
            }
            path.push((cy as u32 * self.world.w + cx as u32));
        }
        if path.len() >= 3 {
            self.settles[si].tendril = Some(Tendril { path, pos: 0 });
        }
    }

    /// 触须每 tick 向前铺一格。
    fn advance_tendril(&mut self, si: usize) {
        let t = self.settles[si].tendril.take();
        if let Some(mut t) = t {
            if t.pos < t.path.len() {
                let cell = t.path[t.pos] as usize;
                let civ_idx = self.settles[si].civ as usize;
                if self.world.land[cell] {
                    self.take_cell(cell, civ_idx, si, 0.55);
                }
                t.pos += 1;
                if t.pos < t.path.len() {
                    self.settles[si].tendril = Some(t);
                } else {
                    // 触须完成：若抵达他邑 → 通衢（亲善+贸易）
                    let end = t.path[t.path.len() - 1];
                    let (ex, ey) = ((end % self.world.w) as i32, (end / self.world.w) as i32);
                    if let Some(other) = self.near_settle_id(ex as u32, ey as u32) {
                        if other as usize != si {
                            let a = self.settles[si].civ as usize;
                            let b = self.settles[other as usize].civ as usize;
                            if a != b {
                                self.heat[a][b] -= 0.35;
                                self.heat[b][a] -= 0.35;
                                let y = self.year();
                                let na = self.civs[a].name.clone();
                                let nb = self.civs[b].name.clone();
                                chronicle!(
                                    self,
                                    11,
                                    1,
                                    ex as u16,
                                    ey as u16,
                                    a as i16,
                                    "{} 年，{} 与 {} 通衢相连，商旅不绝。",
                                    y,
                                    na,
                                    nb
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
