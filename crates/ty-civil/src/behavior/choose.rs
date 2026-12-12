//! 决策级联（The Human Box choose_action.rs 全量移植）：
//! 先硬编码生存反射（数十层优先级），再感知键 Q 策略。
//! 每个分支皆落「心声」（文言短语）。

use crate::behavior::{skill_of_act, Purpose, ARRIVE_THOUGHT, SIGHT, N_ACT, Plan};
use crate::sim::Sim;

/// 方向字符（V = 可见 / O = 不可见）。
fn dir_char(p: Option<(i32, i32)>) -> char {
    match p {
        None => 'O',
        Some(_) => 'V',
    }
}

impl Sim {
    // ============ 感知键 ============

    /// 感知键（14 字节：饥/渴/食向/水向/亲邻/健/险/夜/庇/持物/河/职/境/战
    /// → FNV-1a u64，免逐 tick 字符串分配，跨平台确定性）。
    pub fn perception_key(&self, ai: usize, wolf_near: bool) -> u64 {
        let a = &self.agents[ai];
        let x = a.x.floor() as i32;
        let y = a.y.floor() as i32;
        let hunger = if a.energy < 0.20 { b'2' } else if a.energy < 0.42 { b'1' } else { b'0' };
        let thirst = if a.hydration < 0.20 { b'2' } else if a.hydration < 0.38 { b'1' } else { b'0' };
        let food_dir = if self.nearest_food(x, y, SIGHT).is_some() { b'V' } else { b'O' };
        let water_dir = if self.nearest_water(x, y, SIGHT).is_some() { b'V' } else { b'O' };
        let kin_near = if self.kin_within(ai, 4) { b'K' } else { b'.' };
        let health = ((a.health.max(0.0) * 8.0) as u8).min(8) + b'0';
        let danger = if wolf_near { b'D' } else if self.wolf_within(x, y, 6) { b'd' } else { b'.' };
        let t_day = self.tick % crate::behavior::DAY;
        let night_c = if t_day >= crate::behavior::NIGHT_AT || t_day < crate::behavior::DAWN_AT { b'N' } else { b'D' };
        let sheltered =
            if a.home >= 0 && a.home_tile >= 0 && a.home_tile == self.cell_of(a.x, a.y) as i32 { b'S' } else { b'.' };
        let carry = if a.inv_wood >= 3 { b'W' } else if a.inv_stone >= 2 { b'T' } else if a.inv_food > 0.3 { b'F' } else { b'0' };
        let river = if self.world.river[self.cell_of(a.x, a.y)] > 0 { b'R' } else { b'.' };
        // —— 军制维度（超级 Q 表升级：职业 × 处境 × 兵事皆入键） ——
        // 职业：民c 工a 商m 使e 戍g 征x
        let role_c = match a.role.min(5) {
            0 => b'c', 1 => b'a', 2 => b'm', 3 => b'e', 4 => b'g', _ => b'x',
        };
        // 处境：本国 o／荒野 w／异邦 f
        let where_c = {
            let t = self.territory[self.cell_of(a.x, a.y)];
            if t == 0 { b'w' } else if t == a.civ.wrapping_add(1) { b'o' } else { b'f' }
        };
        // 兵事：无战 .／战地 W（本国交战或身处敌境）
        let war_c = if self.civs[a.civ as usize].at_war() && self.enemy_near(x.max(0) as u32, y.max(0) as u32, a.civ) {
            b'W'
        } else {
            b'.'
        };
        let bytes = [
            hunger, thirst, food_dir, water_dir, kin_near, health, danger, night_c, sheltered, carry, river,
            role_c, where_c, war_c,
        ];
        crate::behavior::fnv1a(&bytes)
    }

    // ============ 感知辅具 ============

    /// 最近的本国领土格（环形外扩搜索，半径 ≤40；思归反射用）。
    pub fn nearest_own_territory(&self, x: i32, y: i32, civ: u16) -> Option<(i32, i32)> {
        let tag = civ.wrapping_add(1);
        let (w, h) = (self.world.w as i32, self.world.h as i32);
        for r in 1..=40i32 {
            let mut best: Option<(i32, i32)> = None;
            let mut bd = i32::MAX;
            for oy in -r..=r {
                for ox in -r..=r {
                    // 只扫外环
                    if oy.abs() != r && ox.abs() != r {
                        continue;
                    }
                    let (nx, ny) = (x + ox, y + oy);
                    if nx < 0 || ny < 0 || nx >= w || ny >= h {
                        continue;
                    }
                    let i = (ny * w + nx) as usize;
                    if self.territory[i] == tag {
                        let d = ox.abs() + oy.abs();
                        if d < bd {
                            bd = d;
                            best = Some((nx, ny));
                        }
                    }
                }
            }
            if best.is_some() {
                return best;
            }
        }
        None
    }

    pub fn cell_of(&self, x: f32, y: f32) -> usize {
        let xi = (x.max(0.0).floor() as u32).min(self.world.w - 1);
        let yi = (y.max(0.0).floor() as u32).min(self.world.h - 1);
        self.world.idx(xi, yi)
    }

    /// 邻域民遍历（空间哈希：只扫 (x±r, y±r) 格）。
    pub fn for_each_agent_near(&self, x: i32, y: i32, r: i32, mut f: impl FnMut(&Self, usize)) {
        let w = self.world.w as i32;
        let h = self.world.h as i32;
        for oy in (-r)..=(r) {
            for ox in (-r)..=(r) {
                let nx = x + ox;
                let ny = y + oy;
                if nx < 0 || ny < 0 || nx >= w || ny >= h {
                    continue;
                }
                let cell = (ny * w + nx) as usize;
                for &ai in &self.cell_agents[cell] {
                    f(self, ai as usize);
                }
            }
        }
    }

    /// 两民是否亲（母同/互为父母/子女/伴侣）。
    pub fn is_kin_pair(&self, a: &crate::agent::Agent, b: &crate::agent::Agent) -> bool {
        (b.mother == a.mother && a.mother != 0)
            || b.id == a.mother
            || b.id == a.father
            || a.children.contains(&b.id)
            || (b.id == a.partner && a.partner != 0)
    }

    /// 最近可见食源（food[ci] > 0.5 的格，r 内）。
    pub fn nearest_food(&self, x: i32, y: i32, r: i32) -> Option<(i32, i32)> {
        self.scan_radius(x, y, r, |sim, i| sim.food[i] > 0.5 && sim.world.land[i])
    }

    /// 最近可见水源（深水/河/泽）。
    pub fn nearest_water(&self, x: i32, y: i32, r: i32) -> Option<(i32, i32)> {
        self.scan_radius(x, y, r, |sim, i| {
            let b = sim.world.biome[i];
            b == 0 || b == 1 || b == 6 || (b == 2 && sim.world.res[i][2] > 0.3) || (sim.world.land[i] && sim.world.river[i] > 0)
        })
    }

