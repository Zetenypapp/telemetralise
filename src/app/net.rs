//! One thread listens to the game, another reads what came in and feeds the overlay, the beeps and
//! the voice.

use std::io::{BufRead, BufReader, Write};
use std::net::UdpSocket;
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::overlay::{self, View};
use super::settings::Settings;
use super::sound::Sound;
use crate::capture::Capture;
use crate::engine::Engine;
use crate::learn;

#[derive(Default)]
pub struct Shared {
    pub engine: Mutex<Engine>,
    pub settings: Mutex<Settings>,
    /// Why the port can't be used, for the Connect page.
    pub port_problem: Mutex<Option<String>>,
}

/// `play`: a recording to run through at normal speed from a millisecond on, for trying things out.
pub fn start(shared: Arc<Shared>, ctx: eframe::egui::Context, play: Option<(PathBuf, u32)>) {
    std::thread::spawn(move || {
        let mut out = Outputs { shared: shared.clone(), sound: Sound::new(), overlay: None, sent: Instant::now(), metres: 0.0 };
        if let Some((path, from)) = play {
            let mut begun = Instant::now();
            for (ms, packet) in Capture::open(&path).into_iter().flatten() {
                if ms < from {
                    shared.engine.lock().unwrap().feed(&packet);
                    begun = Instant::now();
                    continue;
                }
                while begun.elapsed().as_millis() < u128::from(ms - from) {
                    std::thread::sleep(Duration::from_millis(1));
                }
                shared.engine.lock().unwrap().feed(&packet);
                out.update();
                ctx.request_repaint_after(Duration::from_millis(16));
            }
        }
        let (heard, packets) = channel();
        let listening = shared.clone();
        std::thread::spawn(move || listen(&listening, &heard));
        loop {
            match packets.recv_timeout(Duration::from_millis(50)) {
                Ok(packet) => {
                    let mut engine = shared.engine.lock().unwrap();
                    engine.feed(&packet);
                    // Whatever came in meanwhile, but not so much that the window has to wait.
                    packets.try_iter().take(200).for_each(|p| engine.feed(&p));
                    drop(engine);
                    ctx.request_repaint_after(Duration::from_millis(16));
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
            out.update();
        }
    });
}

/// Only takes packets in, so that saving a lap or a slow PC never costs any.
fn listen(shared: &Shared, heard: &Sender<Vec<u8>>) {
    let mut buffer = [0u8; 4096];
    loop {
        let port = shared.settings.lock().unwrap().port;
        let Ok(socket) = UdpSocket::bind(("0.0.0.0", port)) else {
            *shared.port_problem.lock().unwrap() = Some(format!("Another program is already using port {port}. Close it, or pick another port here and in the game."));
            std::thread::sleep(Duration::from_millis(500));
            continue;
        };
        *shared.port_problem.lock().unwrap() = None;
        let _ = socket.set_read_timeout(Some(Duration::from_millis(50)));
        while shared.settings.lock().unwrap().port == port {
            if let Ok((n, _)) = socket.recv_from(&mut buffer) {
                if heard.send(buffer[..n].to_vec()).is_err() { return }
            }
        }
    }
}

struct Outputs {
    shared: Arc<Shared>,
    sound: Sound,
    overlay: Option<(Child, std::process::ChildStdin)>,
    sent: Instant,
    metres: f32,
}

impl Outputs {
    fn update(&mut self) {
        if self.sent.elapsed() < Duration::from_millis(15) {
            return;
        }
        self.sent = Instant::now();
        let shared = self.shared.clone();
        let settings = shared.settings.lock().unwrap().clone();
        let mut engine = shared.engine.lock().unwrap();
        self.beeps(&engine, &settings);
        for i in std::mem::take(&mut engine.news) {
            let study = &engine.study;
            if let Some(lap) = study.laps.get(i).filter(|l| settings.voice && l.clean()) {
                let before = study.laps.iter().enumerate().filter(|(k, l)| *k != i && l.clean()).map(|(_, l)| l.meta.ms).min();
                let words = learn::lap_talk(lap.meta.ms, before, &study.corners, study.like.iter().position(|k| *k == i));
                self.sound.say(words, settings.volume);
            }
        }
        if !settings.overlay.on {
            drop(engine);
            self.close_overlay();
            return;
        }
        let view = engine.driving().then(|| View::live(&engine));
        let frame = overlay::frame(view.as_ref(), &engine.study, &settings);
        drop(engine);
        let Ok(mut line) = serde_json::to_vec(&frame) else { return };
        line.push(b'\n');
        if self.overlay.is_none() {
            self.overlay = self.open_overlay();
        }
        let gone = self.overlay.as_mut().is_none_or(|(_, pipe)| pipe.write_all(&line).is_err());
        if gone {
            // Closed by hand or couldn't start: switched off, not started over and over.
            self.close_overlay();
            self.shared.settings.lock().unwrap().overlay.on = false;
        }
    }

    /// A low beep a second before the braking point, a high one at it.
    fn beeps(&mut self, engine: &Engine, settings: &Settings) {
        let before = std::mem::replace(&mut self.metres, engine.metres);
        if !settings.beeps || !engine.driving() || engine.lap.as_ref().is_some_and(|l| l.pit_status != 0) || !(0.0..40.0).contains(&(self.metres - before)) {
            return;
        }
        let speed = engine.now[crate::lap::SPEED] / 3.6;
        if speed < 20.0 {
            return;
        }
        let crossed = |at: f32| before < at && at <= self.metres;
        for b in engine.study.corners.iter().filter_map(|c| c.learned.as_ref()?.brake) {
            // Sound and foot need a moment too.
            if crossed(b - speed * 0.15) {
                self.sound.beep(1250.0, 130, settings.volume);
            } else if crossed(b - speed * 1.15) {
                self.sound.beep(700.0, 80, settings.volume);
            }
        }
    }

    fn open_overlay(&self) -> Option<(Child, std::process::ChildStdin)> {
        let mut child = std::process::Command::new(std::env::current_exe().ok()?).arg("--overlay").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().ok()?;
        let (pipe, said, shared) = (child.stdin.take()?, child.stdout.take()?, self.shared.clone());
        std::thread::spawn(move || {
            for line in BufReader::new(said).lines().map_while(Result::ok) {
                let mut at = line.split(' ').filter_map(|v| v.parse::<f32>().ok());
                if let (Some(x), Some(y)) = (at.next(), at.next()) {
                    shared.settings.lock().unwrap().overlay.at = Some([x, y]);
                }
            }
        });
        Some((child, pipe))
    }

    fn close_overlay(&mut self) {
        if let Some((mut child, pipe)) = self.overlay.take() {
            drop(pipe);
            // It leaves when its pipe closes; wait for it off this thread.
            std::thread::spawn(move || child.wait());
        }
    }
}
