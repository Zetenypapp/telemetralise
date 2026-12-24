//! One lap: a row of values every 5 metres, and the file it's kept in.

use std::io::{BufRead, Read};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::packets::SetupRow;

pub const STEP: f32 = 5.0;

pub const MS: usize = 0;
pub const SPEED: usize = 1;
/// Percent, like the brake.
pub const THR: usize = 2;
pub const BRK: usize = 3;
/// Percent, left below 0.
pub const STEER: usize = 4;
pub const GEAR: usize = 5;
pub const RPM: usize = 6;
pub const ERS: usize = 7;
pub const BOOST: usize = 8;
pub const FUEL: usize = 9;
pub const X: usize = 10;
pub const Z: usize = 11;
pub const GLAT: usize = 12;
pub const GLON: usize = 13;
/// Floor heights in mm.
pub const FH: usize = 14;
pub const RH: usize = 15;
// Four wheels each: rear left, rear right, front left, front right.
pub const BRAKE_T: usize = 16;
pub const SURF_T: usize = 20;
pub const INNER_T: usize = 24;
pub const LOAD: usize = 28;
/// Percent.
pub const SLIP: usize = 32;
/// Degrees.
pub const ANGLE: usize = 36;
pub const LAT: usize = 40;
pub const LON: usize = 44;
pub const WEAR: usize = 48;
pub const SUSP: usize = 52;
pub const GROUND: usize = 56;
pub const CH: usize = 60;

pub type Row = [f32; CH];
pub const WHEELS: [&str; 4] = ["Rear left", "Rear right", "Front left", "Front right"];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Meta {
    pub session: u64,
    pub track: i32,
    pub length: f32,
    pub lap: u8,
    pub ms: u32,
    pub s1: u32,
    pub s2: u32,
    pub valid: bool,
    /// In the pit lane at some point.
    pub pit: bool,
    /// 16 soft, 17 medium, 18 hard, 7 inter, 8 wet.
    pub tyre: u8,
    pub setup: Option<SetupRow>,
    pub formula: u8,
    pub rain: bool,
    pub track_temp: i8,
    pub air_temp: i8,
    pub race: bool,
    /// Unix seconds.
    pub at: u64,
    pub rival: bool,
    /// Someone else's lap, added from a file. To look at and race against, never to learn from.
    pub friend: bool,
    /// Metres from the line where the game deleted the lap or gave a track limits warning.
    pub cuts: Vec<f32>,
}

impl Meta {
    /// Laps only make a fair yardstick for each other in the same kind of session, weather and car.
    pub fn kind(&self) -> (bool, bool, u8) {
        (self.race, self.rain, self.formula)
    }
}

#[derive(Debug, Clone)]
pub struct Lap {
    pub meta: Meta,
    pub data: Vec<Row>,
}

pub fn tyre_name(tyre: u8) -> &'static str {
    match tyre { 16 => "Soft", 17 => "Medium", 18 => "Hard", 7 => "Inter", 8 => "Wet", _ => "Tyre" }
}

impl Lap {
    /// The lap's rows, resampled to every 5 metres. None if it wasn't seen from line to line.
    pub fn from_rows(rows: &[(f32, Row)], meta: Meta) -> Option<Self> {
        let (first, last) = (rows.first()?, rows.last()?);
        if meta.length < 1000.0 || meta.ms < 20_000 || first.0 > 60.0 || last.0 < meta.length - 60.0 {
            return None;
        }
        // A hole of a second or more (lost packets, a flashback gap) would be made up, not measured.
        if rows.windows(2).any(|w| w[1].0 - w[0].0 > 90.0) {
            return None;
        }
        let mut end = last.1;
        end[MS] = meta.ms as f32;
        let mut start = first.1;
        start[MS] = 0.0;
        let mut data = Vec::with_capacity((meta.length / STEP) as usize + 1);
        let mut i = 0;
        for k in 0..=(meta.length / STEP) as usize {
            let d = k as f32 * STEP;
            while i < rows.len() && rows[i].0 <= d {
                i += 1;
            }
            let (da, a) = if i == 0 { (0.0, &start) } else { (rows[i - 1].0, &rows[i - 1].1) };
            let (db, b) = if i == rows.len() { (meta.length, &end) } else { (rows[i].0, &rows[i].1) };
            data.push(mix(a, b, if db > da { ((d - da) / (db - da)).clamp(0.0, 1.0) } else { 0.0 }));
        }
        Some(Self { meta, data })
    }

    pub fn row(&self, metres: f32) -> Row {
        let x = (metres / STEP).clamp(0.0, (self.data.len() - 1) as f32);
        let i = x as usize;
        if i + 1 < self.data.len() { mix(&self.data[i], &self.data[i + 1], x - i as f32) } else { self.data[i] }
    }

    pub fn at(&self, channel: usize, metres: f32) -> f32 {
        let x = (metres / STEP).clamp(0.0, (self.data.len() - 1) as f32);
        let i = x as usize;
        let a = self.data[i][channel];
        if i + 1 < self.data.len() { a + (self.data[i + 1][channel] - a) * (x - i as f32) } else { a }
    }

