//! 全引擎配置：所有数值旋钮全部对外开放（UI 可实时调整，部分需重生成世界）。

use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct WorldCfg {
    pub width: u32,
    pub height: u32,
    /// 海平面高度阈值（0-1，越高陆地越少）。
    pub sea_level: f32,
    /// 岛屿度：越高世界越破碎成群岛。
    pub island: f32,
    /// 生成河流条数（自高峰向下侵蚀）。
    pub rivers: u32,
    /// 地形扭曲度（域扭曲幅度）。
    pub warp: f32,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct SimCfg {
    /// 初始部落数（多个文明的种子）。
    pub tribes: u32,
    /// 每部落初始人口。
    pub agents_per_tribe: u32,
    pub agent_cap: u32,
    pub settle_cap: u32,
    /// 期望寿命（tick）。
    pub lifespan: f32,
    /// 每对相邻可育民的生育率/tick。
    pub fertility: f32,
    /// 饥饿消耗速率（每 tick 食物需求）。
    pub metabolism: f32,
    /// 每 tick 移动速度（格）。
    pub move_speed: f32,
    /// 发明基准概率系数（乘以学/祀/贸易等因素）。
    pub innov_base: f32,
    /// 战意累积速率（边境摩擦）。
    pub war_heat: f32,
    /// 战意衰减。
    pub war_decay: f32,
    /// 贸易结算周期（tick）。
    pub trade_every: u32,
    /// 贸易距离（格）。
    pub trade_range: f32,
    /// 文化分裂（脱离母邦）概率基数。
    pub secede_p: f32,
    /// 天灾/饥荒概率基数。
    pub famine_p: f32,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct NnCfg {
    /// 民智 L0 主干隐藏层。
    pub hid1: usize,
    pub hid2: usize,
    /// 落之识 L1 维度。
    pub settle_in: usize,
    pub settle_hid: usize,
    /// 邦国之魂 L2 维度。
    pub civ_in: usize,
    pub civ_hid: usize,
    pub lr: f32,
    pub gamma: f32,
    /// 熵正则系数（探索）。
    pub entropy: f32,
    pub v_coef: f32,
    pub wm_coef: f32,
    /// 连续动作（移动）σ。
    pub sigma: f32,
    pub batch: u32,
    pub epochs: u32,
    pub replay: u32,
    /// 每 N tick 联邦训练一轮。
    pub train_every: u32,
    /// 每 N tick 文化灌注（参数扩散）一次。
    pub sync_every: u32,
    pub sync_alpha: f32,
    /// 个体神经突变噪声。
    pub perturb: f32,
}

/// 行为层旋钮（The Human Box 移植）。
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct BehavCfg {
    /// 初始狼群规模。
    pub wolves: u32,
    /// 狼群再升率 / tick。
    pub wolf_respawn: f32,
    /// 醒者慢轮周期（tick）：每民至少每 N tick 决策一次。
    pub rota: u32,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct TerrCfg {
    /// 每 tick 基础扩张预算。
    pub budget_base: f32,
    /// 人口对扩张预算的加成系数。
    pub budget_pop: f32,
    /// 扩张评分噪声（不规则边界来源）。
    pub noise: f32,
    /// 「先驱触须」产生概率/扩张。
    pub tendril_p: f32,
    /// 触须长度上限。
    pub tendril_len: u32,
    pub claim_cap: f32,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Config {
    pub seed: u64,
    pub world: WorldCfg,
    pub sim: SimCfg,
    pub nn: NnCfg,
    pub terr: TerrCfg,
    pub behav: BehavCfg,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            seed: 42,
            world: WorldCfg {
                width: 256,
                height: 160,
                sea_level: 0.45,
                island: 0.6,
                rivers: 26,
                warp: 0.35,
            },
            sim: SimCfg {
                tribes: 8,
                agents_per_tribe: 26,
                agent_cap: 2048,
                settle_cap: 288,
                lifespan: 260.0,
                fertility: 0.02,
                metabolism: 0.010,
                move_speed: 1.3,
                innov_base: 0.00045,
                war_heat: 0.05,
                war_decay: 0.988,
                trade_every: 8,
                trade_range: 24.0,
                secede_p: 0.0005,
                famine_p: 0.00025,
            },
            nn: NnCfg {
                hid1: 24,
                hid2: 16,
                settle_in: 12,
                settle_hid: 14,
                civ_in: 10,
                civ_hid: 12,
                lr: 0.008,
                gamma: 0.9,
                entropy: 0.02,
                v_coef: 0.5,
                wm_coef: 0.25,
                sigma: 0.55,
                batch: 48,
                epochs: 2,
                replay: 3072,
                train_every: 12,
                sync_every: 28,
                sync_alpha: 0.22,
                perturb: 0.012,
            },
            terr: TerrCfg {
                budget_base: 0.65,
                budget_pop: 0.02,
                noise: 0.55,
                tendril_p: 0.05,
                tendril_len: 26,
                claim_cap: 1.0,
            },
            behav: BehavCfg {
                wolves: 18,
                wolf_respawn: 0.005,
                rota: 64,
            },
        }
    }
}
