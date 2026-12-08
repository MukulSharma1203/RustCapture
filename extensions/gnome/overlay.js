import {saveScreenshot} from "./storage.js";
import St from 'gi://St';
import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Shell from 'gi://Shell';
import Meta from 'gi://Meta';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';

const Interface = `
<node>
    <interface name="io.github.rustcapture.Overlay">
        <method name="Toggle"/>
        <method name="Close"/>
    </interface>
</node>`;

const HANDLES = [
    'nw', 'n', 'ne',
    'w', 'e',
    'sw', 's', 'se'
];

export default class RustCapture extends Extension {
    enable() {
        this._overlay = null;
        this._grab = null;
        this._timeout = 0;
        this._busy = false;
        this._enabled = true;

        this._dbus = Gio.DBusExportedObject.wrapJSObject(
            Interface,
            this
        );

        this._dbus.export(
            Gio.DBus.session,
            '/io/github/rustcapture/Overlay'
        );

        this._monitorSignal = Main.layoutManager.connect(
            'monitors-changed',
            () => this.Close()
        );
    }

    disable() {
        this._enabled = false;
        this.Close();

        if (this._monitorSignal) {
            Main.layoutManager.disconnect(
                this._monitorSignal
            );

            this._monitorSignal = 0;
        }

        this._dbus?.unexport();
        this._dbus = null;
    }

    Toggle() {
        if (this._busy)
            return;

        if (this._overlay) {
            this.Close();
            return;
        }

        try {
            this._show();
        } catch (error) {
            this.Close();
            console.error(`RustCapture: ${error.stack}`);
            throw error;
        }
    }

    Close() {
        if (this._timeout) {
            GLib.source_remove(this._timeout);
            this._timeout = 0;
        }

        const overlay = this._overlay;
        const grab = this._grab;

        this._overlay = null;
        this._grab = null;
        this._drag = null;

        try {
            if (grab)
                Main.popModal(grab);
        } finally {
            overlay?.destroy();

            global.display.set_cursor?.(
                Meta.Cursor.DEFAULT
            );
        }
    }

    _show() {
        this._mode = 'region';
        this._type = 'screenshot';
        this._selection = null;
        this._selectedWindow = null;
        this._drag = null;

        this._width = global.stage.width;
        this._height = global.stage.height;

        this._overlay = new St.Widget({
            reactive: true,
            can_focus: true,
            layout_manager: new Clutter.FixedLayout(),
            width: this._width,
            height: this._height
        });

        this._surface = new St.Widget({
            reactive: true,
            width: this._width,
            height: this._height
        });

        this._overlay.add_child(this._surface);

        this._shades = [];

        for (let i = 0; i < 4; i++) {
            const shade = new St.Widget({
                reactive: false,
                style_class: 'rc-shade'
            });

            this._overlay.add_child(shade);
            this._shades.push(shade);
        }

        this._border = new St.Widget({
            reactive: false,
            visible: false,
            style_class: 'rc-selection'
        });

        this._overlay.add_child(this._border);

        this._handles = {};

        for (const name of HANDLES) {
            const handle = new St.Widget({
                reactive: false,
                visible: false,
                style_class: 'rc-handle'
            });

            handle.set_size(10, 10);

            this._overlay.add_child(handle);
            this._handles[name] = handle;
        }

        this._dimensions = new St.Label({
            reactive: false,
            visible: false,
            style_class: 'rc-dimensions'
        });

        this._overlay.add_child(this._dimensions);

        this._buildToolbar();
        this._connectEvents();
        this._updateSelection();
        this._updateButtons();

        this._timeout = GLib.timeout_add_seconds(
            GLib.PRIORITY_DEFAULT,
            300,
            () => {
                this._timeout = 0;
                this.Close();
                return GLib.SOURCE_REMOVE;
            }
        );

        Main.uiGroup.add_child(this._overlay);

        this._grab = Main.pushModal(this._overlay);

        global.stage.set_key_focus(this._overlay);
    }

