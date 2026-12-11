//! 地形生成与生境分类。

use ty_core::config::WorldCfg;
use ty_core::noise::{fbm, ridge, value2};
use ty_core::rng::Rng;

pub const N_BIOME: usize = 14;

/// 生境表（名称 + 基色，中国古典色）。
pub const BIOMES: [BiomeInfo; N_BIOME] = [
    BiomeInfo::new(0, "玄海", 29, 46, 58),     // 深海
    BiomeInfo::new(1, "澄澜", 53, 96, 110),    // 浅海
    BiomeInfo::new(2, "沙渚", 201, 189, 148),  // 滩涂
    BiomeInfo::new(3, "苍原", 138, 154, 102),  // 草原
    BiomeInfo::new(4, "黛林", 78, 107, 79),    // 森林
    BiomeInfo::new(5, "青薮", 63, 122, 94),    // 丛林
    BiomeInfo::new(6, "皋泽", 70, 88, 76),     // 湿泽
    BiomeInfo::new(7, "赤漠", 178, 122, 78),   // 荒漠
    BiomeInfo::new(8, "坦埠", 166, 148, 101),  // 稀树高原
    BiomeInfo::new(9, "磐原", 140, 127, 106),  // 磐石台地
    BiomeInfo::new(10, "霜原", 169, 179, 171), // 苔原
    BiomeInfo::new(11, "皑岭", 221, 217, 204), // 雪峰
    BiomeInfo::new(12, "岩峰", 127, 117, 100), // 山地
    BiomeInfo::new(13, "玄岩", 61, 54, 52),    // 火山岩
];

#[derive(Clone, Copy, Debug)]
pub struct BiomeInfo {
    pub id: u8,
    pub name: &'static str,
    pub color: (u8, u8, u8),
}

impl BiomeInfo {
    const fn new(id: u8, name: &'static str, r: u8, g: u8, b: u8) -> Self {
        BiomeInfo {
            id,
            name,
            color: (r, g, b),
        }
    }
}

/// 完整世界数据（全部为确定性生成，可序列化导出研究数据）。
#[derive(Clone)]
pub struct World {
    pub w: u32,
    pub h: u32,
    /// 高度 0..1。
    pub height: Vec<f32>,
    /// 温度 0..1。
    pub temp: Vec<f32>,
    /// 湿度 0..1。
    pub moist: Vec<f32>,
    pub biome: Vec<u8>,
    pub river: Vec<u8>,
    /// 五行资源：[金, 木, 水, 火, 土] ∈ 0..1。
    pub res: Vec<[f32; 5]>,
    pub land: Vec<bool>,
    /// 河流经过的格（渲染与取水）。
    pub river_cells: Vec<u32>,
}

impl World {
    pub fn gen(cfg: &WorldCfg, seed: u64) -> World {
        let (w, h) = (cfg.width, cfg.height);
        let n = (w * h) as usize;
        let sea = cfg.sea_level;
        let mut height = vec![0.0f32; n];
        let mut temp = vec![0.0f32; n];
        let mut moist = vec![0.0f32; n];
        let mut biome = vec![0u8; n];
        let mut river = vec![0u8; n];
        let mut res = vec![[0.0f32; 5]; n];
        let mut land = vec![false; n];

        let s1 = seed;
        let s2 = seed ^ 0x9E3779B9;
        let s3 = seed ^ 0xABCD1234;
        let s4 = seed.wrapping_mul(31).wrapping_add(7);

        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) as usize;
                let fx = x as f32 / w as f32 * 4.0;
                let fy = y as f32 / h as f32 * 2.5;
                // 域扭曲
                let wx = fx + cfg.warp * (fbm(fx + 5.2, fy + 1.3, s2, 3) - 0.5);
                let wy = fy + cfg.warp * (fbm(fx + 1.7, fy + 9.2, s2, 3) - 0.5);
                let base = fbm(wx, wy, s1, 6);
                let mnt = ridge(fx * 1.35, fy * 1.35, s3, 4);
                let mut hh = base * 0.7 + mnt * 0.3;
                // 岛屿度：中心大陆、边缘群岛
                let dx = (x as f32 / w as f32) * 2.0 - 1.0;
                let dy = (y as f32 / h as f32) * 2.0 - 1.0;
                let d = (dx * dx + dy * dy).sqrt();
                hh -= cfg.island * 0.55 * d * d;
                hh = hh.clamp(0.0, 1.0);
                height[i] = hh;

