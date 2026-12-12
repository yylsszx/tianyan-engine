//! 血缘社交：哺育、分享、结伴、求偶、孕育、孤独与悲恸。
//! （The Human Box bonds/pairing/mortality 同构。）

use crate::sim::Sim;

impl Sim {
    /// 社交阶段（醒者）：孤独升降、亲邻奖励、分食、传艺。
    pub fn social_tick(&mut self, ai: usize) {
        let id = self.agents[ai].id;
        let (x, y) = {
            let a = &self.agents[ai];
            (a.x.floor() as i32, a.y.floor() as i32)
        };

        // —— 孤独：无亲伴则升，有则降
        let kin_r4 = self.kin_count_within(ai, 4);
        let social = self.agents[ai].traits.social;
        if kin_r4 > 0 {
            let a = &mut self.agents[ai];
            a.loneliness = (a.loneliness - 0.004 * (0.5 + social)).max(0.0);
            a.needs[0] = (a.needs[0] + 0.002 * social).min(1.0); // 归
        } else {
            let a = &mut self.agents[ai];
            a.loneliness = (a.loneliness + 0.003).min(1.0);
        }

        // 悲恸与欢喜随时间消解
        {
            let a = &mut self.agents[ai];
            if a.grief_ticks > 0 && self.tick % 8 == 0 {
                a.grief_ticks -= 1;
            }
            if a.joy_ticks > 0 && self.tick % 8 == 0 {
                a.joy_ticks -= 1;
            }
        }

        // —— 分食分水（富余者予贫亲，2.5 格内；空间哈希免全表扫）
        let (e, hy) = (self.agents[ai].energy, self.agents[ai].hydration);
        if e > 0.75 || hy > 0.75 {
            let (am, af, pm, ch, ai_id, inv_food, inv_water) = {
                let a = &self.agents[ai];
                (a.mother, a.father, a.partner, a.children.clone(), a.id, a.inv_food, a.inv_water)
            };
            let mut target: Option<(usize, bool)> = None;
            self.for_each_agent_near(x, y, 2, |s, bj| {
                if target.is_some() {
                    return;
                }
                let b = &s.agents[bj];
                if !b.alive || b.id == ai_id {
                    return;
                }
                let is_kin = (b.mother == am && am != 0)
                    || b.id == am
                    || b.id == af
                    || ch.contains(&b.id)
                    || (b.id == pm && pm != 0);
                if !is_kin {
                    return;
                }
                let d = (b.x.floor() as i32 - x).abs() + (b.y.floor() as i32 - y).abs();
                if d > 2 {
                    return;
                }
                if b.energy < 0.30 && inv_food > 0.15 {
                    target = Some((bj, true));
                } else if b.hydration < 0.30 && inv_water > 1 {
                    target = Some((bj, false));
                }
            });
            if let Some((bj, food)) = target {
                if food {
                    let give = self.agents[ai].inv_food.min(0.16);
                    self.agents[ai].inv_food -= give;
                    self.agents[ai].energy -= 0.02;
                    self.agents[bj].inv_food += give;
                } else {
                    self.agents[ai].inv_water -= 1;
                    self.agents[bj].hydration = (self.agents[bj].hydration + 0.22).min(1.0);
                }
            }
        }

        // —— 友谊升降（邻者信增，久未见者渐忘；id 直查免全表扫）
        if self.tick % 64 == (id % 64) as u32 {
            let mut friends = self.agents[ai].friends.clone();
            let mut changed = false;
            for (fid, trust) in friends.iter_mut() {
                if let Some(bi) = self.agent_idx_of(*fid) {
                    let b = &self.agents[bi];
                    let d = (b.x.floor() as i32 - x).abs() + (b.y.floor() as i32 - y).abs();
                    if d <= 4 {
                        *trust = (*trust + 0.02).min(1.0);
                    } else {
                        *trust -= 0.01;
                    }
                } else {
                    *trust -= 0.05;
                }
                changed = true;
            }
            if changed {
                friends.retain(|(_, t)| *t > 0.15);
                friends.truncate(8);
                self.agents[ai].friends = friends;
            }
            // 邻非亲者可结新友（空间哈希免全表扫）
            if self.agents[ai].friends.len() < 4 {
                let my_traits_social = self.agents[ai].traits.social;
                let existing: Vec<u32> =
                    self.agents[ai].friends.iter().map(|(f, _)| *f).collect();
                let mut new_friend: Option<u32> = None;
                self.for_each_agent_near(x, y, 2, |s, bj| {
                    if new_friend.is_some() {
                        return;
                    }
                    let b = &s.agents[bj];
                    if !b.alive || b.id == id {
                        return;
                    }
                    let d = (b.x.floor() as i32 - x).abs() + (b.y.floor() as i32 - y).abs();
                    if d <= 2 && !existing.contains(&b.id) {
                        new_friend = Some(b.id);
                    }
                });
                if let Some(fid) = new_friend {
                    let trust = 0.3 + my_traits_social * 0.3;
                    self.agents[ai].friends.push((fid, trust));
                }
            }
        }
    }

