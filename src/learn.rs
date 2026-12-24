//! What the laps say: how much grip the car has, how fast each corner can go, where time is lost
//! and what to try on the setup. Everything here comes from the driver's own laps.

use crate::lap::*;
use crate::packets::SetupRow;

/// Most grip seen per kilo of load, by load, for each axle.
#[derive(Debug, Clone, Default)]
pub struct Grip {
    front: Vec<(f32, f32)>,
    rear: Vec<(f32, f32)>,
}

fn interp(points: &[(f32, f32)], x: f32) -> f32 {
    let i = points.partition_point(|p| p.0 <= x);
    if i == 0 {
        return points[0].1;
    }
    if i == points.len() {
        return points[i - 1].1;
    }
    let (a, b) = (points[i - 1], points[i]);
    a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0)
}

fn percentile(values: &mut [f32], p: f32) -> f32 {
    if values.is_empty() {
        return 0.0;
    }
    values.sort_unstable_by(f32::total_cmp);
    values[((values.len() - 1) as f32 * p).round() as usize]
}

fn median(mut values: Vec<f32>) -> f32 {
    percentile(&mut values, 0.5)
}

impl Grip {
    /// None without the per-wheel forces (F1 24 format, or a lap from before they were kept).
    pub fn learn(laps: &[&Lap]) -> Option<Self> {
        let axle = |wheels: [usize; 2]| -> Vec<(f32, f32)> {
            (1..14).filter_map(|band| {
                let (lo, hi) = (band as f32 * 800.0, (band + 1) as f32 * 800.0);
                let mut mu: Vec<f32> = laps.iter().flat_map(|l| &l.data).flat_map(|r| wheels.map(|w| (r[LOAD + w], r[LAT + w].hypot(r[LON + w]))))
                    .filter(|(load, _)| (lo..hi).contains(load)).map(|(load, force)| force / load).collect();
                (mu.len() > 60).then(|| ((lo + hi) / 2.0, percentile(&mut mu, 0.97)))
            }).collect()
        };
        let grip = Self { rear: axle([0, 1]), front: axle([2, 3]) };
        (!grip.front.is_empty() && !grip.rear.is_empty()).then_some(grip)
    }

    /// Share of the grip in use, front and rear.
    pub fn used(&self, r: &Row) -> [f32; 2] {
        [(&self.front, [2, 3]), (&self.rear, [0, 1])].map(|(limit, wheels)| {
            let force: f32 = wheels.iter().map(|w| r[LAT + w].hypot(r[LON + w])).sum();
            let most: f32 = wheels.iter().map(|w| r[LOAD + w].max(1.0)).map(|load| load * interp(limit, load)).sum();
            force / most.max(1.0)
        })
    }
}

/// One trip through a corner.
#[derive(Debug, Clone, Default)]
pub struct Pass {
    /// Metres from the line of the slowest point.
    pub at: f32,
    pub slowest: f32,
    pub gear: i32,
    pub brake: Option<f32>,
    pub full: Option<f32>,
    pub ms: f32,
    /// The time split up: way in, middle, way out. And the speeds at either end.
    pub part_ms: [f32; 3],
    pub speed_in: f32,
    pub speed_out: f32,
    pub coast_ms: f32,
    /// Share of the grip used round the slowest point, 0 when unknown.
    pub grip: f32,
    pub min_throttle: f32,
    /// Time with the fronts turned well past where grip stops growing (7 to 9 degrees), the rears spinning, a front locking.
    pub push_ms: f32,
    pub spin_ms: f32,
    pub lock_ms: f32,
    /// Left the road or slid: not a speed to aim for.
    pub messy: bool,
    pub wear: f32,
    /// The car really is slowest here, and not just on its way down to the next corner.
    pub real: bool,
}

#[derive(Debug, Clone)]
pub struct Learned {
    pub safe: f32,
    pub max: f32,
    pub brake: Option<f32>,
    pub at: f32,
    pub sure: &'static str,
    pub passes: usize,
    /// Tyre wear on the pass that set `safe`.
    pub wear: f32,
}