    _buildToolbar() {
        this._toolbar = new St.Widget({
            reactive: true,
            style_class: 'rc-toolbar',
            layout_manager: new Clutter.FixedLayout()
        });

        this._toolbar.set_size(500, 76);

        this._modeButtons = {};

        this._modeButtons.region = this._button(
            'edit-select-all-symbolic',
            'Region',
            14, 14, 48, 48,
            () => this._setMode('region')
        );

        this._modeButtons.window = this._button(
            'focus-windows-symbolic',
            'Window',
            70, 14, 48, 48,
            () => this._setMode('window')
        );

        this._modeButtons.monitor = this._button(
            'video-display-symbolic',
            'Monitor',
            126, 14, 48, 48,
            () => this._setMode('monitor')
        );

        this._modeButtons.fullscreen = this._button(
            'view-fullscreen-symbolic',
            'All monitors',
            182, 14, 48, 48,
            () => this._setMode('fullscreen')
        );

        this._separator(238);

        this._screenshotButton = this._button(
            'camera-photo-symbolic',
            'Screenshot',
            250, 14, 48, 48,
            () => {
                this._type = 'screenshot';
                this._updateButtons();
            }
        );

        this._videoButton = this._button(
            'camera-video-symbolic',
            'Recording',
            306, 14, 48, 48,
            () => {
                this._type = 'video';
                this._updateButtons();
            }
        );

        this._separator(362);

        this._captureButton = new St.Button({
            reactive: true,
            can_focus: true,
            track_hover: true,
            accessible_name: 'Capture',
            style_class: 'rc-capture'
        });

        this._captureButton.set_size(48, 48);
        this._captureButton.set_position(378, 14);

        this._safeClick(
            this._captureButton,
            () => this._capture()
        );

        this._toolbar.add_child(this._captureButton);

        this._button(
            'window-close-symbolic',
            'Close',
            438, 14, 48, 48,
            () => this.Close()
        );

        this._overlay.add_child(this._toolbar);

        this._hint = new St.Label({
            reactive: false,
            style_class: 'rc-hint'
        });

        this._overlay.add_child(this._hint);

        const [px, py] = global.get_pointer();

        const monitor = this._monitorAt(px, py);

        this._toolbarX = monitor.x +
            Math.round((monitor.width - 500) / 2);

        this._toolbarY = monitor.y +
            monitor.height - 140;

        this._toolbar.set_position(
            this._toolbarX,
            this._toolbarY
        );

        this._setHint('Drag to select an area');
    }

    _monitorAt(x, y) {
        return Main.layoutManager.monitors.find(m =>
            x >= m.x &&
            x < m.x + m.width &&
            y >= m.y &&
            y < m.y + m.height
        ) ?? Main.layoutManager.primaryMonitor;
    }

    _button(icon, name, x, y, width, height, callback) {
        const button = new St.Button({
            reactive: true,
            can_focus: true,
            track_hover: true,
            accessible_name: name,
            style_class: 'rc-button',
            child: new St.Icon({
                icon_name: icon,
                icon_size: 24
            })
        });

        button.set_position(x, y);
        button.set_size(width, height);

        this._safeClick(button, callback);

        this._toolbar.add_child(button);

        return button;
    }

    _separator(x) {
        const separator = new St.Widget({
            reactive: false,
            style_class: 'rc-separator'
        });

        separator.set_position(x, 20);
        separator.set_size(1, 36);

        this._toolbar.add_child(separator);
    }

    _safeClick(button, callback) {
        button.connect('clicked', () => {
            try {
                callback();
            } catch (error) {
                console.error(`RustCapture: ${error.stack}`);
                this.Close();
            }
        });
    }

    _setHint(text) {
        this._hint.set_text(text);

        const [, width] =
            this._hint.get_preferred_width(-1);

        this._hint.set_position(
            this._toolbarX + (500 - width) / 2,
            this._toolbarY + 90
        );
    }

    _setMode(mode) {
        this._mode = mode;
        this._selection = null;
        this._selectedWindow = null;
        this._drag = null;

        if (mode === 'region') {
            this._setHint('Drag to select an area');
        }

        if (mode === 'window') {
            this._setHint('Hover and click a window');
        }

        if (mode === 'monitor') {
            const [x, y] = global.get_pointer();
            const monitor = this._monitorAt(x, y);

            this._selection = {
                x: monitor.x,
                y: monitor.y,
                w: monitor.width,
                h: monitor.height
            };

            this._setHint('Click a monitor to select it');
        }

        if (mode === 'fullscreen') {
            this._selection = {
                x: 0,
                y: 0,
                w: this._width,
                h: this._height
            };

            this._setHint('All monitors selected');
        }

        this._updateButtons();
        this._updateSelection();
    }

    _updateButtons() {
        for (const [mode, button] of
            Object.entries(this._modeButtons)) {

            if (mode === this._mode)
                button.add_style_class_name('active');
            else
                button.remove_style_class_name('active');
        }

        const screenshot = this._type === 'screenshot';

        if (screenshot) {
            this._screenshotButton.add_style_class_name('active');
            this._videoButton.remove_style_class_name('active');
            this._captureButton.remove_style_class_name('record');
        } else {
            this._videoButton.add_style_class_name('active');
            this._screenshotButton.remove_style_class_name('active');
            this._captureButton.add_style_class_name('record');
        }
    }

