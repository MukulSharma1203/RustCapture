use gtk::prelude::*;
use gtk::{gdk, glib};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};

use serde_json::{json, Value};

use std::cell::RefCell;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
};
use std::time::{Duration, Instant};

const FPS: u32 = 60;
const BITRATES: [u32; 5] = [
    10000, 20000, 30000, 50000, 80000,
];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Rect {
    fn right(self) -> f64 {
        self.x + self.w
    }

    fn bottom(self) -> f64 {
        self.y + self.h
    }

    fn intersects(self, r: Rect) -> bool {
        self.x < r.right()
            && self.right() > r.x
            && self.y < r.bottom()
            && self.bottom() > r.y
    }

    fn contains(self, r: Rect) -> bool {
        self.x <= r.x
            && self.y <= r.y
            && self.right() >= r.right()
            && self.bottom() >= r.bottom()
    }

    fn from_points(x: f64, y: f64, ex: f64, ey: f64) -> Self {
        Self {
            x: x.min(ex),
            y: y.min(ey),
            w: (x - ex).abs(),
            h: (y - ey).abs(),
        }
    }

    fn geometry(self) -> String {
        format!(
            "{},{} {}x{}",
            self.x.round() as i32,
            self.y.round() as i32,
            self.w.round() as i32,
            self.h.round() as i32
        )
    }

    fn recording_geometry(self) -> String {
        format!(
            "{}x{}+{}+{}",
            (self.w as i32 / 2) * 2,
            (self.h as i32 / 2) * 2,
            self.x.round() as i32,
            self.y.round() as i32
        )
    }
}

#[derive(Clone)]
struct Output {
    name: String,
    rect: Rect,
    native_width: u32,
    scale: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Region,
    Monitor,
    All,
}

#[derive(Clone, Copy)]
struct Drag {
    original: Rect,
    x: f64,
    y: f64,
    left: bool,
    right: bool,
    top: bool,
    bottom: bool,
    moving: bool,
    drawing: bool,
}

struct Selection {
    mode: Mode,
    region: Option<Rect>,
    drag: Option<Drag>,
}

struct Recording {
    process: Child,
    path: PathBuf,
    started: Instant,
    fps: Arc<AtomicU32>,
    indicator: gtk::ApplicationWindow,
    label: gtk::Button,
    stopping: bool,
}

type Recorder = Rc<RefCell<Option<Recording>>>;

fn home() -> PathBuf {
    glib::home_dir()
}

fn notify(message: &str) {
    let _ = Command::new("notify-send")
        .args(["RustCapture", message])
        .spawn();
}

fn timestamp() -> String {
    glib::DateTime::now_local()
        .unwrap()
        .format("%Y-%m-%d_%H-%M-%S-%f")
        .unwrap()
        .to_string()
}

fn config_path() -> PathBuf {
    home().join(".config/rustcapture/quality.json")
}

fn load_config() -> (usize, bool) {
    let value: Value = fs::read_to_string(config_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| json!({}));

    (
        value["quality"].as_u64()
            .unwrap_or(2)
            .min(4) as usize,
        value["systemAudio"].as_bool().unwrap_or(true),
    )
}

fn save_config(quality: usize, audio: bool) {
    let path = config_path();

    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let _ = fs::write(
        path,
        json!({
            "quality": quality,
            "systemAudio": audio
        }).to_string(),
    );
}

