//! 天演文明库（ty-civil）——纯涌现文明内核。
//!
//! 设计原则：
//! - **纯涌现**：没有任何脚本化的文明 AI。民（Agent）的一切行为来自其真实神经网络
//!   （见 ty-neural），聚落与邦国的决策同样来自真实训练的 L1/L2 网络。
//! - **多文明**：初始若干部族，其后分裂、征服、亡国皆自然发生。
//! - **联邦多层神经网络**：L0 民智（个体策略）→ L1 落之识（聚落价值网）→ L2 邦国之魂
//!   （邦国元网），经验自下而上回流训练（真实反向传播），参数自上而下灌注（文化）。
//! - **领土神经式扩张**：一格格向外增长、带随机不规则边界，并以「先驱触须」
//!   将远距资源点/他邑连成蛛网（神经突触意象）。

pub mod agent;
#[macro_use]
pub mod chronicle;
pub mod civ;
pub mod culture;
pub mod econ;
pub mod metrics;
pub mod settle;
pub mod sim;
pub mod terr;
pub mod war;

pub use agent::Agent;
pub use chronicle::{Event, E_MAX};
pub use civ::Civ;
pub use culture::{INV, INV_NAMES, N_INV};
pub use metrics::{LossSample, Stats};
pub use settle::{Settlement, Tendril};
pub use sim::Sim;

/// 民的观测维度。
pub const OBS_DIM: usize = 14;
/// 离散动作数。
pub const N_ACT: usize = 8;
/// 连续动作维度（移动 dx/dy ∈ [-1,1]）。
pub const N_CONT: usize = 2;
/// 动作名（对外展示）。
pub const ACT_NAMES: [&str; N_ACT] = ["觅食", "汲水", "筑居", "迁徙", "交易", "礼祀", "探赜", "戍守"];
/// 五需求：食 安 归 尊 道。
pub const NEED_NAMES: [&str; 5] = ["食", "安", "归", "尊", "道"];
/// 需求幸福度权重。
pub const NEED_W: [f32; 5] = [0.35, 0.2, 0.2, 0.12, 0.13];
/// 文化维度：勇 仁 工 祀 商 学。
pub const CULT_DIM: usize = 6;
pub const CULT_NAMES: [&str; CULT_DIM] = ["勇", "仁", "工", "祀", "商", "学"];
/// 存活邦国上限（古典色 12 种）。
pub const MAX_CIV: usize = 12;
/// 战意矩阵容量（含亡国记录）。
pub const HEAT_N: usize = 32;
/// 大纪元名。
pub const ERA_NAMES: [&str; 8] = ["洪荒", "垦拓", "聚落", "邦国", "争鸣", "典章", "大同", "陵谷"];

/// 幸福度（奖励信号基础）。
pub fn wellbeing(needs: &[f32; 5]) -> f32 {
    let mut s = 0.0f32;
    for i in 0..5 {
        s += NEED_W[i] * needs[i];
    }
    s
}
