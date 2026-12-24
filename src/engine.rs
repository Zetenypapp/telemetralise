//! Turns the game's packets into the state of the car now and finished laps on disk.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

use crate::lap::*;
use crate::learn::{self, CornerRead, Grip};
use crate::packets::*;
use crate::track::{self, Shape};

/// The rival's laps only need what every car sends.
type Light = (f32, [f32; 8]);

/// The car at one moment.
pub struct Moment(pub Row);

impl Default for Moment {
    fn default() -> Self {
        Self([0.0; CH])
    }
}

impl std::ops::Deref for Moment {
    type Target = Row;
    fn deref(&self) -> &Row {
        &self.0
    }
}

impl std::ops::DerefMut for Moment {
    fn deref_mut(&mut self) -> &mut Row {
        &mut self.0
    }
}

#[derive(Default)]
struct Rival {
    lap: u8,
    last_ms: u32,
    rows: Vec<Light>,
}

/// What the laps of this track add up to, worked out again whenever a lap is added or removed.
#[derive(Default)]
pub struct Study {
    pub shape: Option<Shape>,
    pub laps: Vec<Lap>,
    rivals: Vec<Lap>,
    /// Laps added from files, the newest last.
    pub friends: Vec<Lap>,
    /// The fastest rival and the driver's own best, both of the same kind of session as now: fuel
    /// and traffic make a qualifying lap no yardstick for a race, nor a dry one in the rain.
    pub rival: Option<Lap>,
    pub best: Option<usize>,
    /// Race, rain, formula and tyre now; None goes by the newest lap.
    pub kind: Option<(bool, bool, u8)>,
    pub tyre: Option<u8>,
    /// The map with more points, for drawing.
    pub fine: Option<Shape>,
    /// The middle of the road as a lap without any driving, to draw by until there's a real one.
    pub middle: Option<Lap>,
    pub grip: Option<Grip>,
    /// Laps with the same tyre, setup and weather as the last one: what's learned from.
    pub like: Vec<usize>,
    pub corners: Vec<CornerRead>,
    pub wear_cost: Option<f32>,
    /// The line to drive.
    pub guide: Option<Lap>,
    /// Raised with every change, so pages know to refresh what they keep.
    pub version: u64,
}

impl Study {
    pub fn load(dir: &std::path::Path, track: i32) -> Self {
        let (laps, rivals, friends) = load_track(dir, track);
        let mut study = Self { shape: track::load(dir, track), laps, rivals, friends, ..Self::default() };
        study.refresh();
        study
    }

    pub fn refresh(&mut self) {
        self.version += 1;
        let kind = self.kind.or(self.laps.last().map(|l| l.meta.kind())).unwrap_or_default();
        let fastest = |test: &dyn Fn(&Lap) -> bool| self.laps.iter().enumerate().filter(|(_, l)| test(l)).min_by_key(|(_, l)| l.meta.ms).map(|x| x.0);
        self.best = fastest(&|l| l.clean() && l.meta.kind() == kind).or(fastest(&|l| l.clean() && l.meta.rain == kind.1)).or(fastest(&|l| l.clean())).or(fastest(&|_| true));
        self.rival = self.rivals.iter().find(|r| r.meta.kind() == kind).or(self.rivals.iter().find(|r| r.meta.kind() == (!kind.0, kind.1, kind.2))).cloned();
        self.like.clear();
        self.corners.clear();
        self.grip = None;
        self.wear_cost = None;
        self.guide = None;
        // Learn from what's on the car now, once there are laps like it.
        let now = |l: &&Lap| l.clean() && l.meta.kind() == kind && self.tyre.is_none_or(|t| t == l.meta.tyre);
        self.fine = self.shape.as_ref().map(Shape::fine);
        self.middle = self.shape.as_ref().filter(|_| self.laps.is_empty()).map(Shape::middle);
        let Some(last) = self.laps.iter().rev().find(now).or(self.laps.iter().rev().find(|l| l.clean())).or(self.laps.last()).map(|l| l.meta.clone()) else { return };
        if self.shape.is_none() {
            self.shape = self.best.map(|b| Shape::from_lap(&self.laps[b]));
            self.fine = self.shape.as_ref().map(Shape::fine);
        }
        self.like = self.laps.iter().enumerate().filter(|(_, l)| !l.meta.pit && alike(&l.meta, &last)).map(|x| x.0).collect();
        // The newest 40 are plenty, and keep this quick.
        let skip = self.like.len().saturating_sub(40);
        self.like.drain(..skip);
        let laps: Vec<&Lap> = self.like.iter().map(|i| &self.laps[*i]).collect();
        self.grip = Grip::learn(&laps);
        if let Some(shape) = &self.shape {
            self.corners = learn::read(&laps, self.rival.as_ref(), &shape.corners(), last.length, self.grip.as_ref());
        }
        self.guide = learn::guide(&laps, self.rival.as_ref(), &self.corners);
        self.wear_cost = learn::wear_cost(&self.corners);
    }

