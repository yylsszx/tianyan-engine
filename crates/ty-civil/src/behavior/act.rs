//! 行动阶段：执行所选动作，施其效，得其酬（奖励）。
//! 移动动作用八向一格 + 动量平滑；其余动作与地形/聚落/邦国深度耦合。

use crate::behavior::{skill_of_act, EAT_FERT_COST, EAT_GAIN, PRACTICE_RATE};
use crate::sim::Sim;

impl Sim {
    /// 行动阶段：执行动作 → 奖励。返回 reward（Q 学习信号）。
    pub fn exec_action(&mut self, ai: usize, act: u8) -> f32 {
        let (x, y) = {
            let a = &self.agents[ai];
            (a.x.floor() as i32, a.y.floor() as i32)
        };
        let ci = self.cell_of(self.agents[ai].x, self.agents[ai].y);
        let civ_idx = self.agents[ai].civ as usize;
        let mut reward = 0.0f32;

        match act {
            // —— 0..=7 八向步 ——
            0..=7 => {
                let (dx, dy) = crate::behavior::DIR8[act as usize];
                let (ax, ay) = (self.agents[ai].x, self.agents[ai].y);
                let nx = (ax + dx).clamp(0.5, (self.world.w - 1) as f32 - 0.5);
                let ny = (ay + dy).clamp(0.5, (self.world.h - 1) as f32 - 0.5);
                let ni = self.cell_of(nx, ny);
                if self.world.passable(ni) && self.world.biome[ni] >= 1 {
                    // 边防管控：民不出国——自本国/荒野踏入他国领土须持节（商/使/征）。
                    // 已身处他国者（领土易主之被困者）不受此限，纵其离去归国。
                    let role = (self.agents[ai].role as usize).min(5);
                    let dest = self.territory[ni];
                    let own_tag = self.agents[ai].civ.wrapping_add(1);
                    let origin_foreign = {
                        let ot = self.territory[ci];
                        ot != 0 && ot != own_tag
                    };
                    let blocked = dest != 0
                        && dest != own_tag
                        && !origin_foreign
                        && !crate::ROLE_ABROAD[role];
                    if blocked {
                        reward = -0.03; // 界碑所阻（负反馈，Q 表学之）
                        self.agents[ai].fear = (self.agents[ai].fear + 0.08).min(1.0);
                    } else {
                        let a = &mut self.agents[ai];
                        a.x = nx;
                        a.y = ny;
                        // 动量更新
                        a.vx = a.vx * 0.6 + dx * 0.4;
                        a.vy = a.vy * 0.6 + dy * 0.4;
                        reward = 0.002; // 移动反馈（微正）
                    }
                } else {
                    reward = -0.004; // 撞壁微罚
                }
            }

            // —— 8 觅食：食tile就食 ——
            8 => {
                if self.food[ci] > 0.15 {
                    let f = self.food[ci].min(1.0);
                    let gain = EAT_GAIN * (0.5 + f * 0.5);
                    self.food[ci] = (self.food[ci] - EAT_FERT_COST).max(0.0);
                    // 记其食源
                    self.agents[ai].memories.push_food(ci as u32, f);
                    let a = &mut self.agents[ai];
                    a.energy = (a.energy + gain).min(1.0);
                    a.inv_food = (a.inv_food + gain * 0.3).min(2.0);
                    a.infection *= 0.88;
                    reward = gain * 2.0;
                } else {
                    reward = -0.05;
                }
            }

            // —— 9 汲水 ——
            9 => {
                if self.water_beside(x, y).is_some() {
                    let a = &mut self.agents[ai];
                    a.hydration = 1.0;
                    let room = 4u8.saturating_sub(a.inv_water);
                    a.inv_water += room;
                    a.infection *= 0.94;
                    reward = 0.6;
                } else {
                    reward = -0.05;
                }
            }

            // —— 10 示食：呼亲就食 ——
            10 => {
                if let Some((fx, fy)) = self.nearest_food(x, y, 10) {
                    self.push_food_for_kin(ai, (fx, fy));
                    let a = &mut self.agents[ai];
                    a.needs[1] = (a.needs[1] + 0.02).min(1.0); // 尊
                    reward = 0.05;
                } else {
                    reward = -0.02;
                }
            }

            // —— 11 警声：传险于亲 ——
            11 => {
                let cell = ci as u32;
                let v = 1.0f32;
                let mut told = 0;
                for b in self.agents.iter_mut() {
                    if !b.alive {
                        continue;
                    }
                    if (b.x.floor() as i32 - x).abs() + (b.y.floor() as i32 - y).abs() <= 6 {
                        b.memories.push_danger(cell, v);
                        told += 1;
                    }
                }
                if told > 0 {
                    let a = &mut self.agents[ai];
                    a.needs[1] = (a.needs[1] + 0.03).min(1.0);
                    reward = 0.06;
                } else {
                    reward = -0.01;
                }
            }

            // —— 12 挑衅：挑战生人（邻者异邦） ——
            12 => {
                let mut victim: Option<usize> = None;
                let my_civ = self.agents[ai].civ;
                self.for_each_agent_near(x, y, 2, |s, bj| {
                    if victim.is_some() {
                        return;
                    }
                    let b = &s.agents[bj];
                    if b.alive && b.civ != my_civ {
                        victim = Some(bj);
                    }
                });
                if let Some(bj) = victim {
                    let kin_back = self.kin_count_near_agent(bj, 3);
                    let dmg = if kin_back >= 2 {
                        0.005
                    } else if kin_back == 1 {
                        0.015
                    } else {
                        0.025
                    };
                    let my_kin = self.kin_count_near_agent(ai, 3);
                    let (r, counter) = if my_kin >= 2 {
                        (0.025, 0.0)
                    } else if my_kin == 1 {
                        (0.010, 0.008)
                    } else {
                        (-0.005, 0.015)
                    };
                    self.agents[bj].health -= dmg;
                    self.agents[bj].fear = (self.agents[bj].fear + 0.15).min(1.0);
                    self.agents[ai].health -= counter;
                    // 邦国战意微升
                    let bc = self.agents[bj].civ as usize;
                    self.add_heat(civ_idx, bc, 0.04);
                    let a = &mut self.agents[ai];
                    a.needs[1] = (a.needs[1] + 0.02).min(1.0);
                    a.skills[4] = (a.skills[4] + PRACTICE_RATE).min(1.0);
                    reward = r;
                } else {
                    reward = -0.02;
                }
            }

            // —— 13 授艺：传手艺于邻亲（空间哈希免全表扫）——
            13 => {
                let mut taught = false;
                let my_skills = self.agents[ai].skills;
                let (am, af, ch, ai_id) = {
                    let a = &self.agents[ai];
                    (a.mother, a.father, a.children.clone(), a.id)
                };
                // 先收集邻亲，再统一写入（空间查询只读）
                let mut kins: Vec<usize> = Vec::new();
                self.for_each_agent_near(x, y, 2, |s, bj| {
                    let b = &s.agents[bj];
                    if !b.alive || b.id == ai_id {
                        return;
                    }
                    let is_kin = (b.mother == am && am != 0)
                        || b.id == am
                        || b.id == af
                        || ch.contains(&b.id);
                    if !is_kin {
                        return;
                    }
                    let d = (b.x.floor() as i32 - x).abs() + (b.y.floor() as i32 - y).abs();
                    if d <= 2 {
                        kins.push(bj);
                    }
                });
                for bj in kins {
                    let b = &mut self.agents[bj];
                    for k in 0..6 {
                        if my_skills[k] > b.skills[k] {
                            b.skills[k] = (b.skills[k] + 0.02).min(my_skills[k]);
                        }
                    }
                    // 传半行 Q 经验
                    taught = true;
                }
                if taught {
                    let a = &mut self.agents[ai];
                    a.needs[1] = (a.needs[1] + 0.03).min(1.0);
                    a.needs[2] = (a.needs[2] + 0.02).min(1.0);
                    reward = 0.06;
                } else {
                    reward = -0.01;
                }
            }

            // —— 14 采薪：拾薪草 ——
            14 => {
                if self.on_forest(ci) {
                    let gain = 1 + self.rng.int(2);
                    let a = &mut self.agents[ai];
                    a.inv_wood = (a.inv_wood + gain as u8).min(12);
                    a.skills[0] = (a.skills[0] + PRACTICE_RATE).min(1.0);
                    a.needs[2] = (a.needs[2] + 0.004).min(1.0);
                    reward = 0.10 + gain as f32 * 0.02;
                } else if self.on_grass(ci) {
                    let a = &mut self.agents[ai];
                    a.inv_food = (a.inv_food + 0.25).min(2.0);
                    a.skills[0] = (a.skills[0] + PRACTICE_RATE * 0.5).min(1.0);
                    reward = 0.07;
                } else {
                    reward = -0.03;
                }
            }

            // —— 15 燃火 ——
            15 => {
                if self.agents[ai].inv_wood > 0 {
                    self.agents[ai].inv_wood -= 1;
                    let a = &mut self.agents[ai];
                    a.needs[0] = (a.needs[0] + 0.05).min(1.0);
                    a.needs[2] = (a.needs[2] + 0.05).min(1.0);
                    a.joy_ticks += 4;
                    // 夜间微暖（健复）
                    a.health = (a.health + 0.004).min(1.0);
                    reward = 0.12;
                } else {
                    reward = -0.02;
                }
            }

            // —— 16 整衣 ——
            16 => {
                let a = &mut self.agents[ai];
                a.needs[1] = (a.needs[1] + 0.015).min(1.0);
                reward = 0.02;
            }

            // —— 17 憩息 ——
            17 => {
                let a = &mut self.agents[ai];
                a.health = (a.health + crate::behavior::REST_HEALTH).min(1.0);
                a.sleep_debt = (a.sleep_debt - 0.02).max(0.0);
                reward = 0.01 + a.sleep_debt * 0.05;
            }

            // —— 18 凿井（沙地） ——
            18 => {
                if matches!(self.world.biome[ci], 7 | 8 | 2) {
                    // 化出小水源：水资提升
                    self.world.res[ci][2] = (self.world.res[ci][2] + 0.3).min(1.0);
                    let a = &mut self.agents[ai];
                    a.skills[0] = (a.skills[0] + PRACTICE_RATE).min(1.0);
                    a.needs[1] = (a.needs[1] + 0.06).min(1.0);
                    reward = 0.25;
                } else {
                    reward = -0.03;
                }
            }

            // —— 19 采薇 ——
            19 => {
                if self.on_grass(ci) || self.on_forest(ci) {
                    let gain = 0.20 + self.world.res[ci][4] * 0.2;
                    let a = &mut self.agents[ai];
                    a.inv_food = (a.inv_food + gain).min(2.0);
                    a.skills[0] = (a.skills[0] + PRACTICE_RATE * 0.7).min(1.0);
                    self.food[ci] = (self.food[ci] - 0.03).max(0.0);
                    reward = 0.08;
                } else {
                    reward = -0.02;
                }
            }

            // —— 20 舞雩 / 21 弦歌：篝火之会 ——
            20 | 21 => {
                let near_kin = self.kin_count_near_agent(ai, 5);
                let home = self.agents[ai].home;
                if home >= 0 {
                    self.settles[home as usize].culture[3] += 0.003; // 祀
                }
                let a = &mut self.agents[ai];
                a.needs[0] = (a.needs[0] + 0.03 + near_kin as f32 * 0.01).min(1.0);
                a.needs[2] = (a.needs[2] + 0.06).min(1.0);
                a.loneliness = (a.loneliness - 0.05).max(0.0);
                a.joy_ticks += 6;
                reward = 0.10 + near_kin as f32 * 0.01;
            }

            // —— 22 静思 ——
            22 => {
                let a = &mut self.agents[ai];
                a.needs[2] = (a.needs[2] + 0.05).min(1.0);
                a.loneliness = (a.loneliness + 0.002).min(1.0);
                reward = 0.04;
            }

            // —— 23 藏粮/输纳：投家仓 ——
            23 => {
                let home = self.agents[ai].home;
                if home >= 0 {
                    let (food, wood, stone) = {
                        let a = &self.agents[ai];
                        (a.inv_food, a.inv_wood, a.inv_stone)
                    };
                    reward += self.deposit_res(ai, home as usize, food, wood as f32, stone as f32);
                } else {
                    reward = -0.02;
                }
            }

            // —— 24 眺望：记地形 ——
            24 => {
                let mut found = 0;
                for oy in -crate::behavior::SIGHT..=crate::behavior::SIGHT {
                    for ox in -crate::behavior::SIGHT..=crate::behavior::SIGHT {
                        let nx = x + ox;
                        let ny = y + oy;
                        if !self.world.in_bounds(nx, ny) {
                            continue;
                        }
                        let n = (ny * self.world.w as i32 + nx) as usize;
                        if self.food[n] > 0.5 {
                            self.agents[ai].memories.push_food(n as u32, self.food[n]);
                            found += 1;
                        }
                        let b = self.world.biome[n];
                        if b == 0 || b == 1 || b == 6 || (self.world.land[n] && self.world.river[n] > 0) {
                            self.agents[ai].memories.push_water(n as u32, 1.0);
                        }
                    }
                }
                let a = &mut self.agents[ai];
                a.needs[2] = (a.needs[2] + 0.01).min(1.0);
                reward = if found > 0 { 0.05 } else { 0.01 };
            }

            // —— 25 划界 ——
            25 => {
                if self.territory[ci] == 0 {
                    // 无主之地：为己邦声索（弱）
                    self.take_cell(ci, civ_idx, self.agents[ai].home.max(0) as usize, 0.2);
                    let a = &mut self.agents[ai];
                    a.needs[1] = (a.needs[1] + 0.04).min(1.0);
                    reward = 0.06;
                } else {
                    let a = &mut self.agents[ai];
                    a.needs[1] = (a.needs[1] + 0.01).min(1.0);
                    reward = 0.02;
                }
            }

            // —— 26 采石 / 29 掊石 ——
            26 | 29 => {
                if self.rock_beside(x, y) {
                    let gain = 1 + self.rng.int(2);
                    let a = &mut self.agents[ai];
                    a.inv_stone = (a.inv_stone + gain as u8).min(12);
                    a.skills[1] = (a.skills[1] + PRACTICE_RATE).min(1.0);
                    a.needs[2] = (a.needs[2] + 0.004).min(1.0);
                    reward = 0.10 + gain as f32 * 0.02;
                } else {
                    reward = -0.03;
                }
            }

            // —— 27 斫木（需刃=青铜以上） ——
            27 => {
                let has_blade = self.civs[civ_idx].tech_mask & (1 << 2) != 0;
                if has_blade && self.on_forest(ci) {
                    let gain = 2 + self.rng.int(3) + (self.agents[ai].skills[1] * 3.0) as usize;
                    let a = &mut self.agents[ai];
                    a.inv_wood = (a.inv_wood + gain as u8).min(12);
                    a.skills[1] = (a.skills[1] + PRACTICE_RATE).min(1.0);
                    reward = 0.14;
                } else {
                    reward = -0.03;
                }
            }

            // —— 28 渔猎 ——
            28 => {
                if self.water_beside(x, y).is_some() {
                    let p = 0.35 + self.agents[ai].skills[3] * 0.4;
                    if self.rng.chance(p) {
                        let a = &mut self.agents[ai];
                        a.inv_food = (a.inv_food + 0.4).min(2.0);
                        a.skills[3] = (a.skills[3] + PRACTICE_RATE).min(1.0);
                        a.hydration = (a.hydration + 0.05).min(1.0);
                        reward = 0.18;
                    } else {
                        let a = &mut self.agents[ai];
                        a.skills[3] = (a.skills[3] + PRACTICE_RATE * 0.4).min(1.0);
                        reward = 0.01;
                    }
                } else {
                    reward = -0.03;
                }
            }

            // —— 30 植树 ——
            30 => {
                if self.world.land[ci] && self.on_grass(ci) {
                    self.food[ci] = (self.food[ci] + 0.05).min(1.0);
                    let a = &mut self.agents[ai];
                    a.skills[2] = (a.skills[2] + PRACTICE_RATE).min(1.0);
                    a.needs[2] = (a.needs[2] + 0.03).min(1.0);
                    reward = 0.05;
                } else {
                    reward = -0.02;
                }
            }

            // —— 31 辟地 ——
            31 => {
                if self.on_forest(ci) || self.on_grass(ci) {
                    self.food[ci] = (self.food[ci] + 0.10).min(1.0);
                    let a = &mut self.agents[ai];
                    a.skills[2] = (a.skills[2] + PRACTICE_RATE).min(1.0);
                    reward = 0.06;
                } else {
                    reward = -0.02;
                }
            }

            // —— 32 掘根 ——
            32 => {
                if self.on_grass(ci) {
                    let gain = 0.18 + self.world.res[ci][4] * 0.15;
                    self.food[ci] = (self.food[ci] - 0.04).max(0.0);
                    let a = &mut self.agents[ai];
                    a.energy = (a.energy + gain * 0.7).min(1.0);
                    a.inv_food = (a.inv_food + gain * 0.3).min(2.0);
                    a.skills[0] = (a.skills[0] + PRACTICE_RATE * 0.5).min(1.0);
                    reward = gain * 1.5;
                } else {
                    reward = -0.03;
                }
            }

            // —— 33 交易：赴市输纳 ——
            33 => {
                let home = self.agents[ai].home;
                if home >= 0 {
                    let (food, wood, stone) = {
                        let a = &self.agents[ai];
                        (a.inv_food, a.inv_wood, a.inv_stone)
                    };
                    reward += self.deposit_res(ai, home as usize, food, wood as f32, stone as f32) * 1.2;
                } else {
                    reward = -0.02;
                }
            }

            // —— 34 礼祀 ——
            34 => {
                let home = self.agents[ai].home;
                let shrine = home >= 0 && self.settles[home as usize].buildings & crate::settle::B_SHRINE != 0;
                if home >= 0 {
                    let m = if shrine { 0.09 } else { 0.05 };
                    {
                        let a = &mut self.agents[ai];
                        a.needs[2] = (a.needs[2] + m).min(1.0);
                        a.needs[0] = (a.needs[0] + 0.03).min(1.0);
                        a.fear = (a.fear - 0.05).max(0.0);
                    }
                    self.settles[home as usize].culture[3] += 0.004;
                    reward = if shrine { 0.14 } else { 0.07 };
                } else {
                    let a = &mut self.agents[ai];
                    a.needs[2] = (a.needs[2] + 0.03).min(1.0);
                    reward = 0.05;
                }
            }

            // —— 35 戍守 ——
            35 => {
                let a = &mut self.agents[ai];
                a.needs[1] = (a.needs[1] + 0.02).min(1.0);
                a.skills[4] = (a.skills[4] + PRACTICE_RATE * 0.6).min(1.0);
                let home = a.home;
                if home >= 0 {
                    let s = &mut self.settles[home as usize];
                    s.defense = (s.defense + 0.02).min(4.0);
                    s.culture[0] += 0.003;
                }
                // 搏狼
                self.wolf_hunt_near(ai);
                reward = if self.civs[civ_idx].at_war() { 0.10 } else { 0.02 };
            }

            // —— 36 探赜 ——
            36 => {
                let d = self.rng.int(8) as u8;
                let (dx, dy) = crate::behavior::DIR8[d as usize];
                let (ax, ay) = (self.agents[ai].x, self.agents[ai].y);
                let nx = (ax + dx * 2.0).clamp(0.5, (self.world.w - 1) as f32 - 0.5);
                let ny = (ay + dy * 2.0).clamp(0.5, (self.world.h - 1) as f32 - 0.5);
                let ni = self.cell_of(nx, ny);
                if self.world.passable(ni) && self.world.biome[ni] >= 1 {
                    let a = &mut self.agents[ai];
                    a.x = nx;
                    a.y = ny;
                    a.vx = a.vx * 0.6 + dx * 0.4;
                    a.vy = a.vy * 0.6 + dy * 0.4;
                }
                let a = &mut self.agents[ai];
                a.needs[2] = (a.needs[2] + 0.02).min(1.0);
                a.needs[1] = (a.needs[1] + 0.015).min(1.0);
                reward = 0.05 + self.rng.f01() * 0.03;
            }

            // —— 37 筑居：负薪建屋 / 立邑 ——
            37 => {
                let home = self.agents[ai].home;
                let wood = self.agents[ai].inv_wood;
                if wood >= 2 {
                    let (hx, hy) = (x, y);
                    // 近聚落 → 就地筑屋（shelter 值）
                    let (sid, dist) = self.near_settle_at(hx.clamp(0, self.world.w as i32 - 1) as u32, hy.clamp(0, self.world.h as i32 - 1) as u32);
                    if sid >= 0 && dist <= 6.0 {
                        // 建屋于脚下
                        self.agents[ai].inv_wood -= 2;
                        let sh = self.shelter[ci];
                        self.shelter[ci] = (sh + if self.world.land[ci] { 0.35 } else { 0.10 }).min(0.99);
                        self.agents[ai].home_tile = ci as i32;
                        let a = &mut self.agents[ai];
                        a.needs[0] = (a.needs[0] + 0.08).min(1.0); // 归
                        a.needs[1] = (a.needs[1] + 0.03).min(1.0);
                        a.skills[1] = (a.skills[1] + PRACTICE_RATE).min(1.0);
                        reward = 0.3;
                        if sh == 0.0 && self.rng.f01() < 0.2 {
                            let y_ = self.year();
                            let cname = self.civs[civ_idx].name.clone();
                            chronicle!(self, 12, 0, x.clamp(0, 65535) as u16, y.clamp(0, 65535) as u16, civ_idx as i16, "{} 年，{} 之民始筑室于{}", y_, cname, self.world.biome_name(ci));
                        }
                    } else if wood >= 2 {
                        // 远而沃 → 立新邑（文明扩张之根！）
                        reward += self.try_found_settle_v2(ai);
                    } else {
                        reward = -0.02;
                    }
                } else {
                    reward = -0.02;
                }
                let _ = home;
            }

            _ => reward = -0.01,
        }

        // 手艺练习（对应动作加成）
        if let Some(sk) = skill_of_act(act) {
            let a = &mut self.agents[ai];
            a.skills[sk] = (a.skills[sk] + PRACTICE_RATE * 0.4).min(1.0);
        }

        // 失败惩罚 → 畏行（dread）
        if reward <= -0.03 {
            let a = &mut self.agents[ai];
            a.dread |= 1u64 << act;
            // 畏行随时间消解（每 256 tick 清一位）
            if self.tick % 256 == 0 && a.dread != 0 {
                a.dread >>= 1;
            }
        }

        // 动作奖励入 pending（Q 更新用）
        self.agents[ai].mind.pending_r += reward;
        self.agents[ai].last_act = act;
        reward
    }

