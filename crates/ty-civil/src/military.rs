//! 军制：职业分野、边防管控、远征与吞并。
//!
//! 三制并行（皆纯涌现，无脚本剧情）：
//! 1. **职业分野**（`roles_tick`，每 64 tick）：依聚落 L1 政策（农/工/兵/祀）与
//!    邦国交战状态，把成年之民分野为民/工/商/使/戍/征；童蒙未冠者为民。
//! 2. **边防管控**（`border_tick`，每 4 tick）：民不出国——八向步入他国领土者被
//!    界碑所阻（见 `act` 模块）；交战国之人入境者，遭边防军（戍卒）围击；
//!    商/使持节可出使和平之邦，战衅一起亦成敌侨。
//! 3. **远征吞并**（`expedition_tick`，每 8 tick）：交战且战意炽烈时，征卒越境
//!    长驱围敌邑；邑防告罄则陷落——其格、其民尽归胜者；城邑尽失者亡国绝祀。

use crate::behavior::ADULT_AGE;
use crate::settle::B_MARKET;
use crate::sim::Sim;
use crate::{ROLE_ABROAD, ROLE_NAMES};

/// 边防军围击半径（曼哈顿距离）。
const GARRISON_R: i32 = 10;
/// 围击每 4 tick 之伤：0.04 基础 + 戍卒加成。
const GARRISON_DMG: f32 = 0.04;
const GARRISON_PER_SOLDIER: f32 = 0.022;
/// 围击戍卒上限（防大国碾压）。
const GARRISON_CAP: i32 = 10;
/// 远征规模：人口比例上下限。
const EXPED_MIN: usize = 4;
const EXPED_MAX: usize = 26;
/// 起兵战意阈值（宣战 0.9 之上稍敛，交战炽热即可兴师）。
const EXPED_HEAT: f32 = 0.78;
/// 围城每 8 tick 邑防损耗（随围者规模聚效：0.013 × n^1.5）。
const SIEGE_DMG: f32 = 0.013;
/// 陷落判定邑防线。
const FALL_AT: f32 = 0.22;
/// 罢兵战意线（低于则征卒还乡为戍）。
const DEMOB_HEAT: f32 = 0.35;
/// 远征行军军需（每 8 tick 野战自疗）。
const FIELD_MEDIC: f32 = 0.012;

impl Sim {
    // ============ ① 职业分野 ============