    _connectEvents() {
        this._overlay.connect('captured-event', (_, event) => {
            return this._guardEvent(() => {
                const type = event.type();

                if (type === Clutter.EventType.KEY_PRESS) {
                    const key = event.get_key_symbol();

                    if (key === Clutter.KEY_Escape) {
                        this.Close();
                        return Clutter.EVENT_STOP;
                    }

                    if (key === Clutter.KEY_Return ||
                        key === Clutter.KEY_KP_Enter) {

                        this._capture();

                        return Clutter.EVENT_STOP;
                    }
                }

                if (this._drag &&
                    type === Clutter.EventType.MOTION) {

                    this._updateDrag(event);
                    return Clutter.EVENT_STOP;
                }

                if (this._drag &&
                    type === Clutter.EventType.BUTTON_RELEASE &&
                    event.get_button() === 1) {

                    this._updateDrag(event);
                    this._finishDrag();

                    return Clutter.EVENT_STOP;
                }

                return Clutter.EVENT_PROPAGATE;
            });
        });

        this._surface.connect('button-press-event', (_, event) => {
            return this._guardEvent(() => {
                if (event.get_button() !== 1)
                    return Clutter.EVENT_PROPAGATE;

                const [x, y] = event.get_coords();

                if (this._mode === 'region')
                    this._beginDrag(x, y);

                else if (this._mode === 'monitor')
                    this._selectMonitor(x, y);

                else if (this._mode === 'window')
                    this._selectWindow(x, y);

                return Clutter.EVENT_STOP;
            });
        });

        this._surface.connect('motion-event', (_, event) => {
            return this._guardEvent(() => {
                const [x, y] = event.get_coords();

                if (this._mode === 'region' && !this._drag)
                    this._updateCursor(x, y);

                if (this._mode === 'window' &&
                    !this._selectedWindow) {

                    this._previewWindow(x, y);
                }

                return Clutter.EVENT_PROPAGATE;
            });
        });

        this._toolbar.connect('enter-event', () => {
            global.display.set_cursor?.(Meta.Cursor.DEFAULT);

            return Clutter.EVENT_PROPAGATE;
        });
    }

    _guardEvent(callback) {
        try {
            return callback();
        } catch (error) {
            console.error(`RustCapture: ${error.stack}`);
            this.Close();
            return Clutter.EVENT_STOP;
        }
    }

    _handlePositions() {
        if (!this._selection)
            return {};

        const {x, y, w, h} = this._selection;

        return {
            nw: [x, y],
            n: [x + w / 2, y],
            ne: [x + w, y],
            w: [x, y + h / 2],
            e: [x + w, y + h / 2],
            sw: [x, y + h],
            s: [x + w / 2, y + h],
            se: [x + w, y + h]
        };
    }

    _hitTest(x, y) {
        if (!this._selection)
            return 'new';

        const positions = this._handlePositions();

        for (const [name, point] of
            Object.entries(positions)) {

            if (Math.abs(x - point[0]) <= 12 &&
                Math.abs(y - point[1]) <= 12) {

                return name;
            }
        }

        const r = this._selection;

        if (x >= r.x && x <= r.x + r.w &&
            y >= r.y && y <= r.y + r.h) {

            return 'move';
        }

        return 'new';
    }

    _updateCursor(x, y) {
        const target = this._hitTest(x, y);

        const cursors = {
            nw: Meta.Cursor.NORTH_WEST_RESIZE,
            n: Meta.Cursor.NORTH_RESIZE,
            ne: Meta.Cursor.NORTH_EAST_RESIZE,
            w: Meta.Cursor.WEST_RESIZE,
            e: Meta.Cursor.EAST_RESIZE,
            sw: Meta.Cursor.SOUTH_WEST_RESIZE,
            s: Meta.Cursor.SOUTH_RESIZE,
            se: Meta.Cursor.SOUTH_EAST_RESIZE,
            move: Meta.Cursor.MOVE,
            new: Meta.Cursor.CROSSHAIR
        };

        global.display.set_cursor?.(
            cursors[target] ?? Meta.Cursor.DEFAULT
        );
    }

    _beginDrag(x, y) {
        const action = this._hitTest(x, y);

        this._drag = {
            action,
            startX: x,
            startY: y,
            original: this._selection
                ? {...this._selection}
                : null
        };

        if (action === 'new') {
            this._selection = {
                x,
                y,
                w: 0,
                h: 0
            };
        }

        this._updateSelection();
    }

