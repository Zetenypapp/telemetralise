//! Read-only parsers for the F1 25 UDP feed, packet formats 2025 and 2026, and F1 24's (2024).
//! F1 24 matches 2025 except: Participants and Lobby Info (48-letter names, no livery colours),
//! Car Damage (no tyre blisters), Final Classification (no reason for a retirement), and it has no
//! Lap Positions packet. Its sizes were worked out from a community copy of the spec, so a wrong
//! one is refused by the size check rather than misread.
//!
//! Offsets follow EA's "Data Output from F1 25: 2026 Season Pack" v1.2. All values are little
//! endian and packed. The format arrives in every header, so one listener reads both.

pub const HEADER_SIZE: usize = 29;

const MOTION: u8 = 0;
const SESSION: u8 = 1;
const LAP_DATA: u8 = 2;
const EVENT: u8 = 3;
const PARTICIPANTS: u8 = 4;
const CAR_SETUPS: u8 = 5;
const CAR_TELEMETRY: u8 = 6;
const CAR_STATUS: u8 = 7;
const FINAL_CLASSIFICATION: u8 = 8;
const LOBBY_INFO: u8 = 9;
pub const CAR_DAMAGE: u8 = 10;
const MOTION_EX: u8 = 13;
const SESSION_HISTORY: u8 = 11;
const TYRE_SETS: u8 = 12;
const LAP_POSITIONS: u8 = 15;
const CAR_TELEMETRY_2: u8 = 16;

#[derive(Debug, PartialEq)]
pub enum ParseError {
    Short(usize),
    UnsupportedFormat(u16),
    UnexpectedPacket { format: u16, id: u8 },
    BadSize { format: u16, id: u8, size: usize, expected: usize },
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Short(size) => write!(f, "short datagram ({size} bytes)"),
            Self::UnsupportedFormat(format) => write!(f, "unsupported UDP format {format}"),
            Self::UnexpectedPacket { format, id } => write!(f, "packet {id} in format {format}"),
            Self::BadSize { format, id, size, expected } => {
                write!(f, "format {format} packet {id}: {size} bytes, expected {expected}")
            }
        }
    }
}

fn expected_size(format: u16, id: u8) -> Option<usize> {
    let new = format == 2026;
    if format == 2024 {
        return Some(match id {
            PARTICIPANTS => 1350,
            CAR_DAMAGE => 953,
            FINAL_CLASSIFICATION => 1020,
            LOBBY_INFO => 1306,
            LAP_POSITIONS | CAR_TELEMETRY_2 | MOTION_EX => return None,
            _ => return expected_size(2025, id),
        });
    }
    Some(match id {
        MOTION => if new { 1325 } else { 1349 },
        SESSION => if new { 926 } else { 753 },
        LAP_DATA => if new { 1399 } else { 1285 },
        EVENT => 45,
        PARTICIPANTS => if new { 1470 } else { 1284 },
        CAR_TELEMETRY => if new { 1448 } else { 1352 },
        CAR_STATUS => if new { 1445 } else { 1239 },
        FINAL_CLASSIFICATION => if new { 1134 } else { 1042 },
        CAR_DAMAGE => if new { 1133 } else { 1041 },
        LOBBY_INFO => if new { 1062 } else { 954 },
        SESSION_HISTORY => 1460,
        TYRE_SETS => 231,
        MOTION_EX => 273,
        CAR_SETUPS => if new { 1233 } else { 1133 },
        LAP_POSITIONS => if new { 1231 } else { 1131 },
        CAR_TELEMETRY_2 if new => 269,
        _ => return None,
    })
}

fn u8_at(b: &[u8], o: usize) -> u8 {
    b[o]
}
fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn u64_at(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}
fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn f64_at(b: &[u8], o: usize) -> f64 {
    f64::from_le_bytes(b[o..o + 8].try_into().unwrap())
}
fn i16_at(b: &[u8], o: usize) -> i16 {
    i16::from_le_bytes([b[o], b[o + 1]])
}

#[derive(Debug, Clone)]
pub struct Header {
    pub format: u16,
    pub game_major: u8,
    pub game_minor: u8,
    pub session_uid: u64,
    pub session_time: f32,
    /// Counts up with the game's frames; packets of one moment share it.
    pub frame: u32,
    /// The car the player drives (255 when none, as when spectating).
    pub player_car: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, serde::Serialize)]
pub struct Forecast {
    pub minutes: u8,
    pub weather: u8,
    pub rain_chance: u8,
    pub track_temp: i8,
    pub air_temp: i8,
}

/// The lobby's rules that change what can happen in a session.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct SessionSettings {
    /// 0 off, 1 on.
    pub equal_performance: u8,
    /// 0 none, 1 flashbacks, 2 auto-recovery.
    pub recovery_mode: u8,
    /// 0 low, 1 medium, 2 high, 3 unlimited.
    pub flashback_limit: u8,
    /// 0 off, 1 reduced, 2 standard, 3 simulation.
    pub car_damage: u8,
    /// 0 reduced, 1 standard, 2 simulation.
    pub damage_rate: u8,
    /// 0 off, 1 player-to-player off, 2 on.
    pub collisions: u8,
    pub collisions_off_first_lap: bool,
    /// 0 on, 1 off.
    pub unsafe_pit_release: u8,
    /// 0 regular, 1 strict.
    pub corner_cutting: u8,
    /// 0 off, 1 on.
    pub parc_ferme: u8,
    /// 0 off, 1 reduced, 2 standard, 3 increased.
    pub safety_car: u8,
    /// 0 off, 1 on.
    pub formation_lap: u8,
    /// 0 off, 1 reduced, 2 standard, 3 increased.
    pub red_flags: u8,
}