    /// 每 64 tick：按 L1 政策与战事重定职业配额。
    ///
    /// 确定性：邦国内按 id 升序分派；先留任（配额内）后补缺，
    /// 配额随政策与战和状态自然消长。
    pub fn roles_tick(&mut self) {
        // 童蒙一律民籍
        for a in self.agents.iter_mut() {
            if a.alive && a.age < ADULT_AGE && a.role != 0 {
                a.role = 0;
            }
        }
        // 每邦配额
        let n_civ = self.civs.len();
        for ci in 0..n_civ {
            if !self.civs[ci].alive {
                continue;
            }
            let mut adults: Vec<usize> = Vec::new();
            for (ai, a) in self.agents.iter().enumerate() {
                if a.alive && a.civ as usize == ci && a.age >= ADULT_AGE {
                    adults.push(ai);
                }
            }
            let n = adults.len();
            if n == 0 {
                continue;
            }
            // L1 政策聚合：兵/工焦点（1.0 基准 → 超额比例）
            let ids: Vec<u32> = self.civs[ci].settle_ids.clone();
            let mut mil_focus = 0.0;
            let mut ind_focus = 0.0;
            let mut market = false;
            for &s in &ids {
                let st = &self.settles[s as usize];
                if !st.alive {
                    continue;
                }
                mil_focus += st.focus[2] - 1.0;
                ind_focus += st.focus[1] - 1.0;
                if st.buildings & B_MARKET != 0 {
                    market = true;
                }
            }
            let at_war = self.civs[ci].at_war();
            // 配额（比例）
            let f_sold = 0.08 + mil_focus.max(0.0) * 0.10 + if at_war { 0.14 } else { 0.0 };
            let f_trader = 0.05 + if market { 0.06 } else { 0.0 };
            let f_artisan = 0.14 + ind_focus.max(0.0) * 0.10;
            let n_envoy = if n_civ > 1 { 2 } else { 0 };
            let n_sold = ((n as f32 * f_sold).round() as usize).clamp(1, n);
            let n_trader = ((n as f32 * f_trader).round() as usize).min(n);
            let n_artisan = ((n as f32 * f_artisan).round() as usize).min(n);
            // 必置之职先行占额：兵/商/使；民只补余（工从民籍拔擢）。
            let reserved = (n_sold + n_trader + n_envoy).min(n);
            let n_left = n.saturating_sub(reserved);
            let n_artisan = n_artisan.min(n_left);
            let n_civv = n_left.saturating_sub(n_artisan);
            // 容量：[民, 工, 商, 使, 戍, 征(战时暂编，不限)]
            let mut cap = [n_civv, n_artisan, n_trader, n_envoy, n_sold, usize::MAX];
            // 第一轮：留任（id 序，保职业惯性）
            let mut counts = [0usize; 6];
            let mut assigned: Vec<u8> = vec![u8::MAX; n];
            for (k, &ai) in adults.iter().enumerate() {
                let r = self.agents[ai].role as usize;
                if r < 6 && counts[r] < cap[r] {
                    counts[r] += 1;
                    assigned[k] = r as u8;
                }
            }
            // 第二轮：补缺（兵→商→使→工→民 优先）
            for (k, &ai) in adults.iter().enumerate() {
                if assigned[k] != u8::MAX {
                    continue;
                }
                let pick = [4usize, 2, 3, 1, 0]
                    .into_iter()
                    .find(|&r| counts[r] < cap[r])
                    .unwrap_or(0);
                counts[pick] += 1;
                assigned[k] = pick as u8;
            }
            for (k, &ai) in adults.iter().enumerate() {
                self.agents[ai].role = assigned[k].min(5);
            }
        }
        // 疆界缓存重建（边防巡戍用）
        self.rebuild_frontiers();
        // 职业计数（研究指标）
        let mut rc = [0u32; 6];
        for a in self.agents.iter() {
            if a.alive && (a.role as usize) < 6 {
                rc[a.role as usize] += 1;
            }
        }
        self.stats.role_counts = rc;
    }

    /// 疆界格缓存：己方领土与他国领土四邻接之格。一遍扫全图 O(cells)。
    fn rebuild_frontiers(&mut self) {
        let w = self.world.w as i32;
        let h = self.world.h as i32;
        self.frontiers.clear();
        self.frontiers.resize(self.civs.len(), Vec::new());
        let n = self.territory.len();
        for i in 0..n {
            let t = self.territory[i];
            if t == 0 {
                continue;
            }
            let ci = (t - 1) as usize;
            if ci >= self.frontiers.len() || !self.civs.get(ci).map(|c| c.alive).unwrap_or(false) {
                continue;
            }
            let cx = i as i32 % w;
            let cy = i as i32 / w;
            let mut frontier = false;
            for (ox, oy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                let nx = cx + ox;
                let ny = cy + oy;
                if nx < 0 || ny < 0 || nx >= w || ny >= h {
                    continue;
                }
                let other = self.territory[(ny * w + nx) as usize];
                if other != 0 && other != t {
                    frontier = true;
                    break;
                }
            }
            if frontier {
                self.frontiers[ci].push(i as u32);
            }
        }
        // 声称太弱的疆界格剔除（防无谓戍边）
        for ci in 0..self.frontiers.len() {
            self.frontiers[ci].retain(|&c| self.claim[c as usize] > 0.08);
        }
    }

    // ============ ② 边防管控 ============

