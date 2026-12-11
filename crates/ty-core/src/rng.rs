//! 确定性随机数生成器。
//!
//! 研究引擎要求：同一 seed 在任何机器上得到同一世界。
//! 因此全部随机性都必须经由本 RNG（禁用全局随机源）。

/// xoshiro256** 随机数生成器。
#[derive(Clone, Debug)]
pub struct Rng {
    s: [u64; 4],
}

impl Rng {
    /// 以 SplitMix64 展开 seed 初始化状态。
    pub fn new(seed: u64) -> Self {
        let mut z = seed.wrapping_add(0x9E3779B97F4A7C15);
        let mut s = [0u64; 4];
        for slot in s.iter_mut() {
            z = z.wrapping_add(0x9E3779B97F4A7C15);
            let mut x = z;
            x = (x ^ (x >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
            x = (x ^ (x >> 27)).wrapping_mul(0x94D049BB133111EB);
            *slot = x ^ (x >> 31);
        }
        if s == [0, 0, 0, 0] {
            s[0] = 1;
        }
        Rng { s }
    }

    /// 派生子 RNG（互不干扰的独立流）。
    pub fn fork(&mut self) -> Rng {
        Rng::new(self.next_u64() ^ 0xD1B54A32D192ED03)
    }

    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let result = self.s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = self.s[1] << 17;
        self.s[2] ^= self.s[0];
        self.s[3] ^= self.s[1];
        self.s[1] ^= self.s[2];
        self.s[0] ^= self.s[3];
        self.s[2] ^= t;
        self.s[3] = self.s[3].rotate_left(45);
        result
    }

    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    /// 均匀 [0,1)。
    #[inline]
    pub fn f01(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16777216.0)
    }

    /// 均匀 [a,b)。
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f01()
    }

    /// 均匀整数 [0,n)。
    pub fn int(&mut self, n: usize) -> usize {
        if n == 0 {
            return 0;
        }
        (self.next_u64() % n as u64) as usize
    }

    pub fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.int(xs.len())]
    }

    /// 概率事件。
    pub fn chance(&mut self, p: f32) -> bool {
        self.f01() < p
    }

    /// 标准正态（Box-Muller）。
    pub fn normal(&mut self) -> f32 {
        let u1 = (self.f01() + 1e-7).min(1.0) as f64;
        let u2 = self.f01() as f64;
        let r = (-2.0 * u1.ln()).sqrt();
        (r * (2.0 * std::f64::consts::PI * u2).cos()) as f32
    }

    /// 依权重采样索引（权重不必归一）。
    pub fn weighted(&mut self, w: &[f32]) -> usize {
        let total: f32 = w.iter().sum::<f32>().max(1e-9);
        let mut x = self.f01() * total;
        for (i, v) in w.iter().enumerate() {
            x -= *v;
            if x <= 0.0 {
                return i;
            }
        }
        w.len() - 1
    }
}
