use super::*;

use image::{imageops, Rgba, RgbaImage};
use std::cell::Cell;

struct FrozenOutput {
    output: Output,
    image: RgbaImage,
}

fn freeze_outputs(
    outputs: &[Output],
) -> Result<Vec<FrozenOutput>, String> {
    std::thread::scope(|scope| {
        let jobs: Vec<_> = outputs.iter().cloned()
            .map(|output| {
                scope.spawn(move || {
                    let result = Command::new("grim")
                        .args([
                            "-o",
                            &output.name,
                            "-s",
                            &output.scale.to_string(),
                            "-l",
                            "0",
                            "-",
                        ])
                        .output()
                        .map_err(|e| e.to_string())?;

                    if !result.status.success() {
                        return Err(format!(
                            "Unable to freeze {}: {}",
                            output.name,
                            String::from_utf8_lossy(&result.stderr)
                        ));
                    }

                    let image = image::load_from_memory(
                        &result.stdout
                    )
                    .map_err(|e| e.to_string())?
                    .to_rgba8();

                    Ok(FrozenOutput { output, image })
                })
            })
            .collect();

        jobs.into_iter()
            .map(|job| {
                job.join()
                    .map_err(|_| "Screenshot worker failed".to_string())?
            })
            .collect()
    })
}

fn intersection(a: Rect, b: Rect) -> Option<Rect> {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let right = a.right().min(b.right());
    let bottom = a.bottom().min(b.bottom());

    if right <= x || bottom <= y {
        return None;
    }

    Some(Rect {
        x,
        y,
        w: right - x,
        h: bottom - y,
    })
}

fn crop_frame(
    frame: &FrozenOutput,
    region: Rect,
) -> Option<RgbaImage> {
    let r = intersection(region, frame.output.rect)?;

    let monitor = frame.output.rect;

    let sx = frame.image.width() as f64 / monitor.w;
    let sy = frame.image.height() as f64 / monitor.h;

    let x = ((r.x - monitor.x) * sx)
        .floor()
        .max(0.0) as u32;

    let y = ((r.y - monitor.y) * sy)
        .floor()
        .max(0.0) as u32;

    let right = (((r.right() - monitor.x) * sx).ceil() as u32)
        .min(frame.image.width());

    let bottom = (((r.bottom() - monitor.y) * sy).ceil() as u32)
        .min(frame.image.height());

    if right <= x || bottom <= y {
        return None;
    }

    Some(
        imageops::crop_imm(
            &frame.image,
            x,
            y,
            right - x,
            bottom - y,
        ).to_image()
    )
}

fn compose_screenshot(
    frames: &[FrozenOutput],
    mode: Mode,
    region: Rect,
) -> Result<RgbaImage, String> {
    if mode == Mode::All {
        let width: u32 = frames.iter()
            .map(|frame| frame.image.width())
            .sum();

        let height = frames.iter()
            .map(|frame| frame.image.height())
            .max()
            .unwrap_or(0);

        if width == 0 || height == 0 {
            return Err("No available screenshot frames".into());
        }

        let mut image = RgbaImage::from_pixel(
            width,
            height,
            Rgba([0, 0, 0, 255]),
        );

        let mut offset = 0i64;

        for frame in frames {
            imageops::replace(
                &mut image,
                &frame.image,
                offset,
                0,
            );

            offset += frame.image.width() as i64;
        }

        return Ok(image);
    }

    let selected: Vec<_> = frames.iter()
        .filter(|frame| frame.output.rect.intersects(region))
        .collect();

    if selected.is_empty() {
        return Err("Empty capture region".into());
    }

    if selected.len() == 1 {
        return crop_frame(selected[0], region)
            .ok_or("Invalid screenshot region".into());
    }

    let scale = selected.iter()
        .map(|frame| frame.output.scale)
        .fold(1.0f64, f64::max);

    let width = (region.w * scale).ceil() as u32;
    let height = (region.h * scale).ceil() as u32;

    if width == 0 || height == 0 {
        return Err("Empty screenshot".into());
    }

    let mut result = RgbaImage::from_pixel(
        width,
        height,
        Rgba([0, 0, 0, 255]),
    );

    for frame in selected {
        let Some(r) = intersection(
            region,
            frame.output.rect
        ) else {
            continue;
        };

        let Some(crop) = crop_frame(frame, r) else {
            continue;
        };

        let target_width = (r.w * scale)
            .round()
            .max(1.0) as u32;

        let target_height = (r.h * scale)
            .round()
            .max(1.0) as u32;

        let resized =
            if crop.width() == target_width &&
               crop.height() == target_height {
                crop
            } else {
                imageops::resize(
                    &crop,
                    target_width,
                    target_height,
                    imageops::FilterType::Triangle,
                )
            };

        let x = ((r.x - region.x) * scale)
            .round() as i64;

        let y = ((r.y - region.y) * scale)
            .round() as i64;

        imageops::replace(
            &mut result,
            &resized,
            x,
            y,
        );
    }

    Ok(result)
}

