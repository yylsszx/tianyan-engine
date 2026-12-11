//! 体液：饥渴衰减、健复、眠债、疫、自动进食、庇护恢复。

use crate::agent::Agent;
use crate::behavior::{
    AUTO_DRINK, AUTO_EAT, HUNGER_PER_TICK, NIGHT_HUNGER, REST_HEALTH, SLEEP_DEBT_DRAIN,
    THIRST_PER_TICK,
};
use crate::sim::Sim;

impl Sim {
    /// 体液阶段：衰减 → 依处境调薪 → 自动进食 → 庇护恢复。
    /// （The Human Box vitals.rs 同构，昼夜 300-tick 等比缩放。）
    pub fn vitals_tick(&mut self, ai: usize) {
        let (w, h) = (self.world.w as i32, self.world.h as i32);
        let (x, y, home, home_tile) = {
            let a = &self.agents[ai];
            (
                a.x.floor() as i32,
                a.y.floor() as i32,
                a.home,
                a.home_tile,
            )
        };
        let ci = self.world.idx(x.clamp(0, w - 1) as u32, y.clamp(0, h - 1) as u32);
        let t = self.tick % crate::behavior::DAY;
        let night = t >= crate::behavior::NIGHT_AT || t < crate::behavior::DAWN_AT;
        // 水近（4 格内）→ 渴减半
        let water_near = self.water_within(x, y, 4);
        // 庇护强度：己屋 0.9 / 聚落格 0.55 / 无 0
        let shelter = if home_tile >= 0 && home_tile == ci as i32 {
            0.90
        } else if home >= 0 && self.sowner[ci] == (home as u16 + 1) {
            0.55
        } else {
            0.0
        };

        // —— 衰减 ——
        let hunger_mult = 1.0 - shelter * 0.35;
        let hydration_mult = if water_near { 0.5 } else { 1.0 };
        {
            let a = &mut self.agents[ai];
            a.energy -= HUNGER_PER_TICK * hunger_mult
                + if night { NIGHT_HUNGER } else { 0.0 }
                + if a.sleep_debt > 0.4 { SLEEP_DEBT_DRAIN * a.sleep_debt } else { 0.0 };
            a.hydration -= THIRST_PER_TICK * hydration_mult;
            // 天演三需缓释
            a.needs[0] = (a.needs[0] - 0.0006).max(0.0); // 归
            a.needs[1] = (a.needs[1] - 0.0005).max(0.0); // 尊
            a.needs[2] = (a.needs[2] - 0.0007).max(0.0); // 道
            // 惧意平复
            a.fear = (a.fear - 0.0009).max(0.0);
        }

        // —— 自动进食（行囊 → 聚落仓） ——
        let (e, hy) = (self.agents[ai].energy, self.agents[ai].hydration);
        // 行囊水
        if self.agents[ai].inv_water > 0 && (hy < 0.24 || (hy < 0.55 && self.tick % 8 == 0)) {
            let a = &mut self.agents[ai];
            a.inv_water -= 1;
            a.hydration = (a.hydration + AUTO_DRINK * 2.0).min(1.0);
        }
        // 行囊食
        if self.agents[ai].inv_food > 0.05 && (e < 0.28 || (e < 0.45 && self.tick % 6 == 0)) {
            let a = &mut self.agents[ai];
            let eat = a.inv_food.min(AUTO_EAT);
            a.inv_food -= eat;
            a.energy = (a.energy + eat).min(1.0);
        }
        // 家仓之粟（成员 · 在家 8 格内）
        let (mut cx, mut cy) = (x, y);
        let near_home = if home >= 0 {
            let s = &self.settles[home as usize];
            let d = (s.x as i32 - x).abs() + (s.y as i32 - y).abs();
            cx = s.x as i32;
            cy = s.y as i32;
            d <= 8
        } else {
            false
        };
        if near_home {
            let s = &self.settles[home as usize];
            if s.stock[4] > 1.0 {
                let (e2, hy2) = (self.agents[ai].energy, self.agents[ai].hydration);
                if e2 < 0.30 && self.agents[ai].inv_food < 0.05 && self.settles[home as usize].stock[4] > 2.0 && self.tick % 8 == 0 {
                    self.settles[home as usize].stock[4] -= 0.5;
                    let a = &mut self.agents[ai];
                    a.energy = (a.energy + 0.25).min(1.0);
                }
                if hy2 < 0.30 && self.agents[ai].inv_water == 0 && self.settles[home as usize].stock[2] > 1.0 && self.tick % 8 == 0 {
                    self.settles[home as usize].stock[2] -= 0.5;
                    let a = &mut self.agents[ai];
                    a.hydration = (a.hydration + 0.20).min(1.0);
                }
            }
        }

        // —— 庇护恢复 ——
        if shelter > 0.0 {
            let a = &mut self.agents[ai];
            a.energy = (a.energy + 0.0008 + shelter * 0.0022).min(1.0);
            a.health = (a.health + 0.0006 + shelter * 0.0010).min(1.0);
            a.infection *= 0.992 - shelter * 0.006;
            // 眠
            if night {
                a.sleep_debt = (a.sleep_debt - 0.010).max(0.0);
            }
        } else if night {
            let a = &mut self.agents[ai];
            a.sleep_debt = (a.sleep_debt + 0.0015).min(1.0);
        } else {
            let a = &mut self.agents[ai];
            a.sleep_debt = (a.sleep_debt - 0.001).max(0.0);
        }
        // 眠债过深 → 健损
        if self.agents[ai].sleep_debt > 0.6 {
            self.agents[ai].health -= 0.0004;
        }

        // —— 安卧健复（温饱无疫时微复） ——
        let (e_now, hy_now, inf_now, age_now, max_age_now) = {
            let a_now = &self.agents[ai];
            (a_now.energy, a_now.hydration, a_now.infection, a_now.age, a_now.max_age)
        };
        let fed_dry = e_now > 0.45 && hy_now > 0.45 && inf_now < 0.3;
        let after_prime = age_now > max_age_now * 0.65;
        if fed_dry {
            let a = &mut self.agents[ai];
            a.health = (a.health + if after_prime { 0.0003 } else { 0.001 }).min(1.0);
        }
        // 疫损
        if inf_now > 0.25 {
            self.agents[ai].health -= 0.0008;
        }
        // 老衰
        if after_prime {
            let ratio = (age_now - max_age_now * 0.65) / (max_age_now * 0.35);
            self.agents[ai].energy -= 0.001 * ratio.min(1.0);
        }
        // 饥渴伤身
        if self.agents[ai].energy <= 0.0 {
            self.agents[ai].health -= 0.010;
            self.agents[ai].energy = 0.0;
        }
        if self.agents[ai].hydration <= 0.0 {
            self.agents[ai].health -= 0.014;
            self.agents[ai].hydration = 0.0;
        }
        // 聚落饥荒连坐（温和版：仅在家且仓廪久空时）
        if home >= 0 && self.settles[home as usize].famine > 8 && self.tick % 16 == 0 {
            self.agents[ai].health -= 0.004;
        }
        let _ = (cx, cy);
    }

    /// 哺乳：母亲近婴 → 婴得饮食。
    pub fn nurse_tick(&mut self, ai: usize) {
        let mother_id = self.agents[ai].id;
        let (mx, my) = (self.agents[ai].x, self.agents[ai].y);
        let children: Vec<usize> = self
            .agents
            .iter()
            .enumerate()
            .filter(|(_, a)| a.alive && a.mother == mother_id && a.age < crate::behavior::NURSE_UNTIL)
            .map(|(i, _)| i)
            .collect();
        for ci in children {
            let d = (self.agents[ci].x - mx).abs() + (self.agents[ci].y - my).abs();
            if d < 3.0 && self.agents[ai].energy > 0.3 {
                let (eg, hy) = (self.agents[ai].energy, self.agents[ai].hydration);
                if eg > 0.35 {
                    let a = &mut self.agents[ci];
                    a.energy = (a.energy + 0.012).min(1.0);
                    a.hydration = (a.hydration + 0.010).min(1.0);
                }
            }
        }
    }
}