/// Until the game says otherwise: the standard rules.
impl Default for SessionSettings {
    fn default() -> Self {
        Self {
            equal_performance: 0, recovery_mode: 0, flashback_limit: 0, car_damage: 2, damage_rate: 1, collisions: 2,
            collisions_off_first_lap: false, unsafe_pit_release: 0, corner_cutting: 0, parc_ferme: 0, safety_car: 2,
            formation_lap: 1, red_flags: 2,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Session {
    /// The lobby's rules.
    pub settings: SessionSettings,
    pub total_laps: u8,
    pub track_length: u16,
    pub session_type: u8,
    pub track_id: i8,
    pub session_time_left: u16,
    pub game_paused: bool,
    pub is_spectating: bool,
    pub spectator_car: u8,
    pub safety_car_status: u8,
    pub network_game: bool,
    pub num_safety_cars: u8,
    pub num_virtual_safety_cars: u8,
    pub num_red_flags: u8,
    pub weather: u8,
    pub track_temp: i8,
    pub air_temp: i8,
    pub pit_window_ideal: u8,
    pub pit_window_latest: u8,
    /// Start of each marshal zone as a fraction of the lap, and its flag.
    pub marshal_zones: Vec<(f32, i8)>,
    pub forecast: Vec<Forecast>,
    pub sector2_start: f32,
    pub sector3_start: f32,
    /// Start and end as fractions of the lap. The last two are format 2026 only.
    pub drs_zones: Vec<(f32, f32)>,
    pub aero_zones: Vec<(f32, f32)>,
    pub aero_zones_partial: Vec<(f32, f32)>,
    pub aero_partial_active: bool,
    pub formula: u8,
    pub duration_s: u16,
    pub pit_speed_limit: u8,
    pub pit_rejoin_position: u8,
    pub game_mode: u8,
    pub rule_set: u8,
    /// Minutes since midnight at the track.
    pub time_of_day: u32,
    pub session_length: u8,
    /// Session types of the weekend in order.
    pub weekend: Vec<u8>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct MotionRow {
    pub x: f32,
    /// Height above the game's zero, metres (up).
    pub y: f32,
    pub z: f32,
    /// Direction the car points, from its forward vector, in the map's x/z axes.
    pub heading: f32,
    pub g_lateral: f32,
    pub g_longitudinal: f32,
    pub g_vertical: f32,
    pub extra: MotionExtra,
}

/// Motion beyond position: which way the car is actually travelling, and how it's tilted.
#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
pub struct MotionExtra {
    /// World velocity in m/s: x, y (up), z.
    pub velocity: [f32; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub roll: f32,
}

/// Timing and pit details from Lap Data beyond what the tower needs.
#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
pub struct LapExtra {
    pub current_lap_ms: u32,
    /// Seconds ahead (+) or behind the safety car delta.
    pub sc_delta: f32,
    /// 0 in garage, 1 flying lap, 2 in lap, 3 out lap, 4 on track.
    pub driver_status: u8,
    pub pit_lane_active: bool,
    pub pit_lane_ms: u16,
    pub pit_stop_ms: u16,
    pub must_serve_penalty: bool,
    pub speed_trap_kmh: f32,
    /// Lap of the best speed trap, 255 when none yet.
    pub speed_trap_lap: u8,
}

/// Car Status beyond tyres and ERS store: assists, fuel, engine, flags and energy use.
#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
pub struct StatusExtra {
    /// 0 off, 1 medium, 2 full.
    pub traction_control: u8,
    pub abs: bool,
    /// 0 lean, 1 standard, 2 rich, 3 max.
    pub fuel_mix: u8,
    pub brake_bias: u8,
    pub pit_limiter: bool,
    pub fuel_kg: f32,
    pub fuel_capacity_kg: f32,
    pub max_rpm: u16,
    pub idle_rpm: u16,
    pub max_gears: u8,
    /// Metres until DRS opens, 0 when not counting down.
    pub drs_distance: u16,
    /// The real compound: 16 C5, 17 C4, 18 C3, 19 C2, 20 C1, 21 C0, 22 C6, 7 inter, 8 wet.
    pub actual_tyre: u8,
    /// -1 unknown, 0 none, 1 green, 2 blue, 3 yellow.
    pub fia_flag: i8,
    pub power_ice_w: f32,
    pub power_mguk_w: f32,
    pub ers_harvested_mguk_j: f32,
    pub ers_harvested_mguh_j: f32,
    pub ers_deployed_j: f32,
}

/// Car Telemetry beyond the driver's inputs: rev lights and temperatures.
#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
pub struct TelemetryExtra {
    pub rev_lights_pct: u8,
    pub rev_lights_bits: u16,
    /// Rear left, rear right, front left, front right, °C.
    pub brake_temps: [u16; 4],
    pub engine_temp: u16,
    /// Same wheel order, psi.
    pub tyre_pressure: [f32; 4],
}

/// Car Damage beyond the bodywork: brakes, blisters and the power unit.
#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
pub struct DamageExtra {
    pub brake_damage: [u8; 4],
    pub blisters: [u8; 4],
    /// MGU-H, energy store, control electronics, ICE, MGU-K, turbocharger wear %.
    pub power_unit: [u8; 6],
}

/// One car's setup. Online, the game may send zeros for other players' cars.
#[derive(Debug, Clone, Copy, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SetupRow {
    pub front_wing: u8,
    pub rear_wing: u8,
    pub on_throttle: u8,
    pub off_throttle: u8,
    pub front_camber: f32,
    pub rear_camber: f32,
    pub front_toe: f32,
    pub rear_toe: f32,
    pub front_suspension: u8,
    pub rear_suspension: u8,
    pub front_anti_roll_bar: u8,
    pub rear_anti_roll_bar: u8,
    pub front_ride_height: u8,
    pub rear_ride_height: u8,
    pub brake_pressure: u8,
    pub brake_bias: u8,
    pub engine_braking: u8,
    pub tyre_pressure: [f32; 4],
    pub ballast: u8,
    pub fuel_load: f32,
}

#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
pub struct TyreSet {
    pub actual: u8,
    pub usable_life: u8,
    pub visual: u8,
    pub wear: u8,
    pub available: bool,
    pub life: u8,
    pub delta_ms: i16,
    pub fitted: bool,
}

#[derive(Debug, Clone, Default)]
pub struct LobbyRow {
    pub ai_controlled: bool,
    pub team_id: u16,
    pub race_number: u8,
    pub name: String,
    pub ready: u8,
    pub telemetry_public: bool,
    pub show_online_names: bool,
}

#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
pub struct HistoryLap {
    pub ms: u32,
    pub s1_ms: u32,
    pub s2_ms: u32,
    pub s3_ms: u32,
    pub valid: bool,
    /// Bit 0 lap, bits 1-3 sectors 1-3 valid.
    pub valid_bits: u8,
}

#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
pub struct Stint {
    /// The lap it came in on, counted from 1; 255 while the set is on the car.
    pub end_lap: u8,
    pub visual: u8,
    pub actual: u8,
}

#[derive(Debug, Clone, Default)]
pub struct LapRow {
    pub last_lap_ms: u32,
    pub s1_ms: u32,
    pub s2_ms: u32,
    pub gap_ahead_ms: u32,
    pub gap_leader_ms: u32,
    pub lap_distance: f32,
    pub total_distance: f32,
    pub position: u8,
    pub lap: u8,
    pub pit_status: u8,
    pub num_pit_stops: u8,
    pub sector: u8,
    pub lap_invalid: bool,
    pub penalties_s: u8,
    pub warnings: u8,
    pub corner_cutting_warnings: u8,
    pub unserved_penalties: u8,
    pub grid_position: u8,
    pub result_status: u8,
    pub extra: LapExtra,
}

#[derive(Debug, Clone)]
pub struct ParticipantRow {
    pub ai_controlled: bool,
    pub team_id: u16,
    pub race_number: u8,
    pub name: String,
    pub telemetry_public: bool,
    pub nationality: u8,
    /// Up to four livery colours, as the game lists them.
    pub livery: Vec<[u8; 3]>,
}

#[derive(Debug, Clone)]
pub struct StatusRow {
    pub drs_allowed: bool,
    pub visual_tyre: u8,
    pub tyre_age_laps: u8,
    pub fuel_laps: f32,
    pub ers_store_j: f32,
    pub ers_mode: u8,
    pub extra: StatusExtra,
}

#[derive(Debug, Clone)]
pub struct TelemetryRow {
    pub speed_kmh: u16,
    pub drs_open: bool,
    pub throttle: f32,
    pub brake: f32,
    pub steer: f32,
    pub gear: i8,
    pub rpm: u16,
    pub tyre_surface: [u8; 4],
    pub tyre_inner: [u8; 4],
    /// What each wheel is on: 0 tarmac, 1 kerb, 3 and up off the road.
    pub wheel_surface: [u8; 4],
    pub extra: TelemetryExtra,
}

#[derive(Debug, Clone)]
pub struct Telemetry2Row {
    /// Active aero: 0 is corner mode (wings closed), anything else straight mode (open).
    pub active_aero_mode: u8,
    pub overtake_available: bool,
    pub overtake_active: bool,
    pub regs_2026: bool,
}

#[derive(Debug, Clone)]
pub struct DamageRow {
    pub front_left_wing: u8,
    pub front_right_wing: u8,
    pub tyre_wear: [f32; 4],
    pub tyre_damage: [u8; 4],
    pub rear_wing: u8,
    pub floor: u8,
    pub diffuser: u8,
    pub sidepod: u8,
    pub drs_fault: bool,
    pub ers_fault: bool,
    pub gearbox: u8,
    pub engine: u8,
    pub engine_failed: bool,
    pub extra: DamageExtra,
}

#[derive(Debug, Clone)]
pub struct ClassificationRow {
    pub position: u8,
    pub laps: u8,
    pub grid: u8,
    pub points: u8,
    pub stops: u8,
    pub result_status: u8,
    pub best_lap_ms: u32,
    pub race_time_s: f64,
    pub penalties_s: u8,
    pub result_reason: u8,
    pub num_penalties: u8,
    /// Each stint: end lap, actual compound, visual compound.
    pub stints: Vec<(u8, u8, u8)>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    SessionStarted,
    SessionEnded,
    FastestLap { car: u8, seconds: f32 },
    Retirement { car: u8, reason: u8 },
    DrsEnabled,
    DrsDisabled,
    ChequeredFlag,
    RaceWinner { car: u8 },
    Penalty { penalty: u8, infringement: u8, car: u8, other: u8, seconds: u8, lap: u8, places: u8 },
    /// A speed trap reading, and whether it's the session's or the driver's best.
    SpeedTrap { car: u8, kmh: f32, overall_best: bool, driver_best: bool },
    StartLights { lights: u8 },
    DriveThroughServed { car: u8 },
    StopGoServed { car: u8, stop_s: f32 },
    LightsOut,
    RedFlag,
    Overtake { overtaker: u8, overtaken: u8 },
    SafetyCar { kind: u8, phase: u8 },
    Collision { car1: u8, car2: u8, severity: Option<u8> },
    /// 2026 rules: Overtake Mode allowed (like DRS enabled) or not.
    OvertakeEnabled,
    OvertakeDisabled,
    /// Every button held on this PC's wheel or pad, sent on each press and release.
    Buttons(u32),
    /// A documented event with nothing to do.
    Ignored,
    Unknown(String),
}

/// What the game sends for the player's own car only. Wheels: rear left, rear right, front left,
/// front right.
#[derive(Debug, Clone, Copy, Default)]
pub struct MotionEx {
    /// Suspension travel, mm.
    pub suspension: [f32; 4],
    /// Wheel speed against road speed: above 0 spinning, below 0 locking.
    pub slip_ratio: [f32; 4],
    /// Radians.
    pub slip_angle: [f32; 4],
    /// Newtons.
    pub lateral: [f32; 4],
    pub longitudinal: [f32; 4],
    pub load: [f32; 4],
    /// Metres between floor and road.
    pub front_height: f32,
    pub rear_height: f32,
}

#[derive(Debug)]
pub enum Body {
    MotionEx(MotionEx),
    Motion(Vec<MotionRow>),
    Session(Session),
    Lap(Vec<LapRow>),
    Event(Event),
    Participants { num_active: u8, rows: Vec<ParticipantRow> },
    Telemetry(Vec<TelemetryRow>),
    Telemetry2(Vec<Telemetry2Row>),
    Status(Vec<StatusRow>),
    Damage(Vec<DamageRow>),
    History { car: u8, best_lap_ms: u32, laps: Vec<HistoryLap>, stints: Vec<Stint>, best_sector_laps: [u8; 3] },
    Setups(Vec<SetupRow>),
    Classification(Vec<ClassificationRow>),
    Lobby(Vec<LobbyRow>),
    TyreSets { car: u8, sets: Vec<TyreSet> },
    LapPositions { lap_start: u8, laps: Vec<Vec<u8>> },
}

#[derive(Debug)]
pub struct Packet {
    pub header: Header,
    pub body: Body,
}

fn rows<T>(b: &[u8], start: usize, stride: usize, cars: usize, read: impl Fn(&[u8]) -> T) -> Vec<T> {
    (0..cars).map(|i| read(&b[start + i * stride..start + (i + 1) * stride])).collect()
}

fn clean_name(raw: &[u8]) -> String {
    let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
    String::from_utf8_lossy(&raw[..end]).trim().to_string()
}

fn zones(b: &[u8], count_at: usize, max: usize) -> Vec<(f32, f32)> {
    (0..(b[count_at] as usize).min(max))
        .map(|i| (f32_at(b, count_at + 1 + i * 8), f32_at(b, count_at + 5 + i * 8)))
        .collect()
}

fn session(b: &[u8], new: bool) -> Session {
    Session {
        marshal_zones: (0..(b[18] as usize).min(21))
            .map(|i| (f32_at(b, 19 + i * 5), b[23 + i * 5] as i8))
            .collect(),
        forecast: (0..(b[126] as usize).min(64)).map(|i| {
            let f = &b[127 + i * 8..135 + i * 8];
            Forecast { minutes: f[1], weather: f[2], track_temp: f[3] as i8, air_temp: f[5] as i8, rain_chance: f[7] }
        }).collect(),
        pit_window_ideal: b[653],
        pit_window_latest: b[654],
        sector2_start: f32_at(b, 716),
        sector3_start: f32_at(b, 720),
        aero_partial_active: new && b[724] == 1,
        aero_zones: if new { zones(b, 725, 8) } else { Vec::new() },
        aero_zones_partial: if new { zones(b, 790, 8) } else { Vec::new() },
        drs_zones: if new { zones(b, 855, 4) } else { Vec::new() },
        weather: b[0],
        track_temp: b[1] as i8,
        air_temp: b[2] as i8,
        total_laps: b[3],
        track_length: u16_at(b, 4),
        session_type: b[6],
        track_id: b[7] as i8,
        session_time_left: u16_at(b, 9),
        game_paused: b[14] != 0,
        is_spectating: b[15] != 0,
        spectator_car: b[16],
        safety_car_status: b[124],
        network_game: b[125] != 0,
        num_safety_cars: b[676],
        num_virtual_safety_cars: b[677],
        num_red_flags: b[678],
        formula: b[8],
        duration_s: u16_at(b, 11),
        pit_speed_limit: b[13],
        pit_rejoin_position: b[655],
        game_mode: b[665],
        rule_set: b[666],
        time_of_day: u32_at(b, 667),
        session_length: b[671],
        weekend: b[704..704 + (b[703] as usize).min(12)].to_vec(),
        settings: SessionSettings {
            equal_performance: b[679],
            recovery_mode: b[680],
            flashback_limit: b[681],
            car_damage: b[687],
            damage_rate: b[688],
            collisions: b[689],
            collisions_off_first_lap: b[690] != 0,
            unsafe_pit_release: b[691],
            corner_cutting: b[693],
            parc_ferme: b[694],
            safety_car: b[696],
            formation_lap: b[698],
            red_flags: b[700],
        },
    }
}

fn lap_row(r: &[u8]) -> LapRow {
    LapRow {
        last_lap_ms: u32_at(r, 0),
        s1_ms: r[10] as u32 * 60_000 + u16_at(r, 8) as u32,
        s2_ms: r[13] as u32 * 60_000 + u16_at(r, 11) as u32,
        lap_invalid: r[37] != 0,
        warnings: r[39],
        corner_cutting_warnings: r[40],
        unserved_penalties: r[41] + r[42],
        gap_ahead_ms: r[16] as u32 * 60_000 + u16_at(r, 14) as u32,
        gap_leader_ms: r[19] as u32 * 60_000 + u16_at(r, 17) as u32,
        lap_distance: f32_at(r, 20),
        total_distance: f32_at(r, 24),
        position: r[32],
        lap: r[33],
        pit_status: r[34],
        num_pit_stops: r[35],
        sector: r[36],
        penalties_s: r[38],
        grid_position: r[43],
        result_status: r[45],
        extra: LapExtra {
            current_lap_ms: u32_at(r, 4),
            sc_delta: f32_at(r, 28),
            driver_status: r[44],
            pit_lane_active: r[46] != 0,
            pit_lane_ms: u16_at(r, 47),
            pit_stop_ms: u16_at(r, 49),
            must_serve_penalty: r[51] != 0,
            speed_trap_kmh: f32_at(r, 52),
            speed_trap_lap: r[56],
        },
    }
}

fn participant_2025(r: &[u8]) -> ParticipantRow {
    ParticipantRow {
        ai_controlled: r[0] != 0,
        team_id: r[3] as u16,
        race_number: r[5],
        name: clean_name(&r[7..39]),
        telemetry_public: r[39] != 0,
        nationality: r[6],
        livery: livery(&r[44..57]),
    }
}

// F1 24: 48-letter names, no livery colours.
fn participant_2024(r: &[u8]) -> ParticipantRow {
    ParticipantRow {
        ai_controlled: r[0] != 0,
        team_id: r[3] as u16,
        race_number: r[5],
        name: clean_name(&r[7..55]),
        telemetry_public: r[55] != 0,
        nationality: r[6],
        livery: Vec::new(),
    }
}

// 2026 widened the driver, network and team ids to uint16.
fn participant_2026(r: &[u8]) -> ParticipantRow {
    ParticipantRow {
        ai_controlled: r[0] != 0,
        team_id: u16_at(r, 5),
        race_number: r[8],
        name: clean_name(&r[10..42]),
        telemetry_public: r[42] != 0,
        nationality: r[9],
        livery: livery(&r[47..60]),
    }
}

/// The livery colour count, then up to four RGB colours.
fn livery(b: &[u8]) -> Vec<[u8; 3]> {
    (0..(b[0] as usize).min(4)).map(|i| [b[1 + i * 3], b[2 + i * 3], b[3 + i * 3]]).collect()
}

/// The game counts a stint's last lap from 0 (checked on 500+ stops in 12 recordings: the slow
/// laps round a stop are always its number + 1 and + 2, never the number itself).
fn stint_end(raw: u8) -> u8 {
    raw.saturating_add(1)
}

fn event(b: &[u8], format: u16) -> Event {
    let d = &b[4..];
    match &b[..4] {
        b"SSTA" => Event::SessionStarted,
        b"SEND" => Event::SessionEnded,
        b"FTLP" => Event::FastestLap { car: d[0], seconds: f32_at(d, 1) },
        b"RTMT" => Event::Retirement { car: d[0], reason: d[1] },
        b"DRSE" => Event::DrsEnabled,
        b"DRSD" => Event::DrsDisabled,
        b"CHQF" => Event::ChequeredFlag,
        b"RCWN" => Event::RaceWinner { car: d[0] },
        b"PENA" => Event::Penalty {
            penalty: d[0], infringement: d[1], car: d[2], other: d[3], seconds: d[4], lap: d[5], places: d[6],
        },
        b"SPTP" => Event::SpeedTrap { car: d[0], kmh: f32_at(d, 1), overall_best: d[5] != 0, driver_best: d[6] != 0 },
        b"STLG" => Event::StartLights { lights: d[0] },
        b"DTSV" => Event::DriveThroughServed { car: d[0] },
        b"SGSV" => Event::StopGoServed { car: d[0], stop_s: f32_at(d, 1) },
        b"LGOT" => Event::LightsOut,
        b"RDFL" => Event::RedFlag,
        b"BUTN" => Event::Buttons(u32::from_le_bytes([d[0], d[1], d[2], d[3]])),
        b"OVTK" => Event::Overtake { overtaker: d[0], overtaken: d[1] },
        b"SCAR" => Event::SafetyCar { kind: d[0], phase: d[1] },
        b"COLL" => Event::Collision {
            car1: d[0],
            car2: d[1],
            severity: (format >= 2026).then_some(d[2]),
        },
        b"OVEN" => Event::OvertakeEnabled,
        b"OVDI" => Event::OvertakeDisabled,
        b"TMPT" | b"FLBK" | b"PMEN" | b"PMDI" => Event::Ignored,
        code => Event::Unknown(String::from_utf8_lossy(code).into_owned()),
    }
}

/// Parses one datagram. `Ok(None)` is a packet type the app has no use for.
pub fn parse(d: &[u8]) -> Result<Option<Packet>, ParseError> {
    if d.len() < HEADER_SIZE {
        return Err(ParseError::Short(d.len()));
    }
    let format = u16_at(d, 0);
    if !(2024..=2026).contains(&format) {
        return Err(ParseError::UnsupportedFormat(format));
    }
    let id = u8_at(d, 6);
    let Some(expected) = expected_size(format, id) else {
        return if id == CAR_TELEMETRY_2 {
            Err(ParseError::UnexpectedPacket { format, id })
        } else {
            Ok(None)
        };
    };
    if d.len() != expected {
        return Err(ParseError::BadSize { format, id, size: d.len(), expected });
    }

    let header = Header {
        format,
        game_major: d[3],
        game_minor: d[4],
        session_uid: u64_at(d, 7),
        session_time: f32_at(d, 15),
        frame: u32_at(d, 19),
        player_car: d[27],
    };
    let b = &d[HEADER_SIZE..];
    let new = format == 2026;
    let f124 = format == 2024;
    let cars = if new { 24 } else { 22 };
    let body = match id {
        MOTION_EX => {
            let four = |o: usize| std::array::from_fn(|w| f32_at(b, o + w * 4));
            Body::MotionEx(MotionEx {
                suspension: four(0), slip_ratio: four(64), slip_angle: four(80), lateral: four(96), longitudinal: four(112),
                load: four(172), front_height: f32_at(b, 188), rear_height: f32_at(b, 192),
            })
        }
        MOTION => Body::Motion(rows(b, 0, if new { 54 } else { 60 }, cars, |r| {
            // 2026 packs G-forces into thousandths to save room for the extra cars.
            let (g_lateral, g_longitudinal, g_vertical) = if new {
                (i16_at(r, 36) as f32 / 1000.0, i16_at(r, 38) as f32 / 1000.0, i16_at(r, 40) as f32 / 1000.0)
            } else {
                (f32_at(r, 36), f32_at(r, 40), f32_at(r, 44))
            };
            let heading = (i16_at(r, 28) as f32).atan2(i16_at(r, 24) as f32);
            // 2026 shortened the g-forces, so yaw, pitch and roll sit 6 bytes earlier.
            let angles = if new { 42 } else { 48 };
            let extra = MotionExtra {
                velocity: [f32_at(r, 12), f32_at(r, 16), f32_at(r, 20)],
                yaw: f32_at(r, angles),
                pitch: f32_at(r, angles + 4),
                roll: f32_at(r, angles + 8),
            };
            MotionRow { x: f32_at(r, 0), y: f32_at(r, 4), z: f32_at(r, 8), heading, g_lateral, g_longitudinal, g_vertical, extra }
        })),
        SESSION => Body::Session(session(b, new)),
        LAP_DATA => Body::Lap(rows(b, 0, 57, cars, lap_row)),
        EVENT => Body::Event(event(b, format)),
        PARTICIPANTS => Body::Participants {
            num_active: b[0],
            rows: if new {
                rows(b, 1, 60, cars, participant_2026)
            } else if f124 {
                rows(b, 1, 60, cars, participant_2024)
            } else {
                rows(b, 1, 57, cars, participant_2025)
            },
        },
        CAR_TELEMETRY => Body::Telemetry(rows(b, 0, if new { 59 } else { 60 }, cars, |r| {
            TelemetryRow {
                speed_kmh: u16_at(r, 0),
                drs_open: r[18] != 0,
                throttle: f32_at(r, 2),
                brake: f32_at(r, 10),
                steer: f32_at(r, 6),
                wheel_surface: if new { r[55..59].try_into().unwrap() } else { r[56..60].try_into().unwrap() },
                gear: r[15] as i8,
                rpm: u16_at(r, 16),
                tyre_surface: r[30..34].try_into().unwrap(),
                tyre_inner: r[34..38].try_into().unwrap(),
                // 2026 made the engine temperature one byte, moving the tyre pressures up one.
                extra: TelemetryExtra {
                    rev_lights_pct: r[19],
                    rev_lights_bits: u16_at(r, 20),
                    brake_temps: [u16_at(r, 22), u16_at(r, 24), u16_at(r, 26), u16_at(r, 28)],
                    engine_temp: if new { r[38] as u16 } else { u16_at(r, 38) },
                    tyre_pressure: {
                        let at = if new { 39 } else { 40 };
                        [f32_at(r, at), f32_at(r, at + 4), f32_at(r, at + 8), f32_at(r, at + 12)]
                    },
                },
            }
        })),
        CAR_STATUS => Body::Status(rows(b, 0, if new { 59 } else { 55 }, cars, |r| StatusRow {
            drs_allowed: r[22] != 0,
            visual_tyre: r[26],
            tyre_age_laps: r[27],
            fuel_laps: f32_at(r, 13),
            ers_store_j: f32_at(r, 37),
            ers_mode: r[41],
            // 2026 put a new 4-byte value (the ERS deploy limit) before the energy deployed.
            extra: StatusExtra {
                traction_control: r[0],
                abs: r[1] != 0,
                fuel_mix: r[2],
                brake_bias: r[3],
                pit_limiter: r[4] != 0,
                fuel_kg: f32_at(r, 5),
                fuel_capacity_kg: f32_at(r, 9),
                max_rpm: u16_at(r, 17),
                idle_rpm: u16_at(r, 19),
                max_gears: r[21],
                drs_distance: u16_at(r, 23),
                actual_tyre: r[25],
                fia_flag: r[28] as i8,
                power_ice_w: f32_at(r, 29),
                power_mguk_w: f32_at(r, 33),
                ers_harvested_mguk_j: f32_at(r, 42),
                ers_harvested_mguh_j: f32_at(r, 46),
                ers_deployed_j: f32_at(r, if new { 54 } else { 50 }),
            },
        })),
        FINAL_CLASSIFICATION if f124 => Body::Classification(rows(b, 1, 45, cars, |r| ClassificationRow {
            position: r[0],
            laps: r[1],
            grid: r[2],
            points: r[3],
            stops: r[4],
            result_status: r[5],
            best_lap_ms: u32_at(r, 6),
            race_time_s: f64_at(r, 10),
            penalties_s: r[18],
            result_reason: 0,
            num_penalties: r[19],
            stints: (0..(r[20] as usize).min(8)).map(|i| (r[37 + i], r[21 + i], r[29 + i])).collect(),
        })),
        FINAL_CLASSIFICATION => Body::Classification(rows(b, 1, 46, cars, |r| ClassificationRow {
            position: r[0],
            laps: r[1],
            grid: r[2],
            points: r[3],
            stops: r[4],
            result_status: r[5],
            best_lap_ms: u32_at(r, 7),
            race_time_s: f64_at(r, 11),
            penalties_s: r[19],
            result_reason: r[6],
            num_penalties: r[20],
            stints: (0..(r[21] as usize).min(8)).map(|i| (r[38 + i], r[22 + i], r[30 + i])).collect(),
        })),
        CAR_DAMAGE if f124 => Body::Damage(rows(b, 0, 42, cars, |r| DamageRow {
            front_left_wing: r[24],
            front_right_wing: r[25],
            tyre_wear: [f32_at(r, 0), f32_at(r, 4), f32_at(r, 8), f32_at(r, 12)],
            tyre_damage: r[16..20].try_into().unwrap(),
            rear_wing: r[26],
            floor: r[27],
            diffuser: r[28],
            sidepod: r[29],
            drs_fault: r[30] != 0,
            ers_fault: r[31] != 0,
            gearbox: r[32],
            engine: r[33],
            engine_failed: r[40] != 0 || r[41] != 0,
            extra: DamageExtra {
                brake_damage: r[20..24].try_into().unwrap(),
                blisters: [0; 4],
                power_unit: r[34..40].try_into().unwrap(),
            },
        })),
        CAR_DAMAGE => Body::Damage(rows(b, 0, 46, cars, |r| DamageRow {
            front_left_wing: r[28],
            front_right_wing: r[29],
            tyre_wear: [f32_at(r, 0), f32_at(r, 4), f32_at(r, 8), f32_at(r, 12)],
            tyre_damage: r[16..20].try_into().unwrap(),
            rear_wing: r[30],
            floor: r[31],
            diffuser: r[32],
            sidepod: r[33],
            drs_fault: r[34] != 0,
            ers_fault: r[35] != 0,
            gearbox: r[36],
            engine: r[37],
            engine_failed: r[44] != 0 || r[45] != 0,
            extra: DamageExtra {
                brake_damage: r[20..24].try_into().unwrap(),
                blisters: r[24..28].try_into().unwrap(),
                power_unit: r[38..44].try_into().unwrap(),
            },
        })),
        SESSION_HISTORY => {
            let best = b[3] as usize;
            let best_lap_ms = if (1..=100).contains(&best) { u32_at(b, 7 + 14 * (best - 1)) } else { 0 };
            let laps = (0..(b[1] as usize).min(100)).map(|i| {
                let r = &b[7 + i * 14..21 + i * 14];
                let part = |ms: usize, minutes: usize| r[minutes] as u32 * 60_000 + u16_at(r, ms) as u32;
                HistoryLap { ms: u32_at(r, 0), s1_ms: part(4, 6), s2_ms: part(7, 9), s3_ms: part(10, 12), valid: r[13] & 1 != 0, valid_bits: r[13] }
            }).collect();
            let stints = (0..(b[2] as usize).min(8))
                .map(|i| Stint { end_lap: stint_end(b[1407 + i * 3]), actual: b[1408 + i * 3], visual: b[1409 + i * 3] })
                .collect();
            Body::History { car: b[0], best_lap_ms, laps, stints, best_sector_laps: [b[4], b[5], b[6]] }
        }
        LOBBY_INFO => Body::Lobby((0..(b[0] as usize).min(cars)).map(|i| {
            if f124 {
                let r = &b[1 + i * 58..59 + i * 58];
                LobbyRow {
                    ai_controlled: r[0] != 0, team_id: r[1] as u16, name: clean_name(&r[4..52]),
                    race_number: r[52], telemetry_public: r[53] != 0, show_online_names: r[54] != 0, ready: r[57],
                }
            } else if new {
                let r = &b[1 + i * 43..44 + i * 43];
                LobbyRow {
                    ai_controlled: r[0] != 0, team_id: u16_at(r, 1), name: clean_name(&r[5..37]),
                    race_number: r[37], telemetry_public: r[38] != 0, show_online_names: r[39] != 0, ready: r[42],
                }
            } else {
                let r = &b[1 + i * 42..43 + i * 42];
                LobbyRow {
                    ai_controlled: r[0] != 0, team_id: r[1] as u16, name: clean_name(&r[4..36]),
                    race_number: r[36], telemetry_public: r[37] != 0, show_online_names: r[38] != 0, ready: r[41],
                }
            }
        }).collect()),
        TYRE_SETS => Body::TyreSets {
            car: b[0],
            sets: rows(b, 1, 10, 20, |r| TyreSet {
                actual: r[0], usable_life: r[6], visual: r[1], wear: r[2], available: r[3] != 0, life: r[5], delta_ms: i16_at(r, 7), fitted: r[9] != 0,
            }),
        },
        CAR_SETUPS => Body::Setups(rows(b, 0, 50, cars, |r| SetupRow {
            front_wing: r[0], rear_wing: r[1], on_throttle: r[2], off_throttle: r[3],
            front_camber: f32_at(r, 4), rear_camber: f32_at(r, 8), front_toe: f32_at(r, 12), rear_toe: f32_at(r, 16),
            front_suspension: r[20], rear_suspension: r[21], front_anti_roll_bar: r[22], rear_anti_roll_bar: r[23],
            front_ride_height: r[24], rear_ride_height: r[25], brake_pressure: r[26], brake_bias: r[27], engine_braking: r[28],
            tyre_pressure: [f32_at(r, 29), f32_at(r, 33), f32_at(r, 37), f32_at(r, 41)],
            ballast: r[45], fuel_load: f32_at(r, 46),
        })),
        LAP_POSITIONS => Body::LapPositions {
            lap_start: b[1],
            laps: (0..(b[0] as usize).min(50)).map(|lap| b[2 + lap * cars..2 + (lap + 1) * cars].to_vec()).collect(),
        },
        _ => Body::Telemetry2(rows(b, 0, 10, cars, |r| Telemetry2Row {
            active_aero_mode: r[0],
            overtake_available: r[4] != 0,
            overtake_active: r[5] != 0,
            regs_2026: r[8] != 0,
        })),
    };
    Ok(Some(Packet { header, body }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank(format: u16, id: u8, size: usize) -> Vec<u8> {
        let mut p = vec![0u8; size];
        p[..2].copy_from_slice(&format.to_le_bytes());
        p[6] = id;
        p
    }

    fn body(p: Vec<u8>) -> Body {
        parse(&p).unwrap().unwrap().body
    }

    #[test]
    fn session_fields_at_ea_offsets() {
        for (format, size) in [(2025, 753), (2026, 926)] {
            let mut p = blank(format, SESSION, size);
            p[29 + 3] = 51;
            p[29 + 7] = 20;
            p[29 + 15] = 1;
            p[29 + 16] = 17;
            p[29 + 124] = 2;
            p[29 + 678] = 1;
            let Body::Session(s) = body(p) else { panic!() };
            assert_eq!((s.total_laps, s.track_id, s.spectator_car), (51, 20, 17));
            assert!(s.is_spectating);
            assert_eq!((s.safety_car_status, s.num_red_flags), (2, 1));
        }
    }

    #[test]
    fn lap_row_last_slot_with_minutes_gap() {
        for (format, size, last) in [(2025, 1285, 21), (2026, 1399, 23)] {
            let mut p = blank(format, LAP_DATA, size);
            let o = 29 + 57 * last;
            p[o + 14..o + 16].copy_from_slice(&1234u16.to_le_bytes());
            p[o + 16] = 1;
            p[o + 32] = 21;
            p[o + 34] = 2;
            p[o + 45] = 7;
            let Body::Lap(rows) = body(p) else { panic!() };
            let r = &rows[last];
            assert_eq!(rows.len(), last + 1);
            assert_eq!((r.gap_ahead_ms, r.position, r.pit_status, r.result_status), (61_234, 21, 2, 7));
        }
    }

    #[test]
    fn participant_ids_widen_in_2026() {
        let mut p = blank(2026, PARTICIPANTS, 1470);
        p[29] = 18;
        let o = 30 + 60 * 23;
        p[o + 5..o + 7].copy_from_slice(&486u16.to_le_bytes());
        p[o + 8] = 77;
        p[o + 10..o + 15].copy_from_slice(b"Zeny\0");
        p[o + 15] = 0xff;
        let Body::Participants { num_active, rows } = body(p) else { panic!() };
        assert_eq!(num_active, 18);
        assert_eq!((rows[23].team_id, rows[23].race_number, rows[23].name.as_str()), (486, 77, "Zeny"));

        let mut p = blank(2025, PARTICIPANTS, 1284);
        let o = 30 + 57 * 21;
        p[o + 3] = 8;
        p[o + 5] = 4;
        p[o + 7..o + 10].copy_from_slice(b"NOR");
        let Body::Participants { rows, .. } = body(p) else { panic!() };
        assert_eq!((rows[21].team_id, rows[21].race_number, rows[21].name.as_str()), (8, 4, "NOR"));
    }

    #[test]
    fn status_and_telemetry_strides_differ_by_format() {
        for (format, size, stride) in [(2025, 1239, 55), (2026, 1445, 59)] {
            let mut p = blank(format, CAR_STATUS, size);
            p[29 + stride + 26] = 16;
            let Body::Status(rows) = body(p) else { panic!() };
            assert_eq!(rows[1].visual_tyre, 16);
        }
        for (format, size, stride) in [(2025, 1352, 60), (2026, 1448, 59)] {
            let mut p = blank(format, CAR_TELEMETRY, size);
            p[29 + stride + 18] = 1;
            let Body::Telemetry(rows) = body(p) else { panic!() };
            assert!(rows[1].drs_open);
        }
    }

    #[test]
    fn telemetry_2_only_exists_in_2026() {
        let mut p = blank(2026, CAR_TELEMETRY_2, 269);
        p[29 + 230 + 5] = 1;
        let Body::Telemetry2(rows) = body(p) else { panic!() };
        assert!(rows[23].overtake_active);
        assert!(parse(&blank(2025, CAR_TELEMETRY_2, 269)).is_err());
    }

    #[test]
    fn motion_g_forces_differ_by_format() {
        let mut p = blank(2026, MOTION, 1325);
        let o = 29 + 54 * 23;
        p[o..o + 4].copy_from_slice(&100.5f32.to_le_bytes());
        p[o + 8..o + 12].copy_from_slice(&(-40.0f32).to_le_bytes());
        p[o + 36..o + 38].copy_from_slice(&(-3500i16).to_le_bytes());
        let Body::Motion(rows) = body(p) else { panic!() };
        assert_eq!((rows[23].x, rows[23].z, rows[23].g_lateral), (100.5, -40.0, -3.5));

        let mut p = blank(2026, MOTION, 1325);
        p[29 + 28..29 + 30].copy_from_slice(&32767i16.to_le_bytes());
        let Body::Motion(rows) = body(p) else { panic!() };
        assert!((rows[0].heading - std::f32::consts::FRAC_PI_2).abs() < 0.001); // Pointing along +z.

        let mut p = blank(2025, MOTION, 1349);
        let o = 29 + 60 * 21;
        p[o + 40..o + 44].copy_from_slice(&2.5f32.to_le_bytes());
        let Body::Motion(rows) = body(p) else { panic!() };
        assert_eq!(rows[21].g_longitudinal, 2.5);
    }

    #[test]
    fn session_zones_and_forecast() {
        let mut p = blank(2026, SESSION, 926);
        let b = 29;
        p[b + 18] = 2;
        p[b + 19 + 5..b + 19 + 9].copy_from_slice(&0.5f32.to_le_bytes());
        p[b + 19 + 9] = 3;
        p[b + 126] = 1;
        p[b + 127 + 1] = 10;
        p[b + 127 + 7] = 60;
        p[b + 725] = 1;
        p[b + 726..b + 730].copy_from_slice(&0.1f32.to_le_bytes());
        p[b + 730..b + 734].copy_from_slice(&0.2f32.to_le_bytes());
        p[b + 855] = 1;
        p[b + 856..b + 860].copy_from_slice(&0.7f32.to_le_bytes());
        p[b + 860..b + 864].copy_from_slice(&0.8f32.to_le_bytes());
        let Body::Session(s) = body(p) else { panic!() };
        assert_eq!(s.marshal_zones[1], (0.5, 3));
        assert_eq!((s.forecast[0].minutes, s.forecast[0].rain_chance), (10, 60));
        assert_eq!(s.aero_zones, vec![(0.1, 0.2)]);
        assert_eq!(s.drs_zones, vec![(0.7, 0.8)]);

        let Body::Session(s) = body(blank(2025, SESSION, 753)) else { panic!() };
        assert!(s.drs_zones.is_empty() && s.aero_zones.is_empty());
    }

    #[test]
    fn lobby_lap_positions_tyre_sets_and_history() {
        let mut p = blank(2026, LOBBY_INFO, 1062);
        p[29] = 1;
        p[30 + 5..30 + 8].copy_from_slice(b"Zen");
        p[30 + 37] = 44;
        p[30 + 42] = 1;
        let Body::Lobby(rows) = body(p) else { panic!() };
        assert_eq!((rows.len(), rows[0].name.as_str(), rows[0].race_number, rows[0].ready), (1, "Zen", 44, 1));

        let mut p = blank(2026, LAP_POSITIONS, 1231);
        p[29] = 2;
        p[31 + 24 + 3] = 9;
        let Body::LapPositions { laps, .. } = body(p) else { panic!() };
        assert_eq!((laps.len(), laps[1][3]), (2, 9));

        let mut p = blank(2026, TYRE_SETS, 231);
        p[29] = 7;
        p[30 + 10 + 1] = 16;
        p[30 + 10 + 9] = 1;
        let Body::TyreSets { car, sets } = body(p) else { panic!() };
        assert_eq!((car, sets.len(), sets[1].visual, sets[1].fitted), (7, 20, 16, true));

        let mut p = blank(2026, SESSION_HISTORY, 1460);
        p[29] = 4;
        p[30] = 1;
        p[31] = 1;
        p[32] = 1;
        p[36..40].copy_from_slice(&90_000u32.to_le_bytes());
        p[49] = 1;
        p[29 + 1407] = 255;
        p[29 + 1409] = 17;
        let Body::History { best_lap_ms, laps, stints, .. } = body(p) else { panic!() };
        assert_eq!((best_lap_ms, laps[0].ms, laps[0].valid, stints[0].visual), (90_000, 90_000, true, 17));
    }

    fn event_packet(format: u16, code: &[u8; 4], data: &[u8]) -> Event {
        let mut p = blank(format, EVENT, 45);
        p[29..33].copy_from_slice(code);
        p[33..33 + data.len()].copy_from_slice(data);
        let Body::Event(e) = body(p) else { panic!() };
        e
    }

    #[test]
    fn events_decode() {
        assert_eq!(event_packet(2026, b"RDFL", &[]), Event::RedFlag);
        assert_eq!(event_packet(2026, b"OVTK", &[2, 9]), Event::Overtake { overtaker: 2, overtaken: 9 });
        assert_eq!(event_packet(2026, b"COLL", &[1, 2, 2]),
                   Event::Collision { car1: 1, car2: 2, severity: Some(2) });
        assert_eq!(event_packet(2025, b"COLL", &[1, 2, 2]),
                   Event::Collision { car1: 1, car2: 2, severity: None });
        assert_eq!(event_packet(2026, b"BUTN", &[1, 0, 0x10, 0]), Event::Buttons(0x0010_0001));
        assert_eq!(event_packet(2026, b"OVEN", &[]), Event::OvertakeEnabled);
        assert_eq!(event_packet(2026, b"OVDI", &[]), Event::OvertakeDisabled);
        assert_eq!(event_packet(2026, b"ZZZZ", &[]), Event::Unknown("ZZZZ".into()));
    }

    #[test]
    fn stint_laps_count_from_one() {
        assert_eq!((stint_end(0), stint_end(7), stint_end(255)), (1, 8, 255));
    }

    #[test]
    fn f1_24_reads_its_own_layouts() {
        const H: usize = HEADER_SIZE;
        // Participants: 48-letter names, the telemetry flag after them, no livery.
        let mut p = blank(2024, PARTICIPANTS, 1350);
        p[H] = 20;
        p[H + 1 + 3] = 7;
        p[H + 1 + 7..H + 1 + 7 + 10].copy_from_slice(b"VERSTAPPEN");
        p[H + 1 + 55] = 1;
        let Body::Participants { num_active, rows } = body(p) else { panic!() };
        assert_eq!((num_active, rows.len(), rows[0].team_id, rows[0].name.as_str(), rows[0].telemetry_public, rows[0].livery.len()), (20, 22, 7, "VERSTAPPEN", true, 0));
        // Car damage: no blisters, so the wings come straight after the brakes.
        let mut p = blank(2024, CAR_DAMAGE, 953);
        p[H + 24] = 40;
        p[H + 33] = 12;
        p[H + 41] = 1;
        let Body::Damage(rows) = body(p) else { panic!() };
        assert_eq!((rows[0].front_left_wing, rows[0].engine, rows[0].engine_failed, rows[0].extra.blisters), (40, 12, true, [0; 4]));
        // Final classification: no reason byte, the best lap straight after the result status.
        let mut p = blank(2024, FINAL_CLASSIFICATION, 1020);
        p[H] = 22;
        p[H + 1] = 3;
        p[H + 1 + 6..H + 1 + 10].copy_from_slice(&81_234u32.to_le_bytes());
        let Body::Classification(rows) = body(p) else { panic!() };
        assert_eq!((rows[0].position, rows[0].best_lap_ms, rows[0].result_reason), (3, 81_234, 0));
        // The rest is F1 25's layout; there are no lap positions.
        assert!(parse(&blank(2024, LAP_DATA, 1285)).unwrap().is_some());
        assert!(parse(&blank(2024, CAR_TELEMETRY, 1352)).unwrap().is_some());
        assert!(parse(&blank(2024, LAP_POSITIONS, 1131)).unwrap().is_none());
        assert!(matches!(parse(&blank(2024, PARTICIPANTS, 1284)), Err(ParseError::BadSize { .. })));
    }

    #[test]
    fn bad_datagrams_are_errors_not_panics() {
        assert_eq!(parse(&[0; 5]).unwrap_err(), ParseError::Short(5));
        assert_eq!(parse(&blank(2023, 2, 1000)).unwrap_err(), ParseError::UnsupportedFormat(2023));
        assert!(matches!(parse(&blank(2026, 2, 1398)), Err(ParseError::BadSize { .. })));
        assert!(matches!(parse(&blank(2026, 2, 1285)), Err(ParseError::BadSize { .. })));
        assert!(parse(&blank(2026, 14, 104)).unwrap().is_none());
    }
}
