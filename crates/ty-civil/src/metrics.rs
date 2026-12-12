//! 涌现度量：全局统计、历史环、神经损失史（研究数据）。

use serde::{Deserialize, Serialize};

/// 一条联邦训练样本（对外全开，UI 直接绘制学习曲线）。
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LossSample {
    pub tick: u32,
    pub civ: u16,
    pub pg: f32,
    pub v: f32,
    pub wm: f32,
    pub ent: f32,
    pub gnorm: f32,
}

pub const RING: usize = 512;

/// 全局统计 + 历史环。
#[derive(Clone)]
pub struct Stats {
    pub pop: u32,
    pub civs: u16,
    pub settles: u16,
    pub tech_total: u16,
    pub wars: u16,
    pub entropy: f32,
    pub gini_terr: f32,
    pub well: f32,
    pub year: u32,
    pub era: u8,
    pub pop_peak: u32,
    // —— 军制指标 ——
    /// 职业人数 [民/工/商/使/戍/征]。
    pub role_counts: [u32; 6],
    /// 边防军格杀之敌。
    pub border_kills: u32,
    /// 城邑陷落次数。
    pub annexations: u32,
    /// 灭国次数。
    pub conquests: u32,
    /// 在役远征军人数。
    pub expedition: u32,
    pub hist_pop: Vec<f32>,
    pub hist_civ: Vec<f32>,
    pub hist_tech: Vec<f32>,
    pub hist_war: Vec<f32>,
    pub hist_well: Vec<f32>,
    pub losses: Vec<LossSample>,
}

impl Default for Stats {
    fn default() -> Self {
        Stats {
            pop: 0,
            civs: 0,
            settles: 0,
            tech_total: 0,
            wars: 0,
            entropy: 0.0,
            gini_terr: 0.0,
            well: 0.0,
            year: 0,
            era: 0,
            pop_peak: 0,
            role_counts: [0; 6],
            border_kills: 0,
            annexations: 0,
            conquests: 0,
            expedition: 0,
            hist_pop: Vec::with_capacity(RING),
            hist_civ: Vec::with_capacity(RING),
            hist_tech: Vec::with_capacity(RING),
            hist_war: Vec::with_capacity(RING),
            hist_well: Vec::with_capacity(RING),
            losses: Vec::with_capacity(RING),
        }
    }
}

pub(crate) fn push_ring(v: &mut Vec<f32>, x: f32) {
    if v.len() >= RING {
        v.remove(0);
    }
    v.push(x);
}
