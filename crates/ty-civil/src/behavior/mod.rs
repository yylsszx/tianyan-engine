//! 天演行为层：The Human Box（MIT, thehumanbox.com）民行为模型之全量复刻。
//!
//! 结构与源项目一致：
//! 1. **硬编码生存反射级联**（渴→饥→庇→夜→惧，数十层优先级）；
//! 2. **感知键 Q 表学习**（ε-贪心 + 个体经验 + 部落民俗池）；
//! 3. **意图状态机**（去某处、到而作某事，可被更高优先级否决）；
//! 4. **空间记忆**（食/水/险三图，随时间衰减）；
//! 5. **秉性 × 手艺 × 情绪 × 血缘社交**（孤独/悲恸/惧/孕/哺）；
//! 6. **昼夜作息**（作-食-工-聚-眠五段）。
//!
//! 所有数值按 The Human Box 源码常数移植（依昼夜长度等比缩放）。

pub mod act;
pub mod animals;
pub mod choose;
pub mod memory;
pub mod mind;
pub mod mortality;
pub mod social;
pub mod vitals;

pub use animals::Wolf;
pub use mind::{Customs, Intent, Mind, QTable, ThoughtBuf, fnv1a};

// ============ 时制 ============

/// 一昼夜（tick）。The Human Box 为 600，天演地小程密，取 300。
pub const DAY: u32 = 300;
/// 夜起（昼内时刻）。
pub const NIGHT_AT: u32 = 210;
/// 拂晓（昼内时刻 0..15 渐明）。
pub const DAWN_AT: u32 = 15;
/// 工时窗（30..210）。
pub const WORK_FROM: u32 = 30;
pub const WORK_TO: u32 = 210;
/// 食时（135..165）。
pub const MEAL_FROM: u32 = 135;
pub const MEAL_TO: u32 = 165;
/// 夕聚（210..255：篝火之会）。
pub const EVENING_FROM: u32 = 210;
pub const EVENING_TO: u32 = 255;

/// 幼年截止（tick）。
pub const CHILD_AGE: f32 = 225.0;
/// 成年可育门槛（tick）。
pub const ADULT_AGE: f32 = 225.0;
/// 孕期（tick）：THB 1200/600-tick 昼 → 300-tick 昼等比。
pub const PREGNANCY: u32 = 600;
/// 哺乳增益持续（tick）。
pub const NURSE_UNTIL: f32 = 450.0;

/// 视野（格）。
pub const SIGHT: i32 = 8;
/// 野外暮归可达半径。
pub const NIGHT_HOME_REACH: i32 = 16;
/// 记忆可达（去而未至者仍可信）。
pub const KNOWN_SOURCE_REACH: i32 = 90;

// ============ 体液常数（The Human Box 移植） ============

/// 每 tick 饥耗（依 300-tick 昼缩放自 0.0022）。
pub const HUNGER_PER_TICK: f32 = 0.0044;
/// 每 tick 渴耗。
pub const THIRST_PER_TICK: f32 = 0.0028;
/// 夜间额外饥耗。
pub const NIGHT_HUNGER: f32 = 0.0005;
/// 憩息时健复。
pub const REST_HEALTH: f32 = 0.0010;
/// 食tile进食恢复。
pub const EAT_GAIN: f32 = 0.35;
/// 自动进食恢复。
pub const AUTO_EAT: f32 = 0.30;
/// 自动饮水恢复。
pub const AUTO_DRINK: f32 = 0.18;
/// 食tile肥力损耗。
pub const EAT_FERT_COST: f32 = 0.07;
/// 睡眠债上限内惩罚。
pub const SLEEP_DEBT_DRAIN: f32 = 0.0004;

// ============ 动作表（38 项 · The Human Box 基础动作集移植） ============

/// 动作总数。
pub const N_ACT: usize = 38;
/// 动作名（对外展示）。
pub const ACT_NAMES: [&str; N_ACT] = [
    "北行", "南行", "西行", "东行", "西北行", "东北行", "西南行", "东南行", // 0-7 八向步
    "觅食",    // 8 食tile就食
    "汲水",    // 9 水畔就饮
    "示食",    // 10 呼亲就食
    "警声",    // 11 遇险示警
    "挑衅",    // 12 挑战生人
    "授艺",    // 13 传艺于亲
    "采薪",    // 14 拾薪草
    "燃火",    // 15 燃篝火
    "整衣",    // 16 梳妆
    "憩息",    // 17 憩息
    "凿井",    // 18 沙地凿井
    "采薇",    // 19 采薇于野
    "舞雩",    // 20 篝火而舞
    "弦歌",    // 21 弦歌
    "静思",    // 22 独坐静思
    "藏粮",    // 23 输粮入仓
    "眺望",    // 24 登眺四望
    "划界",    // 25 立石划界
    "采石",    // 26 就石而采
    "斫木",    // 27 斫木（需刃）
    "渔猎",    // 28 临水渔猎
    "掊石",    // 29 掊石于岩
    "植树",    // 30 植树
    "辟地",    // 31 辟地
    "掘根",    // 32 草地掘根
    "交易",    // 33 赴市交易（输纳聚落）
    "礼祀",    // 34 礼祀
    "戍守",    // 35 戍守望
    "探赜",    // 36 探赜索隐
    "筑居",    // 37 筑居立邑
];

