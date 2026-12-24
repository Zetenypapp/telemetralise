//! How good are safe and max? Learns from all laps but the last few and compares with what came next.
//! cargo run --release --example calibrate -- <folder>
use telemetralise::{engine::Study, lap::tracks};
fn main() {
    let dir: std::path::PathBuf = std::env::args().nth(1).unwrap().into();
    let (mut n, mut over_safe, mut over_max, mut gap) = (0, 0, 0, Vec::new());
    let mut by: std::collections::BTreeMap<String, (u32, u32, f32)> = Default::default();
    for t in tracks(&dir) {
        let full = Study::load(&dir, t);
        for cut in 2..full.like.len() {
            // Only the laps before this one.
            let mut s = Study::load(&dir, t);
            let keep: Vec<_> = full.like[..cut].iter().map(|i| s.laps[*i].clone()).collect();
            let next = full.laps[full.like[cut]].clone();
            s.laps = keep;
            s.refresh();
            let limits: Vec<_> = s.corners.iter().filter_map(|c| c.learned.clone().map(|l| (c.at, l))).collect();
            s.laps.push(next);
            s.refresh();
            for (at, l) in limits {
                let Some(p) = s.corners.iter().find(|c| (c.at - at).abs() < 30.0).and_then(|c| c.passes.last()).filter(|p| p.real && !p.messy) else { continue };
                n += 1;
                over_safe += u32::from(p.slowest > l.safe + 0.5);
                over_max += u32::from(p.slowest > l.max + 0.5);
                gap.push(p.slowest - l.max);
                let b = by.entry(format!("{} passes", l.passes)).or_default();
                *b = (b.0 + 1, b.1 + u32::from(p.slowest > l.max + 0.5), b.2 + (p.slowest - l.max).max(0.0));
                let b = by.entry(l.sure.to_string()).or_default();
                *b = (b.0 + 1, b.1 + u32::from(p.slowest > l.max + 0.5), b.2 + (p.slowest - l.max).max(0.0));
            }
        }
    }
    gap.sort_by(f32::total_cmp);
    println!("{n} corners driven after learning: {:.0}% over safe, {:.0}% over max, the fastest tenth from {:.1} km/h against max", over_safe as f32 / n as f32 * 100.0, over_max as f32 / n as f32 * 100.0, gap[gap.len() * 9 / 10]);
    for (sure, (n, over, by)) in by { println!("{sure}: {n} corners, {:.0}% over max, by {:.1} km/h", over as f32 / n as f32 * 100.0, by / over.max(1) as f32); }
}