fn save_frozen_screenshot(
    frames: Arc<Vec<FrozenOutput>>,
    mode: Mode,
    region: Rect,
) {
    std::thread::spawn(move || {
        let result = (|| -> Result<(), String> {
            let image = compose_screenshot(
                &frames,
                mode,
                region,
            )?;

            let directory =
                home().join("Pictures/Screenshots");

            fs::create_dir_all(&directory)
                .map_err(|e| e.to_string())?;

            let path = directory.join(format!(
                "Screenshot_{}.png",
                timestamp()
            ));

            image.save(&path)
                .map_err(|e| e.to_string())?;

            copy_file(&path, true);

            Ok(())
        })();

        match result {
            Ok(()) => notify(
                "Screenshot saved and copied"
            ),

            Err(error) => notify(&format!(
                "Screenshot failed: {error}"
            )),
        }
    });
}

fn clamp_rect(mut r: Rect, bounds: Rect) -> Rect {
    r.w = r.w.min(bounds.w).max(2.0);
    r.h = r.h.min(bounds.h).max(2.0);

    r.x = r.x.clamp(
        bounds.x,
        bounds.right() - r.w,
    );

    r.y = r.y.clamp(
        bounds.y,
        bounds.bottom() - r.h,
    );

    r
}

fn hit_test(r: Rect, x: f64, y: f64) -> (
    bool, bool, bool, bool, bool
) {
    let inside_x =
        x >= r.x - 10.0 &&
        x <= r.right() + 10.0;

    let inside_y =
        y >= r.y - 10.0 &&
        y <= r.bottom() + 10.0;

    let left =
        inside_y && (x - r.x).abs() <= 10.0;

    let right =
        inside_y && (x - r.right()).abs() <= 10.0;

    let top =
        inside_x && (y - r.y).abs() <= 10.0;

    let bottom =
        inside_x && (y - r.bottom()).abs() <= 10.0;

    let moving =
        inside_x && inside_y &&
        !left && !right && !top && !bottom;

    (left, right, top, bottom, moving)
}

fn create_icon(name: &str) -> gtk::Image {
    let icon = gtk::Image::from_icon_name(name);
    icon.set_pixel_size(24);
    icon
}

fn icon_button(
    name: &str,
    tooltip: &str,
) -> gtk::Button {
    let button = gtk::Button::new();

    button.set_child(Some(&create_icon(name)));
    button.set_size_request(48, 48);
    button.set_tooltip_text(Some(tooltip));
    button.add_css_class("rc-button");

    button
}

fn icon_toggle(
    name: &str,
    tooltip: &str,
) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::new();

    button.set_child(Some(&create_icon(name)));
    button.set_size_request(48, 48);
    button.set_tooltip_text(Some(tooltip));
    button.add_css_class("rc-button");

    button
}

fn separator() -> gtk::Separator {
    let separator =
        gtk::Separator::new(gtk::Orientation::Vertical);

    separator.add_css_class("rc-separator");

    separator
}

fn focused_output(outputs: &[Output]) -> String {
    Command::new("niri")
        .args(["msg", "--json", "focused-output"])
        .output()
        .ok()
        .filter(|result| result.status.success())
        .and_then(|result| {
            serde_json::from_slice::<Value>(
                &result.stdout
            ).ok()
        })
        .and_then(|value| {
            value["name"].as_str()
                .map(ToOwned::to_owned)
        })
        .filter(|name| {
            outputs.iter().any(|o| &o.name == name)
        })
        .unwrap_or_else(|| outputs[0].name.clone())
}

