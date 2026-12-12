//! 天演文明库（ty-civil）——纯涌现文明内核。
//!
//! 设计原则：
//! - **行为层**：民的行为按 The Human Box 模型全量复刻——硬编码生存反射级联 +
//!   感知键 Q 表学习 + 意图状态机 + 空间记忆 + 秉性/手艺/情绪/血缘社交
//!   （见 `behavior` 模块）。
//! - **多文明**：初始若干部族，其后分裂、征服、亡国皆自然发生。
//! - **三层联邦**：L0 民俗（个体 Q 表 + 部落民俗池）/ L1 落之识（聚落价值网）/
//!   L2 邦国之魂（邦国元网），经验自下而上回流，参数自上而下扩散。
//! - **领土神经式扩张**：一格格向外增长、带随机不规则边界，并以「先驱触须」
//!   将远距资源点/他邑连成蛛网（神经突触意象）。

pub mod agent;
#[macro_use]
pub mod chronicle;
pub mod climate;
pub mod behavior;
pub mod civ;
pub mod culture;
pub mod dynasty;
pub mod econ;
pub mod metrics;
pub mod military;
pub mod settle;
pub mod sim;
pub mod terr;
pub mod war;

pub use agent::Agent;
pub use behavior::{
    Customs, Intent, Mind, Plan, Purpose, QTable, ThoughtBuf, ACT_NAMES, N_ACT,
    SKILL_NAMES, Traits,
};
pub use chronicle::{Event, E_MAX};
pub use civ::Civ;
pub use culture::{INV, INV_NAMES, N_INV};
pub use metrics::{LossSample, Stats};
pub use settle::{Settlement, Tendril};
pub use sim::Sim;

/// 天演三需名（归/尊/道）。
pub const NEED_NAMES: [&str; 3] = ["归", "尊", "道"];
/// 文化维度：勇 仁 工 祀 商 学。
pub const CULT_DIM: usize = 6;
pub const CULT_NAMES: [&str; CULT_DIM] = ["勇", "仁", "工", "祀", "商", "学"];
/// 存活邦国上限（古典色 12 种）。
pub const MAX_CIV: usize = 12;
/// 战意矩阵容量（含亡邦记录位；64 → 远期分离不至枯竭，
/// 死邦占坑不回收，32 在 ~10 万 tick 会满，64 可支撑超长程）。
pub const HEAT_N: usize = 64;
/// 大纪元名。
pub const ERA_NAMES: [&str; 8] = ["洪荒", "垦拓", "聚落", "邦国", "争鸣", "典章", "大同", "陵谷"];

// ============ 军制：职业分野 ============

/// 职业代号：0民 1工 2商 3使 4戍（边防军）5征（远征军）。
/// 民不出国；工不出邑域；商/使可持节出使他国；戍巡边；征伐国境之外。
/// 可出国者（角色 → 是否许入他国领土）。
pub const ROLE_NAMES: [&str; 6] = ["民", "工", "商", "使", "戍", "征"];
pub const ROLE_ABROAD: [bool; 6] = [false, false, true, true, false, true];

/// 幸福度（奖励信号基础）。
pub fn wellbeing(a: &Agent) -> f32 {
    a.happiness()
}