    fn scan_radius(
        &self,
        x: i32,
        y: i32,
        r: i32,
        pred: impl Fn(&Sim, usize) -> bool,
    ) -> Option<(i32, i32)> {
        let mut best: Option<(i32, i32)> = None;
        let mut bd = i32::MAX;
        for oy in -r..=r {
            for ox in -r..=r {
                let nx = x + ox;
                let ny = y + oy;
                if nx < 0 || ny < 0 || nx >= self.world.w as i32 || ny >= self.world.h as i32 {
                    continue;
                }
                let i = (ny * self.world.w as i32 + nx) as usize;
                if pred(self, i) {
                    let d = ox.abs() + oy.abs();
                    if d < bd {
                        bd = d;
                        best = Some((nx, ny));
                    }
                }
            }
        }
        best
    }

    /// 水畔（4 邻有水）。
    pub fn water_beside(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        for (ox, oy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let nx = x + ox;
            let ny = y + oy;
            if self.world.in_bounds(nx, ny) {
                let i = (ny * self.world.w as i32 + nx) as usize;
                let b = self.world.biome[i];
                if b == 0 || b == 1 || b == 6 || (self.world.land[i] && self.world.river[i] > 0) {
                    return Some((nx, ny));
                }
            }
        }
        None
    }

    pub fn water_within(&self, x: i32, y: i32, r: i32) -> bool {
        self.nearest_water(x, y, r).is_some()
    }

    /// 岩邻（可采石）。
    pub fn rock_beside(&self, x: i32, y: i32) -> bool {
        for (ox, oy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let nx = x + ox;
            let ny = y + oy;
            if self.world.in_bounds(nx, ny) {
                let b = self.world.biome[(ny * self.world.w as i32 + nx) as usize];
                if b == 9 || b == 12 || b == 13 {
                    return true;
                }
            }
        }
        false
    }

    /// 草地（掘根/伐薪）。
    pub fn on_grass(&self, i: usize) -> bool {
        matches!(self.world.biome[i], 3 | 6 | 8)
    }
    pub fn on_forest(&self, i: usize) -> bool {
        matches!(self.world.biome[i], 4 | 5)
    }

    /// 亲在 r 内（空间哈希）。
    pub fn kin_within(&self, ai: usize, r: i32) -> bool {
        let (id, x, y) = {
            let a = &self.agents[ai];
            (a.id, a.x.floor() as i32, a.y.floor() as i32)
        };
        let mut found = false;
        self.for_each_agent_near(x, y, r, |s, bi| {
            if found || s.agents[bi].id == id {
                return;
            }
            if s.is_kin_pair(&s.agents[ai], &s.agents[bi]) {
                found = true;
            }
        });
        found
    }

    /// 最近亲（含伴侣）格位（空间哈希；max_r ≥ 64 时全表扫）。
    pub fn nearest_kin(&self, ai: usize, max_r: i32) -> Option<(i32, i32, u32)> {
        let (id, x, y) = {
            let a = &self.agents[ai];
            (a.id, a.x.floor() as i32, a.y.floor() as i32)
        };
        if max_r > 64 {
            // 远亲：全表扫（稀有事件，每 40 tick 一次）
            let mut best: Option<(i32, i32, u32)> = None;
            let mut bd = i32::MAX;
            for b in self.agents.iter() {
                if !b.alive || b.id == id {
                    continue;
                }
                if !self.is_kin_pair(&self.agents[ai], b) {
                    continue;
                }
                let d = (b.x.floor() as i32 - x).abs() + (b.y.floor() as i32 - y).abs();
                if d < bd {
                    bd = d;
                    best = Some((b.x.floor() as i32, b.y.floor() as i32, b.id));
                }
            }
            return best;
        }
        let mut best: Option<(i32, i32, u32)> = None;
        let mut bd = i32::MAX;
        self.for_each_agent_near(x, y, max_r, |s, bi| {
            let b = &s.agents[bi];
            if b.id == id || !s.is_kin_pair(&s.agents[ai], b) {
                return;
            }
            let d = (b.x.floor() as i32 - x).abs() + (b.y.floor() as i32 - y).abs();
            if d < bd {
                bd = d;
                best = Some((b.x.floor() as i32, b.y.floor() as i32, b.id));
            }
        });
        best
    }

    // ============ 步法 ============

    /// 贪心选向（进展 + 水罚 + 险罚 + 动量）。
    pub fn step_toward(&self, ai: usize, tx: i32, ty: i32) -> u8 {
        let a = &self.agents[ai];
        let x = a.x.floor() as i32;
        let y = a.y.floor() as i32;
        let dist = (tx - x).abs() + (ty - y).abs();
        let w = self.world.w as i32;
        let h = self.world.h as i32;
        let own_tag = (a.civ as u16).wrapping_add(1);
        let fear = a.fear;
        let (vx, vy) = (a.vx, a.vy);
        let at_war = self.civs[a.civ as usize].at_war();
        let mut best_a: u8 = 3;
        let mut best_s = f32::MIN;
        for (d, (dx, dy)) in crate::behavior::DIR8.iter().enumerate() {
            let nx = x + *dx as i32;
            let ny = y + *dy as i32;
            if nx < 0 || ny < 0 || nx >= w || ny >= h {
                continue;
            }
            let ni = (ny * w + nx) as usize;
            if !self.world.land[ni] {
                continue; // 深水不入
            }
            let nd = (tx - nx).abs() + (ty - ny).abs();
            let mut sc = (dist - nd) as f32;
            // 浅水/河涉行微罚
            if self.world.biome[ni] == 1 || self.world.biome[ni] == 2 {
                sc -= 3.0;
            }
            // 险地（狼踪/敌境）
            sc -= self.danger[ni] * 10.0;
            if at_war {
                let t = self.territory[ni];
                if t != 0 && t != own_tag && self.civs[(t - 1) as usize].alive {
                    sc -= 12.0 * (0.7 + fear * 0.8);
                }
            }
            // 动量（防两格间来回踱步）
            sc -= (( *dx as f32) - vx).abs() * 1.5 + ((*dy as f32) - vy).abs() * 1.5;
            if sc > best_s {
                best_s = sc;
                best_a = d as u8;
            }
        }
        best_a
    }

    /// 背向某格步（逃遁用）。
    pub fn step_away(&self, ai: usize, fx: i32, fy: i32) -> u8 {
        let a = &self.agents[ai];
        let x = a.x.floor() as i32;
        let y = a.y.floor() as i32;
        let dx = x - fx;
        let dy = y - fy;
        // 反向延伸点
        let tx = x + dx.signum() * 3;
        let ty = y + dy.signum() * 3;
        self.step_toward(ai, tx, ty)
    }