    pub fn like_laps(&self) -> Vec<&Lap> {
        self.like.iter().map(|i| &self.laps[*i]).collect()
    }

    pub fn best_lap(&self) -> Option<&Lap> {
        self.best.map(|b| &self.laps[b])
    }
}

/// A setup without what changes while driving: fuel, and the differential and brake bias dials.
pub fn fixed(s: SetupRow) -> SetupRow {
    SetupRow { fuel_load: 0.0, on_throttle: 0, brake_bias: 0, ..s }
}

/// Fuel aside, the same car on the same tyre in the same weather, and not qualifying with racing.
fn alike(a: &Meta, b: &Meta) -> bool {
    let setup = |m: &Meta| m.setup.map(fixed);
    a.tyre == b.tyre && a.kind() == b.kind() && setup(a) == setup(b)
}

#[derive(Default)]
pub struct Engine {
    pub dir: PathBuf,
    pub study: Study,
    pub last_packet: Option<Instant>,
    pub packets: u64,
    pub format: u16,
    pub problem: Option<String>,
    pub session: Session,
    pub track: Option<i32>,
    /// The car now, and how far round it is.
    pub now: Moment,
    pub metres: f32,
    pub lap: Option<LapRow>,
    pub tyre: u8,
    pub tyre_age: u8,
    pub fuel_laps: f32,
    /// How far back the next car is.
    pub gap_behind: Option<u32>,
    pub rev_lights: u8,
    pub drs: bool,
    pub damage: Option<DamageRow>,
    pub setup: Option<SetupRow>,
    /// This lap so far.
    pub rows: Vec<(f32, Row)>,
    /// Laps finished in this session: number, time, valid.
    pub done: Vec<(u8, u32, bool)>,
    /// Finished laps no one has read out yet.
    pub news: Vec<usize>,
    /// When a recording was made: its laps aren't from now.
    pub clock: Option<u64>,
    uid: u64,
    frame: u32,
    fresh: bool,
    player: usize,
    number: u8,
    last_ms: u32,
    valid: bool,
    pit: bool,
    cuts: Vec<f32>,
    before: Vec<(f32, Row)>,
    rivals: HashMap<usize, Rival>,
    cars: Vec<(TelemetryRow, MotionRow)>,
    telemetry: Vec<TelemetryRow>,
}

