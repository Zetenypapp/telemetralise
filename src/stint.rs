//! A whole session at once: stints, how the tyres and fuel go down, sectors and how steady it was.

use crate::lap::*;
use crate::learn::CornerRead;

/// Laps in a row on one set of tyres.
#[derive(Debug, Clone, PartialEq)]
pub struct Stint {
    pub tyre: u8,
    /// Places in the list of laps given.
    pub laps: Vec<usize>,
    /// Percent per lap for each wheel, None until a whole lap shows it.
    pub wear: Option<[f32; 4]>,
    /// Milliseconds a lap gets slower, from at least 4 normal laps that agree on it.
    pub fade: Option<f32>,
}

fn wheels(row: &Row) -> [f32; 4] {
    std::array::from_fn(|w| row[WEAR + w])
}

fn median(mut v: Vec<f32>) -> Option<f32> {
    v.sort_by(f32::total_cmp);
    v.get(v.len() / 2).copied()
}

/// Wear put on by one lap. A new set on the way (a stop) or none at all says nothing.
fn worn(lap: &Lap) -> Option<[f32; 4]> {
    let (a, b) = (wheels(&lap.data[0]), wheels(lap.data.last()?));
    let d: [f32; 4] = std::array::from_fn(|w| b[w] - a[w]);
    (d.iter().all(|v| *v >= 0.0) && d.iter().any(|v| *v > 0.05)).then_some(d)
}

pub fn fuel_used(lap: &Lap) -> Option<f32> {
    let used = lap.data[0][FUEL] - lap.data.last()?[FUEL];
    (used > 0.05).then_some(used)
}

/// Laps driven at a normal pace: clean, and near the middle one. A slow lap had a reason; a quick
/// one is only odd when it's far off.
pub fn normal(laps: &[&Lap]) -> Vec<usize> {
    let Some(mid) = median(laps.iter().filter(|l| l.clean()).map(|l| l.meta.ms as f32).collect()) else { return Vec::new() };
    (0..laps.len()).filter(|i| laps[*i].clean() && (-0.08..0.05).contains(&(laps[*i].meta.ms as f32 / mid - 1.0))).collect()
}

/// The laps of one session, in order, cut where the tyres changed.
pub fn stints(laps: &[&Lap]) -> Vec<Stint> {
    let mut out: Vec<Stint> = Vec::new();
    let mut before: Option<&Lap> = None;
    for (i, lap) in laps.iter().enumerate() {
        let end = |l: &Lap| l.data.last().map_or(0.0, |r| wheels(r).iter().sum::<f32>());
        let fresh = before.is_none_or(|b| b.meta.tyre != lap.meta.tyre || end(lap) + 1.0 < end(b));
        match out.last_mut().filter(|_| !fresh) {
            Some(s) => s.laps.push(i),
            None => out.push(Stint { tyre: lap.meta.tyre, laps: vec![i], wear: None, fade: None }),
        }
        before = Some(lap);
    }
    let usual = normal(laps);
    for s in &mut out {
        let each: Vec<[f32; 4]> = s.laps.iter().filter_map(|i| worn(laps[*i])).collect();
        if !each.is_empty() {
            s.wear = Some(std::array::from_fn(|w| each.iter().map(|d| d[w]).sum::<f32>() / each.len() as f32));
        }
        // Laps by number, so a missing one leaves its gap.
        let points: Vec<(f32, f32)> = s.laps.iter().filter(|i| usual.contains(i)).map(|i| (f32::from(laps[*i].meta.lap), laps[*i].meta.ms as f32)).collect();
        if points.len() >= 4 {
            let n = points.len() as f32;
            let (mx, my) = (points.iter().map(|p| p.0).sum::<f32>() / n, points.iter().map(|p| p.1).sum::<f32>() / n);
            let across = points.iter().map(|p| (p.0 - mx).powi(2)).sum::<f32>().max(1.0);
            let slope = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f32>() / across;
            // How unsure the slope is: one odd lap must not turn into a trend.
            let off = (points.iter().map(|p| (p.1 - my - slope * (p.0 - mx)).powi(2)).sum::<f32>() / (n - 2.0) / across).sqrt();
            s.fade = (off < 60.0 || slope.abs() > off * 2.0).then_some(slope);
        }
    }
    out
}

/// Wear of each wheel after so many more laps at this rate.
pub fn wear_after(now: [f32; 4], per_lap: [f32; 4], laps: f32) -> [f32; 4] {
    std::array::from_fn(|w| (now[w] + per_lap[w] * laps).min(100.0))
}

/// Whole laps until the first wheel reaches `limit` percent.
pub fn laps_until(now: [f32; 4], per_lap: [f32; 4], limit: f32) -> Option<u32> {
    (0..4).filter(|w| per_lap[*w] > 0.01).map(|w| ((limit - now[w]) / per_lap[w]).max(0.0) as u32).min()
}

/// What a setup is like to drive: top speed, the usual slowest speed in slow and in fast corners, and
/// the wear a lap puts on the worst wheel.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Character {
    pub top: f32,
    pub slow: Option<f32>,
    pub fast: Option<f32>,
    pub wear: Option<f32>,
}

