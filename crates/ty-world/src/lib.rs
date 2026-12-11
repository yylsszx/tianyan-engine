//! 天演世界库（ty-world）
//!
//! 程序化生成确定性世界：
//! - 域扭曲 FBM 高度场 + 山脊噪声，岛屿度可调
//! - 纬度温度 + 海拔递减 + 湿度 → 十四生境（古典命名）
//! - 自高峰向下侵蚀的河流
//! - 五行资源场（金/木/水/火/土）——文明的物质基础

pub mod terrain;

pub use terrain::{BiomeInfo, World, BIOMES, N_BIOME};