impl Learned {
    /// Safe and max on tyres worn this much, once a stint has shown what wear costs.
    pub fn now(&self, cost: Option<f32>, wear: f32) -> (f32, f32) {
        let k = 1.0 - cost.unwrap_or(0.0) * (wear - self.wear);
        (self.safe * k, self.max * k)
    }
}

#[derive(Debug, Clone)]
pub struct CornerRead {
    pub name: String,
    pub at: f32,
    pub from: f32,
    pub to: f32,
    /// One per lap, in the order the laps were given.
    pub passes: Vec<Pass>,
    /// The quickest clean pass.
    pub best: usize,
    pub rival: Option<Pass>,
    pub flat: bool,
    pub learned: Option<Learned>,
}

/// A rear wheel carrying real weight and spinning more than it can use. Measured over 15 tracks: grip
/// holds to about 20% slip in the dry and 30% in the wet.
fn spins(r: &Row, w: usize, rain: bool) -> bool {
    r[THR] > 20.0 && r[LOAD + w] > 1500.0 && r[SLIP + w] > if rain { 30.0 } else { 20.0 }
}

/// Only the unloaded inner rear spins: drive going nowhere.
fn inner_spins(r: &Row, rain: bool) -> bool {
    let light = if r[LOAD] < r[LOAD + 1] { 0 } else { 1 };
    r[THR] > 20.0 && r[SPEED] > 40.0 && r[LOAD + light] <= 1500.0 && r[SLIP + light] > 20.0 && !spins(r, 1 - light, rain)
}

fn is_off(ground: f32) -> bool {
    // 0 tarmac, 1 kerb, 2 concrete, 9 cobblestone, 11 ridged: the rest is grass, gravel and so on.
    !matches!(ground as u8, 0 | 1 | 2 | 9 | 11)
}

fn pass(lap: &Lap, at: f32, from: f32, to: f32, grip: Option<&Grip>) -> Pass {
    let d = &lap.data;
    let last = d.len() - 1;
    let ix = |m: f32| ((m / STEP).round().max(0.0) as usize).min(last);
    let (a, b) = (ix(from.max(at - 90.0)), ix(to.min(at + 90.0)));
    let i = (a..=b).min_by(|x, y| d[*x][SPEED].total_cmp(&d[*y][SPEED])).unwrap_or(a);
    let mut p = Pass {
        at: i as f32 * STEP, slowest: d[i][SPEED], gear: d[i][GEAR] as i32, ms: lap.between(from, to),
        part_ms: { let (a, b) = ((at - 30.0).max(from), (at + 30.0).min(to)); [lap.between(from, a), lap.between(a, b), lap.between(b, to)] },
        speed_in: d[ix(from)][SPEED], speed_out: d[ix(to)][SPEED],
        wear: d[i][WEAR..WEAR + 4].iter().sum::<f32>() / 4.0, min_throttle: 100.0, ..Pass::default()
    };
    // The last braking before the slowest point, back to where it began.
    if let Some(mut q) = (i.saturating_sub(60).max(ix(from))..=i).rev().find(|q| d[*q][BRK] > 20.0) {
        // A release shorter than 30 m is still the same braking.
        while let Some(back) = (1..=6).find(|back| q >= *back && d[q - back][BRK] > 20.0) {
            q -= back;
        }
        p.brake = Some(q as f32 * STEP);
    }
    p.full = (i..(i + 110).min(d.len().saturating_sub(4))).find(|q| d[*q..q + 4].iter().all(|r| r[THR] > 95.0)).map(|q| q as f32 * STEP);
    let near = i.saturating_sub(4)..=(i + 4).min(last);
    if let Some(grip) = grip {
        let n = near.clone().count() as f32;
        let sum = near.clone().fold([0.0; 2], |s, k| { let u = grip.used(&d[k]); [s[0] + u[0], s[1] + u[1]] });
        p.grip = sum[0].max(sum[1]) / n;
    }
    for k in ix(from)..ix(to) {
        let (r, ms) = (&d[k], d[k + 1][MS] - d[k][MS]);
        p.min_throttle = p.min_throttle.min(r[THR]);
        if r[THR] < 5.0 && r[BRK] < 5.0 { p.coast_ms += ms; }
        if r[SPEED] > 50.0 && (r[ANGLE + 2].abs() + r[ANGLE + 3].abs()) / 2.0 > 10.5 { p.push_ms += ms; }
        if spins(r, 0, lap.meta.rain) || spins(r, 1, lap.meta.rain) { p.spin_ms += ms; }
        if r[BRK] > 20.0 && r[SLIP + 2].min(r[SLIP + 3]) < -20.0 { p.lock_ms += ms; }
    }
    let around = &d[a..=b];
    p.messy = !lap.clean() || around.iter().any(|r| r[GROUND..GROUND + 4].iter().filter(|g| is_off(**g)).count() >= 2
        || (r[ANGLE].abs() + r[ANGLE + 1].abs()) / 2.0 > 14.0);
    p.real = d[i.saturating_sub(6)..=(i + 6).min(last)].iter().all(|r| r[SPEED] >= p.slowest - 3.0) && i > a;
    p
}