fn outputs() -> Result<Vec<Output>, String> {
    let result = Command::new("niri")
        .args(["msg", "--json", "outputs"])
        .output()
        .map_err(|e| e.to_string())?;

    if !result.status.success() {
        return Err("Unable to query Niri outputs".into());
    }

    let data: Value = serde_json::from_slice(&result.stdout)
        .map_err(|e| e.to_string())?;

    let mut list = Vec::new();

    let map = data.as_object()
        .ok_or("Invalid output information")?;

    for (name, value) in map {
        let Some(index) = value["current_mode"].as_u64() else {
            continue;
        };

        let logical = &value["logical"];

        let mode = &value["modes"][index as usize];

        let output = Output {
            name: name.clone(),

            rect: Rect {
                x: logical["x"].as_f64().unwrap_or(0.0),
                y: logical["y"].as_f64().unwrap_or(0.0),
                w: logical["width"].as_f64().unwrap_or(0.0),
                h: logical["height"].as_f64().unwrap_or(0.0),
            },

            native_width: mode["width"]
                .as_u64()
                .unwrap_or(0) as u32,

            scale: logical["scale"]
                .as_f64()
                .unwrap_or(1.0),
        };

        if output.rect.w > 0.0
            && output.rect.h > 0.0
            && output.native_width > 0
        {
            list.push(output);
        }
    }

    list.sort_by(|a, b| {
        a.rect.x.total_cmp(&b.rect.x)
    });

    if list.is_empty() {
        return Err("No active monitor found".into());
    }

    Ok(list)
}

fn desktop_bounds(outputs: &[Output]) -> Rect {
    let x = outputs.iter()
        .map(|o| o.rect.x)
        .fold(f64::INFINITY, f64::min);

    let y = outputs.iter()
        .map(|o| o.rect.y)
        .fold(f64::INFINITY, f64::min);

    let right = outputs.iter()
        .map(|o| o.rect.right())
        .fold(f64::NEG_INFINITY, f64::max);

    let bottom = outputs.iter()
        .map(|o| o.rect.bottom())
        .fold(f64::NEG_INFINITY, f64::max);

    Rect {
        x,
        y,
        w: right - x,
        h: bottom - y,
    }
}

fn redraw(
    canvases: &Rc<RefCell<Vec<glib::WeakRef<gtk::DrawingArea>>>>,
) {
    for canvas in canvases.borrow().iter() {
        if let Some(canvas) = canvas.upgrade() {
            canvas.queue_draw();
        }
    }
}

fn close_windows(app: &gtk::Application) {
    for window in app.windows() {
        window.close();
    }
}

fn copy_file(path: &PathBuf, screenshot: bool) {
    if screenshot {
        if let Ok(file) = fs::File::open(path) {
            let _ = Command::new("wl-copy")
                .args(["--type", "image/png"])
                .stdin(Stdio::from(file))
                .status();
        }
    } else {
        let uri = gtk::gio::File::for_path(path).uri();

        if let Ok(mut child) = Command::new("wl-copy")
            .args(["--type", "text/uri-list"])
            .stdin(Stdio::piped())
            .spawn()
        {
            if let Some(mut input) = child.stdin.take() {
                let _ = writeln!(input, "{}\r", uri);
            }

            let _ = child.wait();
        }
    }
}

fn screenshot(
    region: Rect,
    mode: Mode,
    outputs: Vec<Output>,
) {
    std::thread::spawn(move || {
        let directory = home().join("Pictures/Screenshots");

        let _ = fs::create_dir_all(&directory);

        let path = directory.join(format!(
            "Screenshot_{}.png",
            timestamp()
        ));

        let mut command = Command::new("grim");

        let selected = outputs.iter()
            .find(|o| o.rect.contains(region));

        match mode {
            Mode::Monitor => {
                if let Some(output) = selected {
                    command.args([
                        "-o", &output.name,
                        "-s", &output.scale.to_string(),
                    ]);
                }
            }

            Mode::Region => {
                command.args(["-g", &region.geometry()]);

                if let Some(output) = selected {
                    command.args([
                        "-s",
                        &output.scale.to_string(),
                    ]);
                }
            }

            Mode::All => {}
        }

        let result = command.arg(&path).status();

        if result.is_ok_and(|s| s.success()) {
            copy_file(&path, true);
            notify("Screenshot saved and copied");
        } else {
            notify("Screenshot failed");
        }
    });
}