    /// 求偶与孕育（成年、女、无偶、冷却毕）。
    pub fn pairing_tick(&mut self, ai: usize) {
        let a = &self.agents[ai];
        if !a.female || a.age < crate::behavior::ADULT_AGE || a.pregnant > 0 || a.birth_cd > 0 {
            return;
        }
        if a.partner == 0 {
            return;
        }
        // 生育门（依种群密度分级，The Human Box growth.rs；300-tick 昼等比缩放）
        // stats.pop 每由 recount_pop 维护，避免逐次全表扫描。
        let pop = self.stats.pop as usize;
        let (e_min, h_min, hp_min, cd, pd) = if pop < 30 {
            (0.18, 0.18, 0.22, 175u32, 100.0f32)
        } else if pop < 80 {
            (0.28, 0.28, 0.32, 250, 50.0)
        } else {
            (0.40, 0.40, 0.43, 650, 20.0)
        };
        let (e, hy, hp) = (a.energy, a.hydration, a.health);
        if !(e > e_min && hy > h_min && hp > hp_min) {
            return;
        }
        if let Some((px, py)) = self.agent_pos_of(a.partner) {
            let d = (px - a.x.floor() as i32).abs() + (py - a.y.floor() as i32).abs();
            if d as f32 > pd {
                return;
            }
            // 生育率：社交 × 生境 × 地力
            let ci = self.cell_of(a.x, a.y);
            let biome_mult = match self.world.biome[ci] {
                4 => 1.3,
                5 => 1.25,
                6 => 1.2,
                3 => 1.0,
                8 => 0.85,
                10 => 0.6,
                7 => 0.55,
                11 => 0.4,
                13 => 0.25,
                _ => 1.0,
            };
            let land_mult = 0.4 + self.world.res[ci][4] * 1.2;
            let social = a.traits.social;
            let p = (0.30 + social * 0.50) * biome_mult * land_mult;
            let p = p.clamp(0.20, 0.95);
            if self.rng.chance(p) {
                self.agents[ai].pregnant = crate::behavior::PREGNANCY;
            }
        }
    }

