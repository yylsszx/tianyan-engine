//! 数值工具：clamp/softmax/熵/基尼。

pub fn clamp(x: f32, lo: f32, hi: f32) -> f32 {
    if x < lo {
        lo
    } else if x > hi {
        hi
    } else {
        x
    }
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// 稳定 softmax。
pub fn softmax(logits: &[f32], out: &mut [f32]) {
    let max = logits.iter().cloned().fold(f32::MIN, f32::max);
    let mut sum = 0.0f32;
    for (o, l) in out.iter_mut().zip(logits.iter()) {
        let e = (*l - max).exp();
        *o = e;
        sum += e;
    }
    let inv = 1.0 / sum.max(1e-9);
    for o in out.iter_mut() {
        *o *= inv;
    }
}

/// 香农熵（nats）。
pub fn entropy(p: &[f32]) -> f32 {
    let mut h = 0.0f32;
    for v in p {
        if *v > 1e-7 {
            h -= *v * v.ln();
        }
    }
    h
}

/// 归一化直方图熵 [0,1]（用于群体多样性度量）。
pub fn norm_entropy(counts: &[f32]) -> f32 {
    let total: f32 = counts.iter().sum::<f32>().max(1e-9);
    let p: Vec<f32> = counts.iter().map(|c| c / total).collect();
    let h = entropy(&p);
    let n = p.len() as f32;
    if n <= 1.0 {
        0.0
    } else {
        h / n.ln()
    }
}

/// 基尼系数（不平等度量，0 均衡 / 1 极端集中）。
pub fn gini(values: &[f32]) -> f32 {
    let mut v: Vec<f32> = values.to_vec();
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = v.len() as f32;
    if n == 0.0 {
        return 0.0;
    }
    let mut cum = 0.0f32;
    let mut weighted = 0.0f32;
    for (i, x) in v.iter().enumerate() {
        cum += *x;
        weighted += *x * (i as f32 + 1.0);
    }
    if cum <= 1e-9 {
        return 0.0;
    }
    let g = (2.0 * weighted) / (n * cum) - (n + 1.0) / n;
    g.max(0.0).min(1.0)
}

pub fn argmax(xs: &[f32]) -> usize {
    let mut bi = 0;
    let mut bv = f32::MIN;
    for (i, v) in xs.iter().enumerate() {
        if *v > bv {
            bv = *v;
            bi = i;
        }
    }
    bi
}

/// 安全取对数。
pub fn ln_safe(x: f32) -> f32 {
    if x > 1e-7 {
        x.ln()
    } else {
        -7.0f32
    }
}
