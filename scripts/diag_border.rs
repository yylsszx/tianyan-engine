// 诊断：军制边防测试违例数的时间轨迹（tick 2400 内每 100 tick 打点）
use ty_civil::sim::Sim;
use ty_core::config::Config;

fn main() {
    let cfg = Config {
        seed: 99,
        ..Config::default()
    };
    let mut sim = Sim::new(cfg);
    for t in 1..=2400u32 {
        sim.step();
        if t % 100 == 0 {
            let mut viol = 0usize;
            let mut viol_detail: Vec<(u8, i32, i32)> = Vec::new();
            for a in sim.agents.iter() {
                if !a.alive {
                    continue;
                }
                let cell = sim.cell_of(a.x, a.y);
                let terr = sim.territory[cell];
                if terr != 0 && (terr - 1) as usize != a.civ as usize {
                    let r = (a.role as usize).min(5);
                    if !ty_civil::ROLE_ABROAD[r] {
                        viol += 1;
                        if viol_detail.len() < 6 {
                            viol_detail.push((a.role, a.civ as i32, (terr - 1) as i32));
                        }
                    }
                }
            }
            let st = &sim.stats;
            println!(
                "t={:4} pop={:5} viol={:3} annex={} conq={} climate_phase={:.3} mandate0={:.2} | {:?}",
                t, st.pop, viol, st.annexations, st.conquests,
                sim.climate.phase(t),
                sim.civs.iter().filter(|c| c.alive).map(|c| c.mandate).next().unwrap_or(0.0),
                viol_detail
            );
        }
    }
}
