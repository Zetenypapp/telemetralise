//! Track maps: the ones that come with the app, imported ones, and Spotter's map file format.

use std::path::{Path, PathBuf};

use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};

use crate::lap::{Lap, Meta, CH, SPEED, STEP, X, Z};

pub const NAMES: [(i32, &str); 28] = [
    (0, "Melbourne"), (2, "Shanghai"), (3, "Sakhir"), (4, "Catalunya"), (5, "Monaco"), (6, "Montreal"), (7, "Silverstone"),
    (9, "Hungaroring"), (10, "Spa"), (11, "Monza"), (12, "Singapore"), (13, "Suzuka"), (14, "Yas Marina"), (15, "Texas"),
    (16, "Brazil"), (17, "Austria"), (19, "Mexico"), (20, "Baku"), (26, "Zandvoort"), (27, "Imola"), (29, "Jeddah"),
    (30, "Miami"), (31, "Las Vegas"), (32, "Losail"), (39, "Silverstone (Reverse)"), (40, "Austria (Reverse)"),
    (41, "Zandvoort (Reverse)"), (42, "Madrid"),
];

/// Tracks where the map's own corner count matches the official one, so "Turn 5" is Turn 5.
const OFFICIAL: [i32; 4] = [9, 10, 11, 26];
const YAS_MARINA: [u32; 14] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 12, 13, 15, 16];

