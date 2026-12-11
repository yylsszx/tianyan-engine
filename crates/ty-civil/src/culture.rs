//! 文化与发明：涌现式知识系统 + 古典命名。

use ty_core::rng::Rng;

/// 发明总数。
pub const N_INV: usize = 20;

/// 发明名（依 id 顺序）。
pub const INV_NAMES: [&str; N_INV] = [
    "火", "石", "陶", "弓", "犁", "字", "历", "舟", "帛", "冶", "医", "律", "祀典", "井", "城",
    "货币", "纸", "铁犁", "谶纬", "象数",
];

/// 发明前置（id 依赖）。
pub const INV: [(u8, &[u8]); N_INV] = [
    (0, &[]),        // 火
    (1, &[]),        // 石
    (2, &[0]),       // 陶 ← 火
    (3, &[1]),       // 弓 ← 石
    (4, &[2]),       // 犁 ← 陶
    (5, &[]),        // 字
    (6, &[5]),       // 历 ← 字
    (7, &[]),        // 舟
    (8, &[]),        // 帛
    (9, &[0, 1]),    // 冶 ← 火+石
    (10, &[5]),      // 医 ← 字
    (11, &[5]),      // 律 ← 字
    (12, &[5]),      // 祀典 ← 字
    (13, &[2]),      // 井 ← 陶
    (14, &[9, 11]),  // 城 ← 冶+律
    (15, &[5, 8]),   // 货币 ← 字+帛
    (16, &[5]),      // 纸 ← 字
    (17, &[9, 4]),   // 铁犁 ← 冶+犁
    (18, &[12]),     // 谶纬 ← 祀典
    (19, &[6, 5]),   // 象数 ← 历+字
];

/// 由已掌握技术位掩码计算文明综合乘数。
#[derive(Clone, Debug)]
pub struct TechFx {
    pub food: f32,
    pub mil: f32,
    pub trade_range: f32,
    pub trade_gain: f32,
    pub health: f32,
    pub spread: f32,
    pub war_heat_mul: f32,
    pub meaning_decay: f32,
    pub innov: f32,
    pub popcap: f32,
}

impl Default for TechFx {
    fn default() -> Self {
        TechFx {
            food: 1.0,
            mil: 1.0,
            trade_range: 1.0,
            trade_gain: 1.0,
            health: 1.0,
            spread: 1.0,
            war_heat_mul: 1.0,
            meaning_decay: 1.0,
            innov: 1.0,
            popcap: 1.0,
        }
    }
}

pub fn tech_fx(mask: u64) -> TechFx {
    let mut f = TechFx::default();
    let has = |i: u8| mask & (1u64 << i) != 0;
    if has(0) {
        f.food *= 1.08;
        f.mil *= 1.05;
    }
    if has(1) {
        f.mil *= 1.1;
    }
    if has(2) {
        f.food *= 1.08;
    }
    if has(3) {
        f.mil *= 1.18;
    }
    if has(4) {
        f.food *= 1.22;
    }
    if has(5) {
        f.spread *= 1.5;
    }
    if has(6) {
        f.food *= 1.1;
    }
    if has(7) {
        f.trade_range += 9.0;
    }
    if has(8) {
        f.trade_gain *= 1.2;
    }
    if has(9) {
        f.mil *= 1.25;
    }
    if has(10) {
        f.health *= 1.5;
    }
    if has(11) {
        f.war_heat_mul *= 0.7;
    }
    if has(12) {
        f.meaning_decay *= 0.7;
    }
    if has(13) {
        f.health *= 1.15;
    }
    if has(14) {
        f.mil *= 1.3;
        f.popcap *= 1.15;
    }
    if has(15) {
        f.trade_gain *= 1.4;
    }
    if has(16) {
        f.spread *= 1.4;
    }
    if has(17) {
        f.food *= 1.3;
    }
    if has(18) {
        f.meaning_decay *= 0.85;
        f.war_heat_mul *= 1.15;
    }
    if has(19) {
        f.innov *= 1.3;
    }
    f
}

// —— 古典命名 ——

const PREFIX: [&str; 12] = ["青", "玄", "赤", "白", "苍", "黄", "丹", "墨", "金", "碧", "绛", "缟"];
const BODY: [&str; 12] = ["原", "丘", "泽", "山", "川", "云", "霄", "汀", "崖", "渊", "隰", "岱"];
const SETTLE_SUFFIX: [&str; 6] = ["邑", "城", "关", "埠", "聚", "落"];

/// 生成邦国名（两字古典风）。
pub fn civ_name(rng: &mut Rng, taken: &[String]) -> String {
    for _ in 0..40 {
        let n = format!("{}{}", PREFIX[rng.int(12)], BODY[rng.int(12)]);
        if !taken.contains(&n) {
            return n;
        }
    }
    format!("{}{}", PREFIX[rng.int(12)], BODY[rng.int(12)])
}

/// 生成聚落名。
pub fn settle_name(rng: &mut Rng, taken: &[String]) -> String {
    for _ in 0..40 {
        let n = format!(
            "{}{}{}",
            PREFIX[rng.int(12)],
            BODY[rng.int(12)],
            SETTLE_SUFFIX[rng.int(6)]
        );
        if !taken.contains(&n) {
            return n;
        }
    }
    format!("{}之野", BODY[rng.int(12)])
}

/// 文化向量距离。
pub fn culture_dist(a: &[f32; 6], b: &[f32; 6]) -> f32 {
    let mut s = 0.0f32;
    for i in 0..6 {
        s += (a[i] - b[i]).abs();
    }
    s / 6.0
}