/// Reads every corner of every lap. `grip` comes from the laps being learned from.
pub fn read(laps: &[&Lap], rival: Option<&Lap>, corners: &[(String, f32)], length: f32, grip: Option<&Grip>) -> Vec<CornerRead> {
    if laps.is_empty() {
        return Vec::new();
    }
    let mut corners = corners.to_vec();
    loop {
        let mut out = read_each(laps, rival, &corners, length, grip);
        // Two corners on the map that are one to the car: everyone is slowest at the same spot.
        let spot = |c: &CornerRead| median(c.passes.iter().map(|p| p.at).collect());
        if let Some(k) = (1..out.len()).find(|k| spot(&out[*k]) - spot(&out[k - 1]) < 40.0) {
            let at = spot(&out[k - 1]).clamp(corners[k - 1].1, corners[k].1);
            let (_, number) = corners[k].0.rsplit_once(' ').unwrap_or(("", &corners[k].0));
            let name = format!("{}-{number}", corners[k - 1].0.split('-').next().unwrap_or_default());
            corners[k - 1] = (name, at);
            corners.remove(k);
            continue;
        }
        let mut last_at = f32::NEG_INFINITY;
        for c in &mut out {
            c.learned = learn_corner(c).filter(|l| l.at - last_at >= 60.0); // A chicane counts once.
            if let Some(l) = &c.learned {
                last_at = l.at;
            }
        }
        return out;
    }
}

fn read_each(laps: &[&Lap], rival: Option<&Lap>, corners: &[(String, f32)], length: f32, grip: Option<&Grip>) -> Vec<CornerRead> {
    let n = corners.len();
    corners.iter().enumerate().map(|(k, (name, at))| {
        let from = if k == 0 { 0.0 } else { (corners[k - 1].1 + at) / 2.0 };
        let to = if k + 1 < n { (corners[k + 1].1 + at) / 2.0 } else { length };
        let passes: Vec<Pass> = laps.iter().map(|l| pass(l, *at, from, to, grip)).collect();
        let quickest = |clean: bool| passes.iter().enumerate().filter(|(_, p)| !clean || !p.messy).min_by(|a, b| a.1.ms.total_cmp(&b.1.ms)).map(|x| x.0);
        CornerRead {
            name: name.clone(), at: *at, from, to, best: quickest(true).or(quickest(false)).unwrap_or(0),
            flat: median(passes.iter().map(|p| p.min_throttle).collect()) > 95.0,
            rival: rival.filter(|r| (r.meta.length - length).abs() < 5.0).map(|r| pass(r, *at, from, to, None)), passes, learned: None,
        }
    }).collect()
}