                // 温度：赤道在地图中部（dy=0），向两极递减
                let tt0 = 1.0 - dy.abs(); // 0..1，中部 1
                let mut tt = 0.85 - (1.0 - tt0) * 0.7;
                if hh > sea {
                    tt -= (hh - sea) * 0.55;
                }
                tt += (fbm(fx * 3.0, fy * 3.0, s4, 3) - 0.5) * 0.12;
                temp[i] = tt.clamp(0.0, 1.0);

                let m = fbm(fx * 1.9 + 3.1, fy * 1.9 + 7.7, s2 ^ 0x51, 5);
                moist[i] = m.clamp(0.0, 1.0);
                land[i] = hh >= sea;
            }
        }

        // —— 河流：自高峰选点，向低处侵蚀 ——
        let mut rng = Rng::new(seed ^ 0x5151);
        let mut peaks: Vec<u32> = (0..n as u32)
            .filter(|&i| {
                let hh = height[i as usize];
                hh > sea + 0.25 && hh < 0.92 && land[i as usize]
            })
            .collect();
        // 打乱后取前 N 个（确定性）
        for i in (1..peaks.len()).rev() {
            let j = rng.int(i + 1);
            peaks.swap(i, j);
        }
        let river_n = (cfg.rivers as usize).min(peaks.len());
        for &p in peaks.iter().take(river_n) {
            let mut cur = p;
            for _ in 0..500 {
                if !land[cur as usize] {
                    break;
                }
                river[cur as usize] = river[cur as usize].saturating_add(1).min(3);
                // 湿度加成
                moist[cur as usize] = (moist[cur as usize] + 0.25).min(1.0);
                let (cx, cy) = (cur % w, cur / w);
                let mut best = cur;
                let mut bh = height[cur as usize];
                for (ox, oy) in [
                    (-1i32, 0i32),
                    (1, 0),
                    (0, -1),
                    (0, 1),
                    (-1, -1),
                    (1, 1),
                    (-1, 1),
                    (1, -1),
                ] {
                    let nx = cx as i32 + ox;
                    let ny = cy as i32 + oy;
                    if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                        continue;
                    }
                    let ni = (ny as u32 * w + nx as u32) as usize;
                    let nh = height[ni];
                    if nh < bh {
                        bh = nh;
                        best = ni as u32;
                    }
                }
                if best == cur {
                    // 局部洼地 → 汇成小湖
                    land[cur as usize] = false;
                    biome[cur as usize] = 1;
                    break;
                }
                cur = best;
            }
        }
        let river_cells: Vec<u32> = (0..n as u32)
            .filter(|&i| river[i as usize] > 0)
            .collect();

        // —— 湿度受海与河加成 ——
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) as usize;
                if !land[i] {
                    continue;
                }
                let mut near_water = false;
                for r in 1..=3u32 {
                    for (ox, oy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                        let nx = x as i32 + ox * r as i32;
                        let ny = y as i32 + oy * r as i32;
                        if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                            continue;
                        }
                        let ni = (ny as u32 * w + nx as u32) as usize;
                        if !land[ni] || river[ni] > 0 {
                            near_water = true;
                        }
                    }
                }
                if near_water {
                    moist[i] = (moist[i] + 0.18).min(1.0);
                }
            }
        }

        // —— 生境分类 + 资源 ——
        for i in 0..n {
            let hh = height[i];
            let tt = temp[i];
            let mm = moist[i];
            let b: u8 = if !land[i] {
                if hh < sea - 0.045 {
                    0
                } else {
                    1
                }
            } else if hh < sea + 0.012 {
                2
            } else if hh > 0.86 {
                if tt < 0.55 {
                    11
                } else {
                    13
                }
            } else if hh > 0.68 {
                12
            } else if tt < 0.2 {
                10
            } else if tt < 0.3 {
                if hh > 0.6 {
                    11
                } else {
                    10
                }
            } else if mm < 0.28 && tt > 0.6 {
                7
            } else if mm < 0.36 {
                if hh > 0.56 {
                    9
                } else {
                    8
                }
            } else if mm > 0.74 && hh < sea + 0.08 {
                6
            } else if tt > 0.72 && mm > 0.5 {
                5
            } else if mm > 0.42 {
                4
            } else {
                3
            };
            biome[i] = b;

            // 五行资源
            let (gx, gy) = ((i as u32 % w) as f32, (i as u32 / w) as f32);
            let n1 = value2(gx * 0.13, gy * 0.13, s4 ^ 0x777);
            let n2 = value2(gx * 0.21 + 9.0, gy * 0.21 + 4.0, s4 ^ 0x999);
            let mut r5 = [0.0f32; 5];
            r5[0] = match b { 9 | 12 | 13 => 0.55 + n1 * 0.4, 8 => 0.2 + n1*0.2, _ => n1 * 0.12 }; // 金
            r5[1] = match b { 4 => 0.7 + n2 * 0.3, 5 => 0.55 + n2*0.3, 3 => 0.25 + n2 * 0.2, _ => n2 * 0.1 }; // 木
            r5[2] = match b { 0 | 1 => 1.0, 6 => 0.8, 2 => 0.5, _ => { if river[i] > 0 { 0.9 } else { mm * 0.3 } } }; // 水
            r5[3] = match b { 13 => 0.9, 7 => 0.35 + n1 * 0.3, _ => tt * 0.22 + n2 * 0.1 }; // 火
            r5[4] = match b { 3 | 6 => 0.6 + n1 * 0.35, 8 => 0.35 + n1*0.25, 4 | 5 => 0.45 + n2*0.2, 2 => 0.3, 12 | 11 | 10 => 0.05, _ => n1 * 0.15 }; // 土
            for v in r5.iter_mut() {
                *v = v.clamp(0.0, 1.0);
            }
            res[i] = r5;
        }

        World {
            w,
            h,
            height,
            temp,
            moist,
            biome,
            river,
            res,
            land,
            river_cells,
        }
    }

    #[inline]
    pub fn idx(&self, x: u32, y: u32) -> usize {
        ((y.min(self.h - 1)) * self.w + x.min(self.w - 1)) as usize
    }

    pub fn in_bounds(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as u32) < self.w && (y as u32) < self.h
    }

    /// 可通行（非深水；浅水与滩涂可涉）。
    pub fn passable(&self, i: usize) -> bool {
        self.biome[i] >= 1
    }

    pub fn biome_name(&self, i: usize) -> &'static str {
        BIOMES[self.biome[i] as usize].name
    }

    /// 部落落点评分（食物/水/平缓/临海）。
    pub fn spawn_score(&self, i: usize) -> f32 {
        if !self.land[i] {
            return -1.0;
        }
        let b = self.biome[i];
        if b == 12 || b == 11 || b == 13 {
            return -1.0;
        }
        let soil = self.res[i][4];
        let water = self.res[i][2];
        let warmth = self.temp[i];
        let mut s = soil * 1.2 + water * 0.9 + warmth * 0.5;
        if b == 6 {
            s -= 0.3; // 沼泽不宜
        }
        if b == 7 || b == 10 {
            s -= 0.4;
        }
        // 邻域平缓度
        let w = self.w as i32;
        let h = self.h as i32;
        let x = (i as u32 % self.w) as i32;
        let y = (i as u32 / self.w) as i32;
        let mut dh = 0.0f32;
        for (ox, oy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let nx = x + ox;
            let ny = y + oy;
            if nx >= 0 && ny >= 0 && nx < w && ny < h {
                let ni = (ny as u32 * self.w + nx as u32) as usize;
                dh += (self.height[ni] - self.height[i]).abs();
            }
        }
        s -= dh * 2.0;
        s
    }
}
