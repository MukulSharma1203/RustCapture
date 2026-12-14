import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import St from 'gi://St';
import Clutter from 'gi://Clutter';

import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import {
    initializeStorage,
    recordingPath
} from './storage.js';

import {
    recordingArguments,
    getQuality
} from './quality.js';

const FLATPAK_ID =
    'com.dec05eba.gpu_screen_recorder';

export class Recorder {
    constructor() {
        this.state = 'idle';

        this._process = null;
        this._remuxProcess = null;
        this._path = null;
        this._indicator = null;
        this._label = null;
        this._timer = 0;
        this._startTime = 0;

        this._disposed = false;
        this._logStream = null;

        this._actualFPS = 0;
        this._lastError = '';
        this._stopRequested = false;
    }

    get active() {
        return this.state !== 'idle';
    }

    _geometry(region) {
        const x = Math.round(region.x);
        const y = Math.round(region.y);

        const w = Math.max(
            2,
            Math.floor(region.w / 2) * 2
        );

        const h = Math.max(
            2,
            Math.floor(region.h / 2) * 2
        );

        return `${w}x${h}+${x}+${y}`;
    }

    start(region, fullscreen = false) {
        if (this.active || this._disposed)
            return;

        this.state = 'starting';

        this._actualFPS = 0;
        this._lastError = '';
        this._stopRequested = false;

        try {
            initializeStorage();

            this._path = recordingPath();

            const flatpak =
                GLib.find_program_in_path('flatpak');

            if (!flatpak)
                throw new Error('Flatpak is not installed');

            const captureRegion = fullscreen
                ? {
                    x: 0,
                    y: 0,
                    w: global.stage.width,
                    h: global.stage.height
                }
                : region;

            const args = [
                flatpak,
                'run',
                '--command=gpu-screen-recorder',
                FLATPAK_ID,
                '-w', 'region',
                '-region',
                this._geometry(captureRegion),
                ...recordingArguments(),
                '-o', this._path
            ];

            const launcher =
                new Gio.SubprocessLauncher({
                    flags:
                        Gio.SubprocessFlags.STDOUT_PIPE |
                        Gio.SubprocessFlags.STDERR_MERGE
                });

            launcher.unsetenv(
                '__NV_PRIME_RENDER_OFFLOAD'
            );

            launcher.unsetenv(
                '__GLX_VENDOR_LIBRARY_NAME'
            );

            launcher.unsetenv('DRI_PRIME');

            this._process = launcher.spawnv(args);

            this._logStream =
                new Gio.DataInputStream({
                    base_stream:
                        this._process.get_stdout_pipe()
                });

            this._readLogs();

            this._startTime =
                GLib.get_monotonic_time();

            this.state = 'recording';

            const process = this._process;

            process.wait_async(
                null,
                (source, result) => {
                    try {
                        source.wait_finish(result);
                        this._onExit(source);
                    } catch (error) {
                        this._fail(error);
                    }
                }
            );

            this._showIndicator();

            const quality = getQuality();

            console.log(
                `RustCapture KMS: ${args.join(' ')}`
            );

            Main.notify(
                'RustCapture',
                `GPU recording · ${quality.bitrate / 1000} Mbps`
            );

        } catch (error) {
            if (this._process) {
                this.stop();

                console.error(
                    `RustCapture start: ${error}`
                );
            } else {
                this._fail(error);
            }
        }
    }

    _readLogs() {
        const stream = this._logStream;

        if (!stream)
            return;

        stream.read_line_async(
            GLib.PRIORITY_DEFAULT,
            null,
            (source, result) => {
                try {
                    const [line] =
                        source.read_line_finish_utf8(
                            result
                        );

                    if (line === null)
                        return;

                    console.log(
                        `RustCapture GSR: ${line}`
                    );

                    const match = line.match(
                        /update fps:\s*(\d+(?:\.\d+)?)/i
                    );

                    if (match) {
                        this._actualFPS =
                            Number(match[1]);
                    }

                    if (/error:|failed/i.test(line)) {
                        this._lastError = line;
                    }

                    if (this._logStream === stream)
                        this._readLogs();

                } catch (error) {
                    console.error(
                        `RustCapture logs: ${error}`
                    );
                }
            }
        );
    }

