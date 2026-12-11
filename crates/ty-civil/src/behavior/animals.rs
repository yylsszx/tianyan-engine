//! 野兽：狼群游猎（The Human Box animals.rs 同构——狼咬伤、人惧而避、戍者搏狼）。

use crate::sim::Sim;
use ty_core::rng::Rng;

/// 狼。
#[derive(Clone)]
pub struct Wolf {
    pub x: f32,
    pub y: f32,
    pub hp: f32,
    /// 攻击冷却。
    pub cd: u32,
}

pub const WOLF_MAX: usize = 64;

impl Sim {
    /// 初始放狼于林薮。
    pub fn init_wolves(&mut self) {
        let n = (self.cfg.behav.wolves as usize).min(WOLF_MAX);
        let w = self.world.w as i32;
        let h = self.world.h as i32;
        let mut placed = 0;
        let mut tries = 0;
        while placed < n && tries < 4000 {
            tries += 1;
            let x = self.rng.int(w as usize) as i32;
            let y = self.rng.int(h as usize) as i32;
            let i = (y * w + x) as usize;
            if !self.world.land[i] {
                continue;
            }
            if !matches!(self.world.biome[i], 4 | 5 | 3 | 6) {
                continue;
            }
            self.wolves.push(Wolf {
                x: x as f32 + 0.5,
                y: y as f32 + 0.5,
                hp: 1.0,
                cd: 0,
            });
            placed += 1;
        }
    }

    /// 狼的一日：游走、袭人、被捕。
    pub fn wolves_tick(&mut self) {
        let w = self.world.w as i32;
        let h = self.world.h as i32;
        let mut dead: Vec<usize> = Vec::new();
        for wi in 0..self.wolves.len() {
            if self.wolves[wi].cd > 0 {
                self.wolves[wi].cd -= 1;
            }
            // 游走（八向一格）
            let d = self.rng.int(8);
            let (dx, dy) = crate::behavior::DIR8[d];
            let (ox, oy) = (self.wolves[wi].x, self.wolves[wi].y);
            let nx = (ox + dx).clamp(0.5, (w - 1) as f32 - 0.5);
            let ny = (oy + dy).clamp(0.5, (h - 1) as f32 - 0.5);
            let ni = self.cell_of(nx, ny);
            if self.world.passable(ni) && self.world.biome[ni] >= 2 {
                let wl = &mut self.wolves[wi];
                wl.x = nx;
                wl.y = ny;
            }
        }
        // 袭人：近者咬
        let wolves = self.wolves.clone();
        for wl in wolves.iter() {
            if wl.cd > 0 {
                continue;
            }
            // 找最近可咬之民（2.5 格）
            let (wx, wy) = (wl.x.floor() as i32, wl.y.floor() as i32);
            let mut victim: Option<usize> = None;
            for (ai, a) in self.agents.iter().enumerate() {
                if !a.alive {
                    continue;
                }
                let d = (a.x.floor() as i32 - wx).abs() + (a.y.floor() as i32 - wy).abs();
                if d <= 2 {
                    victim = Some(ai);
                    break;
                }
            }
            let Some(ai) = victim else { continue };
            // 咬中率（The Human Box：0.18 + energy*0.10，亲卫减半）
            let kin_guard = self.kin_count_near(ai, 3);
            let p = (0.18 + self.agents[ai].energy * 0.10)
                * if kin_guard >= 2 { 0.5 } else { 1.0 };
            if self.rng.chance(p) {
                let dmg = 0.12 + self.rng.f01() * 0.08;
                let (vx, vy) = (self.agents[ai].x, self.agents[ai].y);
                let cell = self.cell_of(vx, vy);
                let a = &mut self.agents[ai];
                a.health -= dmg;
                a.fear = (a.fear + 0.25).min(1.0);
                a.memories.push_danger(cell as u32, 1.0);
                self.danger[cell] = (self.danger[cell] + 0.8).min(2.0);
            }
        }
        // 戍者搏狼：戍守动作后由 act 阶段调 wolf_hunt_near；此处处理狼 hp 衰减（饿）
        for wi in 0..self.wolves.len() {
            self.wolves[wi].hp -= 0.0008;
            if self.wolves[wi].hp <= 0.0 {
                dead.push(wi);
            }
        }
        // 狼补充（林中）
        if self.wolves.len() < (self.cfg.behav.wolves as usize).min(WOLF_MAX)
            && self.rng.chance(self.cfg.behav.wolf_respawn)
        {
            let x = self.rng.int(w as usize) as i32;
            let y = self.rng.int(h as usize) as i32;
            let i = (y * w + x) as usize;
            if self.world.land[i] && matches!(self.world.biome[i], 4 | 5) {
                self.wolves.push(Wolf {
                    x: x as f32 + 0.5,
                    y: y as f32 + 0.5,
                    hp: 1.0,
                    cd: 0,
                });
            }
        }
        for wi in dead.iter().rev() {
            self.wolves.remove(*wi);
        }
    }