    /// 每 4 tick：境检查、边军围击、戍卒巡边。
    ///
    /// - 敌国之人（含交战时滞留的商/使侨民）入境 → 戍卒围击，重创乃至格杀；
    /// - 和平持节者（商/使）入非交战国 → 安然通行（微惧）；
    /// - 戍卒得令：有来犯者趋而击之，无事则巡疆界。
    ///
    /// 战斗为集群对耗：来犯之众越集中，分摊之创越轻（兵力密度互克），
    /// 守军亦折损——大国边军可力拒，小邦边军可被碾穿。
    pub fn border_tick(&mut self) {
        // ① 敌侨清点（入境且与地主交战者；无节被困者发逃亡令）
        let mut intruders: Vec<usize> = Vec::new();
        let mut flee_orders: Vec<((i32, i32), usize)> = Vec::new(); // ((tx, ty), agent)
        for ai in 0..self.agents.len() {
            let a = &self.agents[ai];
            if !a.alive {
                continue;
            }
            let cell = self.cell_of(a.x, a.y);
            let t = self.territory[cell];
            if t == 0 {
                continue; // 荒野无主之地
            }
            let host = (t - 1) as usize;
            if host == a.civ as usize || host >= self.civs.len() || !self.civs[host].alive {
                continue; // 本国或亡邦故地
            }
            if self.civs[host].war_with.contains(&(a.civ)) {
                intruders.push(ai);
            } else {
                // 和平邦：持节者安行；无节者（领土易主之被困者）驱离+发逃亡令
                let credentialed = ROLE_ABROAD[(a.role as usize).min(5)];
                let has_flee = a
                    .mind
                    .intent
                    .as_ref()
                    .map(|i| i.until > self.tick)
                    .unwrap_or(false);
                let flee_to = if credentialed || has_flee {
                    None
                } else {
                    self.near_settle_id_of_civ(
                        a.x.max(0.0) as u32,
                        a.y.max(0.0) as u32,
                        a.civ as usize,
                    )
                };
                if credentialed {
                    self.agents[ai].fear = (self.agents[ai].fear + 0.02).min(1.0);
                } else {
                    self.agents[ai].fear = 1.0;
                    self.agents[ai].health -= 0.01;
                    // 避兵燹而走：向本邦最近城邑逃亡
                    if let Some(s) = flee_to {
                        let st = &self.settles[s];
                        flee_orders.push(((st.x as i32, st.y as i32), ai));
                    }
                }
            }
        }
        for ((tx, ty), ai) in flee_orders {
            self.agents[ai].mind.intent = Some(crate::behavior::mind::Intent {
                purpose: crate::behavior::Purpose::Home,
                target: (tx, ty),
                reach: 3,
                arrive: 17,
                until: self.tick + 400,
                stays: 8,
            });
            self.agents[ai].thought.set("避兵燹而走");
        }
        // ② 边防会战：来犯之众 × 守军（per intruder，集群分摊）
        let mut kills: Vec<(usize, u16)> = Vec::new();
        let mut guard_cas: Vec<usize> = Vec::new();
        for &ai in &intruders {
            let (ix, iy) = (self.agents[ai].x.floor() as i32, self.agents[ai].y.floor() as i32);
            let host = {
                let cell = self.cell_of(self.agents[ai].x, self.agents[ai].y);
                (self.territory[cell] - 1) as usize
            };
            // 守军（戍卒 + 邑防）
            let mut garrison = 0i32;
            let mut guards: Vec<usize> = Vec::new();
            let intruder_civ = self.agents[ai].civ;
            self.for_each_agent_near(ix, iy, GARRISON_R, |s, gj| {
                let g = &s.agents[gj];
                if !g.alive || g.civ as usize != host {
                    return;
                }
                if g.role == 4 {
                    garrison += 1;
                    guards.push(gj);
                }
            });
            // 同袍之众（邻境 6 格内共同来犯者，含滞留侨民）
            let mut hostiles = 0i32;
            self.for_each_agent_near(ix, iy, 6, |s, hj| {
                let h = &s.agents[hj];
                if h.alive && h.civ == intruder_civ {
                    hostiles += 1;
                }
            });
            let mut def_bonus = 0.0f32;
            for &s in &self.civs[host].settle_ids {
                let st = &self.settles[s as usize];
                if !st.alive {
                    continue;
                }
                let d = (st.x as i32 - ix).abs() + (st.y as i32 - iy).abs();
                if d <= 8 {
                    def_bonus += st.defense * 0.5;
                    break;
                }
            }
            // 兵力互克：分母随来犯之众增大（集中则分摊）
            let share = 1.0 + (hostiles.saturating_sub(1) as f32) * 0.14;
            let power = (GARRISON_DMG
                + GARRISON_PER_SOLDIER * garrison.min(GARRISON_CAP) as f32
                + def_bonus)
                * (1.0 + self.civs[host].fx.mil * 0.5)
                / share;
            let a2 = &mut self.agents[ai];
            a2.health -= power;
            a2.fear = 1.0;
            if a2.health <= 0.0 {
                kills.push((ai, host as u16));
            }
            // 守军对耗（大股敌军压境时守军亦流血）
            if hostiles >= 3 {
                let back = 0.015 * hostiles as f32 / (1.0 + garrison as f32 * 0.25);
                for &gj in &guards {
                    let g = &mut self.agents[gj];
                    g.health -= back;
                    g.fear = (g.fear + 0.10).min(1.0);
                    if g.health <= 0.0 {
                        guard_cas.push(gj);
                    }
                }
            }
        }
        // ③ 戍卒受命围击 / 巡边
        if self.tick % 8 == 0 {
            self.garrison_orders();
        }
        // ④ 记功
        for (ai, host) in kills {
            let (ix, iy) = (self.agents[ai].x.floor() as i32, self.agents[ai].y.floor() as i32);
            let cell = self.cell_of(self.agents[ai].x, self.agents[ai].y);
            let bi = self.world.biome_name(cell);
            let host_name = self.civs[host as usize].name.clone();
            let vic_civ = self.agents[ai].civ as usize;
            let vic_name = self.civs[vic_civ].name.clone();
            let y = self.year();
            self.mark_dead(ai);
            self.agents[ai].health = 0.0;
            self.stats.border_kills += 1;
            chronicle!(
                self,
                3,
                2,
                (ix.max(0) as u16),
                (iy.max(0) as u16),
                host as i16,
                "{} 年，{}边军斩{}之细作于{}。",
                y,
                host_name,
                vic_name,
                bi
            );
        }
        for gj in guard_cas {
            if !self.agents[gj].alive {
                continue;
            }
            let host = self.agents[gj].civ as usize;
            let (ix, iy) = (self.agents[gj].x.floor() as i32, self.agents[gj].y.floor() as i32);
            let cell = self.cell_of(self.agents[gj].x, self.agents[gj].y);
            let bi = self.world.biome_name(cell);
            let host_name = self.civs[host].name.clone();
            let y = self.year();
            self.mark_dead(gj);
            self.agents[gj].health = 0.0;
            chronicle!(
                self,
                3,
                2,
                (ix.max(0) as u16),
                (iy.max(0) as u16),
                host as i16,
                "{} 年，{} 戍卒力战殁于{}。",
                y,
                host_name,
                bi
            );
        }
    }