/// 八向步位移。
pub const DIR8: [(f32, f32); 8] = [
    (0.0, -1.0),  // 北
    (0.0, 1.0),   // 南
    (-1.0, 0.0),  // 西
    (1.0, 0.0),   // 东
    (-1.0, -1.0), // 西北
    (1.0, -1.0),  // 东北
    (-1.0, 1.0),  // 西南
    (1.0, 1.0),   // 东南
];

/// 到达释义（意图到达后的心声）。
pub const ARRIVE_THOUGHT: [(u8, &str); 6] = [
    (8, "至沃野乃食"),
    (9, "至水泽乃饮"),
    (14, "至林间乃拾薪"),
    (27, "至林中乃斫木"),
    (29, "至石场乃掊石"),
    (33, "至市乃交易"),
];

// ============ 秉性 ============

/// 六维秉性（0.1..0.9，天定 + 遗传混合突变）。
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Traits {
    pub curiosity: f32,
    pub aggression: f32,
    pub fear: f32,
    pub memory_strength: f32,
    pub social: f32,
    pub resilience: f32,
}

impl Traits {
    /// 部落奠基秉性：N(0.5, 0.2)。
    pub fn roll(rng: &mut ty_core::rng::Rng) -> Traits {
        let n = |rng: &mut ty_core::rng::Rng| (rng.normal() * 0.2 + 0.5).clamp(0.1, 0.9);
        Traits {
            curiosity: n(rng),
            aggression: n(rng),
            fear: n(rng),
            memory_strength: n(rng),
            social: n(rng),
            resilience: n(rng),
        }
    }

    /// 遗传：父母混合 + σ=0.07 突变。
    pub fn inherit(a: &Traits, b: &Traits, rng: &mut ty_core::rng::Rng) -> Traits {
        let mix = |x: f32, y: f32, rng: &mut ty_core::rng::Rng| {
            let m = x * 0.5 + y * 0.5 + (rng.f01() - 0.5) * 0.14;
            m.clamp(0.1, 0.9)
        };
        Traits {
            curiosity: mix(a.curiosity, b.curiosity, rng),
            aggression: mix(a.aggression, b.aggression, rng),
            fear: mix(a.fear, b.fear, rng),
            memory_strength: mix(a.memory_strength, b.memory_strength, rng),
            social: mix(a.social, b.social, rng),
            resilience: mix(a.resilience, b.resilience, rng),
        }
    }
}

/// 手艺名。
pub const SKILL_NAMES: [&str; 6] = ["采", "斫", "圃", "渔", "兵", "医"];
/// 手艺动作映射（动作 → 手艺索引）。
pub const fn skill_of_act(act: u8) -> Option<usize> {
    match act {
        14 | 19 | 32 => Some(0), // 采薪/采薇/掘根 → 采
        27 | 31 => Some(1),      // 斫木/辟地 → 斫
        23 | 30 => Some(2),      // 藏粮/植树 → 圃
        28 => Some(3),           // 渔猎 → 渔
        12 | 35 => Some(4),      // 挑衅/戍守 → 兵
        _ => None,
    }
}
/// 手艺纯熟对成功率的加成。
pub const PRACTICE_RATE: f32 = 0.012;
/// 门类熟练阈值：0.35 识手 / 0.65 熟手 / 0.9 宗师。
pub const SKILL_HANDY: f32 = 0.35;
pub const SKILL_SKILLED: f32 = 0.65;
pub const SKILL_MASTER: f32 = 0.9;

/// 记忆上限。
pub const FOOD_MEM_CAP: usize = 12;
pub const WATER_MEM_CAP: usize = 8;
pub const DANGER_MEM_CAP: usize = 6;
/// 记忆衰减 / tick。
pub const MEM_DECAY: f32 = 0.995;

/// 感知键 Q 行数上限（超出按最大 Q 裁剪）。
pub const Q_ROWS_CAP: usize = 48;

// ============ 意图 ============

/// 意图目的（The Human Box Purpose 全移植）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Purpose {
    Water,
    Food,
    Shelter,
    Home,
    Wood,
    Stone,
    Work,
    Duty,
    Company,
    Roam,
    Play,
}

impl Purpose {
    /// 昼间劳作类（工时不可为乐而废）。
    pub fn is_leisure(&self) -> bool {
        matches!(self, Purpose::Play | Purpose::Roam | Purpose::Company)
    }
    /// 夜可行类。
    pub fn fits_night(&self) -> bool {
        matches!(
            self,
            Purpose::Home | Purpose::Shelter | Purpose::Water | Purpose::Food
        )
    }
    pub fn name(&self) -> &'static str {
        match self {
            Purpose::Water => "就水",
            Purpose::Food => "就食",
            Purpose::Shelter => "觅庇",
            Purpose::Home => "归家",
            Purpose::Wood => "求薪",
            Purpose::Stone => "求石",
            Purpose::Work => "赴工",
            Purpose::Duty => "当值",
            Purpose::Company => "寻伴",
            Purpose::Roam => "漫游",
            Purpose::Play => "嬉戏",
        }
    }
}

/// 工作计划（聚落指派）。
#[derive(Clone)]
pub struct Plan {
    pub action: u8,
    /// 工位格。
    pub spot: u32,
    pub until: u32,
}