use gtk::prelude::*;
use gtk::{
    gdk, glib, Align, Application, ApplicationWindow,
    Box as GtkBox, Button, CssProvider, DrawingArea,
    EventControllerKey, GestureDrag, Label, Orientation,
    Overlay, Separator, ToggleButton,
};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq)]
enum CaptureMode {
    Region,
    Window,
    Fullscreen,
}

#[derive(Clone, Copy, PartialEq)]
enum CaptureType {
    Screenshot,
    Video,
}

struct State {
    mode: CaptureMode,
    capture_type: CaptureType,
    start: (f64, f64),
    end: (f64, f64),
    selected: bool,
}

pub fn load_css() {
    let provider = CssProvider::new();

    provider.load_from_data(include_str!("style.css"));

    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

pub fn show(app: &Application) {
    let state = Rc::new(RefCell::new(State {
        mode: CaptureMode::Region,
        capture_type: CaptureType::Screenshot,
        start: (0.0, 0.0),
        end: (0.0, 0.0),
        selected: false,
    }));

    let window = ApplicationWindow::builder()
        .application(app)
        .title("RustCapture")
        .decorated(false)
        .build();

    window.add_css_class("capture-window");

    let overlay = Overlay::new();

    let canvas = DrawingArea::new();
    canvas.set_hexpand(true);
    canvas.set_vexpand(true);
    canvas.set_cursor_from_name(Some("crosshair"));

    let draw_state = state.clone();

    canvas.set_draw_func(move |_, cr, width, height| {
        let s = draw_state.borrow();

        if s.mode == CaptureMode::Region && s.selected {
            let x = s.start.0.min(s.end.0);
            let y = s.start.1.min(s.end.1);
            let w = (s.start.0 - s.end.0).abs();
            let h = (s.start.1 - s.end.1).abs();

            cr.set_source_rgba(0.0, 0.0, 0.0, 0.45);

            cr.rectangle(
                0.0,
                0.0,
                width as f64,
                height as f64,
            );

            cr.rectangle(x, y, w, h);
            cr.set_fill_rule(gtk::cairo::FillRule::EvenOdd);
            let _ = cr.fill();

            cr.set_source_rgba(1.0, 1.0, 1.0, 0.95);
            cr.set_line_width(1.5);
            cr.rectangle(x, y, w, h);
            let _ = cr.stroke();

            let handles = [
                (x, y),
                (x + w, y),
                (x, y + h),
                (x + w, y + h),
                (x + w / 2.0, y),
                (x + w / 2.0, y + h),
                (x, y + h / 2.0),
                (x + w, y + h / 2.0),
            ];

            for (hx, hy) in handles {
                cr.arc(
                    hx,
                    hy,
                    3.5,
                    0.0,
                    std::f64::consts::TAU,
                );

                let _ = cr.fill();
            }

            let dimensions = format!(
                "{} × {}",
                w.round() as i32,
                h.round() as i32
            );

            cr.set_font_size(13.0);

            let tw = cr
                .text_extents(&dimensions)
                .map(|e| e.width())
                .unwrap_or(80.0);

            let tx = x + w / 2.0 - tw / 2.0;
            let ty = (y - 14.0).max(20.0);

            cr.set_source_rgba(0.0, 0.0, 0.0, 0.8);
            cr.rectangle(
                tx - 10.0,
                ty - 17.0,
                tw + 20.0,
                24.0,
            );

            let _ = cr.fill();

            cr.set_source_rgb(1.0, 1.0, 1.0);
            cr.move_to(tx, ty);
            let _ = cr.show_text(&dimensions);
        } else if s.mode == CaptureMode::Fullscreen {
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.15);
            let _ = cr.paint();

            cr.set_source_rgba(1.0, 1.0, 1.0, 0.9);
            cr.set_line_width(3.0);

            cr.rectangle(
                2.0,
                2.0,
                width as f64 - 4.0,
                height as f64 - 4.0,
            );

            let _ = cr.stroke();
        } else {
            cr.set_source_rgba(0.0, 0.0, 0.0, 0.45);
            let _ = cr.paint();
        }
    });

    let drag = GestureDrag::new();
    drag.set_button(1);

    let begin_state = state.clone();
    let begin_canvas = canvas.clone();

    drag.connect_drag_begin(move |_, x, y| {
        let mut s = begin_state.borrow_mut();

        if s.mode != CaptureMode::Region {
            return;
        }

        s.start = (x, y);
        s.end = (x, y);
        s.selected = true;

        begin_canvas.queue_draw();
    });

    let update_state = state.clone();
    let update_canvas = canvas.clone();

    drag.connect_drag_update(move |_, dx, dy| {
        let mut s = update_state.borrow_mut();

        if s.mode != CaptureMode::Region {
            return;
        }

        s.end = (
            (s.start.0 + dx).clamp(
                0.0,
                update_canvas.width() as f64,
            ),
            (s.start.1 + dy).clamp(
                0.0,
                update_canvas.height() as f64,
            ),
        );

        update_canvas.queue_draw();
    });

    let end_state = state.clone();
    let end_canvas = canvas.clone();

    drag.connect_drag_end(move |_, _, _| {
        let mut s = end_state.borrow_mut();

        if s.mode != CaptureMode::Region {
            return;
        }

        let w = (s.start.0 - s.end.0).abs();
        let h = (s.start.1 - s.end.1).abs();

        if w < 5.0 || h < 5.0 {
            s.selected = false;
        }

        end_canvas.queue_draw();
    });

    canvas.add_controller(drag);
    overlay.set_child(Some(&canvas));

    let toolbar = GtkBox::new(Orientation::Vertical, 12);

    toolbar.add_css_class("capture-toolbar");
    toolbar.set_halign(Align::Center);
    toolbar.set_valign(Align::End);
    toolbar.set_margin_bottom(48);

    let modes = GtkBox::new(Orientation::Horizontal, 8);
    modes.set_halign(Align::Center);

    let region = ToggleButton::with_label("Region");
    let single_window = ToggleButton::with_label("Window");
    let fullscreen = ToggleButton::with_label("Fullscreen");

    single_window.set_group(Some(&region));
    fullscreen.set_group(Some(&region));
    region.set_active(true);

    for button in [&region, &single_window, &fullscreen] {
        button.add_css_class("mode-button");
        modes.append(button);
    }

    let capture_controls = GtkBox::new(
        Orientation::Horizontal,
        12,
    );

    capture_controls.set_halign(Align::Center);

    let screenshot = ToggleButton::new();
    screenshot.set_icon_name("camera-photo-symbolic");
    screenshot.set_tooltip_text(Some("Screenshot"));

    let video = ToggleButton::new();
    video.set_icon_name("camera-video-symbolic");
    video.set_tooltip_text(Some("Screen recording"));

    video.set_group(Some(&screenshot));
    screenshot.set_active(true);

    screenshot.add_css_class("type-button");
    video.add_css_class("type-button");

    let capture = Button::new();
    capture.add_css_class("capture-button");
    capture.set_tooltip_text(Some("Capture"));

    capture_controls.append(&screenshot);
    capture_controls.append(&capture);
    capture_controls.append(&video);

    let hint = Label::new(Some(
        "Drag to select an area",
    ));

    hint.add_css_class("capture-hint");

    let region_state = state.clone();
    let region_canvas = canvas.clone();
    let region_hint = hint.clone();

    region.connect_toggled(move |button| {
        if button.is_active() {
            region_state.borrow_mut().mode =
                CaptureMode::Region;

            region_canvas.set_cursor_from_name(
                Some("crosshair"),
            );

            region_hint.set_text(
                "Drag to select an area",
            );

            region_canvas.queue_draw();
        }
    });

    let window_state = state.clone();
    let window_canvas = canvas.clone();
    let window_hint = hint.clone();

    single_window.connect_toggled(move |button| {
        if button.is_active() {
            window_state.borrow_mut().mode =
                CaptureMode::Window;

            window_canvas.set_cursor_from_name(
                Some("default"),
            );

            window_hint.set_text(
                "Window selection will be implemented next",
            );

            window_canvas.queue_draw();
        }
    });

    let fullscreen_state = state.clone();
    let fullscreen_canvas = canvas.clone();
    let fullscreen_hint = hint.clone();

    fullscreen.connect_toggled(move |button| {
        if button.is_active() {
            fullscreen_state.borrow_mut().mode =
                CaptureMode::Fullscreen;

            fullscreen_canvas.set_cursor_from_name(
                Some("default"),
            );

            fullscreen_hint.set_text(
                "Capture the entire screen",
            );

            fullscreen_canvas.queue_draw();
        }
    });

    let ss_state = state.clone();
    let ss_capture = capture.clone();

    screenshot.connect_toggled(move |button| {
        if button.is_active() {
            ss_state.borrow_mut().capture_type =
                CaptureType::Screenshot;

            ss_capture.remove_css_class("record-button");
            ss_capture.set_tooltip_text(
                Some("Take screenshot"),
            );
        }
    });

    let video_state = state.clone();
    let video_capture = capture.clone();

    video.connect_toggled(move |button| {
        if button.is_active() {
            video_state.borrow_mut().capture_type =
                CaptureType::Video;

            video_capture.add_css_class("record-button");
            video_capture.set_tooltip_text(
                Some("Start recording"),
            );
        }
    });

    let capture_state = state.clone();
    let capture_hint = hint.clone();

    capture.connect_clicked(move |_| {
        let s = capture_state.borrow();

        if s.mode == CaptureMode::Region && !s.selected {
            capture_hint.set_text(
                "Select an area first",
            );

            return;
        }

        match s.capture_type {
            CaptureType::Screenshot => {
                capture_hint.set_text(
                    "Screenshot backend not connected yet",
                );
            }
            CaptureType::Video => {
                capture_hint.set_text(
                    "Recording backend not connected yet",
                );
            }
        }
    });

    toolbar.append(&modes);
    toolbar.append(&Separator::new(Orientation::Horizontal));
    toolbar.append(&capture_controls);
    toolbar.append(&hint);

    overlay.add_overlay(&toolbar);

    let key_controller = EventControllerKey::new();

    key_controller.set_propagation_phase(
        gtk::PropagationPhase::Capture,
    );

    let weak_window = window.downgrade();

    key_controller.connect_key_pressed(
        move |_, key, _, _| {
            if key == gdk::Key::Escape {
                if let Some(window) = weak_window.upgrade() {
                    window.close();
                }

                return glib::Propagation::Stop;
            }

            glib::Propagation::Proceed
        },
    );

    window.add_controller(key_controller);

    window.set_child(Some(&overlay));
    window.fullscreen();
    window.present();
}