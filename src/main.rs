#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::{Arc, Mutex};

use eframe::egui;
use telemetralise::app::{net, overlay, settings, App};
use telemetralise::engine::Engine;

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--overlay") {
        return overlay::run();
    }
    let dir = settings::data_dir();
    let shared = Arc::new(net::Shared {
        engine: Mutex::new(Engine::new(dir.clone())),
        settings: Mutex::new(settings::Settings::load(&dir)),
        ..net::Shared::default()
    });
    // --play <recording> [start second]
    let play = args.iter().position(|a| a == "--play").and_then(|i| Some((args.get(i + 1)?.into(), args.get(i + 2).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0) * 1000)));
    // TELEMETRALISE_SIZE: "1040 640", for pictures of a small window.
    let size = std::env::var("TELEMETRALISE_SIZE").ok().and_then(|s| s.split_once(' ').and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?]))).unwrap_or([1440.0, 900.0f32]);
    let mut viewport = egui::ViewportBuilder::default().with_title("Telemetralise").with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).expect("the icon")).with_inner_size(size).with_min_inner_size([1040.0, 640.0]);
    let shots = std::env::var_os("TELEMETRALISE_SHOTS").is_some();
    if shots {
        // Test pictures: off the screens, and never in front.
        viewport = viewport.with_position([-4000.0, 100.0]).with_active(false).with_taskbar(false);
    }
    let options = eframe::NativeOptions { viewport, renderer: eframe::Renderer::Glow, multisampling: 4, centered: !shots, ..Default::default() };
    eframe::run_native("Telemetralise", options, Box::new(move |cc| {
        net::start(shared.clone(), cc.egui_ctx.clone(), play);
        Ok(Box::new(App::new(cc, shared, dir)))
    }))
}