    /// 随机向（探索步）。
    pub fn random_dir(&mut self) -> u8 {
        self.rng.int(8) as u8
    }

    // ============ 意图辅具 ============

    fn set_intent(&mut self, ai: usize, purpose: Purpose, target: (i32, i32), reach: i32, arrive: u8, until: u32, stays: u32) {
        self.agents[ai].mind.intent = Some(crate::behavior::mind::Intent {
            purpose,
            target,
            reach,
            arrive,
            until,
            stays,
        });
    }

    fn clear_intent(&mut self, ai: usize) {
        self.agents[ai].mind.intent = None;
    }

    /// 意图是否被更高优先级否决。
    fn intent_outranked(&self, ai: usize, danger_close: bool) -> bool {
        let a = &self.agents[ai];
        let t = self.tick % crate::behavior::DAY;
        let night = t >= crate::behavior::NIGHT_AT || t < crate::behavior::DAWN_AT;
        let free = t >= crate::behavior::WORK_FROM && t < crate::behavior::WORK_TO;
        let it = a.mind.intent.as_ref().unwrap();
        a.hydration < 0.38
            || a.energy < 0.42
            || danger_close
            || (free && it.purpose.is_leisure())
            || (night && !it.purpose.fits_night())
            || a.fear > 0.65
            || a.health < 0.5
    }

    // ============ THE CASCADE ============

