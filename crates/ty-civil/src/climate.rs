//! 天时：世纪尺度气候周期（纯涌现压力源，非剧本）。
//!
//! 机制：气候相位 = 主谐波 + 次谐波（相位由种子 FNV 派生，确定可复现），
//! 周期 3200 tick ≈ 800 年。相位 > 0.62 为暖纪、< 0.38 为寒纪、其间为平纪。
//!
//! 涌现链路（无脚本干预）：
//! - 寒纪 → 食物复生 ×0.55（草木生养迟滞）→ 饥压 → 徙民、争邑、游牧南压；
//! - 暖纪 → 复生 ×1.25 → 人丁滋长、聚落扩张；
//! - 寒纪狼饥 → 狼袭伤 +（相位差 × 0.7），边地伤亡重；
//! - 纪元更替入史记（创世类异象）。
//!
//! 气候态为 (tick, seed) 之纯函数：存档重载天然一致，无需序列化。

use crate::sim::Sim;

/// 气候周期（tick）：3200 tick ≈ 800 年（4 tick = 1 年）。
pub const CLIMATE_PERIOD: f32 = 3200.0;
/// 暖纪相位阈值。
pub const WARM_AT: f32 = 0.62;
/// 寒纪相位阈值。
pub const COLD_AT: f32 = 0.38;
/// 气候检测节拍（tick）。
const CLIMATE_CHECK: u32 = 32;

/// 气候纪元。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClimateState {
    /// 寒纪：生养迟滞，狼饥南压。
    Cold,
    /// 平纪。
    Mid,
    /// 暖纪：草木丰沛。
    Warm,
}

impl ClimateState {
    pub fn name(self) -> &'static str {
        match self {
            ClimateState::Cold => "寒纪",
            ClimateState::Mid => "平纪",
            ClimateState::Warm => "暖纪",
        }
    }
    /// 数值编码（-1 寒 / 0 平 / 1 暖，对外 ABI）。
    pub fn as_i8(self) -> i8 {
        match self {
            ClimateState::Cold => -1,
            ClimateState::Mid => 0,
            ClimateState::Warm => 1,
        }
    }
}

/// 天时（相位派生自种子，不动主 rng 序列——不扰既有随机流）。
#[derive(Clone)]
pub struct Climate {
    /// 主谐波相位。
    p1: f32,
    /// 次谐波相位（破对称）。
    p2: f32,
    /// 当前纪元（转换检测）。
    pub state: ClimateState,
}

impl Climate {
    pub fn new(seed: u64) -> Self {
        let h = crate::behavior::fnv1a(&seed.to_le_bytes());
        let p1 = (h & 0xffff) as f32 / 65536.0 * std::f32::consts::TAU;
        let p2 = ((h >> 16) & 0xffff) as f32 / 65536.0 * std::f32::consts::TAU;
        Climate {
            p1,
            p2,
            state: ClimateState::Mid,
        }
    }

    /// 气候相位 [0,1]：0 = 极寒，1 = 极暖。
    #[inline]
    pub fn phase(&self, tick: u32) -> f32 {
        use std::f32::consts::TAU;
        let t = tick as f32;
        let m = (TAU * t / CLIMATE_PERIOD + self.p1).sin();
        let s = (TAU * 2.0 * t / CLIMATE_PERIOD + self.p2).sin();
        (0.5 + 0.5 * (0.78 * m + 0.22 * s)).clamp(0.0, 1.0)
    }

    /// 纪元判定。
    pub fn state_of(&self, tick: u32) -> ClimateState {
        let p = self.phase(tick);
        if p > WARM_AT {
            ClimateState::Warm
        } else if p < COLD_AT {
            ClimateState::Cold
        } else {
            ClimateState::Mid
        }
    }

    /// 食物复生乘数：寒 0.55 × 平 0.9 × 暖 1.25。
    #[inline]
    pub fn regen_mult(&self, tick: u32) -> f32 {
        0.55 + 0.70 * self.phase(tick)
    }

    /// 狼凶猛乘数：寒纪相位 0 → ×1.266，暖纪 1。
    #[inline]
    pub fn wolf_mult(&self, tick: u32) -> f32 {
        1.0 + (COLD_AT - self.phase(tick)).max(0.0) * 0.7
    }
}

impl Sim {
    /// 天时节拍（每 32 tick）：纪元更替 → 记史。
    pub fn climate_tick(&mut self) {
        let now = self.climate.state_of(self.tick);
        if now != self.climate.state {
            let y = self.year();
            let (was, txt) = match now {
                ClimateState::Cold => (
                    self.climate.state.name(),
                    format!("{} 年，寒纪至，草木迟滞，狼饥南压。", y),
                ),
                ClimateState::Mid => (self.climate.state.name(), format!("{} 年，天时归平。", y)),
                ClimateState::Warm => (
                    self.climate.state.name(),
                    format!("{} 年，暖纪至，万物滋长。", y),
                ),
            };
            let _ = was;
            self.climate.state = now;
            chronicle!(self, 0, 2, 0, 0, -1, "{}", txt);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn climate_at(seed: u64, tick: u32) -> f32 {
        Climate::new(seed).phase(tick)
    }

    /// 确定性：同种子同 tick 相位恒同。
    #[test]
    fn test_climate_deterministic() {
        let a = Climate::new(42);
        assert_eq!(a.phase(1234), Climate::new(42).phase(1234));
        // 不同种子相位分布散（非退化）
        let mut seen = std::collections::HashSet::new();
        for s in 0..64u64 {
            seen.insert(climate_at(s, 0).to_bits());
        }
        assert!(seen.len() > 32, "种子应产生多样相位");
    }

    /// 周期性：相位在长程中必经寒与暖（涌现压力源存在）。
    #[test]
    fn test_climate_cycle_spans_states() {
        let c = Climate::new(42);
        let mut cold = false;
        let mut warm = false;
        for t in 0..3200u32 {
            match c.state_of(t) {
                ClimateState::Cold => cold = true,
                ClimateState::Warm => warm = true,
                ClimateState::Mid => {}
            }
        }
        assert!(cold && warm, "一个周期内寒暖皆至");
        // 复生乘数边界
        let (mn, mx) = (c.regen_mult(0).min(c.regen_mult(1600)), 0.0);
        let _ = mx;
        assert!(mn < 1.25 && mn > 0.54);
        // 狼凶猛：暖纪不增
        assert!((c.wolf_mult(0) >= 1.0) && (c.wolf_mult(0) < 1.27));
    }
}