    /// 孕程推进与分娩。
    pub fn pregnancy_tick(&mut self, ai: usize) {
        if self.agents[ai].pregnant == 0 {
            return;
        }
        self.agents[ai].pregnant -= 1;
        if self.agents[ai].pregnant > 0 {
            return;
        }
        // 分娩
        let mother_traits = self.agents[ai].traits.clone();
        let father_traits = if let Some(fi) = self.agent_idx_of(self.agents[ai].partner) {
            self.agents[fi].traits.clone()
        } else {
            mother_traits.clone()
        };
        let (mx, my, civ, mid) = {
            let a = &self.agents[ai];
            (a.x, a.y, a.civ, a.id)
        };
        if self.stats.pop >= self.cfg.sim.agent_cap {
            self.agents[ai].birth_cd = 300;
            return;
        }
        let traits = crate::behavior::Traits::inherit(&mother_traits, &father_traits, &mut self.rng);
        let id = self.next_agent_id;
        self.next_agent_id += 1;
        let max_age = (4000.0 + traits.resilience * 5000.0) * self.rng.range(0.85, 1.25);
        self.agents.push(crate::agent::Agent {
            id,
            civ,
            alive: true,
            female: self.rng.f01() < 0.5,
            x: mx + self.rng.range(-1.0, 1.0),
            y: my + self.rng.range(-1.0, 1.0),
            age: 0.0,
            max_age,
            energy: 0.6,
            hydration: 0.7,
            health: 1.0,
            sleep_debt: 0.0,
            infection: 0.0,
            fear: 0.3,
            needs: [0.4, 0.2, 0.2],
            role: 0,
            traits,
            skills: [0.0; 6],
            mind: crate::behavior::Mind::default(),
            memories: crate::behavior::memory::Memories::default(),
            dread: 0,
            partner: 0,
            mother: mid,
            father: 0,
            children: Vec::new(),
            friends: Vec::new(),
            pregnant: 0,
            birth_cd: 0,
            attracted_to: 0,
            inv_food: 0.0,
            inv_water: 0,
            inv_wood: 0,
            inv_stone: 0,
            home: self.agents[ai].home,
            home_tile: -1,
            last_act: 0,
            thought: crate::behavior::ThoughtBuf::default(),
            awake: true,
            grief_ticks: 0,
            joy_ticks: 0,
            loneliness: 0.2,
            vx: 0.0,
            vy: 0.0,
            work_plan: None,
        });
        // id 映射增量维护：新生儿 id = 旧 len
        self.id_to_idx.push(self.agents.len() as i32 - 1);
        self.agents[ai].children.push(id);
        self.agents[ai].birth_cd = 200;
        // 产伤
        self.agents[ai].health -= 0.08;
        // 史记：人丁
        if self.tick % 4 == 0 {
            let home = self.agents[ai].home;
            let (sx, sy) = if home >= 0 {
                (self.settles[home as usize].x, self.settles[home as usize].y)
            } else {
                (mx.floor() as u16, my.floor() as u16)
            };
            let cname = self.civs[civ as usize].name.clone();
            if self.rng.f01() < 0.12 {
                chronicle!(
                    self,
                    10,
                    1,
                    sx,
                    sy,
                    civ as i16,
                    "{} 之民生一子。",
                    cname
                );
            }
        }
    }

    /// 求偶：成年无偶者就近求偶（相互且异性）。
    pub fn courtship_tick(&mut self, ai: usize) {
        let a = &self.agents[ai];
        if a.age < crate::behavior::ADULT_AGE || a.partner != 0 || a.pregnant > 0 {
            return;
        }
        let id = a.id;
        let female = a.female;
        let (x, y) = (a.x.floor() as i32, a.y.floor() as i32);
        let civ = a.civ;
        // 先收集候选，再掷骰（空间哈希只读）
        let mut cands: Vec<usize> = Vec::new();
        self.for_each_agent_near(x, y, 2, |s, bj| {
            let b = &s.agents[bj];
            if !b.alive || b.id == id || b.partner != 0 || b.age < crate::behavior::ADULT_AGE {
                return;
            }
            if b.female != female && b.civ == civ {
                cands.push(bj);
            }
        });
        if cands.is_empty() {
            // 无同邦候选 → 宽容异邦（融合）
            self.for_each_agent_near(x, y, 2, |s, bj| {
                let b = &s.agents[bj];
                if b.alive && b.id != id && b.partner == 0
                    && b.age >= crate::behavior::ADULT_AGE
                    && b.female != female {
                    cands.push(bj);
                }
            });
        }
        let found = if cands.is_empty() { None } else { Some(cands[self.rng.int(cands.len())]) };
        if let Some(bj) = found {
            let bid = self.agents[bj].id;
            self.agents[ai].partner = bid;
            self.agents[bj].partner = id;
            self.agents[ai].needs[0] = (self.agents[ai].needs[0] + 0.2).min(1.0);
            self.agents[bj].needs[0] = (self.agents[bj].needs[0] + 0.2).min(1.0);
        }
    }

    /// 冷却推进。
    pub fn cooldown_tick(&mut self, ai: usize) {
        if self.agents[ai].birth_cd > 0 {
            self.agents[ai].birth_cd -= 1;
        }
    }

    fn kin_count_within(&self, ai: usize, r: i32) -> usize {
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

    pub fn alive_pop(&self) -> usize {
        self.agents.iter().filter(|a| a.alive).count()
    }
}