    /// Where the lap was after this many milliseconds.
    pub fn metres_at(&self, ms: f32) -> f32 {
        let i = self.data.partition_point(|r| r[MS] <= ms).clamp(1, self.data.len() - 1);
        let (a, b) = (self.data[i - 1][MS], self.data[i][MS]);
        (i as f32 - 1.0 + ((ms - a) / (b - a).max(0.01)).clamp(0.0, 1.0)) * STEP
    }

    /// Milliseconds between two points; the lap time closes the last stretch.
    pub fn between(&self, from: f32, to: f32) -> f32 {
        let end = if to >= self.meta.length - STEP { self.meta.ms as f32 } else { self.at(MS, to) };
        end - self.at(MS, from)
    }

    /// Good enough to learn from: no pit lane and not deleted.
    pub fn clean(&self) -> bool {
        self.meta.valid && !self.meta.pit
    }

    pub fn wear(&self) -> f32 {
        let row = &self.data[self.data.len() / 2];
        row[WEAR..WEAR + 4].iter().sum::<f32>() / 4.0
    }

    fn file(&self, dir: &Path) -> PathBuf {
        let m = &self.meta;
        dir.join("laps").join(m.track.to_string()).join(if m.rival { format!("rival{}{}{}.lap", if m.race { "-race" } else { "" }, if m.rain { "-wet" } else { "" }, if m.formula == 0 { String::new() } else { format!("-f{}", m.formula) }) } else { format!("{}{:016x}-{:03}.lap", if m.friend { "friend-" } else { "" }, m.session, m.lap) })
    }

    /// One JSON line about the lap, then the rows as numbers, packed.
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        let path = self.file(dir);
        std::fs::create_dir_all(path.parent().unwrap())?;
        self.write(&path)
    }

    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        let mut raw = serde_json::to_vec(&self.meta)?;
        raw.push(b'\n');
        raw.extend((CH as u16).to_le_bytes());
        for channel in 0..CH {
            raw.extend(self.data.iter().flat_map(|r| r[channel].to_le_bytes()));
        }
        // Written beside it first, so a crash can't leave half a lap.
        let part = path.with_extension("part");
        std::fs::write(&part, zstd::encode_all(&raw[..], 6)?)?;
        std::fs::rename(part, path)
    }

    pub fn delete(&self, dir: &Path) {
        let _ = std::fs::remove_file(self.file(dir));
    }

    pub fn load(path: &Path) -> Option<Self> {
        // Laps can come from strangers. A real one is under 2 MB, so a bomb stops here.
        let mut raw = Vec::new();
        zstd::Decoder::new(std::fs::File::open(path).ok()?).ok()?.take(8 << 20).read_to_end(&mut raw).ok()?;
        let line = raw.iter().position(|b| *b == b'\n')?;
        let meta: Meta = serde_json::from_slice(&raw[..line]).ok()?;
        let body = &raw[line + 1..];
        let channels = u16::from_le_bytes([*body.first()?, *body.get(1)?]) as usize;
        let body = &body[2..];
        if channels == 0 || body.len() % (channels * 4) != 0 {
            return None;
        }
        let rows = body.len() / 4 / channels;
        if !(1000.0..12_000.0).contains(&meta.length) || rows != (meta.length / STEP) as usize + 1 || meta.ms < 20_000 {
            return None;
        }
        let mut data = vec![[0.0; CH]; rows];
        for channel in 0..channels.min(CH) {
            for (i, row) in data.iter_mut().enumerate() {
                let o = (channel * rows + i) * 4;
                row[channel] = f32::from_le_bytes(body[o..o + 4].try_into().unwrap());
            }
        }
        let sound = data.iter().flatten().all(|v| v.is_finite()) && data.windows(2).all(|w| w[1][MS] >= w[0][MS] - 1.0);
        sound.then_some(Self { meta, data })
    }

    /// A row every 5 metres as a table, for spreadsheets.
    pub fn table(&self) -> String {
        const NAMES: [&str; 16] = ["ms", "speed_kmh", "throttle_pct", "brake_pct", "steer_pct", "gear", "rpm", "battery_pct", "boost", "fuel_kg", "x_m", "z_m", "g_lateral", "g_longitudinal", "front_height_mm", "rear_height_mm"];
        const EACH: [&str; 11] = ["brake_temp_c", "surface_temp_c", "inner_temp_c", "load_n", "slip_pct", "slip_angle_deg", "lateral_n", "longitudinal_n", "wear_pct", "suspension_mm", "ground"];
        let wheels = EACH.iter().flat_map(|n| ["rl", "rr", "fl", "fr"].map(|w| format!("{n}_{w}")));
        let mut out = std::iter::once("metres".to_string()).chain(NAMES.map(String::from)).chain(wheels).collect::<Vec<_>>().join(",");
        for (i, r) in self.data.iter().enumerate() {
            out += &format!("\n{}", i as f32 * STEP);
            for v in r { out += &format!(",{}", (v * 1000.0).round() / 1000.0); }
        }
        out + "\n"
    }
}

