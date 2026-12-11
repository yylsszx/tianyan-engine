//! 货殖：聚落间贸易、技术传播（每 trade_every tick）。

use crate::sim::Sim;
use crate::settle::B_MARKET;

impl Sim {
    pub fn trade_pass(&mut self) {
        let mut edges = Vec::new();
        let n = self.settles.len();
        for a in 0..n {
            if !self.settles[a].alive {
                continue;
            }
            for b in (a + 1)..n {
                if !self.settles[b].alive {
                    continue;
                }
                let ca = self.settles[a].civ as usize;
                let cb = self.settles[b].civ as usize;
                if ca == cb {
                    // 同邦内不结算（内部视为一体）
                    continue;
                }
                if self.civs[ca].war_with.contains(&(cb as u16))
                    || self.civs[cb].war_with.contains(&(ca as u16))
                {
                    continue;
                }
                let dx = self.settles[a].x as f32 - self.settles[b].x as f32;
                let dy = self.settles[a].y as f32 - self.settles[b].y as f32;
                let dist = (dx * dx + dy * dy).sqrt();
                let rng_a = self.cfg.sim.trade_range * self.civs[ca].fx.trade_range
                    * self.civs[ca].pol_eff[2];
                let rng_b = self.cfg.sim.trade_range * self.civs[cb].fx.trade_range
                    * self.civs[cb].pol_eff[2];
                let range = rng_a.min(rng_b);
                if dist > range {
                    continue;
                }
                // 五行资源互通（盈缺对流）
                let mut moved = 0.0f32;
                for k in 0..5 {
                    let sa = self.settles[a].stock[k];
                    let sb = self.settles[b].stock[k];
                    let d = sb - sa;
                    if d > 0.6 {
                        let t = d * 0.3;
                        self.settles[a].stock[k] += t;
                        self.settles[b].stock[k] -= t;
                        moved += t;
                    } else if d < -0.6 {
                        let t = -d * 0.3;
                        self.settles[a].stock[k] -= t;
                        self.settles[b].stock[k] += t;
                        moved += t;
                    }
                }
                let market_bonus = if self.settles[a].buildings & B_MARKET != 0
                    && self.settles[b].buildings & B_MARKET != 0
                {
                    1.5
                } else {
                    1.0
                };
                let gain = moved * 0.5 * self.civs[ca].fx.trade_gain
                    * self.civs[cb].fx.trade_gain
                    * market_bonus;
                self.settles[a].wealth += gain * 0.5;
                self.settles[b].wealth += gain * 0.5;
                self.civs[ca].culture[4] += 0.006; // 商
                self.civs[cb].culture[4] += 0.006;
                self.civs[ca].culture[5] += 0.004; // 学
                self.civs[cb].culture[5] += 0.004;
                edges.push((a as u32, b as u32));
                // 战意消解
                self.heat[ca][cb] -= 0.05;
                self.heat[cb][ca] -= 0.05;
                // 技术传播（真实文化扩散）
                if self.rng.chance(0.06) {
                    let (giver, taker) = if self.civs[ca].tech_mask.count_ones()
                        > self.civs[cb].tech_mask.count_ones()
                    {
                        (ca, cb)
                    } else {
                        (cb, ca)
                    };
                    let missing: Vec<u8> = (0..crate::culture::N_INV as u8)
                        .filter(|&i| {
                            self.civs[giver].tech_mask & (1 << i) != 0
                                && self.civs[taker].tech_mask & (1 << i) == 0
                        })
                        .collect();
                    if !missing.is_empty() {
                        let pick = missing[self.rng.int(missing.len())];
                        self.civs[taker].tech_mask |= 1 << pick;
                        self.civs[taker].tech_list.push(pick);
                        self.civs[taker].refresh_tech();
                        let y = self.year();
                        let nt = self.civs[taker].name.clone();
                        let ng = self.civs[giver].name.clone();
                        let inv = crate::culture::INV_NAMES[pick as usize];
                        chronicle!(
                            self,
                            2,
                            1,
                            self.settles[b].x,
                            self.settles[b].y,
                            taker as i16,
                            "{} 年，{} 得「{}」于{}。",
                            y,
                            nt,
                            inv,
                            ng
                        );
                    }
                }
            }
        }
        self.trade_edges = edges;
    }
}