    /// 民的决策：返回 (动作, 心声)。
    /// `wolf_dist` = 最近狼距（-1 无）。
    pub fn choose(&mut self, ai: usize, wolf_dist: i32) -> (u8, String) {
        let (x, y) = {
            let a = &self.agents[ai];
            (a.x.floor() as i32, a.y.floor() as i32)
        };
        let ci = self.cell_of(self.agents[ai].x, self.agents[ai].y);
        let t = self.tick % crate::behavior::DAY;
        let night = t >= crate::behavior::NIGHT_AT || t < crate::behavior::DAWN_AT;
        let free_hours = t >= crate::behavior::WORK_FROM && t < crate::behavior::WORK_TO;

        // —— 1. 临水且未满饮 → 就饮
        if self.world.biome[ci] == 1 && self.agents[ai].hydration < 0.95 {
            return (9, "涉水而饮".into());
        }

        // —— 2. 意图推行
        let danger_close = wolf_dist >= 0 && wolf_dist < 3 + (self.agents[ai].fear * 2.0) as i32;
        if let Some(it) = self.agents[ai].mind.intent.clone() {
            if self.intent_outranked(ai, danger_close) {
                self.clear_intent(ai);
            } else if self.tick > it.until {
                self.clear_intent(ai);
            } else {
                let dist = (it.target.0 - x).abs() + (it.target.1 - y).abs();
                if dist <= it.reach {
                    // 到达
                    // 夜归而居留者：不入眠不止（守家待旦）
                    if it.purpose == Purpose::Home && night && it.stays > 0 {
                        if self.agents[ai].sleep_debt > 0.08 && self.rng.f01() < 0.65 {
                            return (17, "归而入寐".into());
                        }
                        if self.rng.f01() < 0.3 {
                            return (17, "安卧家中".into());
                        }
                        return (17, "守家待旦".into());
                    }
                    self.clear_intent(ai);
                    let arrive = if it.arrive < N_ACT as u8 { it.arrive } else { 17 };
                    let mut thought = String::new();
                    for (aa, nm) in ARRIVE_THOUGHT {
                        if aa == arrive {
                            thought = nm.into();
                        }
                    }
                    if thought.is_empty() {
                        thought = format!("至而{}", crate::behavior::ACT_NAMES[arrive as usize]);
                    }
                    return (arrive, thought);
                } else {
                    let step = self.step_toward(ai, it.target.0, it.target.1);
                    let thought = match it.purpose {
                        Purpose::Water => "往水泽去".to_string(),
                        Purpose::Food => "往沃野就食".to_string(),
                        Purpose::Shelter => "觅庇所去".to_string(),
                        Purpose::Home => "踏上归途".to_string(),
                        Purpose::Wood => "往林中求薪".to_string(),
                        Purpose::Stone => "往石场求石".to_string(),
                        Purpose::Work => "赴工位".to_string(),
                        Purpose::Duty => "赴所当值".to_string(),
                        Purpose::Company => "循伴而去".to_string(),
                        Purpose::Roam => "信步漫游".to_string(),
                        Purpose::Play => "奔逐嬉戏".to_string(),
                    };
                    return (step, thought);
                }
            }
        }

        // —— 2.5 身陷异邦而思归（边防管控闭环：无节之民不滞他国） ——
        // 身处他国领土、非可出国之职、无进行中意图 → 每 6 决策发起一次思归，
        // 归向本国最近领土（环外扩搜索）。修复：领土易主后被困之民长期滞留异邦。
        {
            let own_tag = self.agents[ai].civ.wrapping_add(1);
            let role_idx = (self.agents[ai].role as usize).min(5);
            if (self.tick + ai as u32) % 6 == 0
                && self.agents[ai].mind.intent.is_none()
                && self.territory[ci] != 0
                && self.territory[ci] != own_tag
                && !crate::ROLE_ABROAD[role_idx]
            {
                if let Some((hx, hy)) =
                    self.nearest_own_territory(x, y, self.agents[ai].civ)
                {
                    self.set_intent(
                        ai,
                        Purpose::Home,
                        (hx, hy),
                        1,
                        17,
                        self.tick + 300,
                        0,
                    );
                    return (self.step_toward(ai, hx, hy), "身在异邦，思归故土".into());
                }
            }
        }

        // —— 3. 困于深水 → 泅向最近岸（≤14）
        if self.world.biome[ci] == 1 {
            if let Some(land) = self.nearest_land(x, y, 14) {
                let s = self.step_toward(ai, land.0, land.1);
                return (s, "泅水上岸".into());
            }
        }

        // —— 4. 立于沃野且饥 → 就食
        if self.food[ci] > 0.5 && self.agents[ai].energy < 0.95 {
            return (8, "就野果而食".into());
        }

        // —— 6. 染疫而亲健在侧 → 自避
        if self.agents[ai].infection > 0.30 && self.healthy_kin_within(ai, 4) {
            let (kx, ky) = self.kin_centroid(ai);
            let s = self.step_away(ai, kx, ky);
            return (s, "染疫自避，不欲染亲".into());
        }

        // —— 7. 体安而（伤/眠债）且无庇 → 觅庇
        let needs_ok = self.agents[ai].energy > 0.55
            && self.agents[ai].hydration > 0.50
            && self.agents[ai].health > 0.55;
        if needs_ok
            && (self.agents[ai].health < 0.80 || self.agents[ai].sleep_debt > 0.12)
            && self.agents[ai].home_tile < 0
        {
            if let Some(s) = self.settlement_center_within(x, y, 16) {
                self.set_intent(ai, Purpose::Shelter, s, 2, 17, self.tick + 80, 1);
                let st = self.step_toward(ai, s.0, s.1);
                return (st, "觅庇所将息".into());
            }
        }

        // —— 8. 渴径（hydration < 0.38）
        if self.agents[ai].hydration < 0.38 {
            let scan_r = if self.agents[ai].hydration < 0.20 {
                24
            } else if night {
                6
            } else {
                14
            };
            if let Some(w) = self.water_beside(x, y) {
                let _ = w;
                return (9, "临水而饮".into());
            }
            if let Some((wx, wy)) = self.nearest_water(x, y, scan_r) {
                self.set_intent(ai, Purpose::Water, (wx, wy), 1, 9, self.tick + (scan_r * 3 + 40) as u32, 0);
                let s = self.step_toward(ai, wx, wy);
                return (s, "往水泽去".into());
            }
            if let Some((c, _)) = self.agents[ai]
                .memories
                .best_remembered(1, x, y, self.world.w as i32, self.world.h as i32)
            {
                let (wx, wy) = ((c as i32) % self.world.w as i32, (c as i32) / self.world.w as i32);
                self.set_intent(ai, Purpose::Water, (wx, wy), 2, 9, self.tick + 240, 0);
                let s = self.step_toward(ai, wx, wy);
                return (s, "循记忆往水".into());
            }
            if let Some((kx, ky)) = self.kin_on_water(ai, 14) {
                let s = self.step_toward(ai, kx, ky);
                return (s, "从亲就水".into());
            }
        }

        // —— 9. 饥径（energy < 0.42）
        if self.agents[ai].energy < 0.42 {
            let scan_r = if self.agents[ai].energy < 0.20 {
                16
            } else if night {
                6
            } else {
                9
            };
            if let Some((fx, fy)) = self.nearest_food(x, y, scan_r) {
                self.set_intent(ai, Purpose::Food, (fx, fy), 0, 8, self.tick + (scan_r * 3 + 40) as u32, 0);
                let s = self.step_toward(ai, fx, fy);
                return (s, "往沃野就食".into());
            }
            if let Some((c, _)) = self.agents[ai]
                .memories
                .best_remembered(0, x, y, self.world.w as i32, self.world.h as i32)
            {
                let (fx, fy) = ((c as i32) % self.world.w as i32, (c as i32) / self.world.w as i32);
                self.set_intent(ai, Purpose::Food, (fx, fy), 0, 8, self.tick + 160, 0);
                let s = self.step_toward(ai, fx, fy);
                return (s, "循记忆觅食".into());
            }
            if self.on_grass(ci) {
                return (32, "掘草根以食".into());
            }
            if let Some((gx, gy)) = self.scan_radius(x, y, scan_r, |s, i| {
                matches!(s.world.biome[i], 3 | 6 | 8) && s.world.land[i]
            }) {
                self.set_intent(ai, Purpose::Food, (gx, gy), 0, 32, self.tick + 120, 0);
                let s = self.step_toward(ai, gx, gy);
                return (s, "往草地掘根".into());
            }
        }

        let needs_easy = self.agents[ai].energy > 0.55
            && self.agents[ai].hydration > 0.50
            && self.agents[ai].health > 0.55;

        // —— 10. 工作计划（昼、体安）
        if needs_easy && free_hours {
            if let Some(p) = self.agents[ai].work_plan.clone() {
                if self.tick < p.until {
                    let d = ((p.spot as i32) % self.world.w as i32 - x).abs()
                        + ((p.spot as i32) / self.world.w as i32 - y).abs();
                    if d <= 1 {
                        return (p.action, format!("于工位{}", crate::behavior::ACT_NAMES[p.action as usize]));
                    } else {
                        let (sx, sy) = (
                            (p.spot as i32) % self.world.w as i32,
                            (p.spot as i32) / self.world.w as i32,
                        );
                        let s = self.step_toward(ai, sx, sy);
                        return (s, "赴工位".into());
                    }
                } else {
                    self.agents[ai].work_plan = None;
                }
            }
        }

        // —— 11. 趁暮归家
        let home_xy = self.home_xy(ai);
        if let Some((hx, hy)) = home_xy {
            let dist_home = (hx - x).abs() + (hy - y).abs();
            let dusk_in = crate::behavior::NIGHT_AT as i32 - t as i32;
            if 6 < dist_home && dist_home < 160 && dusk_in <= dist_home + 20 && dusk_in > 0 {
                self.set_intent(ai, Purpose::Home, (hx, hy), 2, 17, self.tick + dusk_in as u32 + 60, 1);
                let s = self.step_toward(ai, hx, hy);
                return (s, "趁暮色归家".into());
            }
        }

        // —— 12. 负薪归投
        if self.agents[ai].inv_wood > 0 {
            if let Some((hx, hy)) = home_xy {
                let dist_home = (hx - x).abs() + (hy - y).abs();
                if dist_home <= 6 {
                    return (37, "负薪筑居".into());
                }
                if dist_home < 60 {
                    self.set_intent(ai, Purpose::Home, (hx, hy), 6, 37, self.tick + 120, 0);
                    let s = self.step_toward(ai, hx, hy);
                    return (s, "负薪归家".into());
                }
            }
        }

        // —— 12.5 邑满携薪远拓（文明扩张之根）
        if self.agents[ai].inv_wood >= 2 && !night {
            let crowded = if self.agents[ai].home >= 0 {
                self.settles[self.agents[ai].home as usize].pop > 14
            } else {
                true
            };
            if crowded {
                if let Some((tx, ty)) = self.colonize_spot(x, y) {
                    self.set_intent(ai, Purpose::Roam, (tx, ty), 1, 37, self.tick + 200, 0);
                    let s = self.step_toward(ai, tx, ty);
                    return (s, "邑满，携薪远拓".into());
                }
            }
        }

        // —— 13. 闲而好奇 → 拾薪
        if self.agents[ai].inv_wood < 3
            && self.rng.f01() < 0.25 + 0.20 * self.agents[ai].traits.curiosity
            && !night
        {
            if self.on_forest(ci) || self.on_grass(ci) {
                return (14, "俯拾薪草".into());
            }
            if let Some((fx, fy)) = self.scan_radius(x, y, 12, |s, i| {
                matches!(s.world.biome[i], 4 | 5 | 3) && s.world.land[i]
            }) {
                self.set_intent(ai, Purpose::Wood, (fx, fy), 1, 14, self.tick + 100, 0);
                let s = self.step_toward(ai, fx, fy);
                return (s, "往拾薪处".into());
            }
        }

        // —— 14/15. 补充饮食
        if self.agents[ai].energy < 0.78 {
            if let Some((fx, fy)) = self.nearest_food(x, y, (6.0 + 8.0 * (1.0 - self.agents[ai].energy)) as i32) {
                if (fx - x).abs() + (fy - y).abs() <= 2 {
                    return (8, "就而食之".into());
                }
                self.set_intent(ai, Purpose::Food, (fx, fy), 0, 8, self.tick + 60, 0);
                let s = self.step_toward(ai, fx, fy);
                return (s, "未饱而谋食".into());
            }
        }
        if self.agents[ai].hydration < 0.82 {
            if self.water_beside(x, y).is_some() {
                return (9, "就水而饮".into());
            }
            if let Some((wx, wy)) = self.nearest_water(x, y, 8) {
                if (wx - x).abs() + (wy - y).abs() <= 3 {
                    self.set_intent(ai, Purpose::Water, (wx, wy), 1, 9, self.tick + 40, 0);
                    let s = self.step_toward(ai, wx, wy);
                    return (s, "近水将饮".into());
                }
            }
        }

        // —— 16. 未渴先谋水 / 未饥先谋食（远见）
        if self.agents[ai].inv_water == 0
            && self.agents[ai].hydration < 0.75
            && self.nearest_water(x, y, 6).is_none()
        {
            if let Some((c, _)) = self.agents[ai]
                .memories
                .best_remembered(1, x, y, self.world.w as i32, self.world.h as i32)
            {
                let (wx, wy) = ((c as i32) % self.world.w as i32, (c as i32) / self.world.w as i32);
                let d = (wx - x).abs() + (wy - y).abs();
                if d <= crate::behavior::KNOWN_SOURCE_REACH {
                    self.set_intent(ai, Purpose::Water, (wx, wy), 2, 9, self.tick + 200, 0);
                    let s = self.step_toward(ai, wx, wy);
                    return (s, "未渴而先谋水".into());
                }
            }
        }
        if self.agents[ai].inv_food < 0.1 && self.agents[ai].energy < 0.70 && needs_easy {
            if let Some((c, _)) = self.agents[ai]
                .memories
                .best_remembered(0, x, y, self.world.w as i32, self.world.h as i32)
            {
                let (fx, fy) = ((c as i32) % self.world.w as i32, (c as i32) / self.world.w as i32);
                let d = (fx - x).abs() + (fy - y).abs();
                if d <= crate::behavior::KNOWN_SOURCE_REACH && d > 6 {
                    self.set_intent(ai, Purpose::Food, (fx, fy), 0, 8, self.tick + 180, 0);
                    let s = self.step_toward(ai, fx, fy);
                    return (s, "未饥而先谋食".into());
                }
            }
        }

        // —— 17. 有刃而乏薪 → 斫木
        let has_blade = self.civs[self.agents[ai].civ as usize].tech_mask & (1 << 2) != 0; // 火炼金属位
        if has_blade
            && self.agents[ai].inv_wood < 3
            && self.agents[ai].dread & (1 << 27) == 0
            && self.rng.f01() < 0.30 + self.agents[ai].skills[1] * 0.5
        {
            if self.on_forest(ci) {
                return (27, "斫木求薪".into());
            }
            if let Some((fx, fy)) = self.scan_radius(x, y, 10, |s, i| {
                matches!(s.world.biome[i], 4 | 5) && s.world.land[i]
            }) {
                self.set_intent(ai, Purpose::Wood, (fx, fy), 1, 27, self.tick + 120, 0);
                let s = self.step_toward(ai, fx, fy);
                return (s, "往林中斫木".into());
            }
        }

        // —— 18. 险地记忆 → 避走
        if let Some((c, v)) = self.agents[ai]
            .memories
            .best_remembered(2, x, y, self.world.w as i32, self.world.h as i32)
        {
            let (dx, dy) = ((c as i32) % self.world.w as i32, (c as i32) / self.world.w as i32);
            let d = (dx - x).abs() + (dy - y).abs();
            if v > 0.4 && d < 3 + (self.agents[ai].fear * 2.0) as i32 {
                let s = self.step_away(ai, dx, dy);
                return (s, "避其险地".into());
            }
        }

        // —— 19. 狼近 → 逃遁（20+惧*30 尺度）
        if wolf_dist >= 0 && wolf_dist < 20 + (self.agents[ai].fear * 30.0) as i32 {
            if let Some((wx, wy)) = self.nearest_wolf_xy(x, y) {
                let s = self.step_away(ai, wx, wy);
                self.agents[ai].fear += 0.07;
                return (s, "疾走避狼".into());
            }
        }

        // —— 20. 夜：归家/入眠/觅处
        if night {
            if let Some((hx, hy)) = home_xy {
                let dist_home = (hx - x).abs() + (hy - y).abs();
                if dist_home <= crate::behavior::NIGHT_HOME_REACH {
                    if dist_home <= 2 {
                        if self.agents[ai].sleep_debt > 0.08 && self.rng.f01() < 0.65 {
                            return (17, "归而入寐".into());
                        }
                        return (17, "安卧家中".into());
                    }
                    self.set_intent(ai, Purpose::Home, (hx, hy), 2, 17, self.tick + (crate::behavior::DAY - t), 1);
                    let s = self.step_toward(ai, hx, hy);
                    return (s, "夜深趋家".into());
                }
            }
            if let Some(s) = self.settlement_center_within(x, y, 16) {
                self.set_intent(ai, Purpose::Shelter, s, 2, 17, self.tick + 60, 1);
                let st = self.step_toward(ai, s.0, s.1);
                return (st, "觅处过夜".into());
            }
            let d = self.random_dir();
            return (d, "夜行觅栖".into());
        }

        // —— 21. 悲恸
        if self.agents[ai].grief_ticks > 40 && self.rng.f01() < 0.45 {
            return (17, "哀恸亲殁".into());
        }

        // —— 22. 病卧
        if (self.agents[ai].health < 0.65 || self.agents[ai].sleep_debt > 0.30)
            && self.agents[ai].home_tile >= 0
            && self.rng.f01() < 0.52
        {
            return (17, "卧病将息".into());
        }

        // —— 24. 童子嬉戏
        if self.agents[ai].is_child() && needs_easy && !night && self.rng.f01() < 0.04 * self.agents[ai].traits.curiosity + 0.01 {
            let d = self.random_dir();
            return (d, "孩童奔逐".into());
        }

        // —— 25. 篝火之会（夕聚）
        if t >= crate::behavior::EVENING_FROM && t < crate::behavior::EVENING_TO {
            if let Some((hx, hy)) = home_xy {
                let dh = (hx - x).abs() + (hy - y).abs();
                if dh <= 3 && self.kin_within(ai, 5) {
                    let roll = self.rng.f01();
                    if roll < 0.12 * self.agents[ai].traits.social {
                        return (20, "篝火而舞".into());
                    } else if roll < 0.20 * self.agents[ai].traits.social {
                        return (21, "弦歌相和".into());
                    } else if roll < 0.5 {
                        return (17, "与亲同憩".into());
                    }
                } else if dh > 3 && dh < 40 {
                    self.set_intent(ai, Purpose::Company, (hx, hy), 3, 17, self.tick + 60, 1);
                    let s = self.step_toward(ai, hx, hy);
                    return (s, "赴篝火之会".into());
                }
            }
        }

        // —— 26. 引饥亲就食
        if self.agents[ai].energy > 0.82 && self.hungry_kin_within(ai, 14) {
            if let Some((fx, fy)) = self.nearest_food(x, y, 14) {
                self.set_intent(ai, Purpose::Food, (fx, fy), 0, 8, self.tick + 80, 0);
                let s = self.step_toward(ai, fx, fy);
                return (s, "引亲就食".into());
            }
        }

        // —— 27. 随长者行
        if self.agents[ai].age < 175.0 {
            if let Some((kx, ky, _)) = self.nearest_kin(ai, 30) {
                let d = (kx - x).abs() + (ky - y).abs();
                if d > 4 && d < 30 && self.rng.f01() < 0.5 {
                    let s = self.step_toward(ai, kx, ky);
                    return (s, "随长者行".into());
                }
            }
        }

        // —— 28. 归宗就亲
        if self.agents[ai].age > 300.0 && self.rng.f01() < 0.025 {
            if let Some((kx, ky, _)) = self.nearest_kin(ai, i32::MAX) {
                let d = (kx - x).abs() + (ky - y).abs();
                if d > 45 {
                    let s = self.step_toward(ai, kx, ky);
                    return (s, "归宗就亲".into());
                }
            }
        }

        // —— 29. 伴侣同行
        if self.agents[ai].partner != 0 && self.rng.f01() < 0.30 {
            if let Some(p) = self.agent_pos_of(self.agents[ai].partner) {
                let d = (p.0 - x).abs() + (p.1 - y).abs();
                if d > 6 && d < 40 {
                    let s = self.step_toward(ai, p.0, p.1);
                    return (s, "与偶同行".into());
                }
            }
        }

        // —— 30. 孤独访友
        if self.agents[ai].loneliness > 0.40 && self.rng.f01() < 0.20 {
            if let Some((fx, fy)) = self.nearest_friend_xy(ai) {
                let d = (fx - x).abs() + (fy - y).abs();
                if d > 4 && d < 60 {
                    let s = self.step_toward(ai, fx, fy);
                    return (s, "往访故友".into());
                }
            }
        }
        if self.agents[ai].loneliness > 0.60 && self.rng.f01() < 0.35 {
            if let Some((kx, ky, _)) = self.nearest_kin(ai, i32::MAX) {
                let d = (kx - x).abs() + (ky - y).abs();
                if d > 8 {
                    let s = self.step_toward(ai, kx, ky);
                    return (s, "寻亲解闷".into());
                }
            }
        }

        // —— 31. 孕而筑巢
        if self.agents[ai].pregnant > 0 && self.agents[ai].home_tile < 0 {
            if let Some(s) = self.settlement_center_within(x, y, 20) {
                self.set_intent(ai, Purpose::Shelter, s, 2, 17, self.tick + 100, 1);
                let st = self.step_toward(ai, s.0, s.1);
                return (st, "筑巢待产".into());
            }
        }

        // —— 32. 远而思归
        if let Some((hx, hy)) = home_xy {
            let dist_home = (hx - x).abs() + (hy - y).abs();
            let p = if dist_home > 200 {
                0.0015
            } else if dist_home > 100 {
                0.0006
            } else if dist_home > 50 {
                0.0002
            } else {
                0.0
            };
            if p > 0.0 && self.rng.f01() < p {
                let s = self.step_toward(ai, hx, hy);
                return (s, "远行思归".into());
            }
        }

        // —— 33. 风味抉择（十余种闲趣）
        if let Some((a, th)) = self.flavor_rolls(ai, ci, x, y, night) {
            return (a, th);
        }

        // —— 34. 学习策略（感知键 Q）
        self.q_policy(ai, night)
    }