pub(super) fn show_overlay(
    app: &gtk::Application,
    recorder: &Recorder,
) -> Result<(), String> {
    let outputs = Rc::new(outputs()?);

    // Capture every monitor before displaying any overlay.
    let frozen = Arc::new(
        freeze_outputs(&outputs)?
    );

    let bounds = desktop_bounds(&outputs);

    let preferred_monitor =
        focused_output(&outputs);

    let state = Rc::new(RefCell::new(Selection {
        mode: Mode::Region,
        region: None,
        drag: None,
    }));

    let canvases = Rc::new(RefCell::new(Vec::new()));

    let (saved_quality, saved_audio) = load_config();

    let quality = Rc::new(Cell::new(saved_quality));
    let audio = Rc::new(Cell::new(saved_audio));
    let video = Rc::new(Cell::new(false));

    let hint = gtk::Label::new(Some(
        "Drag to select an area"
    ));

    hint.add_css_class("rc-hint");

    let action: Rc<dyn Fn()> = {
        let app = app.clone();
        let state = state.clone();
        let outputs = outputs.clone();
        let recorder = recorder.clone();
        let frozen = frozen.clone();
        let quality = quality.clone();
        let audio = audio.clone();
        let video = video.clone();
        let hint = hint.clone();

        Rc::new(move || {
            let s = state.borrow();

            let Some(region) = s.region else {
                hint.set_label("Select an area first");
                return;
            };

            let mode = s.mode;

            drop(s);

            if video.get() {
                let target = match capture_target(
                    region,
                    mode,
                    &outputs,
                ) {
                    Ok(target) => target,

                    Err(error) => {
                        hint.set_label(&error);
                        return;
                    }
                };

                let q = quality.get();
                let sound = audio.get();

                save_config(q, sound);

                close_windows(&app);

                let app = app.clone();
                let recorder = recorder.clone();

                glib::timeout_add_local_once(
                    Duration::from_millis(250),
                    move || {
                        start_recording(
                            &app,
                            &recorder,
                            target,
                            q,
                            sound,
                        );
                    },
                );
            } else {
                close_windows(&app);

                save_frozen_screenshot(
                    frozen.clone(),
                    mode,
                    region,
                );
            }
        })
    };

    let display = gdk::Display::default()
        .ok_or("No Wayland display")?;

    let monitors = display.monitors();

    let mut windows = Vec::new();

    for i in 0..monitors.n_items() {
        let Some(monitor) = monitors.item(i)
            .and_then(|item| {
                item.downcast::<gdk::Monitor>().ok()
            })
        else {
            continue;
        };

        let Some(connector) = monitor.connector() else {
            continue;
        };

        let Some(frame) = frozen.iter()
            .find(|frame| {
                frame.output.name == connector.as_str()
            })
        else {
            continue;
        };

        let monitor_rect = frame.output.rect;

        let window = gtk::ApplicationWindow::builder()
            .application(app)
            .decorated(false)
            .build();

        window.init_layer_shell();
        window.set_layer(Layer::Overlay);
        window.set_monitor(&monitor);
        window.set_exclusive_zone(-1);

        let has_toolbar =
            frame.output.name == preferred_monitor;

        window.set_keyboard_mode(
            if has_toolbar {
                KeyboardMode::Exclusive
            } else {
                KeyboardMode::None
            }
        );

        for edge in [
            Edge::Top,
            Edge::Bottom,
            Edge::Left,
            Edge::Right,
        ] {
            window.set_anchor(edge, true);
        }

        window.add_css_class("rc-window");

        let overlay = gtk::Overlay::new();

        // Display the frozen image as an immutable texture.
        let bytes = glib::Bytes::from_owned(
            frame.image.as_raw().clone()
        );

        let texture = gdk::MemoryTexture::new(
            frame.image.width() as i32,
            frame.image.height() as i32,
            gdk::MemoryFormat::R8g8b8a8,
            &bytes,
            frame.image.width() as usize * 4,
        );

        let picture =
            gtk::Picture::for_paintable(&texture);

        picture.set_can_shrink(true);

        #[allow(deprecated)]
        picture.set_keep_aspect_ratio(false);

        picture.set_hexpand(true);
        picture.set_vexpand(true);
        picture.set_can_target(false);

        overlay.set_child(Some(&picture));

        let canvas = gtk::DrawingArea::new();

        canvas.set_hexpand(true);
        canvas.set_vexpand(true);
        canvas.set_halign(gtk::Align::Fill);
        canvas.set_valign(gtk::Align::Fill);

        canvas.set_cursor_from_name(Some("crosshair"));

        canvases.borrow_mut().push(
            canvas.downgrade()
        );

        let draw_state = state.clone();

        canvas.set_draw_func(
            move |_, cr, width, height| {
                let s = draw_state.borrow();

                if s.mode == Mode::All {
                    return;
                }

                cr.set_source_rgba(
                    0.0, 0.0, 0.0, 0.40
                );

                cr.rectangle(
                    0.0, 0.0,
                    width as f64,
                    height as f64,
                );

                if let Some(r) = s.region {
                    cr.rectangle(
                        r.x - monitor_rect.x,
                        r.y - monitor_rect.y,
                        r.w,
                        r.h,
                    );

                    cr.set_fill_rule(
                        gtk::cairo::FillRule::EvenOdd
                    );
                }

                let _ = cr.fill();

                cr.set_fill_rule(
                    gtk::cairo::FillRule::Winding
                );

                let Some(r) = s.region else {
                    return;
                };

                let x = r.x - monitor_rect.x;
                let y = r.y - monitor_rect.y;

                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.set_line_width(2.0);

                cr.rectangle(x, y, r.w, r.h);

                let _ = cr.stroke();

                if s.mode == Mode::Region {
                    for (hx, hy) in [
                        (x, y),
                        (x + r.w / 2.0, y),
                        (x + r.w, y),
                        (x, y + r.h / 2.0),
                        (x + r.w, y + r.h / 2.0),
                        (x, y + r.h),
                        (x + r.w / 2.0, y + r.h),
                        (x + r.w, y + r.h),
                    ] {
                        cr.arc(
                            hx,
                            hy,
                            5.0,
                            0.0,
                            std::f64::consts::TAU,
                        );

                        let _ = cr.fill();
                    }
                }

                if monitor_rect.intersects(r) &&
                    x + r.w / 2.0 >= 0.0 &&
                    x + r.w / 2.0 <= width as f64
                {
                    let dimensions = format!(
                        "{} × {}",
                        r.w.round() as i32,
                        r.h.round() as i32,
                    );

                    cr.set_font_size(13.0);

                    let text_width =
                        cr.text_extents(&dimensions)
                            .map(|e| e.width())
                            .unwrap_or(80.0);

                    let tx = x + r.w / 2.0 -
                        text_width / 2.0;

                    let ty = (y - 14.0).max(24.0);

                    cr.set_source_rgba(
                        0.09, 0.09, 0.10, 0.95
                    );

                    cr.rectangle(
                        tx - 10.0,
                        ty - 17.0,
                        text_width + 20.0,
                        25.0,
                    );

                    let _ = cr.fill();

                    cr.set_source_rgb(1.0, 1.0, 1.0);
                    cr.move_to(tx, ty);

                    let _ = cr.show_text(&dimensions);
                }
            }
        );

        let click = gtk::GestureClick::new();
        click.set_button(1);

        let s = state.clone();
        let draw = canvases.clone();

        click.connect_pressed(move |_, _, _, _| {
            let mut state = s.borrow_mut();

            if state.mode == Mode::Monitor {
                state.region = Some(monitor_rect);
                redraw(&draw);
            }
        });

        canvas.add_controller(click);

        let drag = gtk::GestureDrag::new();
        drag.set_button(1);

        let s = state.clone();

        drag.connect_drag_begin(move |_, lx, ly| {
            let mut s = s.borrow_mut();

            if s.mode != Mode::Region {
                return;
            }

            let x = lx + monitor_rect.x;
            let y = ly + monitor_rect.y;

            let original = s.region.unwrap_or(Rect {
                x, y, w: 0.0, h: 0.0,
            });

            let (left, right, top, bottom, moving) =
                if let Some(region) = s.region {
                    hit_test(region, x, y)
                } else {
                    (false, false, false, false, false)
                };

            s.drag = Some(Drag {
                original,
                x,
                y,
                left,
                right,
                top,
                bottom,
                moving,
                drawing: !left && !right &&
                    !top && !bottom && !moving,
            });
        });

        let s = state.clone();
        let draw = canvases.clone();

        drag.connect_drag_update(move |_, dx, dy| {
            let mut s = s.borrow_mut();

            let Some(d) = s.drag else {
                return;
            };

            let mut r = d.original;

            if d.drawing {
                r = Rect::from_points(
                    d.x,
                    d.y,
                    (d.x + dx).clamp(
                        bounds.x,
                        bounds.right()
                    ),
                    (d.y + dy).clamp(
                        bounds.y,
                        bounds.bottom()
                    ),
                );
            } else if d.moving {
                r.x += dx;
                r.y += dy;
            } else {
                if d.left {
                    r.x += dx;
                    r.w -= dx;
                }

                if d.right {
                    r.w += dx;
                }

                if d.top {
                    r.y += dy;
                    r.h -= dy;
                }

                if d.bottom {
                    r.h += dy;
                }
            }

            if r.w >= 5.0 && r.h >= 5.0 {
                s.region = Some(
                    clamp_rect(r, bounds)
                );
            }

            redraw(&draw);
        });

        let s = state.clone();
        let selection_hint = hint.clone();

        drag.connect_drag_end(move |_, _, _| {
            let mut s = s.borrow_mut();

            s.drag = None;

            if s.region.is_some() &&
                s.mode == Mode::Region
            {
                selection_hint.set_label(
                    "Drag handles to resize · Enter to capture"
                );
            }
        });

        canvas.add_controller(drag);

        let motion =
            gtk::EventControllerMotion::new();

        let s = state.clone();

        motion.connect_motion(move |controller, x, y| {
            let state = s.borrow();

            let cursor = if state.mode != Mode::Region {
                "default"
            } else if let Some(region) = state.region {
                let (l, r, t, b, moving) = hit_test(
                    region,
                    x + monitor_rect.x,
                    y + monitor_rect.y,
                );

                match (l, r, t, b, moving) {
                    (true, _, true, _, _) => "nw-resize",
                    (_, true, true, _, _) => "ne-resize",
                    (true, _, _, true, _) => "sw-resize",
                    (_, true, _, true, _) => "se-resize",
                    (true, _, _, _, _) => "w-resize",
                    (_, true, _, _, _) => "e-resize",
                    (_, _, true, _, _) => "n-resize",
                    (_, _, _, true, _) => "s-resize",
                    (_, _, _, _, true) => "move",
                    _ => "crosshair",
                }
            } else {
                "crosshair"
            };

            if let Some(widget) = controller.widget() {
                widget.set_cursor_from_name(Some(cursor));
            }
        });

        canvas.add_controller(motion);

        overlay.add_overlay(&canvas);

        if has_toolbar {
            let controls = gtk::Box::new(
                gtk::Orientation::Vertical,
                12,
            );

            controls.set_halign(gtk::Align::Center);
            controls.set_valign(gtk::Align::End);
            controls.set_margin_bottom(24);

            let settings = gtk::Box::new(
                gtk::Orientation::Horizontal,
                8,
            );

            settings.set_halign(gtk::Align::Center);

            let quality_button = gtk::Button::new();

            quality_button.add_css_class(
                "rc-quality-button"
            );

            quality_button.set_size_request(260, 38);

            let names = [
                "Standard",
                "High",
                "Very High",
                "Ultra",
                "Maximum",
            ];

            let q = quality.get();

            quality_button.set_label(&format!(
                "{} · {} Mbps · 60 FPS",
                names[q],
                BITRATES[q] / 1000,
            ));

            let q = quality.clone();
            let sound = audio.clone();

            quality_button.connect_clicked(move |button| {
                let index = (q.get() + 1) % BITRATES.len();

                q.set(index);

                save_config(index, sound.get());

                button.set_label(&format!(
                    "{} · {} Mbps · 60 FPS",
                    names[index],
                    BITRATES[index] / 1000,
                ));
            });

            let audio_button = gtk::Button::new();

            audio_button.add_css_class("rc-audio-button");
            audio_button.set_size_request(130, 38);

            if audio.get() {
                audio_button.set_label("Audio ON");

                audio_button.add_css_class(
                    "audio-enabled"
                );
            } else {
                audio_button.set_label("Audio OFF");
            }

            let sound = audio.clone();
            let q = quality.clone();

            audio_button.connect_clicked(move |button| {
                let enabled = !sound.get();

                sound.set(enabled);

                save_config(q.get(), enabled);

                if enabled {
                    button.set_label("Audio ON");

                    button.add_css_class(
                        "audio-enabled"
                    );
                } else {
                    button.set_label("Audio OFF");

                    button.remove_css_class(
                        "audio-enabled"
                    );
                }
            });

            settings.append(&quality_button);
            settings.append(&audio_button);
            settings.set_visible(false);

            let toolbar = gtk::Box::new(
                gtk::Orientation::Horizontal,
                8,
            );

            toolbar.add_css_class("rc-toolbar");

            let region_button = icon_toggle(
                "edit-select-all-symbolic",
                "Region",
            );


            let monitor_button = icon_toggle(
                "video-display-symbolic",
                "Monitor",
            );

            let all_button = icon_toggle(
                "view-fullscreen-symbolic",
                "All monitors",
            );

            monitor_button.set_group(
                Some(&region_button)
            );

            all_button.set_group(
                Some(&region_button)
            );

            region_button.set_active(true);

            for (button, mode) in [
                (&region_button, Mode::Region),
                (&monitor_button, Mode::Monitor),
                (&all_button, Mode::All),
            ] {
                let s = state.clone();
                let draw = canvases.clone();
                let h = hint.clone();

                button.connect_toggled(move |button| {
                    if !button.is_active() {
                        return;
                    }

                    let mut s = s.borrow_mut();

                    s.mode = mode;
                    s.drag = None;

                    s.region = match mode {
                        Mode::Region => {
                            h.set_label(
                                "Drag to select an area"
                            );

                            None
                        }

                        Mode::Monitor => {
                            h.set_label(
                                "Click a monitor to select it"
                            );

                            Some(monitor_rect)
                        }

                        Mode::All => {
                            h.set_label(
                                "All monitors selected"
                            );

                            Some(bounds)
                        }
                    };

                    redraw(&draw);
                });
            }

            toolbar.append(&region_button);
            toolbar.append(&monitor_button);
            toolbar.append(&all_button);

            toolbar.append(&separator());

            let screenshot_button = icon_toggle(
                "camera-photo-symbolic",
                "Screenshot",
            );

            let video_button = icon_toggle(
                "camera-video-symbolic",
                "Screen recording",
            );

            video_button.set_group(
                Some(&screenshot_button)
            );

            screenshot_button.set_active(true);

            let capture = gtk::Button::new();

            capture.add_css_class("rc-capture");
            capture.set_size_request(48, 48);
            capture.set_tooltip_text(Some("Capture"));

            let recording_mode = video.clone();
            let settings_row = settings.clone();
            let capture_button = capture.clone();

            screenshot_button.connect_toggled(
                move |button| {
                    if button.is_active() {
                        recording_mode.set(false);
                        settings_row.hide();

                        capture_button.remove_css_class(
                            "record"
                        );
                    }
                }
            );

            let recording_mode = video.clone();
            let settings_row = settings.clone();
            let capture_button = capture.clone();

            video_button.connect_toggled(move |button| {
                if button.is_active() {
                    recording_mode.set(true);
                    settings_row.show();

                    capture_button.add_css_class(
                        "record"
                    );
                }
            });

            let capture_action = action.clone();

            capture.connect_clicked(move |_| {
                capture_action();
            });

            toolbar.append(&screenshot_button);
            toolbar.append(&video_button);
            toolbar.append(&separator());
            toolbar.append(&capture);

            let close = icon_button(
                "window-close-symbolic",
                "Close",
            );

            let a = app.clone();

            close.connect_clicked(move |_| {
                close_windows(&a);
            });

            toolbar.append(&close);

            controls.append(&settings);
            controls.append(&toolbar);
            controls.append(&hint);

            overlay.add_overlay(&controls);
        }

        let keys = gtk::EventControllerKey::new();

        keys.set_propagation_phase(
            gtk::PropagationPhase::Capture
        );

        let a = app.clone();
        let capture_action = action.clone();

        keys.connect_key_pressed(
            move |_, key, _, _| {
                if key == gdk::Key::Escape {
                    close_windows(&a);

                    return glib::Propagation::Stop;
                }

                if key == gdk::Key::Return ||
                    key == gdk::Key::KP_Enter
                {
                    capture_action();

                    return glib::Propagation::Stop;
                }

                glib::Propagation::Proceed
            }
        );

        window.add_controller(keys);

        window.set_child(Some(&overlay));

        windows.push(window);
    }

    if windows.is_empty() {
        return Err(
            "Could not match Niri monitors to GTK outputs"
                .into()
        );
    }

    // Only display windows after all snapshots are ready.
    for window in windows {
        window.present();
    }

    Ok(())
}