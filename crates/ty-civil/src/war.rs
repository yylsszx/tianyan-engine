//! 兵事：战意累积、宣战、野战、会盟。

use crate::sim::Sim;

impl Sim {
    pub fn add_heat(&mut self, a: usize, b: usize, amount: f32) {
        if a == b || a >= crate::HEAT_N || b >= crate::HEAT_N {
            return;
        }
        self.heat[a][b] += amount;
        self.heat[b][a] += amount;
    }

    /// 每 tick：战意衰减 → 宣战判定 → 野战（4 tick 一次）→ 议和。
    pub fn war_tick(&mut self) {
        let decay = self.cfg.sim.war_decay;
        for a in 0..crate::HEAT_N {
            for b in 0..crate::HEAT_N {
                self.heat[a][b] *= decay;
            }
        }
        // 诊断：战意矩阵极值与领土规模
        if std::env::var_os("TY_WAR").is_some() && self.tick % 2000 == 0 {
            let mut mx = 0.0f32;
            let mut who = (0usize, 0usize);
            for a in 0..self.civs.len() {
                for b in (a + 1)..self.civs.len() {
                    if self.heat[a][b] > mx {
                        mx = self.heat[a][b];
                        who = (a, b);
                    }
                }
            }
            let terrs: Vec<u32> = self.civs.iter().map(|c| c.terr).collect();
            let wars: Vec<usize> = self.civs.iter().map(|c| c.war_with.len()).collect();
            eprintln!(
                "[war] tick={} max_heat={:.3} ({},{}) terrs={:?} wars={:?}",
                self.tick, mx, who.0, who.1, terrs, wars
            );
        }
        // 宣战
        let n_civ = self.civs.len();
        for a in 0..n_civ {
            if !self.civs[a].alive {
                continue;
            }
            for b in (a + 1)..n_civ {
                if !self.civs[b].alive {
                    continue;
                }
                if self.heat[a][b] > 0.9
                    && !self.civs[a].war_with.contains(&(b as u16))
                    && self.rng.chance(0.25)
                {
                    self.civs[a].war_with.push(b as u16);
                    self.civs[b].war_with.push(a as u16);
                    self.civs[a].wars_fought += 1;
                    self.civs[b].wars_fought += 1;
                    let y = self.year();
                    let na = self.civs[a].name.clone();
                    let nb = self.civs[b].name.clone();
                    // 取冲突最热地带做战场坐标
                    let (mut bx, mut by) = (self.civs[a].settle_ids.first().map(|&s| (self.settles[s as usize].x, self.settles[s as usize].y)).unwrap_or((0, 0)));
                    for &s in &self.civs[a].settle_ids {
                        let st = &self.settles[s as usize];
                        if st.alive && st.war_heat > 0.1 {
                            bx = st.x;
                            by = st.y;
                            break;
                        }
                    }
                    let bi = self.world.biome_name(self.world.idx(bx as u32, by as u32));
                    chronicle!(self, 3, 3, bx, by, a as i16, "{} 年，{} 与 {} 战于{}。", y, na, nb, bi);
                }
            }
        }
        if self.tick % 4 == 0 {
            self.battles();
        }
        // 议和
        for a in 0..n_civ {
            if !self.civs[a].alive {
                continue;
            }
            let wars: Vec<u16> = self.civs[a].war_with.clone();
            for b in wars {
                let b = b as usize;
                if b >= self.civs.len() || !self.civs[b].alive {
                    self.civs[a].war_with.retain(|&x| x != b as u16);
                    continue;
                }
                if self.heat[a][b] < 0.15 {
                    self.civs[a].war_with.retain(|&x| x != b as u16);
                    self.civs[b].war_with.retain(|&x| x != a as u16);
                    let y = self.year();
                    let na = self.civs[a].name.clone();
                    let nb = self.civs[b].name.clone();
                    chronicle!(self, 4, 2, 0, 0, a as i16, "{} 年，{} 与 {} 会盟罢兵。", y, na, nb);
                }
            }
        }
    }