    // ============ 风味抉择 ============

    fn flavor_rolls(&mut self, ai: usize, ci: usize, x: i32, y: i32, night: bool) -> Option<(u8, String)> {
        let r = self.rng.f01();
        let a = &self.agents[ai];
        let on_sand = matches!(self.world.biome[ci], 7 | 8 | 2);
        let beside_water = self.water_beside(x, y).is_some();
        let inv_food = a.inv_food;
        let wood = a.inv_wood;
        let kin_adj = self.kin_within(ai, 3);
        let _ = (inv_food, wood);
        if !night {
            if r < 0.002 && on_sand {
                return Some((18, "凿井求泉".into()));
            }
            if r < 0.02 && self.on_grass(ci) {
                return Some((19, "采薇于野".into()));
            }
            if r < 0.03 && self.on_grass(ci) {
                return Some((14, "俯拾薪草".into()));
            }
            if r < 0.04 && beside_water {
                return Some((28, "临水渔猎".into()));
            }
            if r < 0.05 && beside_water {
                return Some((28, "垂纶待鱼".into()));
            }
            if r < 0.062 && self.on_forest(ci) {
                return Some((14, "拾林间枯枝".into()));
            }
            if r < 0.072 {
                return Some((22, "静坐片刻".into()));
            }
            if r < 0.080 && self.rock_beside(x, y) {
                return Some((29, "掊石于岩".into()));
            }
            if r < 0.088 {
                return Some((24, "登眺四望".into()));
            }
            if r < 0.094 && self.world.height[ci] > 0.55 {
                return Some((25, "立石为界".into()));
            }
            if r < 0.124 && self.agents[ai].inv_food > 0.4 && self.hungry_kin_within(ai, 6) {
                return Some((23, "分食于亲".into()));
            }
            if r < 0.134 && self.agents[ai].inv_wood > 0 && self.agents[ai].home >= 0 {
                return Some((23, "输粮入仓".into()));
            }
            if r < 0.144 && kin_adj && self.agents[ai].skills.iter().sum::<f32>() > 1.2 {
                return Some((13, "传艺于亲".into()));
            }
            if r < 0.156 && self.agents[ai].home >= 0 && self.rng.f01() < 0.3 {
                return Some((34, "敬礼祀事".into()));
            }
            if r < 0.166 && self.agents[ai].traits.curiosity > 0.55 {
                return Some((36, "探赜索隐".into()));
            }
            if r < 0.174 {
                return Some((16, "整衣正冠".into()));
            }
            if r < 0.178 && self.on_forest(ci) {
                return Some((30, "植一株新木".into()));
            }
            if r < 0.180 && a.energy > 0.7 && a.age > 500.0 {
                return Some((22, "忆往昔岁月".into()));
            }
        }
        None
    }

