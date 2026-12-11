//! 天演神经网络库（ty-neural）
//!
//! 「禁止用模拟，要真实」：本库包含**真实的**矩阵微积分实现——
//! 手写前向传播、反向传播（解析梯度）、Adam 优化器、REINFORCE-with-baseline
//! 策略梯度、连续动作高斯策略、以及自监督世界模型回归头。
//! 没有任何"假装在学习"的数值把戏；`tests` 模块用有限差分校验梯度、
//! 用 XOR/正弦回归/多臂老虎机收敛证明学习真实发生。
//!
//! 三层联邦结构共用同一个 [`net::AcNet`]：
//! - L0 民智（每个文明一份，灌注到每个个体）
//! - L1 落之识（聚落价值网络）
//! - L2 邦国之魂（邦国元网络）

pub mod layer;
pub mod mlp;
pub mod net;
pub mod replay;

pub use layer::Linear;
pub use mlp::{Act, Mlp};
pub use net::{AcNet, ActOut, Hp, TrainStats, Trans};
pub use replay::Replay;

#[cfg(test)]
mod tests;