/// Safe is a speed that held twice. Max raises each pass by the grip it left unused: cornering force
/// grows with speed squared. The extra downforce at that speed is left out, so it errs low.
fn learn_corner(c: &CornerRead) -> Option<Learned> {
    if c.flat {
        return None;
    }
    let mut good: Vec<&Pass> = c.passes.iter().filter(|p| p.real && !p.messy).collect();
    good.sort_by(|a, b| b.slowest.total_cmp(&a.slowest));
    let fastest = *good.first()?;
    let safe = good.get(1).unwrap_or(&fastest);
    // Far from the limit says little about where it is.
    let mut tops: Vec<f32> = good.iter().filter(|p| p.grip > 0.7).map(|p| p.slowest / p.grip.min(1.0).sqrt()).collect();
    tops.sort_by(|a, b| b.total_cmp(a));
    // One odd pass shouldn't set the limit once there are enough of them, and nothing much past
    // what was driven is worth promising.
    let max = tops.get(usize::from(tops.len() >= 3)).copied().unwrap_or(0.0).min(fastest.slowest * 1.07).max(fastest.slowest);
    let spread = max - tops.last().copied().unwrap_or(max);
    let quick = good.iter().map(|p| p.ms).fold(f32::MAX, f32::min) + 150.0;
    Some(Learned {
        safe: safe.slowest, max, at: fastest.at, passes: good.len(), wear: safe.wear,
        // The latest braking that still made a quick corner of it.
        brake: good.iter().filter(|p| p.ms <= quick).filter_map(|p| p.brake).filter(|b| *b < fastest.at).fold(None, |a: Option<f32>, b| Some(a.map_or(b, |a| a.max(b)))),
        sure: if tops.len() >= 6 && spread <= max * 0.1 { "Sure" } else if tops.len() >= 4 && spread <= max * 0.15 { "Fairly sure" } else { "Rough guess" },
    })
}

/// How much corner speed goes per percent of tyre wear, as a share (0.001 = 0.1%). Needs a real
/// stint: 8 clean laps and 12 points of wear between them. Fuel burns off meanwhile, so this is
/// what a stint costs, not the rubber alone.
pub fn wear_cost(corners: &[CornerRead]) -> Option<f32> {
    let (mut points, mut laps, mut low, mut high) = (Vec::new(), 0, f32::MAX, f32::MIN);
    for c in corners.iter().filter(|c| c.learned.is_some()) {
        let good: Vec<&Pass> = c.passes.iter().filter(|p| p.real && !p.messy).collect();
        laps = laps.max(good.len());
        let mean = good.iter().map(|p| p.slowest).sum::<f32>() / good.len().max(1) as f32;
        for p in good {
            points.push((p.wear, p.slowest / mean));
            (low, high) = (low.min(p.wear), high.max(p.wear));
        }
    }
    if laps < 8 || high - low < 12.0 {
        return None;
    }
    let n = points.len() as f32;
    let (mx, my) = (points.iter().map(|p| p.0).sum::<f32>() / n, points.iter().map(|p| p.1).sum::<f32>() / n);
    let slope = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f32>() / points.iter().map(|p| (p.0 - mx).powi(2)).sum::<f32>().max(1.0);
    Some((-slope).clamp(0.0, 0.01))
}

/// The best time these laps' corners add up to.
pub fn ideal_ms(corners: &[CornerRead]) -> f32 {
    corners.iter().map(|c| c.passes[c.best].ms).sum()
}

