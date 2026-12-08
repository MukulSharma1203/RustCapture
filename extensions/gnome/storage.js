import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

const HOME = GLib.get_home_dir();

export const SCREENSHOT_DIR =
    `${HOME}/Pictures/Screenshots`;

export const RECORDING_DIR =
    `${HOME}/Videos/Screencasts`;

export function initializeStorage() {
    for (const path of [SCREENSHOT_DIR, RECORDING_DIR]) {
        if (GLib.mkdir_with_parents(path, 0o755) !== 0)
            throw new Error(`Cannot create directory: ${path}`);
    }
}

function timestamp() {
    return GLib.DateTime.new_now_local()
        .format('%Y-%m-%d_%H-%M-%S-%f');
}

export function screenshotPath() {
    return `${SCREENSHOT_DIR}/Screenshot_${timestamp()}.png`;
}

export function recordingPath() {
    return `${RECORDING_DIR}/Screencast_${timestamp()}.mp4`;
}

export function saveScreenshot(bytes, callback) {
    initializeStorage();

    const path = screenshotPath();
    const file = Gio.File.new_for_path(path);

    file.replace_contents_bytes_async(
        bytes,
        null,
        false,
        Gio.FileCreateFlags.NONE,
        null,
        (source, result) => {
            try {
                const [success] =
                    source.replace_contents_finish(result);

                if (!success)
                    throw new Error('Failed to save screenshot');

                callback(null, path);
            } catch (error) {
                callback(error, null);
            }
        }
    );
}