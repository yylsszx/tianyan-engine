//! ty-neural 真实性验证：
//! 1. 解析梯度 vs 数值有限差分梯度（证明反向传播正确）
//! 2. XOR 收敛（监督回归）
//! 3. 正弦函数回归（监督回归）
//! 4. 多臂老虎机 RL 收敛（策略学习）
//! 5. 世界模型损失随训练下降（自监督回归）
//! 6. 同 seed 权重确定性

use crate::mlp::{Act, Mlp};
use crate::net::{AcNet, Hp, Trans};
use ty_core::rng::Rng;

fn mse_loss(m: &Mlp, x: &[f32], t: &[f32]) -> f32 {
    let y = m.forward(x);
    let mut s = 0.0;
    for (a, b) in y.iter().zip(t.iter()) {
        s += (a - b) * (a - b);
    }
    s / y.len() as f32
}

/// 有限差分校验 Mlp 反向传播的解析梯度。
#[test]
fn test_gradient_finite_difference() {
    let mut rng = Rng::new(7);
    let mut m = Mlp::new(&[2, 5, 3, 1], Act::Tanh, &mut rng);
    let x = [0.37f32, -0.81f32];
    let t = [0.6f32];
    // 前向 + 反向
    m.zero_grad();
    let mut cache = Vec::new();
    let y = m.forward_cache(&x, &mut cache);
    let dy = vec![(y[0] - t[0]) * 2.0];
    m.backward(&cache, &dy);
    // 数值梯度抽检（第一层与最后层各取若干权重）
    let eps = 1e-3f32;
    let mut probes: Vec<(usize, usize, f32)> = Vec::new(); // (layer, weight_idx, analytic)
    for probe in [(0usize, 3usize), (0, 7), (1, 0), (2, 2)] {
        let analytic = m.linears[probe.0].gw[probe.1];
        probes.push((probe.0, probe.1, analytic));
    }
    for (li, wi, analytic) in probes {
        let orig = m.linears[li].w[wi];
        m.linears[li].w[wi] = orig + eps;
        let lp = mse_loss(&m, &x, &t);
        m.linears[li].w[wi] = orig - eps;
        let lm = mse_loss(&m, &x, &t);
        m.linears[li].w[wi] = orig;
        let numeric = (lp - lm) / (2.0 * eps);
        let err = (numeric - analytic).abs();
        let denom = numeric.abs().max(analytic.abs()).max(1e-3);
        assert!(
            err / denom < 0.05,
            "梯度不匹配 layer={} w={} analytic={} numeric={}",
            li,
            wi,
            analytic,
            numeric
        );
    }
}

/// XOR：真实学习能力的经典证明。
#[test]
fn test_xor_converges() {
    let mut rng = Rng::new(11);
    let mut m = Mlp::new(&[2, 8, 1], Act::Tanh, &mut rng);
    let data = [
        ([0.0f32, 0.0], [0.0f32]),
        ([0.0, 1.0], [1.0]),
        ([1.0, 0.0], [1.0]),
        ([1.0, 1.0], [0.0]),
    ];
    let lr = 0.05f32;
    for t in 1..=900 {
        m.zero_grad();
        for (x, ty) in &data {
            let mut cache = Vec::new();
            let y = m.forward_cache(x, &mut cache);
            let dy = vec![(y[0] - ty[0]) * 2.0 / 4.0]; // MSE mean
            m.backward(&cache, &dy);
        }
        m.adam(lr, t, 1.0, 0.0);
    }
    let loss = data.iter().map(|(x, t)| mse_loss(&m, x, t)).sum::<f32>() / 4.0;
    assert!(loss < 0.05, "XOR 未收敛，loss={}", loss);
}

/// 正弦回归：连续函数拟合。
#[test]
fn test_sine_regression() {
    let mut rng = Rng::new(13);
    let mut m = Mlp::new(&[1, 16, 1], Act::Tanh, &mut rng);
    let mut data = Vec::new();
    for i in 0..41 {
        let x = -1.0f32 + 2.0 * i as f32 / 40.0;
        data.push(([x], [(x * 3.14159f32).sin() * 0.9]));
    }
    let lr = 0.01f32;
    for t in 1..=4000 {
        m.zero_grad();
        for (x, ty) in &data {
            let mut cache = Vec::new();
            let y = m.forward_cache(x, &mut cache);
            let dy = vec![(y[0] - ty[0]) * 2.0 / 41.0];
            m.backward(&cache, &dy);
        }
        m.adam(lr, t, 1.0, 0.0);
    }
    let loss = data.iter().map(|(x, t)| mse_loss(&m, x, t)).sum::<f32>() / 41.0;
    assert!(loss < 0.02, "正弦回归未收敛，loss={}", loss);
}

/// 多臂老虎机：策略梯度学会选最优臂。
#[test]
fn test_bandit_rl() {
    let mut rng = Rng::new(17);
    let mut net = AcNet::new(3, &[16], 3, 0, &mut rng);
    let hp = Hp {
        lr: 0.02,
        gamma: 0.9,
        entropy: 0.01,
        v_coef: 0.5,
        wm_coef: 0.2,
        sigma: 0.5,
    };
    let obs = vec![0.5f32, 0.5, 0.5];
    let rew_of = [0.1f32, 0.45, 0.95];
    let mut wm_first = None;
    let mut wm_last = 0.0f32;
    for ep in 0..1500 {
        let out = net.act(&obs, &mut rng);
        let rew = rew_of[out.a] + rng.normal() * 0.03;
        let tr = Trans {
            obs: obs.clone(),
            act: out.a,
            cont: vec![],
            logp: out.logp,
            rew,
            next: obs.clone(),
            done: 1.0,
        };
        let st = net.train(&[tr], &hp);
        if ep == 0 {
            wm_first = Some(st.wm);
        }
        wm_last = st.wm;
    }
    let e = net.eval(&obs);
    assert!(
        e.probs[2] > 0.5,
        "策略未学到最优臂：p={:?}",
        e.probs
    );
    assert!(
        wm_last < wm_first.unwrap(),
        "世界模型损失未下降：{} -> {}",
        wm_first.unwrap(),
        wm_last
    );
}

/// 权重确定性：同一 seed 两次构造完全一致。
#[test]
fn test_deterministic_init() {
    let mut r1 = Rng::new(99);
    let mut r2 = Rng::new(99);
    let a = AcNet::new(14, &[24, 16], 8, 2, &mut r1);
    let b = AcNet::new(14, &[24, 16], 8, 2, &mut r2);
    let ea = a.export_params();
    let eb = b.export_params();
    for (x, y) in ea.iter().zip(eb.iter()) {
        assert_eq!(x.to_bits(), y.to_bits());
    }
}