    _updateDrag(event) {
        if (!this._drag)
            return;

        const [px, py] = event.get_coords();

        const x = Math.max(
            0, Math.min(px, this._width)
        );

        const y = Math.max(
            0, Math.min(py, this._height)
        );

        const d = this._drag;

        if (d.action === 'new') {
            this._selection = {
                x: Math.min(d.startX, x),
                y: Math.min(d.startY, y),
                w: Math.abs(x - d.startX),
                h: Math.abs(y - d.startY)
            };
        } else if (d.action === 'move') {
            const r = d.original;

            const dx = x - d.startX;
            const dy = y - d.startY;

            this._selection = {
                x: Math.max(
                    0,
                    Math.min(
                        r.x + dx,
                        this._width - r.w
                    )
                ),
                y: Math.max(
                    0,
                    Math.min(
                        r.y + dy,
                        this._height - r.h
                    )
                ),
                w: r.w,
                h: r.h
            };
        } else {
            const r = d.original;

            let left = r.x;
            let top = r.y;
            let right = r.x + r.w;
            let bottom = r.y + r.h;

            const dx = x - d.startX;
            const dy = y - d.startY;

            if (d.action.includes('w'))
                left += dx;

            if (d.action.includes('e'))
                right += dx;

            if (d.action.includes('n'))
                top += dy;

            if (d.action.includes('s'))
                bottom += dy;

            left = Math.max(
                0, Math.min(left, right - 10)
            );

            top = Math.max(
                0, Math.min(top, bottom - 10)
            );

            right = Math.min(
                this._width,
                Math.max(right, left + 10)
            );

            bottom = Math.min(
                this._height,
                Math.max(bottom, top + 10)
            );

            this._selection = {
                x: left,
                y: top,
                w: right - left,
                h: bottom - top
            };
        }

        this._updateSelection();
    }

    _finishDrag() {
        this._drag = null;

        if (this._selection &&
            (this._selection.w < 5 ||
             this._selection.h < 5)) {

            this._selection = null;
        }

        this._updateSelection();

        if (this._selection) {
            this._setHint(
                'Drag handles to resize · Enter to capture'
            );
        }
    }

    _selectMonitor(x, y) {
        const monitor = this._monitorAt(x, y);

        this._selection = {
            x: monitor.x,
            y: monitor.y,
            w: monitor.width,
            h: monitor.height
        };

        this._updateSelection();
        this._setHint('Monitor selected · Enter to capture');
    }

    _windowAt(x, y) {
        const actors = global.get_window_actors();
        const windows = [];

        for (const actor of actors) {
            const window = actor.meta_window;

            if (!window || window.minimized)
                continue;

            if (!window.showing_on_its_workspace())
                continue;

            const type = window.get_window_type();

            if (type !== Meta.WindowType.NORMAL &&
                type !== Meta.WindowType.DIALOG &&
                type !== Meta.WindowType.MODAL_DIALOG)
                continue;

            windows.push(window);
        }

        const stacked = global.display.sort_windows_by_stacking(
            windows
        );

        for (const window of stacked.reverse()) {
            const rect = window.get_frame_rect();

            if (x >= rect.x &&
                x < rect.x + rect.width &&
                y >= rect.y &&
                y < rect.y + rect.height) {

                return window;
            }
        }

        return null;
    }

    _previewWindow(x, y) {
        const window = this._windowAt(x, y);

        if (!window) {
            this._selection = null;
            this._updateSelection();
            return;
        }

        const rect = window.get_frame_rect();

        this._selection = {
            x: rect.x,
            y: rect.y,
            w: rect.width,
            h: rect.height
        };

        this._updateSelection();
    }

    _selectWindow(x, y) {
        this._selectedWindow = this._windowAt(x, y);

        if (!this._selectedWindow) {
            this._selection = null;
            this._updateSelection();
            return;
        }

        const rect = this._selectedWindow.get_frame_rect();

        this._selection = {
            x: rect.x,
            y: rect.y,
            w: rect.width,
            h: rect.height
        };

        this._updateSelection();

        this._setHint('Window selected · Enter to capture');
    }

    _setRect(actor, x, y, width, height) {
        actor.set_position(x, y);

        actor.set_size(
            Math.max(0, width),
            Math.max(0, height)
        );
    }