/// The line to drive: each corner's best pass joined up, or the rival's where they were clearly
/// quicker. Put together from driven laps, not a calculated racing line.
pub fn guide(laps: &[&Lap], rival: Option<&Lap>, corners: &[CornerRead]) -> Option<Lap> {
    let first = laps.first()?;
    let n = first.data.len();
    if corners.is_empty() || laps.iter().any(|l| l.data.len() != n) {
        return None;
    }
    let rival = rival.filter(|r| r.data.len() == n);
    let mut lap = Lap { meta: Meta { valid: true, ..first.meta.clone() }, data: Vec::with_capacity(n) };
    let (mut k, mut clock, mut from) = (0, 0.0, None);
    let mut sources: Vec<&Lap> = Vec::with_capacity(n);
    for i in 0..n {
        while k + 1 < corners.len() && i as f32 * STEP >= corners[k].to {
            k += 1;
        }
        let c = &corners[k];
        let source = match (rival, &c.rival) {
            (Some(lap), Some(p)) if p.ms + 200.0 < c.passes[c.best].ms => lap,
            _ => laps[c.best],
        };
        if from != Some(k) {
            // The clock carries on from where the last corner left it.
            clock = lap.data.last().map_or(0.0, |r: &Row| r[MS] + source.data[i][MS] - source.data[i - 1][MS]) - source.data[i][MS];
            from = Some(k);
        }
        let mut row = source.data[i];
        row[MS] += clock;
        lap.data.push(row);
        sources.push(source);
    }
    lap.meta.ms = lap.data[n - 1][MS] as u32;
    // Two lines never meet exactly: blend the joins over 45 m either side.
    for (i, row) in lap.data.iter_mut().enumerate() {
        let near = &sources[i.saturating_sub(9)..(i + 10).min(n)];
        for c in [X, Z] {
            row[c] = near.iter().map(|l| l.data[i][c]).sum::<f32>() / near.len() as f32;
        }
    }
    Some(lap)
}

/// What to say over the radio about the lap that just finished.
pub fn lap_talk(ms: u32, best_ms: Option<u32>, corners: &[CornerRead], pass: Option<usize>) -> String {
    let mut said = format!("{} {:.1}. ", ms / 60_000, (ms % 60_000) as f32 / 1000.0);
    match best_ms {
        Some(best) if ms > best => said += &format!("{:.1} off your best. ", (ms - best) as f32 / 1000.0),
        _ => said += "Your best lap. ",
    }
    let worst = pass.and_then(|i| corners.iter().filter(|c| !c.flat).map(|c| (c, &c.passes[i], c.passes[i].ms - c.passes[c.best].ms)).max_by(|a, b| a.2.total_cmp(&b.2)));
    if let Some((c, p, lost)) = worst.filter(|w| w.2 >= 80.0) {
        let best = &c.passes[c.best];
        said += &format!("{:.1} lost in {}. ", lost / 1000.0, c.name.to_lowercase());
        let early = best.brake.zip(p.brake).map_or(0.0, |(b, a)| b - a);
        said += &if (8.0..80.0).contains(&early) { format!("Brake {early:.0} metres later.") }
            else if best.slowest - p.slowest >= 3.0 { format!("Carry {:.0} more.", best.slowest - p.slowest) }
            else if best.full.zip(p.full).is_some_and(|(b, a)| a - b >= 10.0) { "Get on the throttle sooner.".into() }
            else { String::new() };
    }
    said
}

/// Where laps get deleted or warned for track limits: the corner and how often, worst first.
pub fn limits(laps: &[&Lap], corners: &[CornerRead]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = corners.iter().map(|c| {
        // The game says so a moment after the corner.
        (c.name.clone(), laps.iter().flat_map(|l| &l.meta.cuts).filter(|d| (c.from..c.to).contains(&(**d - 40.0).max(0.0))).count())
    }).filter(|c| c.1 > 0).collect();
    out.sort_by_key(|c| std::cmp::Reverse(c.1));
    out
}

#[derive(Debug, Clone)]
pub struct Tip {
    pub title: String,
    pub text: String,
    /// Milliseconds it costs in a normal lap.
    pub ms: f32,
    pub at: f32,
}

