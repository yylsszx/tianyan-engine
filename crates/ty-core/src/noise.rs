//! 值噪声与分形噪声（确定性，无浮点环境依赖）。

use crate::rng::Rng;

/// 整数格点哈希 → [0,1)。
#[inline]
pub fn hash2(x: i32, y: i32, seed: u64) -> f32 {
    let mut h = (x as u64).wrapping_mul(0x9E3779B97F4A7C15)
        ^ (y as u64).wrapping_mul(0xC2B2AE3D27D4EB4F)
        ^ seed.wrapping_mul(0x165667B19E3779F9);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85EBCA6B2E582DB5);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC4A7E9F5A27DBB97);
    h ^= h >> 16;
    ((h & 0xFFFF_FFFF) as f32) / 4294967296.0
}

#[inline]
fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// 二维值噪声（双线性 + smoothstep 插值），输出 [0,1]。
pub fn value2(x: f32, y: f32, seed: u64) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let fx = smooth(x - xi as f32);
    let fy = smooth(y - yi as f32);
    let a = hash2(xi, yi, seed);
    let b = hash2(xi + 1, yi, seed);
    let c = hash2(xi, yi + 1, seed);
    let d = hash2(xi + 1, yi + 1, seed);
    let top = a + (b - a) * fx;
    let bot = c + (d - c) * fx;
    top + (bot - top) * fy
}

/// 分形布朗运动（FBM），输出约 [0,1]。
pub fn fbm(x: f32, y: f32, seed: u64, octaves: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut freq = 1.0f32;
    let mut norm = 0.0f32;
    for _ in 0..octaves {
        sum += amp * value2(x * freq, y * freq, seed);
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm.max(1e-6)
}

/// 山脊噪声（山脉走向），输出约 [0,1]。
pub fn ridge(x: f32, y: f32, seed: u64, octaves: u32) -> f32 {
    let mut sum = 0.0f32;
    let mut amp = 0.5f32;
    let mut freq = 1.0f32;
    let mut norm = 0.0f32;
    for _ in 0..octaves {
        let v = value2(x * freq, y * freq, seed);
        let r = 1.0 - (2.0 * v - 1.0).abs();
        sum += amp * r * r;
        norm += amp;
        amp *= 0.55;
        freq *= 2.1;
    }
    sum / norm.max(1e-6)
}

/// 在 [0,1) 内抖动采样的候选点（用于非均匀放置）。
pub fn jittered_xy(rng: &mut Rng, n: usize, w: u32, h: u32) -> Vec<(u32, u32)> {
    let mut pts = Vec::with_capacity(n);
    for _ in 0..n {
        let x = (rng.f01() * w as f32) as u32;
        let y = (rng.f01() * h as f32) as u32;
        pts.push((x.min(w - 1), y.min(h - 1)));
    }
    pts
}