    _updateSelection() {
        const W = this._width;
        const H = this._height;

        for (const handle of Object.values(this._handles))
            handle.hide();

        if (this._mode === 'fullscreen') {
            for (const shade of this._shades)
                shade.hide();

            this._border.hide();
            this._dimensions.hide();

            return;
        }

        for (const shade of this._shades)
            shade.show();

        if (!this._selection) {
            this._setRect(
                this._shades[0],
                0, 0, W, H
            );

            for (let i = 1; i < 4; i++)
                this._shades[i].hide();

            this._border.hide();
            this._dimensions.hide();

            return;
        }

        const {x, y, w, h} = this._selection;

        this._setRect(
            this._shades[0],
            0, 0, W, y
        );

        this._setRect(
            this._shades[1],
            0, y + h, W, H - y - h
        );

        this._setRect(
            this._shades[2],
            0, y, x, h
        );

        this._setRect(
            this._shades[3],
            x + w, y, W - x - w, h
        );

        this._setRect(this._border, x, y, w, h);
        this._border.show();

        if (this._mode === 'region') {
            const positions = this._handlePositions();

            for (const [name, point] of
                Object.entries(positions)) {

                const handle = this._handles[name];

                handle.set_position(
                    point[0] - 5,
                    point[1] - 5
                );

                handle.show();
            }
        }

        this._dimensions.set_text(
            `${Math.round(w)} × ${Math.round(h)}`
        );

        this._dimensions.show();

        const [, dw] =
            this._dimensions.get_preferred_width(-1);

        this._dimensions.set_position(
            x + (w - dw) / 2,
            Math.max(0, y - 32)
        );
    }

    _capture() {
        if (!this._selection) {
            this._setHint('Select an area first');
            return;
        }

        if (this._mode === 'window' &&
            !this._selectedWindow) {

            this._setHint('Click a window first');
            return;
        }

        if (this._type === 'video') {
            this._setHint('Recording backend pending');
            return;
        }

        const region = {
            x: Math.max(
                0, Math.floor(this._selection.x)
            ),
            y: Math.max(
                0, Math.floor(this._selection.y)
            ),
            w: Math.max(
                1, Math.round(this._selection.w)
            ),
            h: Math.max(
                1, Math.round(this._selection.h)
            )
        };

        region.w = Math.min(
            region.w,
            this._width - region.x
        );

        region.h = Math.min(
            region.h,
            this._height - region.y
        );

        const fullscreen = this._mode === 'fullscreen';

        if (region.w <= 0 || region.h <= 0) {
            this._setHint('Invalid capture area');
            return;
        }

        this._busy = true;
        this.Close();

        GLib.timeout_add(
            GLib.PRIORITY_DEFAULT,
            150,
            () => {
                if (!this._enabled) {
                    this._busy = false;
                    return GLib.SOURCE_REMOVE;
                }

                this._takeScreenshot(region, fullscreen);

                return GLib.SOURCE_REMOVE;
            }
        );
    }

    _takeScreenshot(region, fullscreen) {
        const screenshot = new Shell.Screenshot();

        const stream = Gio.MemoryOutputStream.new_resizable();

        const callback = (source, result) => {
            try {
                const output = fullscreen
                    ? source.screenshot_finish(result)
                    : source.screenshot_area_finish(result);

                const success = Array.isArray(output)
                    ? output[0]
                    : output;

                if (!success)
                    throw new Error('Screenshot failed');

                stream.close(null);

                const bytes = stream.steal_as_bytes();

                if (!this._enabled)
                    return;

                St.Clipboard.get_default().set_content(
                    St.ClipboardType.CLIPBOARD,
                    'image/png',
                    bytes
                );

                saveScreenshot(bytes, (error, path) => {
                    if (error) {
                        console.error(`RustCapture storage: ${error}`);
                        Main.notify(
                            "RustCapture",
                            "Copied to clipboard, but saving failed"
                        );
                        return;
                    }

                    Main.notify(
                        "RustCapture",
                        "Screenshot saved and copied to clipboard"
                    );
                });
            } catch (error) {
                console.error(
                    `RustCapture screenshot: ${error.stack}`
                );

                Main.notify(
                    'RustCapture',
                    'Screenshot failed'
                );
            } finally {
                this._busy = false;
            }
        };

        try {
            if (fullscreen) {
                screenshot.screenshot(
                    false,
                    stream,
                    callback
                );
            } else {
                screenshot.screenshot_area(
                    region.x,
                    region.y,
                    region.w,
                    region.h,
                    stream,
                    callback
                );
            }
        } catch (error) {
            this._busy = false;

            console.error(
                `RustCapture screenshot: ${error.stack}`
            );

            Main.notify(
                'RustCapture',
                'Screenshot failed'
            );
        }
    }
}