    /// 野战：在前沿格附近，以战力定胜负、定伤亡、定领土得失。
    fn battles(&mut self) {
        let n_civ = self.civs.len();
        for a in 0..n_civ {
            if !self.civs[a].alive || self.civs[a].war_with.is_empty() {
                continue;
            }
            let foes: Vec<u16> = self.civs[a].war_with.clone();
            for fb in foes {
                let b = fb as usize;
                if b <= a || !self.civs[b].alive {
                    continue;
                }
                // 找前沿格：a 的领土邻接 b 的领土
                let mut frontier = None;
                for &s in &self.civs[a].settle_ids {
                    let st = &self.settles[s as usize];
                    if !st.alive {
                        continue;
                    }
                    for &c in st.cells.iter().rev().take(64) {
                        if self.territory[c as usize] != (a + 1) as u16 {
                            continue;
                        }
                        let (w, _) = (self.world.w as i32, self.world.h as i32);
                        let cx = c as i32 % w;
                        let cy = c as i32 / w;
                        for (ox, oy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                            let nx = cx + ox;
                            let ny = cy + oy;
                            if nx < 0 || ny < 0 || nx >= w || ny >= self.world.h as i32 {
                                continue;
                            }
                            let n = (ny * w + nx) as usize;
                            if self.territory[n] == (b + 1) as u16 {
                                frontier = Some(n);
                                break;
                            }
                        }
                        if frontier.is_some() {
                            break;
                        }
                    }
                    if frontier.is_some() {
                        break;
                    }
                }
                let f = match frontier {
                    Some(v) => v,
                    None => continue, // 不接壤：无从开战
                };
                let (fx, fy) = (
                    (f as u32 % self.world.w) as f32,
                    (f as u32 / self.world.w) as f32,
                );
                // 战力：附近之民 ×（勇武 + 兵技）+ 聚落防御
                let mut pa = 0.0f32;
                let mut pb = 0.0f32;
                let mut cas_a: Vec<usize> = Vec::new();
                let mut cas_b: Vec<usize> = Vec::new();
                for ai in 0..self.agents.len() {
                    let ag = &self.agents[ai];
                    if !ag.alive {
                        continue;
                    }
                    let d2 = (ag.x - fx) * (ag.x - fx) + (ag.y - fy) * (ag.y - fy);
                    if d2 > 64.0 {
                        continue;
                    }
                    let civ = ag.civ as usize;
                    let power = 1.0 + self.civs[civ].fx.mil * 0.6
                        + self.civs[civ].culture[0] * 0.5;
                    if civ == a {
                        pa += power;
                        cas_a.push(ai);
                    } else if civ == b {
                        pb += power;
                        cas_b.push(ai);
                    }
                }
                for &s in &self.civs[a].settle_ids {
                    let st = &self.settles[s as usize];
                    let d2 = (st.x as f32 - fx) * (st.x as f32 - fx)
                        + (st.y as f32 - fy) * (st.y as f32 - fy);
                    if st.alive && d2 < 25.0 {
                        pa += st.defense * 1.5;
                    }
                }
                for &s in &self.civs[b].settle_ids {
                    let st = &self.settles[s as usize];
                    let d2 = (st.x as f32 - fx) * (st.x as f32 - fx)
                        + (st.y as f32 - fy) * (st.y as f32 - fy);
                    if st.alive && d2 < 25.0 {
                        pb += st.defense * 1.5;
                    }
                }
                if pa + pb < 1.0 {
                    continue;
                }
                let r = pa / (pa + pb);
                let a_wins = self.rng.f01() < r;
                let (winner, loser, cas_l) = if a_wins {
                    (a, b, cas_b)
                } else {
                    (b, a, cas_a)
                };
                // 伤亡：败方折损
                let k = (cas_l.len() / 8 + 1).min(5);
                for &vi in cas_l.iter().take(k) {
                    self.mark_dead(vi);
                    self.agents[vi].health = 0.0;
                }
                let cas = k;
                // 胜方圈占前沿数格
                let (w, h) = (self.world.w as i32, self.world.h as i32);
                for (ox, oy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let nx = (f as i32 % w) + ox;
                    let ny = (f as i32 / w) + oy;
                    if nx < 0 || ny < 0 || nx >= w || ny >= h {
                        continue;
                    }
                    let n = (ny * w + nx) as usize;
                    if self.territory[n] == (loser + 1) as u16 {
                        // 找胜方最近聚落承接
                        if let Some(sidx) = self.near_settle_id_of_civ(nx as u32, ny as u32, winner) {
                            self.take_cell(n, winner, sidx, 0.5);
                        }
                    }
                }
                // 战意消耗
                self.heat[a][b] -= 0.18;
                self.heat[b][a] -= 0.18;
                self.civs[a].culture[0] += 0.004; // 勇（战争淬炼）
                self.civs[b].culture[0] += 0.004;
                let y = self.year();
                let na = self.civs[a].name.clone();
                let nb = self.civs[b].name.clone();
                let nw = self.civs[winner].name.clone();
                let bi = self.world.biome_name(f);
                let sev: u8 = if cas > 3 { 3 } else { 2 };
                chronicle!(
                    self,
                    3,
                    sev,
                    (f as u32 % self.world.w) as u16,
                    (f as u32 / self.world.w) as u16,
                    winner as i16,
                    "{} 年，{} 与 {} 战于{}，{} 胜，折{}人。",
                    y,
                    na,
                    nb,
                    bi,
                    nw,
                    cas
                );
            }
        }
    }

    /// 找某格附近属于指定邦国的聚落。
    pub fn near_settle_id_of_civ(&self, x: u32, y: u32, civ: usize) -> Option<usize> {
        let mut best: Option<usize> = None;
        let mut bd = f32::MAX;
        for si in 0..self.settles.len() {
            let s = &self.settles[si];
            if !s.alive || s.civ as usize != civ {
                continue;
            }
            let d = (s.x as f32 - x as f32) * (s.x as f32 - x as f32)
                + (s.y as f32 - y as f32) * (s.y as f32 - y as f32);
            if d < bd {
                bd = d;
                best = Some(si);
            }
        }
        best
    }
}
