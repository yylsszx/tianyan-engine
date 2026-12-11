//! Actor-Critic 网络：策略头 + 连续动作头 + 价值头 + 世界模型回归头，共享主干。
//!
//! 训练信号全部来自**真实梯度**：
//! - 策略：REINFORCE with baseline（优势加权 log-导数）
//! - 连续动作：高斯策略的 μ 梯度
//! - 价值：MSE 回归（TD 目标）
//! - 世界模型：预测下一观测与奖励的 MSE 回归（自监督）

use crate::layer::Linear;
use crate::mlp::{Act, Mlp};
use ty_core::mathf::{entropy, ln_safe, softmax};
use ty_core::rng::Rng;

/// 训练超参数。
#[derive(Clone, Debug)]
pub struct Hp {
    pub lr: f32,
    pub gamma: f32,
    pub entropy: f32,
    pub v_coef: f32,
    pub wm_coef: f32,
    pub sigma: f32,
}

impl Default for Hp {
    fn default() -> Self {
        Hp {
            lr: 0.008,
            gamma: 0.9,
            entropy: 0.02,
            v_coef: 0.5,
            wm_coef: 0.25,
            sigma: 0.55,
        }
    }
}

/// 一条经验转移。
#[derive(Clone, Debug)]
pub struct Trans {
    pub obs: Vec<f32>,
    pub act: usize,
    /// 连续动作（无连续头时为空）。
    pub cont: Vec<f32>,
    pub logp: f32,
    pub rew: f32,
    pub next: Vec<f32>,
    /// 终止标记（死亡等；1 = 终止）。
    pub done: f32,
}

/// 采样输出。
#[derive(Clone, Debug)]
pub struct ActOut {
    pub a: usize,
    pub cont: Vec<f32>,
    pub logp: f32,
    pub value: f32,
    pub probs: Vec<f32>,
}

/// 一轮训练统计（对外全开：UI 直接展示）。
#[derive(Clone, Debug, Default)]
pub struct TrainStats {
    pub pg: f32,
    pub v: f32,
    pub wm: f32,
    pub ent: f32,
    pub gnorm: f32,
    pub n: usize,
}

/// 多头 Actor-Critic 网络。L0/L1/L2 三层联邦共用本结构。
#[derive(Clone, Debug)]
pub struct AcNet {
    pub trunk: Mlp,
    pub pol: Linear,
    pub cont: Linear,
    pub val: Linear,
    pub wm: Linear,
    pub n_act: usize,
    pub n_cont: usize,
    pub obs_n: usize,
    pub t: u32,
}

impl AcNet {
    /// `hid`：主干隐藏层宽度序列（如 &[24, 16]）。
    pub fn new(obs_n: usize, hid: &[usize], n_act: usize, n_cont: usize, rng: &mut Rng) -> Self {
        let mut dims: Vec<usize> = vec![obs_n];
        dims.extend_from_slice(hid);
        let trunk = Mlp::new(&dims, Act::Tanh, rng);
        let last = *hid.last().unwrap_or(&obs_n);
        let cont = Linear::new(last, n_cont.max(1), rng);
        AcNet {
            trunk,
            pol: Linear::new(last, n_act, rng),
            cont,
            val: Linear::new(last, 1, rng),
            wm: Linear::new(last, obs_n + 1, rng),
            n_act,
            n_cont,
            obs_n,
            t: 0,
        }
    }

    /// 采样动作（训练期探索）。
    pub fn act(&self, obs: &[f32], rng: &mut Rng) -> ActOut {
        let h = self.trunk.forward(obs);
        let logits = self.pol.forward_vec(&h);
        let mut p = vec![0.0f32; self.n_act];
        softmax(&logits, &mut p);
        let a = rng.weighted(&p);
        let mut logp = ln_safe(p[a]);
        let mut cont = Vec::new();
        if self.n_cont > 0 {
            let pre = self.cont.forward_vec(&h);
            let sig = 0.55f32;
            for k in 0..self.n_cont {
                let mu = pre[k].tanh();
                let a = (mu + sig * rng.normal()).clamp(-1.0, 1.0);
                logp += -((a - mu) / sig) * ((a - mu) / sig) * 0.5 - sig.ln() - 0.9189;
                cont.push(a);
            }
        }
        let v = self.val.forward_vec(&h)[0];
        ActOut {
            a,
            cont,
            logp,
            value: v,
            probs: p,
        }
    }

