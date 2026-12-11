//! 邦国：文化共同体 + L0 民智（联邦脑）+ L2 邦国之魂 + 技术。

use crate::culture::{civ_name, tech_fx, TechFx};
use crate::{CULT_DIM, MAX_CIV};
use ty_core::rng::Rng;
use ty_neural::{AcNet, Hp, Replay, TrainStats};

#[derive(Clone)]
pub struct Civ {
    pub id: u32,
    pub alive: bool,
    pub name: String,
    /// 古典色索引（0-11）。
    pub color: u8,
    pub culture: [f32; CULT_DIM],
    /// L0 民智：全体成员经验的联邦训练结果。
    pub brain: AcNet,
    pub replay: Replay,
    pub hp: Hp,
    /// L2 邦国之魂。
    pub civ_net: AcNet,
    pub civ_replay: Replay,
    pub tech_mask: u64,
    pub tech_list: Vec<u8>,
    pub settle_ids: Vec<u32>,
    pub founded: u32,
    pub died: u32,
    /// L2 最近决策（拓0 守1 商2 祀3）。
    pub pol: u8,
    /// 决策效果乘数 [扩张, 战意衰减, 贸易, 文化传播]。
    pub pol_eff: [f32; 4],
    pub war_with: Vec<u16>,
    pub score_prev: f32,
    pub pop: u32,
    pub terr: u32,
    pub wars_fought: u32,
    pub train_stats: TrainStats,
    pub fx: TechFx,
    pub last_innov: u32,
    /// 待完成 L2 转移 (obs, act, logp)。
    pub pend: Option<(Vec<f32>, usize, f32)>,
}

impl Civ {
    pub fn new(
        id: u32,
        color: u8,
        culture: [f32; CULT_DIM],
        brain: AcNet,
        civ_net: AcNet,
        hp: Hp,
        name_rng: &mut Rng,
        taken: &[String],
        tick: u32,
    ) -> Self {
        Civ {
            id,
            alive: true,
            name: civ_name(name_rng, taken),
            color,
            culture,
            brain,
            replay: Replay::new(4096),
            hp,
            civ_net,
            civ_replay: Replay::new(96),
            tech_mask: 0,
            tech_list: Vec::new(),
            settle_ids: Vec::new(),
            founded: tick,
            died: 0,
            pol: 0,
            pol_eff: [1.0, 1.0, 1.0, 1.0],
            war_with: Vec::new(),
            score_prev: 0.0,
            pop: 0,
            terr: 0,
            wars_fought: 0,
            train_stats: TrainStats::default(),
            fx: tech_fx(0),
            last_innov: 0,
            pend: None,
        }
    }

    /// 综合评分（L2 奖励基础）。
    pub fn score(&self) -> f32 {
        self.pop as f32 * 0.01
            + self.terr as f32 * 0.005
            + self.tech_list.len() as f32 * 0.5
            + self.settle_ids.len() as f32 * 0.2
    }

    /// L2 决策生效乘数。
    pub fn apply_pol(&mut self, pol: u8) {
        self.pol = pol;
        // [扩张, 战意衰减, 贸易, 文化传播]
        self.pol_eff = match pol {
            0 => [1.45, 0.85, 1.0, 1.0],  // 拓：扩张↑ 好战
            1 => [0.7, 1.8, 1.0, 1.0],    // 守：防御
            2 => [0.9, 1.0, 1.4, 1.1],    // 商：贸易
            _ => [0.85, 1.0, 1.0, 1.7],   // 祀：文化
        };
    }

    /// 重新计算技术乘数。
    pub fn refresh_tech(&mut self) {
        self.fx = tech_fx(self.tech_mask);
    }

    pub fn at_war(&self) -> bool {
        !self.war_with.is_empty()
    }

    /// 下一个可用色（取用最少的）。
    pub fn next_color(used: &[u8; MAX_CIV]) -> u8 {
        let mut best = 0u8;
        let mut bn = u8::MAX;
        for (i, c) in used.iter().enumerate() {
            if *c < bn {
                bn = *c;
                best = i as u8;
            }
        }
        best
    }
}
