mod ui;

use gtk::prelude::*;
use gtk::{gio, glib, Application};
use std::cell::RefCell;
use std::rc::Rc;
use std::env;
use std::process::Command;

fn is_gnome_wayland() -> bool {
    let desktop = env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .to_lowercase();

    let session = env::var("XDG_SESSION_TYPE")
        .unwrap_or_default()
        .to_lowercase();

    desktop.contains("gnome") && session == "wayland"
}

fn gnome_overlay(method: &str) {
    let method_name = format!(
        "io.github.rustcapture.Overlay.{}",
        method
    );

    let result = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.gnome.Shell",
            "--object-path",
            "/io/github/rustcapture/Overlay",
            "--method",
            &method_name,
        ])
        .output();

    match result {
        Ok(output) => {
            if !output.status.success() {
                eprintln!(
                    "RustCapture overlay error: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
        }

        Err(error) => {
            eprintln!("Failed to trigger overlay: {}", error);
        }
    }
}

fn toggle_window(app: &Application) {
    if is_gnome_wayland() {
        gnome_overlay("Toggle");
        return;
    }

    if let Some(window) = app.windows().first() {
        window.close();
        return;
    }

    ui::overlay::show(app);
}

fn main() -> glib::ExitCode {
    let app = Application::builder()
        .application_id("io.github.rustcapture")
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();

    let guard = Rc::new(RefCell::new(None));
    let startup_guard = guard.clone();

    app.connect_startup(move |app| {
        *startup_guard.borrow_mut() = Some(app.hold());

        if !is_gnome_wayland() {
            ui::overlay::load_css();
        }
    });

    app.connect_activate(|app| {
        toggle_window(app);
    });

    app.connect_command_line(|app, cmd| {
        let args = cmd.arguments();

        match args.get(1).and_then(|arg| arg.to_str()) {
            Some("daemon") => {}

            Some("quit") => {
                if is_gnome_wayland() {
                    gnome_overlay("Close");
                }

                app.quit();
            }

            Some("toggle") | None => {
                app.activate();
            }

            _ => {
                return 1;
            }
        }

        0
    });

    app.run()
}