    fn wolves_tick_bite_chronicle(&mut self, ai: usize, dmg: f32) {
        let _ = (ai, dmg);
        // 咬伤太频繁，不逐条入史；由 mortality 汇总
    }

    /// 戍守者搏狼：邻近狼 hp -0.4，狼毙则记功。
    pub fn wolf_hunt_near(&mut self, ai: usize) {
        let (x, y) = {
            let a = &self.agents[ai];
            (a.x.floor() as i32, a.y.floor() as i32)
        };
        let mut slain = None;
        for wi in 0..self.wolves.len() {
            let d = (self.wolves[wi].x.floor() as i32 - x).abs()
                + (self.wolves[wi].y.floor() as i32 - y).abs();
            if d <= 2 {
                self.wolves[wi].hp -= 0.4 * (0.5 + self.agents[ai].skills[4]);
                if self.wolves[wi].hp <= 0.0 {
                    slain = Some(wi);
                }
                break;
            }
        }
        if let Some(wi) = slain {
            self.wolves.remove(wi);
            let a = &mut self.agents[ai];
            a.needs[1] = (a.needs[1] + 0.1).min(1.0); // 尊
            a.skills[4] = (a.skills[4] + crate::behavior::PRACTICE_RATE).min(1.0);
            a.joy_ticks += 8;
        }
    }

    /// 最近狼距（-1 无）。
    pub fn wolf_within(&self, x: i32, y: i32, r: i32) -> bool {
        for wl in self.wolves.iter() {
            let d = (wl.x.floor() as i32 - x).abs() + (wl.y.floor() as i32 - y).abs();
            if d <= r {
                return true;
            }
        }
        false
    }

    pub fn nearest_wolf_dist(&self, x: i32, y: i32) -> i32 {
        let mut best = -1;
        for wl in self.wolves.iter() {
            let d = (wl.x.floor() as i32 - x).abs() + (wl.y.floor() as i32 - y).abs();
            if best < 0 || d < best {
                best = d;
            }
        }
        best
    }

    pub fn nearest_wolf_xy(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        let mut best: Option<(i32, i32)> = None;
        let mut bd = i32::MAX;
        for wl in self.wolves.iter() {
            let d = (wl.x.floor() as i32 - x).abs() + (wl.y.floor() as i32 - y).abs();
            if d < bd {
                bd = d;
                best = Some((wl.x.floor() as i32, wl.y.floor() as i32));
            }
        }
        best
    }

    fn kin_count_near(&self, ai: usize, r: i32) -> usize {
        let a = &self.agents[ai];
        let (x, y) = (a.x.floor() as i32, a.y.floor() as i32);
        let mut n = 0;
        for b in self.agents.iter() {
            if !b.alive || b.id == a.id {
                continue;
            }
            let is_kin = (b.mother == a.mother && a.mother != 0)
                || b.id == a.mother
                || b.id == a.father
                || a.children.contains(&b.id)
                || (b.id == a.partner && a.partner != 0);
            if is_kin && (b.x.floor() as i32 - x).abs() + (b.y.floor() as i32 - y).abs() <= r {
                n += 1;
            }
        }
        n
    }
}