/// Where the last few laps lose time against the driver's own best pass, and why.
pub fn tips(corners: &[CornerRead]) -> Vec<Tip> {
    let mut out = Vec::new();
    for (k, c) in corners.iter().enumerate() {
        let best = &c.passes[c.best];
        let recent: Vec<&Pass> = c.passes.iter().rev().filter(|p| !p.messy).take(5).collect();
        if recent.len() < 2 {
            continue;
        }
        let mid = |f: &dyn Fn(&Pass) -> Option<f32>| median(recent.iter().filter_map(|p| f(p)).collect());
        let ms = mid(&|p| Some(p.ms)) - best.ms;
        if c.flat {
            // Nothing to do in the corner itself: the speed was lost on the way out of the one before.
            if ms >= 60.0 && k > 0 {
                let slower = best.slowest - mid(&|p| Some(p.slowest));
                let how = if slower >= 1.0 { format!(" You get there {slower:.0} km/h slower than on your best pass.") } else { String::new() };
                out.push(Tip { title: format!("Out of {}", corners[k - 1].name), at: corners[k - 1].at, ms, text: format!("{} is flat, so the time goes at the exit before it.{how}", c.name) });
            }
            continue;
        }
        let mut why = Vec::new();
        if let Some(b) = best.brake {
            let early = b - mid(&|p| p.brake);
            if (8.0..80.0).contains(&early) { why.push(format!("Brake {early:.0} m later, like your best pass.")); }
        }
        let slow = best.slowest - mid(&|p| Some(p.slowest).filter(|_| p.real));
        if slow >= 3.0 && slow < 60.0 && best.real { why.push(format!("Carry {slow:.0} km/h more: {:.0} at the slowest point.", best.slowest)); }
        if let Some(f) = best.full {
            let late = mid(&|p| p.full) - f;
            if (10.0..200.0).contains(&late) { why.push(format!("Get to full throttle {late:.0} m sooner.")); }
        }
        let gear = mid(&|p| Some(p.gear as f32)) as i32;
        if gear != best.gear && best.gear > 0 && gear > 0 { why.push(format!("Take it in gear {}, not {gear}.", best.gear)); }
        let coast = mid(&|p| Some(p.coast_ms)) - best.coast_ms;
        if coast >= 80.0 { why.push(format!("You roll for {:.2} s longer without either pedal.", coast / 1000.0)); }
        let spin = mid(&|p| Some(p.spin_ms)) - best.spin_ms;
        if spin >= 80.0 { why.push(format!("The rears spin for {:.2} s longer: squeeze the throttle.", spin / 1000.0)); }
        let lock = mid(&|p| Some(p.lock_ms));
        if lock >= 60.0 { why.push(format!("A front wheel locks for {:.2} s: ease off the brake as you turn in.", lock / 1000.0)); }
        if ms >= 40.0 {
            if why.is_empty() {
                let slower = [best.speed_in - mid(&|p| Some(p.speed_in)), 0.0, best.speed_out - mid(&|p| Some(p.speed_out))];
                let lost: Vec<f32> = (0..3).map(|i| mid(&|p| Some(p.part_ms[i])) - best.part_ms[i]).collect();
                let i = (0..3).max_by(|a, b| lost[*a].total_cmp(&lost[*b])).unwrap_or(0);
                let place = ["on the way in", "in the middle", "on the way out"][i];
                why.push(if lost[i] < ms * 0.4 { "A little everywhere.".into() } else { format!("{:.2} s of it goes {place}.", lost[i].min(ms) / 1000.0) });
                if slower[i] >= 3.0 { why.push(format!("You {} {:.0} km/h slower than on your best pass.", if i == 0 { "arrive" } else { "leave" }, slower[i])); }
            }
            out.push(Tip { title: c.name.clone(), text: why.join(" "), ms, at: c.at });
        } else if best.brake.is_none() && best.min_throttle > 30.0 && best.grip > 0.0 && best.grip < 0.85 {
            out.push(Tip { title: c.name.clone(), at: c.at, ms: 0.0, text: format!("Try it flat: you lift to {:.0}%, and the tyres only use {:.0}% of their grip.", best.min_throttle, best.grip * 100.0) });
        }
    }
    out.sort_by(|a, b| b.ms.total_cmp(&a.ms));
    out
}