/// Between two moments; gear and the like jump instead of sliding.
fn mix(a: &Row, b: &Row, t: f32) -> Row {
    std::array::from_fn(|c| {
        if c == GEAR || c == BOOST || c >= GROUND { if t < 0.5 { a[c] } else { b[c] } } else { a[c] + (b[c] - a[c]) * t }
    })
}

/// What's saved for a track: the driver's own laps, oldest first, the fastest rivals' (one for each
/// kind of session), and laps from friends.
pub fn load_track(dir: &Path, track: i32) -> (Vec<Lap>, Vec<Lap>, Vec<Lap>) {
    let mut laps: Vec<Lap> = std::fs::read_dir(dir.join("laps").join(track.to_string())).into_iter().flatten().flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "lap"))
        .filter_map(|e| Lap::load(&e.path()))
        .collect();
    laps.sort_by_key(|l| (l.meta.at, l.meta.lap));
    let (rivals, friends);
    (rivals, laps) = laps.into_iter().partition(|l| l.meta.rival);
    (friends, laps) = laps.into_iter().partition(|l| l.meta.friend);
    (laps, rivals, friends)
}

/// About every own lap on every track, without reading the laps themselves.
pub fn history(dir: &Path) -> Vec<Meta> {
    let files = std::fs::read_dir(dir.join("laps")).into_iter().flatten().flatten().flat_map(|d| std::fs::read_dir(d.path()).into_iter().flatten().flatten());
    files.filter(|f| f.path().extension().is_some_and(|x| x == "lap")).filter_map(|f| {
        let mut line = Vec::new();
        let mut file = std::io::BufReader::new(zstd::Decoder::new(std::fs::File::open(f.path()).ok()?).ok()?.take(1 << 16));
        file.read_until(b'\n', &mut line).ok()?;
        serde_json::from_slice::<Meta>(&line).ok()
    }).filter(|m| !m.rival && !m.friend && m.ms > 0).collect()
}

/// Tracks with saved laps, the one driven last first.
pub fn tracks(dir: &Path) -> Vec<i32> {
    let mut found: Vec<_> = std::fs::read_dir(dir.join("laps")).into_iter().flatten().flatten()
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.file_name().to_str()?.parse().ok()?)))
        .collect();
    found.sort();
    found.into_iter().rev().map(|(_, t)| t).collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn fake(ms: u32) -> Lap {
        let rows: Vec<(f32, Row)> = (0..2000).map(|i| {
            let mut r = [0.0; CH];
            r[MS] = i as f32 * ms as f32 / 2000.0;
            r[SPEED] = 100.0 + i as f32 / 10.0;
            r[GEAR] = (i / 500) as f32;
            (i as f32 * 2.0, r)
        }).collect();
        Lap::from_rows(&rows, Meta { length: 4000.0, ms, valid: true, session: 7, lap: 3, track: 99, ..Meta::default() }).unwrap()
    }

    #[test]
    fn resamples_and_survives_a_save() {
        let lap = fake(80_000);
        assert_eq!(lap.data.len(), 801);
        assert!((lap.at(SPEED, 1000.0) - 150.0).abs() < 0.1);
        assert!((lap.metres_at(40_000.0) - 2000.0).abs() < 2.0);
        assert!((lap.between(0.0, 4000.0) - 80_000.0).abs() < 1.0);
        let dir = std::env::temp_dir().join("telemetralise-lap-test");
        let _ = std::fs::remove_dir_all(&dir);
        lap.save(&dir).unwrap();
        let (laps, rival, _) = load_track(&dir, 99);
        assert!(rival.is_empty() && laps.len() == 1 && laps[0].data == lap.data && laps[0].meta.ms == 80_000);
        // A damaged file is skipped, not a crash.
        std::fs::write(dir.join("laps/99/broken.lap"), b"nope").unwrap();
        assert_eq!(load_track(&dir, 99).0.len(), 1);
        // So is one from a stranger whose numbers can't be right.
        let mut odd = lap.clone();
        odd.meta.friend = true;
        odd.data[50][SPEED] = f32::NAN;
        odd.save(&dir).unwrap();
        assert!(load_track(&dir, 99).2.is_empty());
        odd.data[50][SPEED] = 100.0;
        odd.save(&dir).unwrap();
        assert_eq!((load_track(&dir, 99).0.len(), load_track(&dir, 99).2.len()), (1, 1));
        odd.data.truncate(700);
        odd.save(&dir).unwrap();
        assert!(load_track(&dir, 99).2.is_empty());
        assert_eq!(lap.table().lines().next().unwrap().split(',').count(), CH + 1);
        assert_eq!(lap.table().lines().count(), 802);
        assert_eq!(history(&dir).iter().map(|m| m.ms).collect::<Vec<_>>(), [80_000], "own laps only");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn half_a_lap_is_no_lap() {
        let rows: Vec<(f32, Row)> = (0..500).map(|i| (i as f32 * 2.0, [0.0; CH])).collect();
        assert!(Lap::from_rows(&rows, Meta { length: 4000.0, ms: 80_000, ..Meta::default() }).is_none());
    }
}
