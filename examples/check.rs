//! Feeds a recording through the engine and prints what it learned.
//! cargo run --release --example check -- <recording> [folder for the laps]
use telemetralise::{capture::Capture, engine::Engine, learn};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = args.get(2).map_or_else(|| std::env::temp_dir().join("telemetralise-check"), Into::into);
    let mut engine = Engine::new(dir);
    let start = std::time::Instant::now();
    for (_, packet) in Capture::open(args[1].as_ref()).expect("the recording") {
        engine.feed(&packet);
    }
    let s = &engine.study;
    println!("{} packets in {:?}, track {:?}, problem {:?}", engine.packets, start.elapsed(), engine.track, engine.problem);
    for l in &s.laps {
        println!("lap {} {:.3} valid {} pit {} tyre {} wear {:.1} setup {}", l.meta.lap, l.meta.ms as f32 / 1000.0, l.meta.valid, l.meta.pit, l.meta.tyre, l.wear(), l.meta.setup.is_some());
    }
    println!("rival {:?}, best {:?}, like {:?}, ideal {:.3}, wear cost {:?}", s.rival.as_ref().map(|l| l.meta.ms), s.best_lap().map(|l| l.meta.ms), s.like, learn::ideal_ms(&s.corners) / 1000.0, s.wear_cost);
    for c in &s.corners {
        let v: Vec<String> = c.passes.iter().map(|p| format!("{:.0}@{:.0}/{:.2}{}", p.slowest, p.at, p.grip, if p.messy { "!" } else { "" })).collect();
        println!("{:9} flat {:5} {} learned {:?}", c.name, c.flat, v.join(" "), c.learned.as_ref().map(|l| (l.safe.round(), l.max.round(), l.brake, l.sure)));
    }
    for t in learn::tips(&s.corners) { println!("{:.0} ms {}: {}", t.ms, t.title, t.text); }
    for (a, b) in learn::setup_ideas(&s.like_laps(), s.grip.as_ref(), s.laps.last().and_then(|l| l.meta.setup.as_ref())) { println!("{a}: {b}"); }
}
