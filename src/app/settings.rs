use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Versus {
    Best,
    Line,
    Rival,
    Friend,
    Off,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Overlay {
    pub on: bool,
    /// Dragging allowed; otherwise clicks go through to the game.
    pub moving: bool,
    pub inputs: bool,
    pub speed: bool,
    pub corner: bool,
    pub tyres: bool,
    /// Percent.
    pub size: f32,
    pub background: f32,
    /// Where it was put, None until it has been moved.
    pub at: Option<[f32; 2]>,
}

impl Default for Overlay {
    fn default() -> Self {
        Self { on: false, moving: false, inputs: true, speed: true, corner: true, tyres: false, size: 100.0, background: 85.0, at: None }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub port: u16,
    pub versus: Versus,
    pub overlay: Overlay,
    /// Beeps for the braking point, and a voice after each lap.
    pub beeps: bool,
    pub voice: bool,
    pub volume: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Self { port: 20777, versus: Versus::Best, overlay: Overlay::default(), beeps: false, voice: false, volume: 60.0 }
    }
}

pub fn data_dir() -> PathBuf {
    std::env::var_os("TELEMETRALISE_DIR").map(PathBuf::from).or_else(|| dirs::data_dir().map(|d| d.join("Telemetralise"))).unwrap_or_else(|| "Telemetralise".into())
}

impl Settings {
    pub fn load(dir: &Path) -> Self {
        let mut s: Self = std::fs::read(dir.join("settings.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        s.overlay.moving = false;
        s.port = s.port.max(1024);
        s
    }

    pub fn save(&self, dir: &Path) {
        let _ = std::fs::create_dir_all(dir);
        if let Ok(text) = serde_json::to_vec_pretty(self) {
            let part = dir.join("settings.part");
            if std::fs::write(&part, text).is_ok() {
                let _ = std::fs::rename(part, dir.join("settings.json"));
            }
        }
    }
}