    /// 贪婪评估（检查器/可视化用）。
    pub fn eval(&self, obs: &[f32]) -> ActOut {
        let h = self.trunk.forward(obs);
        let logits = self.pol.forward_vec(&h);
        let mut p = vec![0.0f32; self.n_act];
        softmax(&logits, &mut p);
        let mut bi = 0;
        let mut bv = f32::MIN;
        for (i, v) in p.iter().enumerate() {
            if *v > bv {
                bv = *v;
                bi = i;
            }
        }
        ActOut {
            a: bi,
            cont: Vec::new(),
            logp: 0.0,
            value: self.val.forward_vec(&h)[0],
            probs: p,
        }
    }

    /// 在一批转移上做一轮真实反传训练（梯度累积 → Adam 步进）。
    pub fn train(&mut self, batch: &[Trans], hp: &Hp) -> TrainStats {
        if batch.is_empty() {
            return TrainStats::default();
        }
        self.zero_grad();
        let mut st = TrainStats::default();
        let mut cache: Vec<Vec<f32>> = Vec::new();
        let sig2 = hp.sigma * hp.sigma;
        for tr in batch {
            let h = self.trunk.forward_cache(&tr.obs, &mut cache);
            // —— 头部输出 ——
            let logits = self.pol.forward_vec(&h);
            let mut p = vec![0.0f32; self.n_act];
            softmax(&logits, &mut p);
            let v = self.val.forward_vec(&h)[0];
            // —— TD 回报 G = r + γ(1-done)V(s') ——
            let next_h = self.trunk.forward(&tr.next);
            let next_v = self.val.forward_vec(&next_h)[0];
            let g = tr.rew + hp.gamma * (1.0 - tr.done) * next_v;
            let adv = (g - v).clamp(-8.0, 8.0);

            // —— 策略梯度（含熵正则）——
            let ent = entropy(&p);
            let mut dlogits = vec![0.0f32; self.n_act];
            for i in 0..self.n_act {
                let one = if i == tr.act { 1.0 } else { 0.0 };
                dlogits[i] = -adv * (one - p[i]) + hp.entropy * p[i] * (ln_safe(p[i]) + ent);
            }
            let mut dh = self.pol.backward(&h, &dlogits);
            st.pg += -adv * ln_safe(p[tr.act]);
            st.ent += ent;

            // —— 连续动作（高斯 μ 梯度）——
            if self.n_cont > 0 && !tr.cont.is_empty() {
                let pre = self.cont.forward_vec(&h);
                let mut dpre = vec![0.0f32; self.n_cont];
                for k in 0..self.n_cont {
                    let mu = pre[k].tanh();
                    let dmu = -adv * (tr.cont[k] - mu) / sig2;
                    dpre[k] = dmu * (1.0 - mu * mu);
                    st.pg += -adv
                        * (((tr.cont[k] - mu) / hp.sigma) * ((tr.cont[k] - mu) / hp.sigma) * 0.5
                            + hp.sigma.ln()
                            + 0.9189);
                }
                let dh_c = self.cont.backward(&h, &dpre);
                for (i, x) in dh_c.iter().enumerate() {
                    dh[i] += x;
                }
            }

            // —— 价值回归（MSE）——
            let dv = [hp.v_coef * (v - g)];
            let dh_v = self.val.backward(&h, &dv);
            st.v += 0.5 * (v - g) * (v - g);

            // —— 世界模型回归（预测 next obs + rew）——
            let pred = self.wm.forward_vec(&h);
            let wm_n = (self.obs_n + 1) as f32;
            let mut dwm = vec![0.0f32; self.obs_n + 1];
            for k in 0..self.obs_n {
                dwm[k] = hp.wm_coef * 2.0 * (pred[k] - tr.next[k]) / wm_n;
                st.wm += (pred[k] - tr.next[k]) * (pred[k] - tr.next[k]) / wm_n;
            }
            dwm[self.obs_n] = hp.wm_coef * 2.0 * (pred[self.obs_n] - tr.rew) / wm_n;
            st.wm += (pred[self.obs_n] - tr.rew) * (pred[self.obs_n] - tr.rew) / wm_n;
            let dh_wm = self.wm.backward(&h, &dwm);

            for i in 0..dh.len() {
                dh[i] += dh_v[i];
                dh[i] += dh_wm[i];
            }

            // —— 主干反传 ——
            self.trunk.backward(&cache, &dh);
        }

        let n = batch.len();
        let scale = 1.0 / n as f32;
        self.t += 1;
        let t = self.t;
        self.trunk.adam(hp.lr, t, scale, 0.0);
        self.pol.adam(hp.lr, t, scale, 0.0);
        self.cont.adam(hp.lr, t, scale, 0.0);
        self.val.adam(hp.lr, t, scale, 0.0);
        self.wm.adam(hp.lr, t, scale, 0.0);

        st.pg /= n as f32;
        st.v /= n as f32;
        st.wm /= n as f32;
        st.ent /= n as f32;
        st.gnorm = (self.trunk.grad_norm() + self.pol.grad_norm() + self.cont.grad_norm()
            + self.val.grad_norm() + self.wm.grad_norm())
            * scale;
        st.n = n;
        st
    }