    // ============ Q 策略 ============

    fn q_policy(&mut self, ai: usize, night: bool) -> (u8, String) {
        let a = &self.agents[ai];
        let (e, h) = (a.energy, a.hydration);
        let (hp, sd) = (a.health, a.sleep_debt);
        let key = self.perception_key(ai, self.wolf_within(a.x.floor() as i32, a.y.floor() as i32, 6));
        let age = a.age;
        let curiosity = a.traits.curiosity;
        let x = a.x.floor() as i32;
        let y = a.y.floor() as i32;
        let ci = self.cell_of(a.x, a.y);
        let civ_tech = self.civs[a.civ as usize].tech_mask;
        let home_ok = a.home >= 0;
        let (mut crit_food, mut crit_water, mut crit_rec) = (false, false, false);
        if e < 0.34 {
            crit_food = true;
        }
        if h < 0.34 {
            crit_water = true;
        }
        if hp < 0.48 || sd > 0.48 {
            crit_rec = true;
        }

        // 可行动作池
        let mut pool: Vec<u8> = vec![0, 1, 2, 3, 4, 5, 6, 7];
        if self.food[ci] > 0.5 {
            pool.push(8);
        }
        if self.water_beside(x, y).is_some() {
            pool.push(9);
        }
        if self.on_grass(ci) || self.on_forest(ci) {
            pool.push(14);
        }
        if on_grassy_or_forest(self, ci) {
            pool.push(19);
        }
        if self.on_grass(ci) {
            pool.push(32);
        }
        if self.rock_beside(x, y) {
            pool.push(26);
            pool.push(29);
        }
        if self.water_beside(x, y).is_some() {
            pool.push(28);
        }
        if civ_tech & (1 << 2) != 0 && self.on_forest(ci) {
            pool.push(27);
        }
        if home_ok {
            pool.push(33);
            pool.push(34);
            pool.push(23);
            pool.push(37);
            pool.push(35);
        }
        pool.push(22);
        pool.push(24);
        pool.push(17);

        // 危急时过滤为生存相关动作（The Human Box survival_relevant_action）
        if crit_food || crit_water || crit_rec {
            pool.retain(|&act| match act {
                0..=7 => true,        // 步行永远可行
                8 | 9 | 14 | 19 | 32 => true, // 食/水/充饥采集
                23 => crit_food,       // 藏粮
                17 => crit_rec,        // 憩息
                27 | 28 | 26 | 29 => crit_food || crit_water,
                _ => false,
            });
            if pool.is_empty() {
                let d = self.rng.int(8) as u8;
                return (d, "觅食水而行".into());
            }
        }

        // ε：随龄衰减
        let epsilon = (0.30 - age * 0.00005).max(0.08);
        let eff_eps = (epsilon * (0.5 + curiosity) * (1.0 / (1.0 + age / 2000.0)))
            .clamp(0.02, 0.80);

        // 感知行（不存在则建）
        let key_owned = key;
        {
            let mind = &mut self.agents[ai].mind;
            let row = mind.q.row_mut(key_owned);
            row.tried += 1;
        }

        if self.rng.f01() < eff_eps {
            // 探索：偏好未试动作与当前朝向，绝不行所畏
            let (vx, vy) = (self.agents[ai].vx, self.agents[ai].vy);
            let prefer_heading = self.rng.f01() < 0.75;
            let untried = self.rng.f01() < 0.25 + curiosity * 0.65;
            let mut cands: Vec<u8> = pool
                .iter()
                .copied()
                .filter(|&act| self.agents[ai].dread & (1u64 << act) == 0)
                .collect();
            if cands.is_empty() {
                cands = vec![0, 1, 2, 3, 4, 5, 6, 7];
            }
            if untried {
                let row = self.agents[ai].mind.q.row(key_owned).cloned();
                if let Some(row) = row {
                    let fresh: Vec<u8> = cands
                        .iter()
                        .copied()
                        .filter(|&a| {
                            row.q
                                .iter()
                                .enumerate()
                                .find(|(i, _)| *i == a as usize)
                                .map(|(_, v)| *v == 0.0)
                                .unwrap_or(true)
                        })
                        .collect();
                    if !fresh.is_empty() {
                        cands = fresh;
                    }
                }
            }
            let pick = if prefer_heading && cands.contains(&(heading_dir(vx, vy))) {
                heading_dir(vx, vy)
            } else {
                cands[self.rng.int(cands.len())]
            };
            let th = explore_thought(pick);
            return (pick, th);
        }

        // 贪心 argmax（+ 手艺引力 + 新颖种子）
        let has_blade = civ_tech & (1 << 2) != 0;
        let row = self.agents[ai].mind.q.row(key_owned).cloned();
        let mut best_a = 3u8;
        let mut best_v = f32::MIN;
        if let Some(row) = row {
            for &act in pool.iter() {
                if self.agents[ai].dread & (1u64 << act) != 0 {
                    continue;
                }
                let mut v = row.q[act as usize];
                if v == 0.0 {
                    v = 0.006 + curiosity * 0.012; // 新颖种子
                }
                if let Some(sk) = skill_of_act(act) {
                    v += self.agents[ai].skills[sk] * 0.5; // 手艺引力
                }
                if act == 27 && !has_blade {
                    continue;
                }
                if v > best_v {
                    best_v = v;
                    best_a = act;
                }
            }
        }
        if best_v == f32::MIN || best_v <= 0.0 && self.rng.f01() < 0.4 {
            // 无可取者 → 随机向（保底活气）
            let d = self.rng.int(8) as u8;
            return (d, "信步而行".into());
        }
        (
            best_a,
            format!("行所习：{}", crate::behavior::ACT_NAMES[best_a as usize]),
        )
    }

