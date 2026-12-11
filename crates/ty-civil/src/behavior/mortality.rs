//! 死亡：死因判定、墓冢、亲族悲恸、终局 Q 更新、史记。

use crate::sim::Sim;

impl Sim {
    /// 死亡阶段。返回 true = 本 tick 亡故。
    pub fn mortality_tick(&mut self, ai: usize) -> bool {
        let a = &self.agents[ai];
        let (starved, dehydrated, wounded) = (a.energy <= 0.0, a.hydration <= 0.0, a.health <= 0.0);
        let aged = a.age >= a.max_age;
        if !(starved || dehydrated || wounded || aged) {
            return false;
        }
        let (id, civ, x, y, age, max_age, home, home_tile, key, la, alpha, mother, partner, father, children) = {
            let a = &self.agents[ai];
            (
                a.id,
                a.civ,
                a.x.floor() as i32,
                a.y.floor() as i32,
                a.age,
                a.max_age,
                a.home,
                a.home_tile,
                a.mind.last_key.clone(),
                a.mind.last_a as usize,
                (0.08 + a.traits.memory_strength * 0.14).clamp(0.08, 0.22),
                a.mother,
                a.partner,
                a.father,
                a.children.clone(),
            )
        };
        // 终局 Q 更新（真实强化信号：死亡即巨额负酬）
        if !key.is_empty() {
            let mind = &mut self.agents[ai].mind;
            let row = mind.q.row_mut(&key);
            if la < row.q.len() {
                row.q[la] += alpha * (-2.0 - row.q[la]);
            }
        }

        // 死因
        let cause: &str = if starved {
            "饿殍"
        } else if dehydrated {
            "渴殍"
        } else if wounded {
            "病殁"
        } else {
            "寿终"
        };

        // 墓冢：归其居所格或立身格
        let grave_cell = if home_tile >= 0 {
            home_tile as usize
        } else {
            self.cell_of(x as f32, y as f32)
        };
        self.grave[grave_cell] = 1;

        // 亲族悲恸（母/父/伴侣/子）
        for b in self.agents.iter_mut() {
            if !b.alive {
                continue;
            }
            let is_kin = b.id == mother
                || b.id == father
                || b.id == partner
                || children.contains(&b.id)
                || (b.mother == mother && mother != 0);
            if is_kin {
                b.grief_ticks += 60;
                b.loneliness = (b.loneliness + 0.2).min(1.0);
                b.needs[0] = (b.needs[0] - 0.15).max(0.0);
            }
        }
        // 伴侣守寡
        if partner != 0 {
            if let Some(p) = self.agents.iter_mut().find(|b| b.id == partner) {
                p.partner = 0;
            }
        }

        self.agents[ai].alive = false;

        // 史记：寿终之宿老与殁于邦者入史
        let elder = age > max_age * 0.85;
        if elder || (self.rng.f01() < 0.04) {
            let (sx, sy) = if home >= 0 {
                (self.settles[home as usize].x, self.settles[home as usize].y)
            } else {
                (x.clamp(0, 65535) as u16, y.clamp(0, 65535) as u16)
            };
            let cname = self.civs[civ as usize].name.clone();
            let year = self.year();
            if elder {
                chronicle!(self, 10, 1, sx, sy, civ as i16, "{} 年，{} 有{}者卒。", year, cname, cause);
            } else {
                chronicle!(self, 10, 0, sx, sy, civ as i16, "{} 年，{} 之民{}。", year, cname, cause);
            }
        }
        true
    }
}