    stop() {
        if (!this._process ||
            this.state === 'stopping' ||
            this.state === 'finalizing')
            return;

        this._stopRequested = true;
        this.state = 'stopping';

        if (this._label)
            this._label.set_text('Saving...');

        try {
            const pkill =
                GLib.find_program_in_path('pkill');

            if (!pkill)
                throw new Error('pkill is unavailable');

            const recordingProcess = this._process;

            const signalProcess =
                Gio.Subprocess.new(
                    [
                        pkill,
                        '-SIGINT',
                        '-f',
                        `^.*gpu-screen-recorder.*${this._escapeRegex(this._path)}$`
                    ],
                    Gio.SubprocessFlags.NONE
                );

            signalProcess.wait_async(
                null,
                (source, result) => {
                    try {
                        source.wait_finish(result);

                        if (!source.get_successful() &&
                            this._process === recordingProcess) {

                            recordingProcess.send_signal(2);
                        }
                    } catch (error) {
                        console.error(
                            `RustCapture stop: ${error}`
                        );
                    }
                }
            );

        } catch (error) {
            console.error(
                `RustCapture stop: ${error}`
            );

            try {
                this._process.send_signal(2);
            } catch (signalError) {
                console.error(
                    `RustCapture signal: ${signalError}`
                );
            }
        }
    }

    _escapeRegex(value) {
        return value.replace(
            /[.*+?^${}()|[\]\\]/g,
            '\\$&'
        );
    }

    _onExit(process) {
        if (process !== this._process)
            return;

        const path = this._path;

        const requested =
            this._stopRequested;

        const successful =
            process.get_successful();

        const exists =
            path &&
            GLib.file_test(
                path,
                GLib.FileTest.IS_REGULAR
            );

        const error = this._lastError;

        this._process = null;
        this._logStream = null;

        if (exists &&
            (successful || requested)) {

            this.state = 'finalizing';

            if (this._label)
                this._label.set_text('Finalizing...');

            this._verifyFile(path);

            return;
        }

        this._reset();

        if (!this._disposed) {
            Main.notify(
                'RustCapture',
                error || 'Recording failed'
            );
        }
    }

    _verifyFile(path) {
        try {
            const file =
                Gio.File.new_for_path(path);

            file.query_info_async(
                'standard::size',
                Gio.FileQueryInfoFlags.NONE,
                GLib.PRIORITY_DEFAULT,
                null,
                (source, result) => {
                    try {
                        const info =
                            source.query_info_finish(
                                result
                            );

                        if (info.get_size() <= 0)
                            throw new Error(
                                'Recording is empty'
                            );

                        this._remuxFile(path);

                    } catch (error) {
                        this._fail(error);
                    }
                }
            );

        } catch (error) {
            this._fail(error);
        }
    }

    _remuxFile(path) {
        const ffmpeg =
            GLib.find_program_in_path('ffmpeg');

        if (!ffmpeg) {
            console.error(
                'RustCapture: FFmpeg not installed'
            );

            this._finishRecording(path, false);
            return;
        }

        const tempPath =
            path.replace(/\.mp4$/i, '') +
            `.remux-${GLib.uuid_string_random()}.mp4`;

        try {
            const args = [
                ffmpeg,
                '-hide_banner',
                '-loglevel', 'error',
                '-nostdin',
                '-n',
                '-i', path,
                '-map', '0',
                '-c', 'copy',
                '-movflags', '+faststart',
                tempPath
            ];

            this._remuxProcess =
                Gio.Subprocess.new(
                    args,
                    Gio.SubprocessFlags.NONE
                );

            console.log(
                `RustCapture: Remuxing ${path}`
            );

            this._remuxProcess.wait_check_async(
                null,
                (source, result) => {
                    this._remuxProcess = null;

                    try {
                        source.wait_check_finish(result);

                        const tempFile =
                            Gio.File.new_for_path(
                                tempPath
                            );

                        const info =
                            tempFile.query_info(
                                'standard::size',
                                Gio.FileQueryInfoFlags.NONE,
                                null
                            );

                        if (info.get_size() <= 0)
                            throw new Error(
                                'Remuxed file is empty'
                            );

                        const status =
                            GLib.rename(
                                tempPath,
                                path
                            );

                        if (status !== 0)
                            throw new Error(
                                'Could not replace original recording'
                            );

                        console.log(
                            'RustCapture: MP4 remux successful'
                        );

                        this._finishRecording(
                            path,
                            true
                        );

                    } catch (error) {
                        console.error(
                            `RustCapture remux: ${error.message}`
                        );

                        this._removeTempFile(tempPath);

                        this._finishRecording(
                            path,
                            false
                        );
                    }
                }
            );

        } catch (error) {
            this._remuxProcess = null;

            console.error(
                `RustCapture remux: ${error.message}`
            );

            this._removeTempFile(tempPath);

            this._finishRecording(
                path,
                false
            );
        }
    }

