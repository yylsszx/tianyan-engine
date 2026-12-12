//! 心灵：意图状态机 + 感知键 Q 表 + 心声。

use crate::behavior::{Purpose, Q_ROWS_CAP, N_ACT};
use std::collections::BTreeMap;

/// FNV-1a 64（确定性、跨平台稳定）：感知键字符串 → u64。
#[inline]
pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x1000_0000_01b3);
    }
    h
}

/// 意图：去某处、到而作某事。跨 tick 持存，可被更高优先级否决。
#[derive(Clone, Debug)]
pub struct Intent {
    pub purpose: Purpose,
    /// 目标格。
    pub target: (i32, i32),
    /// 到达半径。
    pub reach: i32,
    /// 到达动作（0..N_ACT，255 = 无）。
    pub arrive: u8,
    /// 截止 tick。
    pub until: u32,
    /// 到达后停留（tick）。
    pub stays: u32,
}

/// 心声（内嵌定长 UTF-8，免分配）。
#[derive(Clone)]
pub struct ThoughtBuf {
    buf: [u8; 24],
    len: u8,
}

impl Default for ThoughtBuf {
    fn default() -> Self {
        ThoughtBuf { buf: [0; 24], len: 0 }
    }
}

impl ThoughtBuf {
    pub fn set(&mut self, text: &str) {
        let b = text.as_bytes();
        let n = b.len().min(24);
        self.buf.fill(0);
        self.buf[..n].copy_from_slice(&b[..n]);
        self.len = n as u8;
    }
    pub fn get(&self) -> String {
        String::from_utf8_lossy(&self.buf[..self.len as usize]).into_owned()
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len as usize]
    }
}

/// 一行 Q 值（感知键 → 38 动作价值；键为 FNV-1a 哈希的 u64）。
#[derive(Clone)]
pub struct QRow {
    pub key: u64,
    pub q: Vec<f32>,
    /// 尝试计数（新颖度判断）。
    pub tried: u32,
}

/// 个体 Q 表（感知键 → 行）。行数上限 Q_ROWS_CAP，超出按最大 Q 裁剪。
#[derive(Clone, Default)]
pub struct QTable {
    pub rows: Vec<QRow>,
    pub hits: u32,
}

impl QTable {
    pub fn row_mut(&mut self, key: u64) -> &mut QRow {
        if let Some(p) = self.rows.iter().position(|r| r.key == key) {
            return &mut self.rows[p];
        }
        self.rows.push(QRow {
            key,
            q: vec![0.0; N_ACT],
            tried: 0,
        });
        if self.rows.len() > Q_ROWS_CAP {
            // 裁剪：除当前行外，保留最大 Q 之和的前 Q_ROWS_CAP-1 行
            self.rows.sort_by(|a, b| {
                b.q.iter().fold(0.0f32, |acc, x| acc.max(*x))
                    .partial_cmp(&a.q.iter().fold(0.0f32, |acc, x| acc.max(*x)))
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            self.rows.truncate(Q_ROWS_CAP);
        }
        self.rows.last_mut().unwrap()
    }

    pub fn row(&self, key: u64) -> Option<&QRow> {
        self.rows.iter().find(|r| r.key == key)
    }

    pub fn best_value(&self, key: u64) -> f32 {
        self.row(key)
            .map(|r| r.q.iter().cloned().fold(f32::MIN, f32::max))
            .unwrap_or(0.0)
    }

    /// ε-贪心选择：返回动作。novelty：未试动作带种子分。
    pub fn greedy(&self, key: u64, eps: f32, rng: &mut ty_core::rng::Rng, pool: &[u8]) -> Option<u8> {
        let row = self.row(key)?;
        let mut best_a = pool[0];
        let mut best_v = f32::MIN;
        for &a in pool {
            let v = row.q[a as usize];
            if v > best_v + 1e-9 {
                best_v = v;
                best_a = a;
            }
        }
        // 平局随机取样（水库抽样）
        let ties: Vec<u8> = pool
            .iter()
            .copied()
            .filter(|&a| (row.q[a as usize] - best_v).abs() < 1e-9)
            .collect();
        if !ties.is_empty() {
            best_a = ties[rng.int(ties.len())];
        }
        Some(best_a)
    }
}

/// 心灵：意图 + Q 表 + 待完成的转移（Q 学习）。
#[derive(Clone, Default)]
pub struct Mind {
    pub intent: Option<Intent>,
    pub q: QTable,
    /// 上一感知键（用于 Q 更新；0 = 尚无）。
    pub last_key: u64,
    /// 上一动作。
    pub last_a: u8,
    /// 悬而未决的奖励（逐 tick 累积，于下次决策时结算）。
    pub pending_r: f32,
    /// 该 (key, act) 是否首试。
    pub first_try: bool,
}

impl Mind {
    pub fn set_thought_of(&self) {}
}

/// 部落民俗池（L0 联邦：个体经验自下而上汇聚，再自上而下扩散）。
/// 键为感知键哈希（u64）；BTreeMap 保序 —— std HashMap 每进程迭代序随机，会破坏同种子跨进程确定性。
#[derive(Clone, Default)]
pub struct Customs {
    pub pool: BTreeMap<u64, Vec<f32>>,
    /// 汇聚代数。
    pub gen: u32,
}

impl Customs {
    /// 从成员 Q 表汇聚民俗（加权平均，权重 = 行命中）。
    pub fn pool_from(&mut self, members: &[&Mind]) {
        let mut acc: BTreeMap<u64, (Vec<f32>, f32)> = BTreeMap::new();
        for m in members {
            for row in &m.q.rows {
                let e = acc.entry(row.key).or_insert_with(|| (vec![0.0; N_ACT], 0.0));
                let w = 1.0 + row.tried as f32 * 0.25;
                for k in 0..N_ACT {
                    e.0[k] += row.q[k] * w;
                }
                e.1 += w;
            }
        }
        for (k, (sum, w)) in acc {
            let pooled = if w > 0.0 {
                sum.iter().map(|v| v / w).collect::<Vec<f32>>()
            } else {
                sum
            };
            self.pool.insert(k, pooled);
        }
        self.gen += 1;
        // 民俗池行数上限（同个体）
        if self.pool.len() > Q_ROWS_CAP * 2 {
            let mut keys: Vec<(u64, f32)> = self
                .pool
                .iter()
                .map(|(k, v)| (*k, v.iter().fold(0.0f32, |a, x| a.max(*x))))
                .collect();
            keys.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            keys.truncate(Q_ROWS_CAP * 2);
            let keep: std::collections::BTreeSet<u64> = keys.into_iter().map(|(k, _)| k).collect();
            self.pool.retain(|k, _| keep.contains(k));
        }
    }

    /// 民俗扩散：成员未见过的行以 0.8 系数植入，见过的向民俗轻靠。
    pub fn diffuse(&self, m: &mut Mind) {
        for (k, v) in &self.pool {
            if let Some(row) = m.q.rows.iter_mut().find(|r| &r.key == k) {
                for i in 0..N_ACT {
                    row.q[i] += (v[i] - row.q[i]) * 0.10;
                }
            } else if m.q.rows.len() < Q_ROWS_CAP {
                m.q.rows.push(crate::behavior::mind::QRow {
                    key: k.clone(),
                    q: v.iter().map(|x| x * 0.8).collect(),
                    tried: 1,
                });
            }
        }
    }
}