    /// 示食：将食源写入邻亲记忆。
    fn push_food_for_kin(&mut self, ai: usize, food_xy: (i32, i32)) {
        let cell = (food_xy.1 * self.world.w as i32 + food_xy.0) as u32;
        let (x, y, mother, father, partner, children) = {
            let a = &self.agents[ai];
            (
                a.x.floor() as i32,
                a.y.floor() as i32,
                a.mother,
                a.father,
                a.partner,
                a.children.clone(),
            )
        };
        for b in self.agents.iter_mut() {
            if !b.alive {
                continue;
            }
            let is_kin = (b.mother == mother && mother != 0)
                || b.id == mother
                || b.id == father
                || children.contains(&b.id)
                || (b.id == partner && partner != 0);
            if is_kin && (b.x.floor() as i32 - x).abs() + (b.y.floor() as i32 - y).abs() <= 6 {
                b.memories.push_food(cell, 1.0);
            }
        }
    }

    fn kin_count_near_agent(&self, ai: usize, r: i32) -> usize {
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

    /// 输纳聚落（食/木/石 → 五行仓 + 建筑 + 繁荣）。
    fn deposit_res(&mut self, ai: usize, home: usize, food: f32, wood: f32, stone: f32) -> f32 {
        let y = self.year();
        let mut unlock: Option<u16> = None;
        let (name, sx, sy, civ) = {
            let s = &mut self.settles[home];
            // 食→土仓、木→木、石→金
            s.stock[4] += food * 0.8;
            s.stock[1] += wood * 0.5;
            s.stock[0] += stone * 0.5;
            let total = food + wood + stone;
            s.wealth += total * 0.4;
            s.deposits += total;
            for k in 0..6u16 {
                if s.deposits >= crate::settle::BUILDING_AT[k as usize] && s.buildings & (1 << k) == 0 {
                    s.buildings |= 1 << k;
                    unlock = Some(k);
                }
            }
            (s.name.clone(), s.x, s.y, s.civ)
        };
        {
            let a = &mut self.agents[ai];
            a.inv_food = 0.0;
            a.inv_wood = 0;
            a.inv_stone = 0;
            a.needs[0] = (a.needs[0] + 0.06).min(1.0); // 归
            a.needs[1] = (a.needs[1] + 0.03).min(1.0); // 尊
        }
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
                crate::settle::BUILDING_NAMES[k as usize]
            );
        }
        0.12 + (food + wood + stone) * 0.08
    }

    /// 立邑（筑居远拓版）：条件放宽——沃土 + 距旧邑 ≥ 11 + 人口压力。
    fn try_found_settle_v2(&mut self, ai: usize) -> f32 {
        let x = self.agents[ai].x.max(0.0).floor() as u32;
        let y = self.agents[ai].y.max(0.0).floor() as u32;
        let i = self.world.idx(x.min(self.world.w - 1), y.min(self.world.h - 1));
        let (sid, dist) = self.near_settle_at(x, y);
        if sid >= 0 && dist < 10.0 {
            return -0.05;
        }
        if !(self.world.land[i]
            && self.world.res[i][4] + self.world.res[i][2] > 0.70)
        {
            return -0.1;
        }
        let live_settles = self.settles.iter().filter(|s| s.alive).count();
        if live_settles >= self.cfg.sim.settle_cap as usize {
            return -0.1;
        }
        let civ_idx = self.agents[ai].civ as usize;
        let culture = self.civs[civ_idx].culture;
        let net = ty_neural::AcNet::new(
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
        let mut s = crate::settle::Settlement::new(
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
        self.agents[ai].inv_wood -= 2;
        self.agents[ai].home = sid_new as i32; // 立邑者即居之
        self.agents[ai].home_tile = i as i32;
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
}
