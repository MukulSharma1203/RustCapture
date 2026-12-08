import GLib from 'gi://GLib';

export const FPS = 60;
export const SHOW_CURSOR = true;
export const AUDIO_BITRATE = 320;

export const PRESETS = [
    {name: 'Standard', bitrate: 10000},
    {name: 'High', bitrate: 20000},
    {name: 'Very High', bitrate: 30000},
    {name: 'Ultra', bitrate: 50000},
    {name: 'Maximum', bitrate: 80000}
];

const CONFIG_DIR =
    `${GLib.get_user_config_dir()}/rustcapture`;

const CONFIG_FILE =
    `${CONFIG_DIR}/quality.json`;

let selected = 2;
let systemAudio = true;

export function loadQuality() {
    try {
        const [success, contents] =
            GLib.file_get_contents(CONFIG_FILE);

        if (success) {
            const config = JSON.parse(
                new TextDecoder().decode(contents)
            );

            if (Number.isInteger(config.quality) &&
                config.quality >= 0 &&
                config.quality < PRESETS.length) {

                selected = config.quality;
            }

            if (typeof config.systemAudio === 'boolean') {
                systemAudio = config.systemAudio;
            }
        }
    } catch (_) {
        selected = 2;
        systemAudio = true;
    }

    return getQuality();
}

function saveConfig() {
    try {
        GLib.mkdir_with_parents(CONFIG_DIR, 0o755);

        GLib.file_set_contents(
            CONFIG_FILE,
            JSON.stringify({
                quality: selected,
                systemAudio
            })
        );
    } catch (error) {
        console.error(
            `RustCapture config: ${error}`
        );
    }
}

export function getQuality() {
    return PRESETS[selected];
}

export function nextQuality() {
    selected = (selected + 1) % PRESETS.length;

    saveConfig();

    return getQuality();
}

export function getAudioEnabled() {
    return systemAudio;
}

export function toggleAudio() {
    systemAudio = !systemAudio;

    saveConfig();

    return systemAudio;
}

export function recordingArguments() {
    const quality = getQuality();

    const args = [
        '-f', String(FPS),
        '-fm', 'vfr',
        '-k', 'h264',
        '-bm', 'cbr',
        '-q', String(quality.bitrate),
        '-cursor', SHOW_CURSOR ? 'yes' : 'no',
        '-encoder', 'gpu',
        '-c', 'mp4'
    ];

    if (systemAudio) {
        args.push(
            '-a', 'default_output',
            '-ac', 'aac',
            '-ab', String(AUDIO_BITRATE)
        );
    }

    return args;
}