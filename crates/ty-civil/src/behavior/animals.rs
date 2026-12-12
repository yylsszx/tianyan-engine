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

    /// 追加放狼（开发者指令用）。
    pub fn spawn_wolves(&mut self, n: u8) {
        let n = n as usize;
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
        // 袭人：近者咬（咬后 80 tick 冷却）
        let wolves = self.wolves.clone();
        for (wi, wl) in wolves.iter().enumerate() {
            if wl.cd > 0 {
                continue;
            }
            // 找最近可咬之民（2.5 格）
            let (wx, wy) = (wl.x.floor() as i32, wl.y.floor() as i32);
            let mut victim: Option<usize> = None;
            self.for_each_agent_near(wx, wy, 2, |_s, bi| {
                if victim.is_none() {
                    victim = Some(bi);
                }
            });
            let Some(ai) = victim else { continue };
            self.wolves[wi].cd = 80;
            // 咬中率（The Human Box：0.18 + energy*0.10，亲卫减半）
            let kin_guard = self.kin_count_near(ai, 3);
            let p = (0.18 + self.agents[ai].energy * 0.10)
                * if kin_guard >= 2 { 0.5 } else { 1.0 };
            if self.rng.chance(p) {
                // 寒纪狼饥而凶（天时调制：×1.0…1.27）
                let dmg = (0.12 + self.rng.f01() * 0.08) * self.climate.wolf_mult(self.tick);
                let (vx, vy) = (self.agents[ai].x, self.agents[ai].y);
                let cell = self.cell_of(vx, vy);
                let a = &mut self.agents[ai];
                a.health -= dmg;
                a.fear = (a.fear + 0.25).min(1.0);
                a.memories.push_danger(cell as u32, 1.0);
                self.danger[cell] = (self.danger[cell] + 0.8).min(2.0);
            }
        }
        // 狼代谢（缓饿，寿 ~11 昼）
        for wi in 0..self.wolves.len() {
            self.wolves[wi].hp -= 0.0003;
            if self.wolves[wi].hp <= 0.0 {
                dead.push(wi);
            }
        }
        // 狼群繁衍：双狼相遇而群未满 → 产崽（免同步灭绝）
        let cap = (self.cfg.behav.wolves as usize).min(WOLF_MAX);
        if self.wolves.len() >= 2 && self.wolves.len() < cap && self.tick % 16 == 0 {
            'pair: for a in 0..self.wolves.len() {
                for b in (a + 1)..self.wolves.len() {
                    let d = (self.wolves[a].x - self.wolves[b].x).abs()
                        + (self.wolves[a].y - self.wolves[b].y).abs();
                    if d <= 3.0 && self.rng.chance(0.35) {
                        self.wolves.push(Wolf {
                            x: self.wolves[a].x,
                            y: self.wolves[a].y,
                            hp: 1.0,
                            cd: 120,
                        });
                        break 'pair;
                    }
                }
            }
        }
        // 狼群繁息（林中；濒危时每 300 tick 强制补一小群，防绝迹）
        let respawn_p = if self.wolves.len() < 4 {
            self.cfg.behav.wolf_respawn * 6.0
        } else {
            self.cfg.behav.wolf_respawn
        };
        let mut spawned: Vec<Wolf> = Vec::new();
        if self.wolves.len() < cap && self.rng.chance(respawn_p) {
            if let Some(wl) = self.wolf_in_forest(w, h) {
                spawned.push(wl);
            }
        }
        if self.wolves.is_empty() && self.tick % 300 == 0 {
            for _ in 0..3 {
                if let Some(wl) = self.wolf_in_forest(w, h) {
                    spawned.push(wl);
                }
            }
        }
        for wl in spawned {
            self.wolves.push(wl);
        }
        for wi in dead.iter().rev() {
            self.wolves.remove(*wi);
        }
    }

    /// 于林中随机点产一狼。
    fn wolf_in_forest(&mut self, w: i32, h: i32) -> Option<Wolf> {
        for _ in 0..8 {
            let x = self.rng.int(w as usize) as i32;
            let y = self.rng.int(h as usize) as i32;
            let i = (y * w + x) as usize;
            if self.world.land[i] && matches!(self.world.biome[i], 4 | 5) {
                return Some(Wolf {
                    x: x as f32 + 0.5,
                    y: y as f32 + 0.5,
                    hp: 1.0,
                    cd: 0,
                });
            }
        }
        None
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
        let (id, x, y) = {
            let a = &self.agents[ai];
            (a.id, a.x.floor() as i32, a.y.floor() as i32)
        };
        let mut n = 0;
        self.for_each_agent_near(x, y, r, |s, bi| {
            let b = &s.agents[bi];
            if b.id != id && s.is_kin_pair(&s.agents[ai], b) {
                n += 1;
            }
        });
        n
    }
}
