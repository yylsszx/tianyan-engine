//! 多层感知机：线性层 + 激活的可微序列，支持缓存前向与反向。

use crate::layer::Linear;
use ty_core::rng::Rng;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Relu,
    Tanh,
    Id,
}

impl Act {
    #[inline]
    fn f(&self, x: f32) -> f32 {
        match self {
            Act::Relu => x.max(0.0),
            Act::Tanh => x.tanh(),
            Act::Id => x,
        }
    }
    /// 以输出 y（激活后）表示的激活导数乘子。
    #[inline]
    fn db(&self, y: f32) -> f32 {
        match self {
            Act::Relu => {
                if y > 0.0 {
                    1.0
                } else {
                    0.0
                }
            }
            Act::Tanh => 1.0 - y * y,
            Act::Id => 1.0,
        }
    }
}

/// `dims = [in, h1, h2, ..., out]`；每层同一激活。
#[derive(Clone, Debug)]
pub struct Mlp {
    pub linears: Vec<Linear>,
    pub acts: Vec<Act>,
}

impl Mlp {
    pub fn new(dims: &[usize], act: Act, rng: &mut Rng) -> Self {
        assert!(dims.len() >= 2, "Mlp 至少需要输入与输出维度");
        let mut linears = Vec::with_capacity(dims.len() - 1);
        for w in dims.windows(2) {
            linears.push(Linear::new(w[0], w[1], rng));
        }
        Mlp {
            linears,
            acts: vec![act; dims.len() - 1],
        }
    }

    pub fn forward(&self, x: &[f32]) -> Vec<f32> {
        let mut cur = x.to_vec();
        for l in &self.linears {
            let mut out = vec![0.0; l.out_n];
            l.forward(&cur, &mut out);
            let act = self.acts[0];
            for o in out.iter_mut() {
                *o = act.f(*o);
            }
            cur = out;
        }
        cur
    }

    /// 前向并缓存每层输入/输出（反向传播所需）。
    /// `cache[0] = 输入`，`cache[i+1] = 第 i 层激活输出`。
    pub fn forward_cache(&self, x: &[f32], cache: &mut Vec<Vec<f32>>) -> Vec<f32> {
        cache.clear();
        cache.push(x.to_vec());
        let mut cur = x.to_vec();
        for l in &self.linears {
            let mut out = vec![0.0; l.out_n];
            l.forward(&cur, &mut out);
            let act = self.acts[0];
            for o in out.iter_mut() {
                *o = act.f(*o);
            }
            cache.push(out.clone());
            cur = out;
        }
        cur
    }

    /// 反向传播：`dout` 为对最终输出的梯度；返回对原始输入的梯度（顶层可忽略）。
    pub fn backward(&mut self, cache: &[Vec<f32>], dout: &[f32]) -> Vec<f32> {
        let mut dy = dout.to_vec();
        for li in (0..self.linears.len()).rev() {
            let out = &cache[li + 1];
            let act = self.acts[li];
            let mut dz = vec![0.0; dy.len()];
            for (k, d) in dy.iter().enumerate() {
                dz[k] = *d * act.db(out[k]);
            }
            let dx = self.linears[li].backward(&cache[li], &dz);
            dy = dx;
        }
        dy
    }

    pub fn adam(&mut self, lr: f32, t: u32, scale: f32, wd: f32) {
        for l in self.linears.iter_mut() {
            l.adam(lr, t, scale, wd);
        }
    }

    pub fn zero_grad(&mut self) {
        for l in self.linears.iter_mut() {
            l.zero_grad();
        }
    }

    pub fn grad_norm(&self) -> f32 {
        let mut s = 0.0f32;
        for l in &self.linears {
            let g = l.grad_norm();
            s += g * g;
        }
        s.sqrt()
    }

    pub fn count(&self) -> usize {
        self.linears.iter().map(|l| l.count()).sum()
    }

    pub fn perturb(&mut self, rng: &mut Rng, s: f32) {
        for l in self.linears.iter_mut() {
            l.perturb(rng, s);
        }
    }

    pub fn lerp_from(&mut self, o: &Mlp, t: f32) {
        for (a, b) in self.linears.iter_mut().zip(o.linears.iter()) {
            a.lerp_from(b, t);
        }
    }

    pub fn export(&self, out: &mut Vec<f32>) {
        for l in &self.linears {
            l.export(out);
        }
    }

    pub fn import(&mut self, src: &[f32], pos: &mut usize) {
        for l in self.linears.iter_mut() {
            l.import(src, pos);
        }
    }
}