fn capture_target(
    region: Rect,
    mode: Mode,
    outputs: &[Output],
) -> Result<Vec<String>, String> {
    let selected: Vec<&Output> =
        outputs.iter()
            .filter(|o| {
                mode == Mode::All
                    || o.rect.intersects(region)
            })
            .collect();

    if selected.is_empty() {
        return Err("Select a valid capture area".into());
    }

    if selected.len() == 1 {
        let output = selected[0];

        if mode != Mode::Region
            || region.contains(output.rect)
        {
            return Ok(vec![
                "-w".into(),
                output.name.clone(),
            ]);
        }

        return Ok(vec![
            "-w".into(),
            "region".into(),
            "-region".into(),
            region.recording_geometry(),
        ]);
    }

    if mode != Mode::All
        && selected.iter().any(|o| {
            !region.contains(o.rect)
        })
    {
        return Err(
            "For multi-monitor video, select complete monitors"
                .into()
        );
    }

    let mut x = 0u32;
    let mut sources = Vec::new();

    for output in selected {
        sources.push(format!(
            "{};x={};y=0",
            output.name, x
        ));

        x += output.native_width;
    }

    Ok(vec![
        "-w".into(),
        sources.join("|"),
    ])
}

fn finalize_recording(path: PathBuf) {
    std::thread::spawn(move || {
        let temporary = path.with_extension("remux.mp4");

        let result = Command::new("ffmpeg")
            .args([
                "-hide_banner",
                "-loglevel", "error",
                "-nostdin",
                "-n",
                "-i",
            ])
            .arg(&path)
            .args([
                "-map", "0",
                "-c", "copy",
                "-movflags", "+faststart",
            ])
            .arg(&temporary)
            .status();

        let success =
            result.is_ok_and(|s| s.success())
            && fs::metadata(&temporary)
                .is_ok_and(|m| m.len() > 0)
            && fs::rename(&temporary, &path).is_ok();

        if !success {
            let _ = fs::remove_file(&temporary);
        }

        if fs::metadata(&path)
            .is_ok_and(|m| m.len() > 0)
        {
            copy_file(&path, false);

            notify(if success {
                "Recording saved, optimized and copied"
            } else {
                "Recording saved; MP4 optimization failed"
            });
        } else {
            notify("Recording failed");
        }
    });
}

fn stop_recording(recorder: &Recorder) {
    let mut state = recorder.borrow_mut();

    let Some(recording) = state.as_mut() else {
        return;
    };

    if recording.stopping {
        return;
    }

    let result = Command::new("kill")
        .args([
            "-INT",
            &recording.process.id().to_string(),
        ])
        .status();

    if result.is_ok_and(|s| s.success()) {
        recording.stopping = true;
        recording.label.set_label("Saving…");
    } else {
        notify("Unable to stop recording");
    }
}