pub fn name(track: i32) -> String {
    NAMES.iter().find(|(id, _)| *id == track).map_or_else(|| format!("Track {track}"), |(_, n)| n.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Corner {
    pub number: u32,
    /// Fraction of the lap.
    pub at: f32,
    pub x: f32,
    pub z: f32,
    pub speed_kmh: f32,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Side {
    pub kerb_in: f32,
    pub kerb_out: f32,
    pub paved: f32,
    pub grass: f32,
    pub gravel: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Shape {
    pub track_id: i32,
    pub length_m: f32,
    pub outline: Vec<[f32; 2]>,
    pub corners: Vec<Corner>,
    #[serde(default)]
    pub left: Vec<f32>,
    #[serde(default)]
    pub right: Vec<f32>,
    #[serde(default)]
    pub ground: Vec<[Side; 2]>,
    #[serde(default)]
    pub sectors: Vec<f32>,
    #[serde(default)]
    pub kerb_rules: u8,
}

impl Shape {
    fn sound(&self) -> bool {
        let n = self.outline.len();
        n >= 50 && self.length_m > 1000.0 && self.length_m.is_finite() && self.outline.iter().flatten().all(|v| v.is_finite())
            && self.corners.iter().all(|c| (0.0..=1.0).contains(&c.at))
            && [self.left.len(), self.right.len(), self.ground.len()].iter().all(|len| *len == 0 || *len == n)
    }

    /// Name and metres from the line of every corner.
    pub fn corners(&self) -> Vec<(String, f32)> {
        self.corners.iter().enumerate().map(|(i, c)| {
            let name = match self.track_id {
                14 if self.corners.len() == YAS_MARINA.len() => format!("Turn {}", YAS_MARINA[i]),
                id if OFFICIAL.contains(&id) => format!("Turn {}", c.number),
                // The map leaves out some gentle bends, so its numbers aren't the official ones.
                _ => format!("Corner {}", c.number),
            };
            (name, c.at * self.length_m)
        }).collect()
    }

    /// Points a fixed distance to the side of the line, [left, right] of it.
    pub fn edge(&self, side: usize, out: impl Fn(usize) -> f32) -> Vec<[f32; 2]> {
        let n = self.outline.len();
        (0..n).map(|i| {
            let (a, b) = (self.outline[(i + n - 1) % n], self.outline[(i + 1) % n]);
            let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
            let len = dx.hypot(dz).max(0.01);
            let s = if side == 0 { 1.0 } else { -1.0 } * out(i);
            [self.outline[i][0] + dz / len * s, self.outline[i][1] - dx / len * s]
        }).collect()
    }

    /// The middle of the road, a point every 5 metres like a lap.
    pub fn middle(&self) -> Lap {
        let n = self.outline.len();
        let data = (0..=(self.length_m / STEP) as usize).map(|i| {
            let x = i as f32 * STEP / self.length_m * n as f32;
            let (a, b, t) = (self.outline[x as usize % n], self.outline[(x as usize + 1) % n], x.fract());
            let mut row = [0.0; CH];
            (row[X], row[Z]) = (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t);
            row
        }).collect();
        Lap { meta: Meta { track: self.track_id, length: self.length_m, ..Meta::default() }, data }
    }

    /// Four points for every one, on a smooth curve through them, so bends don't look cut.
    pub fn fine(&self) -> Self {
        let n = self.outline.len();
        let curve = |p: [f32; 4], t: f32| 0.5 * (2.0 * p[1] + (p[2] - p[0]) * t + (2.0 * p[0] - 5.0 * p[1] + 4.0 * p[2] - p[3]) * t * t + (3.0 * p[1] - p[0] - 3.0 * p[2] + p[3]) * t * t * t);
        let spread = |list: &[f32]| -> Vec<f32> { (0..list.len() * 4).map(|k| { let (i, t) = (k / 4, (k % 4) as f32 / 4.0); list[i] + (list[(i + 1) % list.len()] - list[i]) * t }).collect() };
        Self {
            outline: (0..n * 4).map(|k| std::array::from_fn(|c| curve([n - 1, 0, 1, 2].map(|o| self.outline[(k / 4 + o) % n][c]), (k % 4) as f32 / 4.0))).collect(),
            left: spread(&self.left), right: spread(&self.right),
            ground: (0..self.ground.len() * 4).map(|k| self.ground[k / 4]).collect(),
            ..self.clone()
        }
    }

    /// A map drawn from a driven lap, for a track nobody mapped yet: the line, no edges or kerbs.
    pub fn from_lap(lap: &Lap) -> Self {
        let n = 500;
        let length = lap.meta.length;
        let outline: Vec<[f32; 2]> = (0..n).map(|i| { let m = i as f32 / n as f32 * length; [lap.at(X, m), lap.at(Z, m)] }).collect();
        // A corner is where the car is slowest for 150 m around and clearly slower than on the way in.
        let reach = (75.0 / STEP) as usize;
        let speed: Vec<f32> = lap.data.iter().map(|r| r[SPEED]).collect();
        let mut corners: Vec<Corner> = Vec::new();
        for i in reach..speed.len().saturating_sub(reach) {
            let around = &speed[i - reach..=i + reach];
            if around.iter().any(|s| *s < speed[i]) || around.iter().fold(0.0f32, |a, b| a.max(*b)) < speed[i] + 12.0 {
                continue;
            }
            let at = i as f32 * STEP / length;
            if corners.last().is_some_and(|c| (at - c.at) * length < 75.0) {
                continue;
            }
            corners.push(Corner { number: corners.len() as u32 + 1, at, x: lap.data[i][X], z: lap.data[i][Z], speed_kmh: speed[i] });
        }
        Self { track_id: lap.meta.track, length_m: length, outline, corners, ..Self::default() }
    }
}

fn own_file(dir: &Path, track: i32) -> PathBuf {
    dir.join("maps").join(format!("{track}.json"))
}

fn built_in(track: i32) -> Option<Shape> {
    use std::{collections::HashMap, sync::OnceLock};
    static MAPS: OnceLock<HashMap<i32, Shape>> = OnceLock::new();
    MAPS.get_or_init(|| serde_json::from_str(include_str!("../assets/maps.json")).expect("the built-in maps")).get(&track).cloned()
}

/// The imported map of a track if there is one, else the one that came with the app.
pub fn load(dir: &Path, track: i32) -> Option<Shape> {
    std::fs::read(own_file(dir, track)).ok().and_then(|b| serde_json::from_slice::<Shape>(&b).ok()).filter(Shape::sound).or_else(|| built_in(track))
}

pub fn export(shape: &Shape) -> String {
    let json = serde_json::to_vec(shape).unwrap_or_default();
    serde_json::json!({ "spotter_map": 1, "track": shape.track_id, "files": { "json": STANDARD.encode(json) } }).to_string()
}

/// Puts a shared map in place. The imported map it replaces is kept beside it as a backup.
pub fn import(dir: &Path, text: &str) -> Result<i32, String> {
    let bad = || "not a track map".to_string();
    let value: serde_json::Value = serde_json::from_str(text).map_err(|_| bad())?;
    if value["spotter_map"] != 1 {
        return Err(bad());
    }
    let track = value["track"].as_i64().filter(|t| NAMES.iter().any(|(id, _)| i64::from(*id) == *t)).ok_or_else(bad)? as i32;
    let bytes = STANDARD.decode(value["files"]["json"].as_str().ok_or_else(bad)?).map_err(|_| bad())?;
    let mut shape: Shape = serde_json::from_slice(&bytes).map_err(|_| bad())?;
    if !shape.sound() {
        return Err(bad());
    }
    shape.track_id = track;
    let path = own_file(dir, track);
    let write = || -> std::io::Result<()> {
        std::fs::create_dir_all(path.parent().unwrap())?;
        if path.exists() {
            std::fs::rename(&path, path.with_extension(format!("backup-{}.json", crate::engine::unix_now())))?;
        }
        std::fs::write(&path, serde_json::to_vec(&shape)?)
    };
    write().map_err(|e| e.to_string())?;
    Ok(track)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_built_in_map_is_sound() {
        let found: Vec<i32> = NAMES.iter().map(|(id, _)| *id).filter(|id| built_in(*id).is_some_and(|s| s.sound())).collect();
        assert_eq!(found.len(), 26);
        assert_eq!(built_in(14).unwrap().corners()[10].0, "Turn 12");
    }

    #[test]
    fn a_map_goes_out_and_comes_back() {
        let dir = std::env::temp_dir().join("telemetralise-map-test");
        let _ = std::fs::remove_dir_all(&dir);
        let mut shape = built_in(11).unwrap();
        shape.length_m += 7.0;
        assert_eq!(import(&dir, &export(&shape)), Ok(11));
        assert_eq!(load(&dir, 11).unwrap().length_m, shape.length_m);
        for junk in ["{}", "nope", r#"{"spotter_map":1,"track":11,"files":{"json":"e30="}}"#, r#"{"spotter_map":1,"track":999,"files":{}}"#] {
            assert!(import(&dir, junk).is_err());
        }
        assert_eq!(load(&dir, 11).unwrap().length_m, shape.length_m);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
