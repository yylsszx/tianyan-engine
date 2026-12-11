//! 全连接层：前向 / 反向（解析梯度累积）/ Adam / 参数演化操作。

use ty_core::rng::Rng;

/// 全连接层，附带梯度和 Adam 动量缓冲。
#[derive(Clone, Debug)]
pub struct Linear {
    pub in_n: usize,
    pub out_n: usize,
    /// 权重，行主序 `w[j*in_n + i]`。
    pub w: Vec<f32>,
    pub b: Vec<f32>,
    /// 梯度累积（每次训练前清零）。
    pub gw: Vec<f32>,
    pub gb: Vec<f32>,
    /// Adam 一阶/二阶动量。
    pub mw: Vec<f32>,
    pub vw: Vec<f32>,
    pub mb: Vec<f32>,
    pub vb: Vec<f32>,
}

impl Linear {
    /// Xavier 正态初始化。
    pub fn new(in_n: usize, out_n: usize, rng: &mut Rng) -> Self {
        let scale = (2.0f32 / (in_n + out_n) as f32).sqrt();
        let mut w = Vec::with_capacity(in_n * out_n);
        for _ in 0..in_n * out_n {
            w.push(rng.normal() * scale);
        }
        Linear {
            in_n,
            out_n,
            w,
            b: vec![0.0; out_n],
            gw: vec![0.0; in_n * out_n],
            gb: vec![0.0; out_n],
            mw: vec![0.0; in_n * out_n],
            vw: vec![0.0; in_n * out_n],
            mb: vec![0.0; out_n],
            vb: vec![0.0; out_n],
        }
    }

    /// y = Wx + b，写入 out（长度须为 out_n）。
    pub fn forward(&self, x: &[f32], out: &mut [f32]) {
        for (j, o) in out.iter_mut().enumerate() {
            let mut s = self.b[j];
            let base = j * self.in_n;
            for (i, xi) in x.iter().enumerate() {
                s += self.w[base + i] * xi;
            }
            *o = s;
        }
    }

    pub fn forward_vec(&self, x: &[f32]) -> Vec<f32> {
        let mut out = vec![0.0; self.out_n];
        self.forward(x, &mut out);
        out
    }

    /// 反向传播：给定本层输出的梯度 `dy` 与本层输入 `x`，
    /// 累积 gw/gb，返回对输入的梯度 dx = Wᵀ·dy。
    pub fn backward(&mut self, x: &[f32], dy: &[f32]) -> Vec<f32> {
        let mut dx = vec![0.0f32; self.in_n];
        for (j, d) in dy.iter().enumerate().take(self.out_n) {
            if *d == 0.0 {
                continue;
            }
            self.gb[j] += *d;
            let base = j * self.in_n;
            for (i, xi) in x.iter().enumerate().take(self.in_n) {
                self.gw[base + i] += *d * xi;
                dx[i] += self.w[base + i] * *d;
            }
        }
        dx
    }

    /// Adam 步进；`scale` 用于把批内累积梯度归一（如 1/batch_n）。
    pub fn adam(&mut self, lr: f32, t: u32, scale: f32, wd: f32) {
        let t = t.max(1) as f32;
        let (b1, b2, eps) = (0.9f32, 0.999f32, 1e-8f32);
        let bc1 = 1.0 - b1.powi(t as i32);
        let bc2 = 1.0 - b2.powi(t as i32);
        for j in 0..self.w.len() {
            let g = self.gw[j] * scale;
            let m = b1 * self.mw[j] + (1.0 - b1) * g;
            let v = b2 * self.vw[j] + (1.0 - b2) * g * g;
            self.mw[j] = m;
            self.vw[j] = v;
            let mh = m / bc1;
            let vh = v / bc2;
            self.w[j] -= lr * (mh / (vh.sqrt() + eps) + wd * self.w[j]);
        }
        for j in 0..self.b.len() {
            let g = self.gb[j] * scale;
            let m = b1 * self.mb[j] + (1.0 - b1) * g;
            let v = b2 * self.vb[j] + (1.0 - b2) * g * g;
            self.mb[j] = m;
            self.vb[j] = v;
            let mh = m / bc1;
            let vh = v / bc2;
            self.b[j] -= lr * mh / (vh.sqrt() + eps);
        }
    }

    pub fn zero_grad(&mut self) {
        for g in self.gw.iter_mut() {
            *g = 0.0;
        }
        for g in self.gb.iter_mut() {
            *g = 0.0;
        }
    }

    pub fn grad_norm(&self) -> f32 {
        let mut s = 0.0f32;
        for g in &self.gw {
            s += g * g;
        }
        for g in &self.gb {
            s += g * g;
        }
        s.sqrt()
    }

    pub fn count(&self) -> usize {
        self.w.len() + self.b.len()
    }

    /// 参数注入噪声（个体神经突变）。
    pub fn perturb(&mut self, rng: &mut Rng, s: f32) {
        for v in self.w.iter_mut() {
            *v += rng.normal() * s;
        }
        for v in self.b.iter_mut() {
            *v += rng.normal() * s;
        }
    }

    /// 向另一份参数插值（文化灌注：本层 ← 本层·(1-t) + o·t）。
    pub fn lerp_from(&mut self, o: &Linear, t: f32) {
        for i in 0..self.w.len() {
            self.w[i] += (o.w[i] - self.w[i]) * t;
        }
        for i in 0..self.b.len() {
            self.b[i] += (o.b[i] - self.b[i]) * t;
        }
    }

    /// 导出参数（w 后 b）。
    pub fn export(&self, out: &mut Vec<f32>) {
        out.extend_from_slice(&self.w);
        out.extend_from_slice(&self.b);
    }

    /// 从扁平参数导入。
    pub fn import(&mut self, src: &[f32], pos: &mut usize) {
        let n = self.w.len();
        for i in 0..n {
            self.w[i] = src[*pos + i];
        }
        *pos += n;
        let n = self.b.len();
        for i in 0..n {
            self.b[i] = src[*pos + i];
        }
        *pos += n;
    }
}
