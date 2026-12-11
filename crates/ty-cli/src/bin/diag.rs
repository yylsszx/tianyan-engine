fn main() {
    let cfg = ty_core::config::Config::default();
    let mut sim = ty_civil::Sim::new(cfg);
    println!("t0 wolves {}", sim.wolves.len());
    for t in 0..2500 {
        sim.step();
        if t % 250 == 249 {
            println!("tick {} wolves {} pop {}", t + 1, sim.wolves.len(), sim.stats.pop);
        }
    }
}
