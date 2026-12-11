//! 经验回放缓冲（环形）。

use crate::net::Trans;
use ty_core::rng::Rng;

#[derive(Clone, Debug)]
pub struct Replay {
    cap: usize,
    buf: Vec<Trans>,
    head: usize,
    len: usize,
}

impl Replay {
    pub fn new(cap: usize) -> Self {
        Replay {
            cap,
            buf: Vec::with_capacity(cap),
            head: 0,
            len: 0,
        }
    }

    pub fn push(&mut self, t: Trans) {
        if self.cap == 0 {
            return;
        }
        if self.len < self.cap {
            self.buf.push(t);
            self.len += 1;
        } else {
            self.buf[self.head] = t;
        }
        self.head = (self.head + 1) % self.cap;
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// 均匀采样 n 条（不足则重复采样）。
    pub fn sample(&self, rng: &mut Rng, n: usize) -> Vec<Trans> {
        let mut out = Vec::with_capacity(n);
        if self.len == 0 {
            return out;
        }
        for _ in 0..n {
            out.push(self.buf[rng.int(self.len)].clone());
        }
        out
    }

    pub fn clear(&mut self) {
        self.buf.clear();
        self.head = 0;
        self.len = 0;
    }
}