pub fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Engine {
    pub fn new(dir: PathBuf) -> Self {
        let track = tracks(&dir).first().copied();
        let study = track.map(|t| Study::load(&dir, t)).unwrap_or_default();
        Self { dir, study, track, ..Self::default() }
    }

    pub fn session_id(&self) -> u64 {
        self.uid
    }

    pub fn connected(&self) -> bool {
        self.last_packet.is_some_and(|t| t.elapsed().as_secs_f32() < 2.0)
    }

    /// Driving a lap right now, not sitting in a menu.
    pub fn driving(&self) -> bool {
        self.connected() && self.lap.is_some() && !self.session.is_spectating
    }

    pub fn open_track(&mut self, track: i32) {
        if self.track != Some(track) {
            self.track = Some(track);
            let version = self.study.version;
            self.study = Study::load(&self.dir, track);
            self.study.version += version;
            self.news.clear();
        }
    }

    pub fn remove_lap(&mut self, index: usize) {
        self.study.laps.remove(index).delete(&self.dir);
        self.news.clear();
        self.study.refresh();
    }

    pub fn remove_friend(&mut self, index: usize) {
        self.study.friends.remove(index).delete(&self.dir);
    }

    pub fn reload_map(&mut self) {
        if let Some(track) = self.track {
            self.study.shape = track::load(&self.dir, track);
            self.study.refresh();
        }
    }

    pub fn feed(&mut self, datagram: &[u8]) {
        let packet = match parse(datagram) {
            Ok(Some(packet)) => packet,
            Ok(None) => return,
            Err(error) => {
                self.problem = Some(error.to_string());
                return;
            }
        };
        self.last_packet = Some(Instant::now());
        self.packets += 1;
        self.format = packet.header.format;
        self.problem = None;
        if packet.header.session_uid != self.uid {
            self.new_session(packet.header.session_uid);
        }
        // Packets of one frame belong together: keep the moment once the next frame starts.
        if packet.header.frame != self.frame {
            self.keep_moment();
            self.frame = packet.header.frame;
        }
        let me = packet.header.player_car as usize;
        self.player = me;
        match packet.body {
            Body::Session(s) => {
                let track = i32::from(s.track_id);
                if track >= 0 && s.track_length > 1000 {
                    self.open_track(track);
                }
                self.session = s;
                let kind = Some((self.racing(), self.session.weather >= 3, self.session.formula));
                if self.study.kind != kind {
                    self.study.kind = kind;
                    self.study.refresh();
                }
            }
            Body::Lap(rows) => {
                self.rival_laps(&rows, me);
                self.gap_behind = rows.get(me).and_then(|m| rows.iter().find(|r| m.position > 0 && r.position == m.position + 1 && r.lap > 0)).map(|r| r.gap_ahead_ms);
                if let Some(row) = rows.into_iter().nth(me) {
                    self.lap_row(row);
                }
            }
            Body::Motion(rows) => {
                if let Some(r) = rows.get(me) {
                    self.now[X] = r.x;
                    self.now[Z] = r.z;
                    self.now[GLAT] = r.g_lateral;
                    self.now[GLON] = r.g_longitudinal;
                }
                if rows.len() == self.telemetry.len() {
                    self.cars = self.telemetry.iter().cloned().zip(rows).collect();
                }
            }
            Body::Telemetry(rows) => {
                if let Some(r) = rows.get(me) {
                    let n = &mut self.now;
                    n[SPEED] = f32::from(r.speed_kmh);
                    n[THR] = r.throttle * 100.0;
                    n[BRK] = r.brake * 100.0;
                    n[STEER] = r.steer * 100.0;
                    n[GEAR] = f32::from(r.gear);
                    n[RPM] = f32::from(r.rpm);
                    for w in 0..4 {
                        n[BRAKE_T + w] = f32::from(r.extra.brake_temps[w]);
                        n[SURF_T + w] = f32::from(r.tyre_surface[w]);
                        n[INNER_T + w] = f32::from(r.tyre_inner[w]);
                        n[GROUND + w] = f32::from(r.wheel_surface[w]);
                    }
                    self.rev_lights = r.extra.rev_lights_pct;
                    self.drs = r.drs_open;
                }
                self.telemetry = rows;
            }
            Body::Status(rows) => {
                if let Some(r) = rows.get(me) {
                    self.now[ERS] = r.ers_store_j / 40_000.0;
                    self.now[BOOST] = f32::from(u8::from(r.ers_mode >= 3));
                    self.now[FUEL] = r.extra.fuel_kg;
                    self.tyre = r.visual_tyre;
                    if self.tyre != 0 && self.study.tyre != Some(self.tyre) {
                        self.study.tyre = Some(self.tyre);
                        self.study.refresh();
                    }
                    self.tyre_age = r.tyre_age_laps;
                    self.fuel_laps = r.fuel_laps;
                }
            }
            Body::Damage(rows) => {
                if let Some(r) = rows.into_iter().nth(me) {
                    self.now[WEAR..WEAR + 4].copy_from_slice(&r.tyre_wear);
                    self.damage = Some(r);
                }
            }
            Body::Setups(rows) => {
                if let Some(r) = rows.get(me).filter(|r| **r != SetupRow::default()) {
                    self.setup = Some(*r);
                }
            }
            Body::MotionEx(m) => {
                let n = &mut self.now;
                n[FH] = m.front_height * 1000.0;
                n[RH] = m.rear_height * 1000.0;
                for w in 0..4 {
                    n[LOAD + w] = m.load[w];
                    n[SLIP + w] = m.slip_ratio[w] * 100.0;
                    n[ANGLE + w] = m.slip_angle[w].to_degrees();
                    n[LAT + w] = m.lateral[w];
                    n[LON + w] = m.longitudinal[w];
                    n[SUSP + w] = m.suspension[w];
                }
            }
            _ => {}
        }
    }

    fn racing(&self) -> bool {
        matches!(self.session.session_type, 15..=17)
    }

    fn new_session(&mut self, uid: u64) {
        self.uid = uid;
        self.rows.clear();
        self.before.clear();
        self.done.clear();
        self.rivals.clear();
        self.cars.clear();
        self.telemetry.clear();
        self.now = Moment::default();
        self.lap = None;
        self.damage = None;
        self.setup = None;
        self.number = 0;
        self.last_ms = 0;
        self.fresh = false;
        self.cuts.clear();
    }

    fn keep_moment(&mut self) {
        if !std::mem::take(&mut self.fresh) || self.metres < 0.0 || self.now.iter().any(|v| !v.is_finite()) {
            return;
        }
        // Standing still or replaying a frame adds nothing; going back is a flashback.
        if self.rows.last().is_some_and(|(d, _)| self.metres < d - 2.0) {
            self.rows.retain(|(d, _)| *d < self.metres);
        }
        if self.rows.last().is_none_or(|(d, _)| self.metres > d + 0.01) {
            self.rows.push((self.metres, self.now.0));
        }
    }

    fn lap_row(&mut self, row: LapRow) {
        if row.lap == 0 || self.session.is_spectating {
            self.lap = None;
            return;
        }
        if row.lap < self.number {
            // A flashback over the line: that lap isn't finished after all.
            let session = self.uid;
            let undone: Vec<usize> = self.study.laps.iter().enumerate().filter(|(_, l)| l.meta.session == session && l.meta.lap >= row.lap).map(|x| x.0).collect();
            for i in undone.iter().rev() {
                self.study.laps.remove(*i).delete(&self.dir);
            }
            self.news.clear();
            self.done.retain(|(n, ..)| *n < row.lap);
            self.rows = if row.lap + 1 == self.number { std::mem::take(&mut self.before) } else { Vec::new() };
            if !undone.is_empty() {
                self.study.refresh();
            }
            self.number = row.lap;
            self.last_ms = row.last_lap_ms;
        } else if self.number != 0 && row.last_lap_ms != 0 && (row.lap > self.number || row.last_lap_ms != self.last_ms) {
            self.finish_lap(&row);
        }
        if row.lap != self.number || self.number == 0 {
            self.number = row.lap;
            self.rows.clear();
            self.valid = true;
            self.pit = false;
            self.cuts.clear();
        }
        let warned = self.lap.as_ref().is_some_and(|l| row.corner_cutting_warnings > l.corner_cutting_warnings);
        if (warned || (row.lap_invalid && self.valid)) && self.cuts.last().is_none_or(|c| row.lap_distance - c > 100.0) {
            self.cuts.push(row.lap_distance.max(0.0));
        }
        self.last_ms = row.last_lap_ms;
        self.valid &= !row.lap_invalid;
        self.pit |= row.pit_status != 0;
        self.metres = row.lap_distance;
        self.now[MS] = row.extra.current_lap_ms as f32;
        self.fresh = true;
        self.lap = Some(row);
    }

    fn finish_lap(&mut self, row: &LapRow) {
        self.before = std::mem::take(&mut self.rows);
        let (s1, s2) = self.lap.as_ref().map_or((0, 0), |l| (l.s1_ms, l.s2_ms));
        let meta = Meta {
            session: self.uid, track: self.track.unwrap_or(-1), length: f32::from(self.session.track_length), lap: self.number,
            ms: row.last_lap_ms, s1, s2, valid: self.valid, pit: self.pit, tyre: self.tyre, setup: self.setup,
            formula: self.session.formula, rain: self.session.weather >= 3, track_temp: self.session.track_temp,
            air_temp: self.session.air_temp, race: self.racing(), at: self.clock.unwrap_or_else(unix_now), rival: false, friend: false, cuts: std::mem::take(&mut self.cuts),
        };
        self.done.push((self.number, row.last_lap_ms, self.valid));
        if let Some(lap) = Lap::from_rows(&self.before, meta) {
            if let Err(error) = lap.save(&self.dir) {
                self.problem = Some(format!("The lap couldn't be saved: {error}"));
            }
            // The same lap again, from playing a recording twice, replaces itself.
            self.study.laps.retain(|l| (l.meta.session, l.meta.lap) != (lap.meta.session, lap.meta.lap));
            self.study.laps.push(lap);
            self.study.refresh();
            self.news.push(self.study.laps.len() - 1);
        }
        self.valid = true;
        self.pit = false;
    }

    /// Keeps the fastest clean lap any other car drives here, for the ghost and the comparison.
    fn rival_laps(&mut self, rows: &[LapRow], me: usize) {
        if self.cars.len() != rows.len() {
            return;
        }
        let kind = (self.racing(), self.session.weather >= 3, self.session.formula);
        for (i, row) in rows.iter().enumerate().filter(|(i, r)| *i != me && r.lap > 0 && r.lap_distance >= 0.0) {
            let r = self.rivals.entry(i).or_default();
            if row.lap != r.lap {
                let ms = row.last_lap_ms;
                let beat = self.study.rivals.iter().find(|l| l.meta.kind() == kind).is_none_or(|l| ms < l.meta.ms);
                if row.lap == r.lap + 1 && ms != 0 && ms != r.last_ms && beat && !r.rows.is_empty() {
                    let full: Vec<(f32, Row)> = r.rows.iter().map(|(d, v)| {
                        let mut row = [0.0; CH];
                        for (c, value) in [MS, SPEED, THR, BRK, STEER, GEAR, X, Z].into_iter().zip(v) {
                            row[c] = *value;
                        }
                        (*d, row)
                    }).collect();
                    let meta = Meta { session: self.uid, track: self.track.unwrap_or(-1), length: f32::from(self.session.track_length), lap: r.lap, ms, race: kind.0, rain: kind.1, formula: kind.2, valid: true, at: self.clock.unwrap_or_else(unix_now), rival: true, ..Meta::default() };
                    // Cars that hide their telemetry send no speed.
                    if let Some(lap) = Lap::from_rows(&full, meta).filter(|l| l.data.iter().filter(|r| r[SPEED] > 20.0).count() > l.data.len() * 9 / 10) {
                        let _ = lap.save(&self.dir);
                        self.study.rivals.retain(|l| l.meta.kind() != kind);
                        self.study.rivals.push(lap);
                        self.study.refresh();
                    }
                }
                *r = Rival { lap: row.lap, last_ms: ms, rows: Vec::new() };
            }
            // A deleted lap or one through the pits is no yardstick.
            if row.lap_invalid || row.pit_status != 0 {
                r.last_ms = u32::MAX;
                r.rows.clear();
            }
            let (t, m) = &self.cars[i];
            if r.last_ms != u32::MAX && r.rows.last().is_none_or(|(d, _)| row.lap_distance > d + 1.0) {
                r.rows.push((row.lap_distance, [row.extra.current_lap_ms as f32, f32::from(t.speed_kmh), t.throttle * 100.0, t.brake * 100.0, t.steer * 100.0, f32::from(t.gear), m.x, m.z]));
            }
        }
    }

    /// Seconds up (-) or down (+) on a lap at this point.
    pub fn delta(&self, other: &Lap) -> f32 {
        (self.now[MS] - other.at(MS, self.metres)) / 1000.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start(name: &str) -> Engine {
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        let mut e = Engine::new(dir);
        e.track = Some(99);
        e.session.track_length = 4000;
        e
    }

    /// Drives from one point to another at 50 m/s, 2 m at a time.
    fn drive(e: &mut Engine, lap: u8, from: f32, to: f32, last: u32, invalid: bool) {
        let mut d = from;
        while d < to {
            e.keep_moment();
            e.now[SPEED] = 180.0;
            let mut row = LapRow { lap, lap_distance: d, last_lap_ms: last, lap_invalid: invalid, ..LapRow::default() };
            row.extra.current_lap_ms = (d * 20.0) as u32;
            e.lap_row(row);
            d += 2.0;
        }
        e.keep_moment();
    }

    #[test]
    fn laps_are_kept_once_they_are_whole() {
        let mut e = start("telemetralise-engine-laps");
        drive(&mut e, 1, 1000.0, 4000.0, 0, false);
        drive(&mut e, 2, 0.0, 4000.0, 81_000, false);
        drive(&mut e, 3, 0.0, 4000.0, 80_000, true);
        drive(&mut e, 4, 0.0, 100.0, 79_000, false);
        // Lap 1 was only seen from 1000 m on.
        assert_eq!(e.study.laps.iter().map(|l| (l.meta.lap, l.meta.ms, l.meta.valid)).collect::<Vec<_>>(), [(2, 80_000, true), (3, 79_000, false)]);
        assert_eq!(e.done.len(), 3);
        assert_eq!(e.study.laps[1].meta.cuts, [0.0]);
        std::fs::remove_dir_all(&e.dir).unwrap();
    }

    #[test]
    fn a_flashback_inside_a_lap_leaves_no_trace() {
        let mut e = start("telemetralise-engine-back");
        drive(&mut e, 1, 0.0, 2500.0, 0, false);
        drive(&mut e, 1, 2000.0, 4000.0, 0, false);
        drive(&mut e, 2, 0.0, 10.0, 80_000, false);
        let lap = &e.study.laps[0];
        assert!((lap.at(MS, 2400.0) - 48_000.0).abs() < 60.0 && lap.data.windows(2).all(|w| w[1][MS] >= w[0][MS]));
        std::fs::remove_dir_all(&e.dir).unwrap();
    }

    #[test]
    fn a_flashback_over_the_line_takes_the_lap_back() {
        let mut e = start("telemetralise-engine-line");
        drive(&mut e, 1, 0.0, 4000.0, 0, false);
        drive(&mut e, 2, 0.0, 300.0, 80_000, false);
        assert_eq!(e.study.laps.len(), 1);
        drive(&mut e, 1, 3700.0, 3702.0, 0, false);
        assert!(e.study.laps.is_empty() && e.done.is_empty() && load_track(&e.dir, 99).0.is_empty());
        // Driven to the line again, it counts, whole.
        drive(&mut e, 1, 3704.0, 4000.0, 0, false);
        drive(&mut e, 2, 0.0, 10.0, 80_500, false);
        assert_eq!(e.study.laps.iter().map(|l| l.meta.ms).collect::<Vec<_>>(), [80_500]);
        std::fs::remove_dir_all(&e.dir).unwrap();
    }
}
