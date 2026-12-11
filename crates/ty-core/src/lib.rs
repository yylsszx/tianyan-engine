//! 天演核心库（ty-core）
//!
//! 提供整个研究引擎共用的基础设施：
//! - [`rng`]：确定性随机数（xoshiro256** + SplitMix64 初始化）
//! - [`noise`]：值噪声、FBM 分形噪声、山脊噪声（地形生成用）
//! - [`mathf`]：数值工具（softmax / 熵 / 基尼）
//! - [`config`]：全引擎可调参数（对外完全开放）

pub mod config;
pub mod mathf;
pub mod noise;
pub mod rng;

/// 稳定 64 位哈希（FNV-1a 变体）。
pub fn hash64(mut x: u64) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for _ in 0..8 {
        h ^= x & 0xff;
        h = h.wrapping_mul(0x100000001b3);
        x >>= 8;
    }
    h
}

/// 基于若干标量的状态指纹（研究复现/回归测试用）。
pub fn fingerprint(parts: &[f32]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for v in parts {
        let b = v.to_bits();
        h ^= (b & 0xffff) as u64;
        h = h.wrapping_mul(0x100000001b3);
        h ^= ((b >> 16) & 0xffff) as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}
