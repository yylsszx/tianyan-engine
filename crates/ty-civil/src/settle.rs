//! 聚落：五行库存、建筑、文化、L1 落之识网络、领土扩张状态。

use crate::culture::settle_name;
use crate::CULT_DIM;
use ty_core::rng::Rng;
use ty_neural::{AcNet, Replay};

/// 建筑位掩码。
pub const B_SHRINE: u16 = 1; // 祠
pub const B_GRANARY: u16 = 2; // 仓
pub const B_WALL: u16 = 4; // 坞
pub const B_OBSERV: u16 = 8; // 台
pub const B_MARKET: u16 = 16; // 市
pub const B_CANAL: u16 = 32; // 渠

pub const BUILDING_NAMES: [&str; 6] = ["祠", "仓", "坞", "台", "市", "渠"];
/// 建筑解锁所需累积贡献（交易/筑居投放）。
pub const BUILDING_AT: [f32; 6] = [12.0, 30.0, 60.0, 110.0, 180.0, 260.0];

/// 先驱触须：向远距目标铺设一格格相连的领土丝线（神经突触意象）。
#[derive(Clone, Debug)]
pub struct Tendril {
    /// 逐格路径（已铺/待铺）。
    pub path: Vec<u32>,
    pub pos: usize,
}

#[derive(Clone)]
pub struct Settlement {
    pub id: u32,
    pub civ: u16,
    pub alive: bool,
    pub x: u16,
    pub y: u16,
    pub pop: u32,
    /// 五行库存 [金木水火土]。
    pub stock: [f32; 5],
    pub buildings: u16,
    pub culture: [f32; CULT_DIM],
    /// L1 落之识（12 维观测 → 4 动作：农/工/兵/祀）。
    pub net: AcNet,
    pub replay: Replay,
    pub wealth: f32,
    pub prosperity: f32,
    pub prosperity_prev: f32,
    pub name: String,
    pub founded: u32,
    pub war_heat: f32,
    pub defense: f32,
    /// 领土扩张预算累积。
    pub budget_acc: f32,
    /// 本聚落拥有的格。
    pub cells: Vec<u32>,
    pub tendril: Option<Tendril>,
    /// L1 最近决策（农0 工1 兵2 祀3）。
    pub pol: u8,
    /// 聚落焦点乘数 [农, 工, 兵, 祀]。
    pub focus: [f32; 4],
    pub deposits: f32,
    /// 待完成 L1 转移 (obs, act, logp)。
    pub pend: Option<(Vec<f32>, usize, f32)>,
    /// 饥荒计数。
    pub famine: u8,
}

impl Settlement {
    pub fn new(
        id: u32,
        civ: u16,
        x: u16,
        y: u16,
        culture: &[f32; CULT_DIM],
        net: AcNet,
        name_rng: &mut Rng,
        taken: &[String],
        tick: u32,
    ) -> Self {
        Settlement {
            id,
            civ,
            alive: true,
            x,
            y,
            pop: 0,
            stock: [3.0, 3.0, 3.0, 1.0, 3.0],
            buildings: 0,
            culture: *culture,
            net,
            replay: Replay::new(160),
            wealth: 0.0,
            prosperity: 0.0,
            prosperity_prev: 0.0,
            name: settle_name(name_rng, taken),
            founded: tick,
            war_heat: 0.0,
            defense: 1.0,
            budget_acc: 0.0,
            cells: Vec::new(),
            tendril: None,
            pol: 0,
            focus: [1.0; 4],
            deposits: 0.0,
            pend: None,
            famine: 0,
        }
    }
}