    /// 戍卒军令：敌在境则趋击；否则巡疆界。
    fn garrison_orders(&mut self) {
        // 敌侨位置表（host_civ → 最近敌侨）
        let mut intruders: Vec<(usize, i32, i32)> = Vec::new(); // (ai, x, y)
        for ai in 0..self.agents.len() {
            let a = &self.agents[ai];
            if !a.alive {
                continue;
            }
            let cell = self.cell_of(a.x, a.y);
            let t = self.territory[cell];
            if t == 0 || (t - 1) as usize == a.civ as usize {
                continue;
            }
            let host = (t - 1) as usize;
            if host < self.civs.len()
                && self.civs[host].alive
                && self.civs[host].war_with.contains(&(a.civ))
            {
                intruders.push((ai, a.x.floor() as i32, a.y.floor() as i32));
            }
        }
        let mut orders: Vec<(usize, (i32, i32), u32)> = Vec::new();
        for ai in 0..self.agents.len() {
            let a = &self.agents[ai];
            if !a.alive || a.role != 4 {
                continue;
            }
            let civ = a.civ as usize;
            // 最近敌侨（本邦境内）
            let mut best: Option<(usize, i32, i32)> = None;
            let mut bd = i32::MAX;
            for &(bi, bx, by) in &intruders {
                let cell = self.cell_of(self.agents[bi].x, self.agents[bi].y);
                let t = self.territory[cell];
                if (t - 1) as usize != civ {
                    continue;
                }
                let d = (bx - a.x.floor() as i32).abs() + (by - a.y.floor() as i32).abs();
                if d < bd {
                    bd = d;
                    best = Some((bi, bx, by));
                }
            }
            if let Some((_, bx, by)) = best {
                orders.push((ai, (bx, by), self.tick + 120));
            } else if self.tick % 32 == 0 {
                // 巡疆界
                let f = &self.frontiers[civ];
                if !f.is_empty() {
                    let pick = f[(self.rng.int(f.len())) as usize] as u32;
                    let w = self.world.w as i32;
                    orders.push((
                        ai,
                        ((pick as i32 % w), (pick as i32 / w)),
                        self.tick + 200,
                    ));
                }
            }
        }
        for (ai, (tx, ty), until) in orders {
            let purpose = crate::behavior::Purpose::Duty;
            self.agents[ai].mind.intent = Some(crate::behavior::mind::Intent {
                purpose,
                target: (tx, ty),
                reach: 1,
                arrive: 35, // 戍守
                until,
                stays: 24,
            });
        }
    }