/// Setup changes worth a test, each with what was measured. A test, not a promise.
pub fn setup_ideas(laps: &[&Lap], grip: Option<&Grip>, setup: Option<&SetupRow>) -> Vec<(String, String)> {
    let recent: Vec<&Lap> = laps.iter().rev().filter(|l| l.clean()).take(6).copied().collect();
    let mut out = Vec::new();
    let n = recent.len() as f32;
    if recent.len() < 2 || recent[0].data[100][LOAD] == 0.0 {
        return out;
    }
    let time = |test: &dyn Fn(&Row) -> bool| -> f32 {
        recent.iter().flat_map(|l| l.data.windows(2)).filter(|w| test(&w[0])).map(|w| w[1][MS] - w[0][MS]).sum::<f32>() / n / 1000.0
    };
    if let Some(grip) = grip {
        // Which end runs out first while cornering hard, slow and fast.
        for (label, lo, hi) in [("slow", 60.0, 150.0), ("fast", 180.0, 400.0)] {
            let front = time(&|r| (lo..hi).contains(&r[SPEED]) && r[GLAT].abs() > 1.5 && { let u = grip.used(r); u[0] > 0.95 && u[1] < 0.88 });
            let rear = time(&|r| (lo..hi).contains(&r[SPEED]) && r[GLAT].abs() > 1.5 && { let u = grip.used(r); u[1] > 0.95 && u[0] < 0.88 });
            let now = |v: Option<u8>| v.map_or(String::new(), |v| format!(" (now {v})"));
            if front > 0.5 && front > rear * 1.8 {
                out.push(if label == "slow" {
                    ("Softer front anti-roll bar".into(), format!("In slow corners the front runs out of grip first for {front:.1} s a lap. Try one or two clicks softer{}.", now(setup.map(|s| s.front_anti_roll_bar))))
                } else {
                    ("More front wing".into(), format!("In fast corners the front runs out of grip first for {front:.1} s a lap. Try one click more{}.", now(setup.map(|s| s.front_wing))))
                });
            } else if rear > 0.5 && rear > front * 1.8 {
                out.push(if label == "slow" {
                    ("Softer rear anti-roll bar".into(), format!("In slow corners the rear runs out of grip first for {rear:.1} s a lap. Try one or two clicks softer{}.", now(setup.map(|s| s.rear_anti_roll_bar))))
                } else {
                    ("More rear wing, or less front".into(), format!("In fast corners the rear runs out of grip first for {rear:.1} s a lap. Try one click{}.", now(setup.map(|s| s.rear_wing))))
                });
            }
        }
    }
    let rain = recent[0].meta.rain;
    let (spin, inner) = (time(&|r| spins(r, 0, rain) || spins(r, 1, rain)), time(&|r| inner_spins(r, rain)));
    let lock_now = setup.map_or(String::new(), |s| format!(" (now {})", s.on_throttle));
    if spin > 0.5 && spin > inner {
        out.push(("Lower on-throttle differential".into(), format!("The loaded rear wheel spins for {spin:.1} s a lap on the way out. Try 5 lower{lock_now}, and squeeze the throttle.")));
    } else if inner > 0.8 && setup.is_none_or(|s| s.on_throttle < 100) {
        out.push(("Higher on-throttle differential".into(), format!("The inside rear, with little weight on it, spins alone for {inner:.1} s a lap. More lock sends that drive to the other wheel. Try 5 higher{lock_now}.")));
    }
    let lock = time(&|r| r[BRK] > 20.0 && r[SLIP + 2].min(r[SLIP + 3]) < -20.0);
    if lock > 0.3 {
        out.push(("Less brake pressure, or bias to the rear".into(), format!("A front wheel locks for {lock:.1} s a lap.{}", setup.map_or(String::new(), |s| format!(" Pressure is {}%, bias {}%.", s.brake_pressure, s.brake_bias)))));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_differential_goes_the_right_way() {
        let laps = |load: [f32; 2], slip: [f32; 2]| {
            let mut l = crate::lap::tests::fake(80_000);
            for r in &mut l.data[200..300] { (r[THR], r[LOAD], r[LOAD + 1], r[SLIP], r[SLIP + 1]) = (80.0, load[0], load[1], slip[0], slip[1]); }
            l.data[100][LOAD] = 3000.0;
            [l.clone(), l]
        };
        let idea = |l: [Lap; 2]| setup_ideas(&[&l[0], &l[1]], None, None).into_iter().map(|i| i.0).find(|t| t.contains("differential"));
        assert_eq!(idea(laps([500.0, 6000.0], [60.0, 8.0])).as_deref(), Some("Higher on-throttle differential"));
        assert_eq!(idea(laps([500.0, 6000.0], [60.0, 30.0])).as_deref(), Some("Lower on-throttle differential"));
        assert_eq!(idea(laps([3000.0, 6000.0], [12.0, 10.0])), None);
    }

    fn p(slowest: f32, grip: f32, wear: f32) -> Pass {
        Pass { at: 500.0, slowest, grip, wear, real: true, min_throttle: 0.0, brake: Some(400.0), ms: 1000.0, ..Pass::default() }
    }
    fn corner(passes: Vec<Pass>) -> CornerRead {
        CornerRead { name: "T".into(), at: 500.0, from: 0.0, to: 900.0, passes, best: 0, rival: None, flat: false, learned: None }
    }

    #[test]
    fn safe_is_driven_and_max_adds_the_grip_left() {
        let mut slid = p(130.0, 1.0, 0.0);
        slid.messy = true;
        let l = learn_corner(&corner(vec![p(100.0, 0.81, 0.0), p(104.0, 1.0, 0.0), slid])).unwrap();
        assert_eq!(l.safe, 100.0, "104 was only done once");
        assert!((l.max - 111.1).abs() < 0.2);
        assert_eq!(l.sure, "Rough guess", "two laps are never sure");
        // No forces known: never promise more than was driven.
        assert_eq!(learn_corner(&corner(vec![p(100.0, 0.0, 0.0)])).unwrap().max, 100.0);
    }

    #[test]
    fn wear_needs_a_real_stint() {
        let stint = |laps: usize| {
            let mut c = corner((0..laps).map(|i| p(100.0 - i as f32 * 0.4, 1.0, i as f32 * 4.0)).collect());
            c.learned = learn_corner(&c);
            wear_cost(&[c])
        };
        assert!(stint(3).is_none());
        assert!((stint(10).unwrap() - 0.001).abs() < 0.0002);
    }

    #[test]
    fn the_line_to_drive_stays_on_the_driven_line() {
        // A tight circle: smoothing along the lap would cut it.
        let mut lap = crate::lap::tests::fake(80_000);
        for (i, r) in lap.data.iter_mut().enumerate() {
            let a = i as f32 * 0.3;
            (r[X], r[Z]) = (a.cos() * 15.0, a.sin() * 15.0);
        }
        let corners = [("A".to_string(), 1000.0), ("B".to_string(), 3000.0)];
        let read = read(&[&lap], None, &corners, 4000.0, None);
        let line = guide(&[&lap], None, &read).unwrap();
        assert!(line.data.iter().zip(&lap.data).all(|(a, b)| (a[X] - b[X]).abs() < 0.01 && (a[MS] - b[MS]).abs() < 1.0));
    }

    #[test]
    fn two_corners_at_one_spot_are_one() {
        let mut lap = crate::lap::tests::fake(80_000);
        for (i, r) in lap.data.iter_mut().enumerate() {
            let d = i as f32 * STEP;
            r[SPEED] = 60.0 + (d - 1010.0).abs().min((d - 2500.0).abs()).min(100.0);
        }
        let corners = [("Corner 8", 1000.0), ("Corner 9", 1015.0), ("Corner 10", 2500.0)].map(|(n, d)| (n.to_string(), d));
        let names: Vec<String> = read(&[&lap], None, &corners, 4000.0, None).into_iter().map(|c| c.name).collect();
        assert_eq!(names, ["Corner 8-9", "Corner 10"]);
    }
}
