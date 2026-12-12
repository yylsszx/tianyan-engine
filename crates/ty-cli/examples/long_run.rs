// 长程冒烟：40k tick 观察气候/王朝/战争涌现与稳定性（NaN/恐慌/人口崩溃检查）
use ty_civil::Sim;
use ty_core::config::Config;

fn main() {
    let cfg = Config {
        seed: 2026,
        ..Config::default()
    };
    let mut sim = Sim::new(cfg);
    let t0 = std::time::Instant::now();
    for s in 1..=40000u32 {
        sim.step();
        if s % 2000 == 0 {
            let st = &sim.stats;
            let climate = sim.climate.state_of(sim.tick);
            let mandates: Vec<String> = sim
                .civs
                .iter()
                .filter(|c| c.alive)
                .map(|c| format!("{}:{:.2}/{}世", c.name, c.mandate, c.dynasty))
                .collect();
            println!(
                "t={:6} 年={:5} 民={:5} 邦={:2} 邑={:3} 作={:3} 战={:2} 稔={:.2} | 天时={} 陷={} 灭={} 征={} | {:?}",
                s, st.year, st.pop, st.civs, st.settles, st.tech_total, st.wars, st.well,
                climate.name(), st.annexations, st.conquests, st.expedition, mandates
            );
        }
    }
    // 稳定性终检
    let st = &sim.stats;
    assert!(st.pop > 50, "人口未崩溃");
    let mut nan = 0;
    for c in sim.civs.iter() {
        if c.mandate.is_nan() {
            nan += 1;
        }
    }
    assert_eq!(nan, 0, "天命 NaN");
    for a in sim.agents.iter() {
        if a.alive && (a.health.is_nan() || a.energy.is_nan()) {
            nan += 1;
        }
    }
    assert_eq!(nan, 0, "民数值 NaN");
    let climate_events: Vec<&ty_civil::chronicle::Event> = sim
        .events
        .iter()
        .filter(|e| e.text.contains("纪"))
        .collect();
    let dynasty_events: Vec<&ty_civil::chronicle::Event> = sim
        .events
        .iter()
        .filter(|e| e.text.contains("承运立"))
        .collect();
    println!(
        "OK {}s | 气候事件 {} 条 | 王朝换代 {} 次 | 陷邑 {} | 灭国 {} | 编年 {} 条",
        t0.elapsed().as_secs(),
        climate_events.len(),
        dynasty_events.len(),
        st.annexations,
        st.conquests,
        sim.events.len()
    );
}