/// `corners` is where they are, each with whether it counts as fast: the same ones for every setup.
pub fn character(laps: &[&Lap], corners: &[(f32, bool)]) -> Character {
    let top = median(laps.iter().map(|l| l.data.iter().map(|r| r[SPEED]).fold(0.0, f32::max)).collect()).unwrap_or(0.0);
    let speed = |fast: bool| {
        let each: Vec<f32> = corners.iter().filter(|c| c.1 == fast).filter_map(|(at, _)| {
            let span = |l: &Lap| { let i = |m: f32| ((m.max(0.0) / STEP) as usize).min(l.data.len() - 1); l.data[i(at - 50.0)..=i(at + 50.0)].iter().map(|r| r[SPEED]).fold(f32::MAX, f32::min) };
            median(laps.iter().map(|l| span(l)).collect())
        }).collect();
        (!each.is_empty()).then(|| each.iter().sum::<f32>() / each.len() as f32)
    };
    let wear: Vec<f32> = laps.iter().filter_map(|l| worn(l)).map(|w| w.into_iter().fold(0.0, f32::max)).collect();
    Character { top, slow: speed(false), fast: speed(true), wear: (!wear.is_empty()).then(|| wear.iter().sum::<f32>() / wear.len() as f32) }
}

/// Sector times; 0 where the game didn't send one.
pub fn sectors(lap: &Lap) -> [u32; 3] {
    let m = &lap.meta;
    if m.s1 == 0 || m.s2 == 0 || m.s1 + m.s2 >= m.ms { [0; 3] } else { [m.s1, m.s2, m.ms - m.s1 - m.s2] }
}

pub fn best_sectors(laps: &[&Lap]) -> [u32; 3] {
    std::array::from_fn(|i| laps.iter().filter(|l| l.clean()).map(|l| sectors(l)[i]).filter(|t| *t > 0).min().unwrap_or(0))
}

/// How far a normal lap is from the average, in milliseconds. Needs three.
pub fn spread(times: &[f32]) -> Option<f32> {
    let n = times.len() as f32;
    (times.len() >= 3).then(|| {
        let mean = times.iter().sum::<f32>() / n;
        (times.iter().map(|t| (t - mean).powi(2)).sum::<f32>() / n).sqrt()
    })
}

/// Corners by how much their time varies from lap to lap, the least steady first. `count` says which
/// of the passes belong to the session.
pub fn unsteady(corners: &[CornerRead], count: impl Fn(usize) -> bool) -> Vec<(String, f32)> {
    let mut out: Vec<(String, f32)> = corners.iter().filter(|c| !c.flat).filter_map(|c| {
        let clean: Vec<f32> = c.passes.iter().enumerate().filter(|(i, p)| count(*i) && !p.messy).map(|(_, p)| p.ms).collect();
        Some((c.name.clone(), spread(&clean)?))
    }).collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lap(number: u8, ms: u32, tyre: u8, from: f32) -> Lap {
        let mut l = crate::lap::tests::fake(ms);
        (l.meta.lap, l.meta.tyre) = (number, tyre);
        let n = l.data.len() as f32;
        for (i, r) in l.data.iter_mut().enumerate() {
            for w in 0..4 { r[WEAR + w] = from + (2.0 + w as f32) * i as f32 / (n - 1.0); }
            r[FUEL] = 50.0 - 1.5 * i as f32 / (n - 1.0);
        }
        l
    }

    #[test]
    fn a_stop_starts_a_new_stint_even_on_the_same_tyre() {
        let laps = [lap(1, 80_000, 16, 0.0), lap(2, 80_100, 16, 3.0), lap(3, 79_000, 16, 0.0), lap(4, 81_000, 17, 9.0)];
        let s = stints(&laps.iter().collect::<Vec<_>>());
        assert_eq!(s.iter().map(|s| s.laps.clone()).collect::<Vec<_>>(), [vec![0, 1], vec![2], vec![3]]);
        assert!((s[0].wear.unwrap()[3] - 5.0).abs() < 0.01 && s[0].fade.is_none());
        assert!((fuel_used(&laps[0]).unwrap() - 1.5).abs() < 0.01);
    }

    #[test]
    fn fade_ignores_a_slow_lap() {
        let mut laps: Vec<Lap> = (0..6).map(|i| lap(i + 1, 80_000 + u32::from(i) * 100, 16, f32::from(i) * 3.0)).collect();
        laps[3].meta.ms = 95_000;
        let s = stints(&laps.iter().collect::<Vec<_>>());
        assert!(s.len() == 1 && (s[0].fade.unwrap() - 100.0).abs() < 1.0);
        // One quick lap among steady ones is no trend.
        for (l, ms) in laps.iter_mut().zip([77_000, 80_500, 80_400, 80_600, 80_300, 80_500]) { l.meta.ms = ms; }
        assert_eq!(stints(&laps.iter().collect::<Vec<_>>())[0].fade, None);
    }

    #[test]
    fn a_setup_is_read_from_the_same_corners() {
        // 100 km/h at the line and 0.05 more every metre.
        let laps = [lap(1, 80_000, 16, 0.0), lap(2, 80_000, 16, 5.0)];
        let c = character(&laps.iter().collect::<Vec<_>>(), &[(1050.0, false), (3050.0, true)]);
        assert!((c.top - 299.9).abs() < 0.2 && (c.slow.unwrap() - 150.0).abs() < 0.2 && (c.fast.unwrap() - 250.0).abs() < 0.2 && (c.wear.unwrap() - 5.0).abs() < 0.01);
    }

    #[test]
    fn tyres_are_counted_to_the_first_wheel_that_goes() {
        assert_eq!(laps_until([20.0, 30.0, 10.0, 10.0], [2.0, 4.0, 1.0, 0.0], 70.0), Some(10));
        assert_eq!(laps_until([20.0; 4], [0.0; 4], 70.0), None);
        assert_eq!(wear_after([90.0, 10.0, 0.0, 0.0], [5.0; 4], 4.0), [100.0, 30.0, 20.0, 20.0]);
    }
}
