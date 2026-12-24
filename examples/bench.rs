//! How long learning takes with a full folder: cargo run --release --example bench -- <folder> <track>
use telemetralise::engine::Study;
fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut s = Study::load(args[1].as_ref(), args[2].parse().unwrap());
    let real = s.laps.clone();
    for n in [real.len(), 10, 40, 200] {
        while s.laps.len() < n {
            let mut l = real[s.laps.len() % real.len()].clone();
            l.meta.session += s.laps.len() as u64;
            s.laps.push(l);
        }
        let t = std::time::Instant::now();
        s.refresh();
        println!("{n} laps: {:?}", t.elapsed());
    }
}
