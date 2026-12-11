//! 民（个体 Agent）：需求、健康、个人大脑（L0 个体副本）。

use ty_neural::AcNet;

#[derive(Clone)]
pub struct Agent {
    pub id: u32,
    pub civ: u16,
    pub alive: bool,
    pub x: f32,
    pub y: f32,
    /// 五需求 [食, 安, 归, 尊, 道] ∈ 0..1。
    pub needs: [f32; 5],
    pub health: f32,
    pub age: f32,
    /// 个人大脑：文明脑的副本 + 个体漂移（文化灌注不断向文明收敛）。
    pub brain: AcNet,
    pub last_act: u8,
    /// 所属聚落（-1 无）。
    pub home: i32,
    /// 携带食物。
    pub carry: f32,
    /// 上一 tick 幸福度（奖励成形）。
    pub well_prev: f32,
    /// 寿命系数（0.85-1.25 随机）。
    pub life_roll: f32,
}