    pub fn zero_grad(&mut self) {
        self.trunk.zero_grad();
        self.pol.zero_grad();
        self.cont.zero_grad();
        self.val.zero_grad();
        self.wm.zero_grad();
    }

    pub fn param_count(&self) -> usize {
        self.trunk.count() + self.pol.count() + self.cont.count() + self.val.count() + self.wm.count()
    }

    pub fn perturb(&mut self, rng: &mut Rng, s: f32) {
        self.trunk.perturb(rng, s);
        self.pol.perturb(rng, s);
        self.cont.perturb(rng, s);
        self.val.perturb(rng, s);
        self.wm.perturb(rng, s);
    }

    /// 文化灌注：个体向文明脑插值。
    pub fn lerp_from(&mut self, o: &AcNet, t: f32) {
        self.trunk.lerp_from(&o.trunk, t);
        self.pol.lerp_from(&o.pol, t);
        self.cont.lerp_from(&o.cont, t);
        self.val.lerp_from(&o.val, t);
        self.wm.lerp_from(&o.wm, t);
    }

    pub fn export_params(&self) -> Vec<f32> {
        let mut out = Vec::new();
        self.trunk.export(&mut out);
        self.pol.export(&mut out);
        self.cont.export(&mut out);
        self.val.export(&mut out);
        self.wm.export(&mut out);
        out
    }

    pub fn import_params(&mut self, src: &[f32]) {
        let mut pos = 0usize;
        self.trunk.import(src, &mut pos);
        self.pol.import(src, &mut pos);
        self.cont.import(src, &mut pos);
        self.val.import(src, &mut pos);
        self.wm.import(src, &mut pos);
    }

    /// 层描述（UI 神经总览用）。
    pub fn layers_info(&self) -> Vec<(usize, usize, String)> {
        let mut v = Vec::new();
        for l in &self.trunk.linears {
            v.push((l.in_n, l.out_n, "tanh".into()));
        }
        v.push((self.pol.in_n, self.pol.out_n, "policy".into()));
        if self.n_cont > 0 {
            v.push((self.cont.in_n, self.cont.out_n, "gauss-μ".into()));
        }
        v.push((self.val.in_n, self.val.out_n, "value".into()));
        v.push((self.wm.in_n, self.wm.out_n, "worldmodel".into()));
        v
    }
}