    // ============ 其余辅具 ============

    /// 拓殖点：良田 + 距任一聚落 12..40 格 + 距己 8..40 格。
    pub fn colonize_spot(&mut self, x: i32, y: i32) -> Option<(i32, i32)> {
        let (w, h) = (self.world.w as i32, self.world.h as i32);
        let mut best: Option<(i32, i32)> = None;
        let mut bs = f32::MIN;
        for _ in 0..32 {
            let tx = x + self.rng.range(-60.0, 60.0) as i32;
            let ty = y + self.rng.range(-60.0, 60.0) as i32;
            if tx < 2 || ty < 2 || tx >= w - 2 || ty >= h - 2 {
                continue;
            }
            let i = (ty * w + tx) as usize;
            if !self.world.land[i] || self.world.res[i][4] + self.world.res[i][2] <= 0.75 {
                continue;
            }
            let d_me = (tx - x).abs() + (ty - y).abs();
            if d_me < 8 || d_me > 60 {
                continue;
            }
            let near = self.nearest_settle_dist(tx, ty);
            if near < 10.0 {
                continue;
            }
            let mut sc = self.world.res[i][4] * 1.5 + self.world.res[i][2] - near * 0.02;
            if self.world.biome[i] == 12 || self.world.biome[i] == 11 {
                sc -= 1.0;
            }
            if sc > bs {
                bs = sc;
                best = Some((tx, ty));
            }
        }
        best
    }

