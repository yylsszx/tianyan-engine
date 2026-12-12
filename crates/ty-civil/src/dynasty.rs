//! 王朝：天命兴衰周期（纯涌现政治复杂度）。
//!
//! 每邦国有「天命」mandate ∈ [0,1]（中央权威）：
//! - 丰稔而升、饥馑而损（邑之稔度自下而上驱动）；寒纪折损加速（气候-王朝耦合，
//!   「王朝崩溃多在气候恶化期」的历史规律由机制涌现，非脚本）；
//! - 交战耗命、失邑大损、陷敌之邑涨命（捷报）；
//! - 每甲子（60 年 = 240 tick）一验：天命屡衰（< 0.22）→ **改朝换代**：国号更、
//!   民俗池轻扰（新朝新政）、天命重萌；史册记之。天命 > 0.85 而邦大 → 盛世记史。
//! - 低天命 → 藩邑离心（分裂阈值放宽）、远征围城之力衰减。
//! 王朝更替不改国体（Civ 延续，同一 L2 灵枢与民俗），是文明内生的政治周期，
//! 与分裂（国体裂解、另立新邦）相区分。

use crate::sim::Sim;

/// 天命初值。
pub const MANDATE_INIT: f32 = 0.62;
/// 换代天命阈值。
pub const RENEW_AT: f32 = 0.22;
/// 盛世天命阈值。
pub const GOLDEN_AT: f32 = 0.85;
/// 甲子（tick）：60 年一验。
const JIAZI: u32 = 240;

impl Sim {
    /// 天时节拍（每 16 tick）：天命演化；每甲子一验换代/盛世。
    pub fn dynasty_tick(&mut self) {
        let n = self.civs.len();
        // —— 天命演化（邑稔驱动 + 气候耦合 + 兵事耗损） ——
        for ci in 0..n {
            if !self.civs[ci].alive || self.civs[ci].settle_ids.is_empty() {
                continue;
            }
            let (mut pros, mut cnt) = (0.0f32, 0.0f32);
            for &s in &self.civs[ci].settle_ids {
                let st = &self.settles[s as usize];
                if st.alive {
                    pros += st.prosperity;
                    cnt += 1.0;
                }
            }
            let mean_pros = if cnt > 0.0 { pros / cnt } else { 1.4 };
            // 邑稔驱动（有界，防后期单向推高饱和）
            let mut dm = (mean_pros - 1.4).clamp(-0.4, 0.4) * 0.0005;
            // 寒纪折损（气候-王朝耦合）
            let phase = self.climate.phase(self.tick);
            if phase < crate::climate::COLD_AT {
                dm -= 0.0009 * (crate::climate::COLD_AT - phase) / crate::climate::COLD_AT;
            }
            // 交战耗命
            if self.civs[ci].at_war() {
                dm -= 0.0011;
            }
            // 王朝老化（senescence）：在位越久衰减越重（满衰 1200 年）——
            // 王朝周期律之根：新朝上升 → 盛世 → 建制僵化 → 衰世 → 改元。
            let age = self.tick.saturating_sub(self.civs[ci].dynasty_at);
            dm -= 0.0006 * ((age as f32) / 4800.0).min(1.0);
            self.civs[ci].mandate = (self.civs[ci].mandate + dm).clamp(0.0, 1.0);
        }
        // —— 甲子大验：改元换代 / 盛世 ——
        if self.tick % JIAZI != 0 || self.tick == 0 {
            return;
        }
        let y = self.year();
        for ci in 0..n {
            if !self.civs[ci].alive {
                continue;
            }
            let m = self.civs[ci].mandate;
            // 换代：天命屡衰而有邑者（在位至少一甲子，防频繁改号）
            let ruled = self.tick.saturating_sub(self.civs[ci].dynasty_at);
            if m < RENEW_AT && !self.civs[ci].settle_ids.is_empty() && ruled >= JIAZI {
                let old = self.civs[ci].name.clone();
                let taken: Vec<String> = self.civs.iter().map(|c| c.name.clone()).collect();
                let new_name = crate::culture::civ_name(&mut self.name_rng, &taken);
                self.civs[ci].name = new_name.clone();
                self.civs[ci].dynasty += 1;
                self.civs[ci].dynasty_at = self.tick;
                self.civs[ci].mandate = 0.55;
                // 新朝新政：民俗池轻扰（政策动荡）
                for (_, row) in self.civs[ci].customs.pool.iter_mut() {
                    for v in row.iter_mut() {
                        *v += (self.rng.f01() - 0.5) * 0.05;
                        *v = v.clamp(-1.2, 1.2);
                    }
                }
                let d = self.civs[ci].dynasty;
                chronicle!(
                    self,
                    5,
                    3,
                    0,
                    0,
                    ci as i16,
                    "{} 年，{} 祚尽，{} 承运立（第 {} 世）。",
                    y,
                    old,
                    new_name,
                    d
                );
            }
            // 盛世：天命高而邦大
            else if m > GOLDEN_AT && self.civs[ci].pop >= 120 && self.civs[ci].dynasty_mark {
                self.civs[ci].dynasty_mark = false;
                let nm = self.civs[ci].name.clone();
                chronicle!(
                    self,
                    9,
                    1,
                    0,
                    0,
                    ci as i16,
                    "{} 年，{} 当阳，海内殷阜。",
                    y,
                    nm
                );
            } else if m <= GOLDEN_AT {
                self.civs[ci].dynasty_mark = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ty_core::config::Config;

    /// 天命演化与换代：构造小世界跑长程，天命有界且换代事件会自然发生。
    #[test]
    fn test_dynasty_mandate_bounded() {
        let mut cfg = Config::default();
        cfg.world.width = 96;
        cfg.world.height = 64;
        cfg.sim.agent_cap = 300;
        let mut sim = Sim::new(cfg);
        // 直接操纵：把 0 号邦天命压到换代阈下，跑一甲子后应换代（国号更、代数+1）
        let before = sim.civs[0].name.clone();
        let d0 = sim.civs[0].dynasty;
        sim.civs[0].mandate = 0.05;
        let settles = sim.civs[0].settle_ids.len();
        if settles >= 1 {
            for t in 1..=240u32 {
                sim.tick = t;
                sim.dynasty_tick();
            }
            assert!(sim.civs[0].dynasty == d0 + 1, "应改朝换代");
            assert!(sim.civs[0].name != before, "国号应更");
            assert!(sim.civs[0].mandate >= 0.5, "新朝天命重萌");
        } else {
            // 无邑者不换代但天命仍有界
            sim.civs[0].mandate = 0.5;
            sim.dynasty_tick();
            assert!(sim.civs[0].mandate >= 0.0 && sim.civs[0].mandate <= 1.0);
        }
        // 天命值域护栏
        for c in sim.civs.iter() {
            assert!(c.mandate >= 0.0 && c.mandate <= 1.0);
        }
        let _ = Config::default();
    }
}