fn start_recording(
    app: &gtk::Application,
    recorder: &Recorder,
    target: Vec<String>,
    quality: usize,
    audio: bool,
) {
    if recorder.borrow().is_some() {
        return;
    }

    let directory = home().join("Videos/Screencasts");

    let _ = fs::create_dir_all(&directory);

    let path = directory.join(format!(
        "Screencast_{}.mp4",
        timestamp()
    ));

    let mut command = Command::new("gpu-screen-recorder");

    command
        .args(target)
        .args([
            "-f", &FPS.to_string(),
            "-fm", "vfr",
            "-k", "h264",
            "-bm", "cbr",
            "-q", &BITRATES[quality].to_string(),
            "-encoder", "gpu",
            "-cursor", "yes",
        ])
        .env_remove("DRI_PRIME")
        .env_remove("__NV_PRIME_RENDER_OFFLOAD")
        .env_remove("__GLX_VENDOR_LIBRARY_NAME");

    if audio {
        command.args([
            "-a", "default_output",
            "-ac", "aac",
            "-ab", "320",
        ]);
    }

    let result = command
        .arg("-o")
        .arg(&path)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn();

    let mut process = match result {
        Ok(process) => process,

        Err(error) => {
            notify(&format!("Recording failed: {error}"));
            return;
        }
    };

    let fps = Arc::new(AtomicU32::new(0));

    if let Some(stderr) = process.stderr.take() {
        let current_fps = fps.clone();

        std::thread::spawn(move || {
            for line in BufReader::new(stderr)
                .lines()
                .map_while(Result::ok)
            {
                eprintln!("{line}");

                if let Some(value) =
                    line.split("update fps:").nth(1)
                {
                    if let Some(number) =
                        value.trim().split(',').next()
                    {
                        if let Ok(number) =
                            number.trim().parse::<u32>()
                        {
                            current_fps.store(
                                number,
                                Ordering::Relaxed,
                            );
                        }
                    }
                }
            }
        });
    }

    let indicator = gtk::ApplicationWindow::builder()
        .application(app)
        .decorated(false)
        .resizable(false)
        .build();

    indicator.init_layer_shell();
    indicator.set_layer(Layer::Overlay);
    indicator.set_anchor(Edge::Top, true);
    indicator.set_anchor(Edge::Right, true);
    indicator.set_margin(Edge::Top, 12);
    indicator.set_margin(Edge::Right, 16);
    indicator.set_exclusive_zone(0);
    indicator.set_keyboard_mode(KeyboardMode::None);
    indicator.add_css_class("rc-window");

    let label = gtk::Button::with_label("● 00:00");
    label.add_css_class("rc-recording");

    let stop = recorder.clone();

    label.connect_clicked(move |_| {
        stop_recording(&stop);
    });

    indicator.set_child(Some(&label));
    indicator.present();

    *recorder.borrow_mut() = Some(Recording {
        process,
        path,
        started: Instant::now(),
        fps,
        indicator,
        label,
        stopping: false,
    });

    notify("Recording started");
}

fn poll_recording(recorder: &Recorder) {
    let mut state = recorder.borrow_mut();

    let Some(recording) = state.as_mut() else {
        return;
    };

    match recording.process.try_wait() {
        Ok(Some(status)) => {
            let recording = state.take().unwrap();

            recording.indicator.close();

            if status.success() || recording.stopping {
                finalize_recording(recording.path);
            } else {
                notify("GPU Screen Recorder exited with an error");
            }
        }

        Ok(None) => {
            if recording.stopping {
                return;
            }

            let elapsed = recording.started
                .elapsed()
                .as_secs();

            recording.label.set_label(&format!(
                "● {:02}:{:02}  |  {} FPS",
                elapsed / 60,
                elapsed % 60,
                recording.fps.load(Ordering::Relaxed)
            ));
        }

        Err(error) => {
            eprintln!("Recorder: {error}");
        }
    }
}


mod niri_overlay;
use niri_overlay::show_overlay;

fn main() -> glib::ExitCode {
    let app = gtk::Application::builder()
        .application_id("io.github.rustcapture.niri")
        .build();

    let recorder: Recorder =
        Rc::new(RefCell::new(None));

    let hold = Rc::new(RefCell::new(None));

    let guard = hold.clone();
    let recording = recorder.clone();

    app.connect_startup(move |app| {
        *guard.borrow_mut() = Some(app.hold());

        let css = gtk::CssProvider::new();

        css.load_from_data(include_str!("niri.css"));

        if let Some(display) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &css,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }

        let rec = recording.clone();

        glib::timeout_add_local(
            Duration::from_millis(250),
            move || {
                poll_recording(&rec);
                glib::ControlFlow::Continue
            },
        );
    });

    let recording = recorder.clone();

    app.connect_activate(move |app| {
        if recording.borrow().is_some() {
            stop_recording(&recording);
            return;
        }

        if !app.windows().is_empty() {
            close_windows(app);
            return;
        }

        if !gtk4_layer_shell::is_supported() {
            notify("Layer Shell is unavailable");
            return;
        }

        if let Err(error) = show_overlay(app, &recording) {
            notify(&error);
        }
    });

    app.run()
}