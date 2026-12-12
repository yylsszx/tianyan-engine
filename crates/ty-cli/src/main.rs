//! 天演研究命令行：无头演化、指标 JSONL 导出、编年史与状态指纹。
//!
//! 用法：
//!   tianyan [--steps N] [--seed S] [--jsonl] [--chronicle] [--quiet]
//!
//! 示例：
//!   cargo run --release -p ty-cli -- --steps 2000 --jsonl > metrics.jsonl
//!   tianyan --steps 5000 --seed 7 --chronicle > chronicle.txt

use std::time::Instant;
use ty_civil::Sim;
use ty_core::config::Config;

fn main() {
    let mut steps: u32 = 2000;
    let mut seed: u64 = 42;
    let mut jsonl = false;
    let mut chronicle_out = false;
    let mut quiet = false;
    let args: Vec<String> = std::env::args().collect();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--steps" => {
                i += 1;
                steps = args.get(i).and_then(|v| v.parse().ok()).unwrap_or(steps);
            }
            "--seed" => {
                i += 1;
                seed = args.get(i).and_then(|v| v.parse().ok()).unwrap_or(seed);
            }
            "--jsonl" => jsonl = true,
            "--chronicle" => chronicle_out = true,
            "--quiet" => quiet = true,
            other => {
                eprintln!("未知参数：{}", other);
                std::process::exit(2);
            }
        }
        i += 1;
    }

    let cfg = Config {
        seed,
        ..Config::default()
    };
    let mut sim = Sim::new(cfg);
    let t0 = Instant::now();
    for s in 0..steps {
        sim.step();
        if jsonl && s % 4 == 0 {
            let line = format!(
                "{{\"tick\":{},\"year\":{},\"pop\":{},\"civs\":{},\"settles\":{},\"tech\":{},\"wars\":{},\"entropy\":{:.4},\"gini\":{:.4},\"well\":{:.4},\"era\":{}}}",
                sim.tick,
                sim.stats.year,
                sim.stats.pop,
                sim.stats.civs,
                sim.stats.settles,
                sim.stats.tech_total,
                sim.stats.wars,
                sim.stats.entropy,
                sim.stats.gini_terr,
                sim.stats.well,
                sim.stats.era
            );
            println!("{}", line);
        }
    }
    let el = t0.elapsed().as_secs_f32();
    let tps = if el > 0.0 { steps as f32 / el } else { 0.0 };

    if chronicle_out {
        for e in &sim.events {
            println!("{}\t{}", e.tick, e.text);
        }
    }

    if !quiet {
        eprintln!("=== 天演 headless run ===");
        eprintln!(
            "seed={} steps={} 用时{:.2}s（{:.0} tick/s）",
            seed, steps, el, tps
        );
        eprintln!(
            "人口 {} | 邦国 {} | 聚落 {} | 发明 {} | 纪元 {}",
            sim.stats.pop,
            sim.stats.civs,
            sim.stats.settles,
            sim.stats.tech_total,
            ty_civil::ERA_NAMES[sim.stats.era as usize]
        );
        let rc = sim.stats.role_counts;
        eprintln!(
            "职业 民{} 工{} 商{} 使{} 戍{} 征{} | 边防斩敌 {} | 邑陷 {} | 灭国 {}",
            rc[0], rc[1], rc[2], rc[3], rc[4], sim.stats.expedition,
            sim.stats.border_kills, sim.stats.annexations, sim.stats.conquests
        );
        eprintln!("状态指纹 {:#x}", sim.fingerprint());
        eprintln!("--- 史记（最近 12 条）---");
        let tail: Vec<&ty_civil::chronicle::Event> = sim.events.iter().rev().take(12).collect();
        for e in tail.iter().rev() {
            eprintln!("{}: {}", e.tick, e.text);
        }
        eprintln!(
            "--- 联邦训练样本 {} 条 | 最新损失 pg={:.4} v={:.4} wm={:.4} ent={:.4} grad={:.4}",
            sim.stats.losses.len(),
            sim.stats.losses.last().map(|l| l.pg).unwrap_or(0.0),
            sim.stats.losses.last().map(|l| l.v).unwrap_or(0.0),
            sim.stats.losses.last().map(|l| l.wm).unwrap_or(0.0),
            sim.stats.losses.last().map(|l| l.ent).unwrap_or(0.0),
            sim.stats.losses.last().map(|l| l.gnorm).unwrap_or(0.0),
        );
    }
}