    fn nearest_settle_dist(&self, x: i32, y: i32) -> f32 {
        let mut bd = f32::MAX;
        for s in self.settles.iter() {
            if !s.alive {
                continue;
            }
            let d = ((s.x as i32 - x).abs() + (s.y as i32 - y).abs()) as f32;
            if d < bd {
                bd = d;
            }
        }
        if bd == f32::MAX { 999.0 } else { bd }
    }

    pub fn nearest_land(&self, x: i32, y: i32, r: i32) -> Option<(i32, i32)> {
        self.scan_radius(x, y, r, |s, i| s.world.land[i] && s.world.biome[i] >= 2)
    }

    pub fn home_xy(&self, ai: usize) -> Option<(i32, i32)> {
        let a = &self.agents[ai];
        if a.home_tile >= 0 {
            let c = a.home_tile as usize;
            return Some(((c as i32) % self.world.w as i32, (c as i32) / self.world.w as i32));
        }
        if a.home >= 0 {
            let s = &self.settles[a.home as usize];
            return Some((s.x as i32, s.y as i32));
        }
        None
    }

    pub fn agent_pos_of(&self, id: u32) -> Option<(i32, i32)> {
        let i = self.agent_idx_of(id)?;
        let a = &self.agents[i];
        Some((a.x.floor() as i32, a.y.floor() as i32))
    }

    fn healthy_kin_within(&self, ai: usize, r: i32) -> bool {
        let (id, x, y) = {
            let a = &self.agents[ai];
            (a.id, a.x.floor() as i32, a.y.floor() as i32)
        };
        let mut found = false;
        self.for_each_agent_near(x, y, r, |s, bi| {
            let b = &s.agents[bi];
            if found || b.id == id || b.infection > 0.2 {
                return;
            }
            if s.is_kin_pair(&s.agents[ai], b) {
                found = true;
            }
        });
        found
    }

    fn kin_centroid(&self, ai: usize) -> (i32, i32) {
        let (id, ax, ay) = {
            let a = &self.agents[ai];
            (a.id, a.x.floor() as i32, a.y.floor() as i32)
        };
        let mut sx = 0i64;
        let mut sy = 0i64;
        let mut n = 0i64;
        self.for_each_agent_near(ax, ay, 4, |s, bi| {
            let b = &s.agents[bi];
            if b.id == id || !s.is_kin_pair(&s.agents[ai], b) {
                return;
            }
            sx += b.x.floor() as i64;
            sy += b.y.floor() as i64;
            n += 1;
        });
        if n == 0 {
            (ax, ay)
        } else {
            ((sx / n) as i32, (sy / n) as i32)
        }
    }

    fn kin_on_water(&self, ai: usize, r: i32) -> Option<(i32, i32)> {
        let a = &self.agents[ai];
        let (x, y) = (a.x.floor() as i32, a.y.floor() as i32);
        let (am, af, pm, ch, a_id) = (a.mother, a.father, a.partner, a.children.clone(), a.id);
        let mut hit: Option<(i32, i32)> = None;
        self.for_each_agent_near(x, y, r, |s, bi| {
            if hit.is_some() {
                return;
            }
            let b = &s.agents[bi];
            if !b.alive || b.id == a_id {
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
            let (bx, by) = (b.x.floor() as i32, b.y.floor() as i32);
            if (bx - x).abs() + (by - y).abs() > r {
                return;
            }
            let bi_cell = s.cell_of(b.x, b.y);
            let wb = s.world.biome[bi_cell];
            if wb == 0 || wb == 1 || wb == 6 || (s.world.land[bi_cell] && s.world.river[bi_cell] > 0) {
                hit = Some((bx, by));
            }
        });
        hit
    }

    fn hungry_kin_within(&self, ai: usize, r: i32) -> bool {
        let (id, x, y) = {
            let a = &self.agents[ai];
            (a.id, a.x.floor() as i32, a.y.floor() as i32)
        };
        let mut found = false;
        self.for_each_agent_near(x, y, r, |s, bi| {
            let b = &s.agents[bi];
            if found || b.id == id || b.energy > 0.30 {
                return;
            }
            if s.is_kin_pair(&s.agents[ai], b) {
                found = true;
            }
        });
        found
    }

    fn nearest_friend_xy(&self, ai: usize) -> Option<(i32, i32)> {
        let a = &self.agents[ai];
        let (x, y) = (a.x.floor() as i32, a.y.floor() as i32);
        let mut best: Option<(i32, i32)> = None;
        let mut bd = i32::MAX;
        for &(fid, _) in &a.friends {
            if let Some(bi) = self.agent_idx_of(fid) {
                let b = &self.agents[bi];
                let d = (b.x.floor() as i32 - x).abs() + (b.y.floor() as i32 - y).abs();
                if d < bd {
                    bd = d;
                    best = Some((b.x.floor() as i32, b.y.floor() as i32));
                }
            }
        }
        best
    }

    fn settlement_center_within(&self, x: i32, y: i32, r: i32) -> Option<(i32, i32)> {
        let mut best: Option<(i32, i32)> = None;
        let mut bd = i32::MAX;
        for s in self.settles.iter() {
            if !s.alive || s.pop == 0 {
                continue;
            }
            let d = (s.x as i32 - x).abs() + (s.y as i32 - y).abs();
            if d < bd && d <= r {
                bd = d;
                best = Some((s.x as i32, s.y as i32));
            }
        }
        best
    }
}

fn on_grassy_or_forest(sim: &Sim, ci: usize) -> bool {
    sim.on_grass(ci) || sim.on_forest(ci)
}

fn heading_dir(vx: f32, vy: f32) -> u8 {
    // 朝向 → 8 向动作
    let dirs = crate::behavior::DIR8;
    let (x, y) = (vx, vy);
    let mut best = 3u8;
    let mut best_dot = f32::MIN;
    for (i, (dx, dy)) in dirs.iter().enumerate() {
        let d = x * dx + y * dy;
        if d > best_dot {
            best_dot = d;
            best = i as u8;
        }
    }
    best
}

fn explore_thought(act: u8) -> String {
    match act {
        8 => "试就野而食".into(),
        9 => "试临水而饮".into(),
        14 => "试拾薪草".into(),
        19 => "试采薇".into(),
        22 => "出神片刻".into(),
        24 => "四下张望".into(),
        27 => "试斫木".into(),
        28 => "试渔于水".into(),
        29 => "试掊石".into(),
        32 => "试掘草根".into(),
        _ => "东走西顾".into(),
    }
}