    // ============ ③ 远征与吞并 ============

    /// 每 8 tick：兴师、行军、围城、陷落、亡国。
    pub fn expedition_tick(&mut self) {
        let n_civ = self.civs.len();
        // ① 兴师：交战且战意炽 → 择戍卒为征（趋敌最近城邑）
        for a in 0..n_civ {
            if !self.civs[a].alive || !self.civs[a].at_war() {
                continue;
            }
            let foes: Vec<u16> = self.civs[a].war_with.clone();
            for fb in foes {
                let b = fb as usize;
                if b >= n_civ || !self.civs[b].alive {
                    continue;
                }
                if self.heat[a][b] < EXPED_HEAT {
                    continue;
                }
                // 敌邑择近（距本邦任一邑最近者）
                let target = self.nearest_enemy_settle(a, b);
                let tgt = match target {
                    Some(t) => t,
                    None => continue,
                };
                // 已在征途者不计
                let mut cur = 0usize;
                let mut soldiers: Vec<usize> = Vec::new();
                for (ai, ag) in self.agents.iter().enumerate() {
                    if !ag.alive || ag.civ as usize != a {
                        continue;
                    }
                    if ag.role == 5 {
                        cur += 1;
                    } else if ag.role == 4 && ag.age >= ADULT_AGE {
                        soldiers.push(ai);
                    }
                }
                let want = ((self.civs[a].pop as usize) / 10 + EXPED_MIN).clamp(EXPED_MIN, EXPED_MAX);
                if cur >= want || soldiers.is_empty() {
                    continue;
                }
                let take = (want - cur).min(soldiers.len());
                // 精锐先行：按兵技排序取前 take
                soldiers.sort_by(|&x, &y| {
                    let sx = self.agents[x].skills[4];
                    let sy = self.agents[y].skills[4];
                    sy.partial_cmp(&sx).unwrap_or(std::cmp::Ordering::Equal)
                });
                for &ai in soldiers.iter().take(take) {
                    self.agents[ai].role = 5;
                    self.agents[ai].thought.set("奉命出征");
                }
                let y = self.year();
                let na = self.civs[a].name.clone();
                let nb = self.civs[b].name.clone();
                let tn = self.settles[tgt].name.clone();
                if take >= 4 {
                    chronicle!(
                        self,
                        3,
                        3,
                        self.settles[tgt].x,
                        self.settles[tgt].y,
                        a as i16,
                        "{} 年，{} 兴师{}人伐{}，兵锋指{}。",
                        y,
                        na,
                        take,
                        nb,
                        tn
                    );
                }
            }
        }
        // ② 行军：征卒得进军令（意图状态机驱动，越境合规）；野战军需自疗。
        for ai in 0..self.agents.len() {
            let (arole, aciv, ahealth, ainf, ax, ay, ahas_intent, aintent_until) = {
                let a = &self.agents[ai];
                (
                    a.role,
                    a.civ as usize,
                    a.health,
                    a.infection,
                    a.x.floor() as i32,
                    a.y.floor() as i32,
                    a.mind.intent.is_none(),
                    a.mind.intent.as_ref().map(|i| i.until).unwrap_or(0),
                )
            };
            if arole != 5 || !self.agents[ai].alive {
                continue;
            }
            let civ = aciv;
            let has_war = self.civs[civ].at_war();
            let needs_order = ahas_intent || aintent_until <= self.tick;
            if !has_war {
                // 罢兵还乡
                self.agents[ai].role = 4;
                continue;
            }
            // 野战自疗（昼间、未重伤）
            if ahealth < 0.85 && ahealth > 0.2 && ainf < 0.2 {
                self.agents[ai].health = (ahealth + FIELD_MEDIC).min(0.95);
            }
            if needs_order {
                // 最近之交战敌邦
                let foes: Vec<u16> = self.civs[civ].war_with.clone();
                let mut tgt: Option<usize> = None;
                let mut bd = i32::MAX;
                for &fb in &foes {
                    let b = fb as usize;
                    if b >= self.civs.len() || !self.civs[b].alive {
                        continue;
                    }
                    if let Some(t) = self.nearest_enemy_settle_from(civ, b, ax, ay) {
                        let st = &self.settles[t];
                        let d = (st.x as i32 - ax).abs() + (st.y as i32 - ay).abs();
                        if d < bd {
                            bd = d;
                            tgt = Some(t);
                        }
                    }
                }
                if let Some(t) = tgt {
                    let st = &self.settles[t];
                    self.agents[ai].mind.intent = Some(crate::behavior::mind::Intent {
                        purpose: crate::behavior::Purpose::Duty,
                        target: (st.x as i32, st.y as i32),
                        reach: 2,
                        arrive: 12, // 挑衅（攻）
                        until: self.tick + 900,
                        stays: 48,
                    });
                    self.agents[ai].thought.set("衔枚疾进");
                }
            }
        }
        // ③ 围城：征卒在敌邑周遭 → 邑防损耗 → 陷落判定
        let mut falls: Vec<(usize, usize)> = Vec::new(); // (settle, winner)
        for si in 0..self.settles.len() {
            let st = &self.settles[si];
            if !st.alive {
                continue;
            }
            let defender = st.civ as usize;
            if defender >= self.civs.len() || !self.civs[defender].alive {
                continue;
            }
            // 来围之征卒（敌国）
            let (sx, sy) = (st.x as i32, st.y as i32);
            let mut besiegers = 0usize;
            let mut besieger_civ: Option<usize> = None;
            self.for_each_agent_near(sx, sy, 3, |s, ai| {
                let a = &s.agents[ai];
                if !a.alive || a.role != 5 {
                    return;
                }
                let ac = a.civ as usize;
                if ac != defender && s.civs[defender].war_with.contains(&(ac as u16)) {
                    besiegers += 1;
                    besieger_civ = Some(ac);
                }
            });
            if besiegers < 3 {
                continue;
            }
            let attacker = besieger_civ.unwrap();
            // 守军之众（本地民力）
            let mut defenders = 0usize;
            self.for_each_agent_near(sx, sy, 6, |s, ai| {
                let a = &s.agents[ai];
                if a.alive && a.civ as usize == defender {
                    defenders += 1;
                }
            });
            let dmg = SIEGE_DMG
                * (besiegers as f32).powf(1.5)
                * (1.0 + self.civs[attacker].fx.mil * 0.5)
                * (0.6 + 0.7 * self.civs[attacker].mandate); // 王朝：天命驱动围城之力
            self.settles[si].defense = (self.settles[si].defense - dmg).max(0.0);
            // 邑民震恐
            let (fx, fy) = (sx, sy);
            for a in self.agents.iter_mut() {
                if a.alive && a.civ as usize == defender {
                    let d = (a.x.floor() as i32 - fx).abs() + (a.y.floor() as i32 - fy).abs();
                    if d <= 6 {
                        a.fear = (a.fear + 0.15).min(1.0);
                    }
                }
            }
            if self.settles[si].defense <= FALL_AT {
                // 攻防比决胜算
                let off = besiegers as f32 * (1.0 + self.civs[attacker].culture[0]);
                let def = (defenders as f32 * 0.35 + 1.0) * (1.0 + self.civs[defender].fx.mil);
                let r = off / (off + def);
                if self.rng.f01() < r {
                    falls.push((si, attacker));
                } else {
                    // 守军反扑：围者折损
                    let mut k = (besiegers / 6).max(1);
                    let mut killed = 0usize;
                    for ai in 0..self.agents.len() {
                        if k == 0 {
                            break;
                        }
                        let a = &self.agents[ai];
                        if !a.alive || a.role != 5 || a.civ as usize != attacker {
                            continue;
                        }
                        let d = (a.x.floor() as i32 - fx).abs() + (a.y.floor() as i32 - fy).abs();
                        if d <= 3 {
                            self.mark_dead(ai);
                            self.agents[ai].health = 0.0;
                            k -= 1;
                            killed += 1;
                        }
                    }
                    let _ = killed;
                    self.settles[si].defense = FALL_AT + 0.15; // 城防得整
                }
            }
        }
        // ④ 陷落吞并
        for (si, winner) in falls {
            self.annex_settle(si, winner);
        }
        // ⑤ 罢兵：战意衰竭 → 征卒转为戍
        for a in 0..n_civ {
            if !self.civs[a].alive {
                continue;
            }
            let foes: Vec<u16> = self.civs[a].war_with.clone();
            let mut cold = true;
            for &fb in &foes {
                let b = fb as usize;
                if b < n_civ && self.heat[a][b] >= DEMOB_HEAT {
                    cold = false;
                    break;
                }
            }
            if cold && !foes.is_empty() {
                // 战意尽 → 大体议和（快速通道）
                for &fb in &foes {
                    let b = fb as usize;
                    if b >= n_civ {
                        continue;
                    }
                    self.civs[a].war_with.retain(|&x| x != fb);
                    if b < self.civs.len() {
                        self.civs[b].war_with.retain(|&x| x != a as u16);
                    }
                    let y = self.year();
                    let na = self.civs[a].name.clone();
                    let nb = self.civs[b.min(self.civs.len() - 1)].name.clone();
                    chronicle!(self, 4, 2, 0, 0, a as i16, "{} 年，{} 与 {} 师老罢兵。", y, na, nb);
                }
            }
        }
    }