    _removeTempFile(path) {
        try {
            if (GLib.file_test(
                path,
                GLib.FileTest.EXISTS
            )) {
                GLib.unlink(path);
            }
        } catch (error) {
            console.error(
                `RustCapture cleanup: ${error}`
            );
        }
    }

    _finishRecording(path, remuxed) {
        console.log(
            `RustCapture saved: ${path}`
        );

        this._reset();

        if (this._disposed)
            return;

        try {
            this._copyFile(path);

            Main.notify(
                'RustCapture',
                remuxed
                    ? 'Recording optimized and copied to clipboard'
                    : 'Recording saved, but compatibility optimization failed'
            );

        } catch (error) {
            console.error(
                `RustCapture clipboard: ${error}`
            );

            Main.notify(
                'RustCapture',
                'Recording saved, but clipboard copying failed'
            );
        }
    }

    _copyFile(path) {
        const file =
            Gio.File.new_for_path(path);

        const bytes = new GLib.Bytes(
            new TextEncoder().encode(
                `${file.get_uri()}\r\n`
            )
        );

        St.Clipboard.get_default().set_content(
            St.ClipboardType.CLIPBOARD,
            'text/uri-list',
            bytes
        );
    }

    _showIndicator() {
        this._indicator = new St.Button({
            reactive: true,
            can_focus: true,
            track_hover: true,
            style_class: 'panel-button',
            accessible_name:
                'Stop RustCapture recording'
        });

        this._label = new St.Label({
            text: '● 00:00',
            y_align: Clutter.ActorAlign.CENTER,

            style: `
                background-color: #c42b35;
                color: white;
                border-radius: 20px;
                padding: 4px 12px;
                font-weight: bold;
                font-size: 12px;
            `
        });

        this._indicator.set_child(
            this._label
        );

        this._indicator.connect(
            'clicked',
            () => this.stop()
        );

        Main.panel._rightBox
            .insert_child_at_index(
                this._indicator,
                0
            );

        this._timer = GLib.timeout_add(
            GLib.PRIORITY_DEFAULT,
            250,
            () => {
                if (this.state !== 'recording') {
                    this._timer = 0;

                    return GLib.SOURCE_REMOVE;
                }

                this._updateTimer();

                return GLib.SOURCE_CONTINUE;
            }
        );
    }

    _updateTimer() {
        if (!this._label)
            return;

        const elapsed = Math.floor(
            (
                GLib.get_monotonic_time() -
                this._startTime
            ) / 1000000
        );

        const hours =
            Math.floor(elapsed / 3600);

        const minutes =
            Math.floor((elapsed % 3600) / 60);

        const seconds =
            elapsed % 60;

        const mm =
            String(minutes).padStart(2, '0');

        const ss =
            String(seconds).padStart(2, '0');

        let time = `${mm}:${ss}`;

        if (hours > 0) {
            time =
                `${String(hours).padStart(2, '0')}:${time}`;
        }

        const fps = this._actualFPS > 0
            ? `  |  ${Math.round(this._actualFPS)} FPS`
            : '';

        this._label.set_text(
            `● ${time}${fps}`
        );
    }

    _removeIndicator() {
        if (this._timer) {
            GLib.source_remove(
                this._timer
            );

            this._timer = 0;
        }

        this._indicator?.destroy();

        this._indicator = null;
        this._label = null;
    }

    _reset() {
        this._removeIndicator();

        this._process = null;
        this._remuxProcess = null;
        this._path = null;
        this._logStream = null;

        this._actualFPS = 0;
        this._stopRequested = false;

        this.state = 'idle';
    }

    _fail(error) {
        console.error(
            `RustCapture KMS: ${error.stack ?? error}`
        );

        this._reset();

        if (!this._disposed) {
            Main.notify(
                'RustCapture',
                `Recording failed: ${error.message ?? error}`
            );
        }
    }

    dispose() {
        this._disposed = true;

        this._removeIndicator();

        if (this._process) {
            this.stop();
        } else if (this.state !== 'finalizing') {
            this._reset();
        }
    }
}