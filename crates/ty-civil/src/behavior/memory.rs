//! 空间记忆：食/水/险三图（随时间衰减），部落险图共享。

use crate::behavior::{DANGER_MEM_CAP, FOOD_MEM_CAP, MEM_DECAY, WATER_MEM_CAP};

/// 个体记忆（食/水/险，格号 + 强度）。
#[derive(Clone, Default)]
pub struct Memories {
    pub food: Vec<(u32, f32)>,
    pub water: Vec<(u32, f32)>,
    pub danger: Vec<(u32, f32)>,
}

impl Memories {
    pub fn push_food(&mut self, cell: u32, v: f32) {
        push_mem(&mut self.food, cell, v, FOOD_MEM_CAP);
    }
    pub fn push_water(&mut self, cell: u32, v: f32) {
        push_mem(&mut self.water, cell, v, WATER_MEM_CAP);
    }
    pub fn push_danger(&mut self, cell: u32, v: f32) {
        push_mem(&mut self.danger, cell, v, DANGER_MEM_CAP);
    }

    /// 衰减（每 tick 调用于醒者；休眠者跳过，代价极低）。
    pub fn decay(&mut self) {
        for m in [&mut self.food, &mut self.water, &mut self.danger] {
            for (_, v) in m.iter_mut() {
                *v *= MEM_DECAY;
            }
            m.retain(|(_, v)| *v > 0.05);
        }
    }

    /// 最优记忆格（紧急度加权：越渴权重越高，险格降权）。
    pub fn best_remembered(&self, kind: u8, x: i32, y: i32, w: i32, h: i32) -> Option<(u32, f32)> {
        let mem = match kind {
            0 => &self.food,
            1 => &self.water,
            _ => &self.danger,
        };
        let mut best: Option<(u32, f32)> = None;
        for &(c, v) in mem {
            let (cx, cy) = ((c as i32) % w, (c as i32) / w);
            let d = ((cx - x).abs() + (cy - y).abs()) as f32;
            let s = v / (1.0 + d * 0.08);
            if best.map(|(_, bv)| s > bv).unwrap_or(true) {
                best = Some((c, s));
            }
        }
        best
    }
}

fn push_mem(v: &mut Vec<(u32, f32)>, cell: u32, val: f32, cap: usize) {
    if let Some(p) = v.iter().position(|&(c, _)| c == cell) {
        v[p].1 = v[p].1.max(val);
        return;
    }
    v.push((cell, val));
    if v.len() > cap {
        // 淘汰最弱
        let mut min_i = 0;
        let mut min_v = f32::MAX;
        for (i, (_, s)) in v.iter().enumerate() {
            if *s < min_v {
                min_v = *s;
                min_i = i;
            }
        }
        v.remove(min_i);
    }
}
