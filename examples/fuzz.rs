//! Feeds a recording with damaged packets: nothing may panic.
//! cargo run --release --example fuzz -- <recording> <empty folder> [seed] [one in]
use telemetralise::{app::overlay::{self, View}, app::settings::Settings, capture::Capture, engine::Engine, learn, stint};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut seed: u64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1);
    let mut random = move || { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; seed };
    let mut engine = Engine::new(args[2].clone().into());
    let settings = Settings::default();
    // One packet in this many; above 100 only the insides are damaged, so laps still finish.
    let rate: u64 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(50);
    let mut damaged = 0;
    for (n, (_, mut packet)) in Capture::open(args[1].as_ref()).expect("the recording").enumerate() {
        if random() % rate == 0 && !packet.is_empty() {
            damaged += 1;
            match if rate > 100 { 2 + random() % 2 } else { random() % 4 } {
                0 => packet.truncate(random() as usize % packet.len()),
                1 => { let i = random() as usize % packet.len(); packet[i] = random() as u8; }
                // Not the header: whole numbers and floats at their extremes.
                2 => { let i = random() as usize % packet.len(); for b in packet.iter_mut().skip(i.max(29)).take(4) { *b = 0xff; } }
                _ => for _ in 0..8 { let i = 29 + random() as usize % packet.len(); if let Some(b) = packet.get_mut(i) { *b = random() as u8; } },
            }
        }
        engine.feed(&packet);
        if n % 40 == 0 {
            let view = View::live(&engine);
            overlay::frame(Some(&view), &engine.study, &settings);
        }
    }
    let laps: Vec<_> = engine.study.laps.iter().collect();
    let _ = (learn::tips(&engine.study.corners), learn::setup_ideas(&engine.study.like_laps(), engine.study.grip.as_ref(), None), stint::stints(&laps), stint::unsteady(&engine.study.corners, |_| true));
    println!("{damaged} damaged packets, {} laps kept, track {:?}", laps.len(), engine.track);
}