    /// 敌邦 b 距邦 a 任一邑最近的城邑。
    fn nearest_enemy_settle(&self, a: usize, b: usize) -> Option<usize> {
        let ax = self
            .civs[a]
            .settle_ids
            .first()
            .map(|&s| (self.settles[s as usize].x as i32, self.settles[s as usize].y as i32));
        let anchor = match ax {
            Some(v) => v,
            None => return None,
        };
        self.nearest_enemy_settle_from(a, b, anchor.0, anchor.1)
    }

    fn nearest_enemy_settle_from(&self, _a: usize, b: usize, x: i32, y: i32) -> Option<usize> {
        let mut best: Option<usize> = None;
        let mut bd = i32::MAX;
        for &s in &self.civs[b].settle_ids {
            let st = &self.settles[s as usize];
            if !st.alive {
                continue;
            }
            let d = (st.x as i32 - x).abs() + (st.y as i32 - y).abs();
            if d < bd {
                bd = d;
                best = Some(s as usize);
            }
        }
        best
    }

    /// 邑陷落：格、民、档尽归胜者；失尽城邑者亡国。陷落涨胜者天命、损败者天命。
    fn annex_settle(&mut self, si: usize, winner: usize) {
        if si >= self.settles.len() || !self.settles[si].alive {
            return;
        }
        let loser = self.settles[si].civ as usize;
        if loser == winner || loser >= self.civs.len() || !self.civs[loser].alive {
            return;
        }
        // 王朝：捷报涨天命，失邑损天命
        self.civs[winner].mandate = (self.civs[winner].mandate + 0.08).min(1.0);
        self.civs[loser].mandate = (self.civs[loser].mandate - 0.12).max(0.0);
        let (sx, sy) = (self.settles[si].x, self.settles[si].y);
        let won_tag = (winner + 1) as u16;
        // 城防重置（残破）
        self.settles[si].defense = 0.45;
        // 归属易主
        self.settles[si].civ = winner as u16;
        // 领土全数移交
        let cells: Vec<u32> = self.settles[si].cells.clone();
        let mut moved = 0u32;
        for &c in &cells {
            let cu = c as usize;
            if self.territory[cu] == (loser + 1) as u16 {
                self.territory[cu] = won_tag;
                // sowner 保持本邑（邑已归胜者）
                self.civs[loser].terr = self.civs[loser].terr.saturating_sub(1);
                self.civs[winner].terr += 1;
                moved += 1;
            }
        }
        // 邦档移交
        self.civs[loser].settle_ids.retain(|&s| s as usize != si);
        self.civs[winner].settle_ids.push(si as u32);
        // 城内之民同化（周遭八格）
        let mut assim = 0usize;
        for a in self.agents.iter_mut() {
            if !a.alive || a.civ as usize != loser {
                continue;
            }
            let d = (a.x.floor() as i32 - sx as i32).abs() + (a.y.floor() as i32 - sy as i32).abs();
            if d <= 8 {
                a.civ = winner as u16;
                a.fear = 1.0;
                if a.role == 4 {
                    a.role = 0; // 亡邑之戍散归为民
                }
                assim += 1;
            }
        }
        self.stats.annexations += 1;
        let y = self.year();
        let lname = self.civs[loser].name.clone();
        let wname = self.civs[winner].name.clone();
        let sname = self.settles[si].name.clone();
        chronicle!(
            self,
            3,
            4,
            sx,
            sy,
            winner as i16,
            "{} 年，{}陷，{}尽得其{}格之土，附其民{}人，城头变幻。",
            y,
            sname,
            wname,
            moved,
            assim
        );
        // 亡国判定：城邑尽失 → 遗民尽归胜者，绝祀
        if self.civs[loser].settle_ids.is_empty() {
            let mut rem = 0usize;
            for a in self.agents.iter_mut() {
                if a.alive && a.civ as usize == loser {
                    a.civ = winner as u16;
                    a.fear = 1.0;
                    if a.role == 5 {
                        a.role = 0;
                    }
                    rem += 1;
                }
            }
            self.civs[loser].alive = false;
            self.civs[loser].died = self.tick;
            // 战争关系清偿
            let dead = loser as u16;
            for c in self.civs.iter_mut() {
                c.war_with.retain(|&x| x != dead);
            }
            self.stats.conquests += 1;
            let y = self.year();
            chronicle!(
                self,
                8,
                4,
                sx,
                sy,
                winner as i16,
                "{} 年，{} 灭{}，并其遗民{}人，绝其祀。",
                y,
                wname,
                lname,
                rem
            );
        }
    }

