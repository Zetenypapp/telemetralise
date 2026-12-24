//! Reads recordings into a data folder, like Settings does: cargo run --example import -- <folder> <recording>...
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let laps: usize = args[1..].iter().map(|f| telemetralise::app::pages::read_recording(args[0].as_ref(), f.as_ref())).sum();
    println!("{laps} laps");
}
