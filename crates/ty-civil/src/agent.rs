//! 民（个体 Agent）：The Human Box 行为模型复刻。
//!
//! 每个民携带：
//! - 六维秉性（好奇/进取/畏缩/记性/合群/坚韧）
//! - 六门手艺（采/斫/圃/渔/兵/医）
//! - 体液平衡（饥/渴/健/眠/疫/惧）
//! - 心灵（意图状态机 + Q 表 + 心声）

use crate::behavior::{Mind, Plan, Traits, ThoughtBuf};
use crate::behavior::memory::Memories;

/// 民（个体）。
#[derive(Clone)]
pub struct Agent {
    pub id: u32,
    pub civ: u16,
    pub alive: bool,
    pub female: bool,
    /// 连续坐标（动作按 8 向一格推进）。
    pub x: f32,
    pub y: f32,
    /// 年龄（tick）。
    pub age: f32,
    /// 寿命上限（tick）。
    pub max_age: f32,

    // —— 体液 ——
    /// 饥（能量 0..1）。
    pub energy: f32,
    /// 渴（水合 0..1）。
    pub hydration: f32,
    /// 健（气血 0..1）。
    pub health: f32,
    /// 眠债。
    pub sleep_debt: f32,
    /// 染疫。
    pub infection: f32,
    /// 惧（0..1，遇狼/战而升，居安而降）。
    pub fear: f32,

    // —— 天演三需（归/尊/道） ——
    pub needs: [f32; 3],

    // —— 军制：职业分野（0民 1工 2商 3使 4戍 5征） ——
    pub role: u8,

    // —— 心灵 ——
    pub traits: Traits,
    pub skills: [f32; 6],
    pub mind: Mind,
    pub memories: Memories,
    /// 畏行 bitmask（吃过亏的动作不再轻易尝试）。
    pub dread: u64,

    // —— 血缘与社交 ——
    /// 伴侣 id（0 = 无）。
    pub partner: u32,
    pub mother: u32,
    pub father: u32,
    pub children: Vec<u32>,
    /// 好友 (id, 信)。
    pub friends: Vec<(u32, f32)>,
    /// 怀孕剩余 tick（0 = 未孕）。
    pub pregnant: u32,
    /// 产后冷却。
    pub birth_cd: u32,
    /// 倾慕对象。
    pub attracted_to: u32,

    // —— 行囊 ——
    pub inv_food: f32,
    pub inv_water: u8,
    pub inv_wood: u8,
    pub inv_stone: u8,

    // —— 归所 ——
    /// 所属聚落（-1 无）。
    pub home: i32,
    /// 居所格（-1 无屋）。
    pub home_tile: i32,

    // —— 状态与展示 ——
    pub last_act: u8,
    pub thought: ThoughtBuf,
    /// 本 tick 是否醒着（休眠者只衰不减算）。
    pub awake: bool,
    pub grief_ticks: u16,
    pub joy_ticks: u16,
    pub loneliness: f32,
    /// 动量（平滑朝向，防来回踱步）。
    pub vx: f32,
    pub vy: f32,
    /// 工作计划（聚落指派）。
    pub work_plan: Option<Plan>,
}

impl Agent {
    pub fn is_child(&self) -> bool {
        self.age < crate::behavior::CHILD_AGE
    }
    pub fn is_elder(&self) -> bool {
        self.age > self.max_age * 0.65
    }
    /// 快乐度（奖励成形基础）。
    pub fn happiness(&self) -> f32 {
        0.30 * self.energy
            + 0.30 * self.hydration
            + 0.20 * self.health
            + 0.20 * (self.needs[0] + self.needs[1] + self.needs[2]) / 3.0
    }
}