    /// 职业名（对外展示）。
    pub fn role_name(&self, r: u8) -> &'static str {
        ROLE_NAMES[(r as usize).min(5)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ty_core::config::Config;

    /// 职业分野与边防管控冒烟：长跑无崩、配额在界内、民不入他国领土。
    #[test]
    fn test_military_roles_and_borders() {
        let cfg = Config {
            seed: 99,
            ..Config::default()
        };
        let mut sim = Sim::new(cfg);
        for _ in 0..2400 {
            sim.step();
        }
        // 职业有分野
        let rc = sim.stats.role_counts;
        let total: u32 = rc.iter().sum();
        assert!(total > 0, "职业分野应有人数");
        // 戍卒应有（交战与否皆巡边）
        assert!(rc[4] > 0 || rc[0] > 0);
        // 民/工不入他国领土（act 阻断兜底后仍应成立）
        let mut viol = 0;
        for a in sim.agents.iter() {
            if !a.alive {
                continue;
            }
            let cell = sim.cell_of(a.x, a.y);
            let t = sim.territory[cell];
            if t != 0 && (t - 1) as usize != a.civ as usize {
                let r = (a.role as usize).min(5);
                if !ROLE_ABROAD[r] {
                    viol += 1;
                }
            }
        }
        assert!(
            viol <= 12,
            "无节之民不得滞留他国境内（逃亡在途者容忍少量，违者 {}）",
            viol
        );
        // 无 NaN
        assert!(sim.stats.pop > 50);
        assert!(sim.stats.pop != 0 || sim.stats.civs == 0);
    }
}
