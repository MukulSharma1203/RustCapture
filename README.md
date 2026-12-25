# RustCapture

RustCapture is a lightweight, open-source screenshot and screen recording
tool for Linux, designed to provide an instant desktop capture experience
with high-quality, hardware-accelerated recording.

It uses direct DRM/KMS capture through GPU Screen Recorder to achieve
smooth 60 FPS recording at native resolution.

## Features

- Native-resolution screenshots and video recording
- Hardware-accelerated 60 FPS recording
- Resizable and movable region selection
- Individual monitor and multi-monitor capture
- Native desktop capture overlay
- Frozen screen selection on Niri
- Configurable recording quality (10–80 Mbps)
- System audio recording
- Live recording timer and FPS indicator
- Automatic saving and clipboard integration
- Lossless MP4 optimization for mobile playback and sharing
- Configurable keyboard shortcut

## Supported Desktops

| Desktop / Compositor | Support |
|----------------------|---------|
| GNOME Wayland | Supported |
| Niri | Supported |
| KDE Plasma | Not yet supported |
| Hyprland | Not yet supported |
| Sway | Not yet supported |
| X11 | Not yet supported |

RustCapture has been tested on Fedora with GNOME and CachyOS with Niri.

The Niri backend is written in Rust using GTK4 and Wayland Layer Shell.
The GNOME backend uses a native GNOME Shell extension.

RustCapture is open source. Feel free to fork, modify or adapt it for
your preferred Linux distribution, desktop environment or compositor.

## Installation

Clone or download this repository and open a terminal inside the
RustCapture directory.

Make the installer executable:

```bash
chmod +x install.sh
```

Run:

```bash
./install.sh
```

The installer automatically detects your desktop environment and installs
the appropriate backend.

### Distribution Support

| Distribution | GNOME | Niri |
|--------------|-------|------|
| Arch Linux / CachyOS | Installer supported | Installer supported |
| Fedora | Installer supported | Requires native GPU Screen Recorder |
| Ubuntu / Debian | Installer supported | Requires compatible dependencies and native GPU Screen Recorder |
| openSUSE | Installer supported | Manual dependencies required |

Niri requires GTK4 Layer Shell, a recent Rust toolchain and a compatible
native version of GPU Screen Recorder. These dependencies may not be
available on older distributions.

### Manual Installation Options

Force GNOME installation:

```bash
./install.sh --gnome
```

Force Niri installation:

```bash
./install.sh --niri
```

Skip system package installation if the required dependencies are
already available:

```bash
./install.sh --skip-deps
```

Do not run the installer itself with sudo.

## Configure Keyboard Shortcut

The installer intentionally does not modify existing keyboard shortcuts
to avoid conflicts with your desktop configuration.

### GNOME

After installation, log out and log back in.

Enable the extension:

```bash
gnome-extensions enable rustcapture@local
```

Open:

Settings > Keyboard > View and Customize Shortcuts > Custom Shortcuts

Create a custom shortcut:

**Name:** RustCapture

**Command:**

```bash
gdbus call --session --dest org.gnome.Shell --object-path /io/github/rustcapture/Overlay --method io.github.rustcapture.Overlay.Toggle
```

Recommended shortcut: `Super + Shift + S`

### Niri

Test the application:

```bash
~/.local/bin/rustcapture-niri
```

Open your Niri keybindings configuration and add the following inside
the existing `binds` block:

```kdl
Mod+Shift+S {
    spawn "~/.local/bin/rustcapture-niri";
}
```

Replace `~` with your absolute home directory path if necessary.

If this shortcut is already assigned, replace the existing binding
or choose a different shortcut.

Validate your configuration:

```bash
niri validate
```

### Optional Niri Autostart

The installer can optionally configure XDG autostart.

Alternatively, add the following to your Niri startup configuration:

```kdl
spawn-at-startup "/home/YOUR_USERNAME/.local/bin/rustcapture-niri" "--gapplication-service"
```

Replace `YOUR_USERNAME` with your Linux username.

Use only one startup method.

## Usage

| Action | Control |
|--------|---------|
| Open capture overlay | Configured shortcut |
| Close capture overlay | Escape |
| Capture screenshot | Enter or capture button |
| Start recording | Select video mode and press capture |
| Stop recording | Configured shortcut or recording indicator |
| Paste screenshot or video | Ctrl + V |

## Recording Quality

| Preset | Target Bitrate |
|--------|----------------|
| Standard | 10 Mbps |
| High | 20 Mbps |
| Very High | 30 Mbps |
| Ultra | 50 Mbps |
| Maximum | 80 Mbps |

All presets target 60 FPS.

System audio can be enabled or disabled from the capture overlay.

Actual recording performance depends on your hardware, display refresh
rate, capture resolution and GPU driver.

## Performance

Tested using AMD Radeon Vega integrated graphics:

| Recording Mode | Resolution | Average FPS |
|----------------|------------|-------------|
| Single monitor | 1920 × 1080 | 60 FPS |
| Dual monitor | 3840 × 1080 | 60 FPS |

The dual-monitor result was verified using the native GPU Screen Recorder
backend on CachyOS Niri.

Hardware encoding is automatically selected by GPU Screen Recorder.

## Save Locations

Screenshots:

```
~/Pictures/Screenshots/
```

Video recordings:

```
~/Videos/Screencasts/
```

Configuration:

```
~/.config/rustcapture/
```

Screenshots are saved as PNG files and recordings as MP4 files.

Recordings are automatically remuxed using FFmpeg after recording stops
for improved compatibility with WhatsApp and mobile media players,
without re-encoding the video.

## Updating

Stop any active recording before updating.

```bash
git pull
./install.sh
```

Log out and log back in to ensure the updated backend is loaded.

Existing keyboard shortcuts and saved recordings are preserved.

## Uninstallation

### Niri

Stop RustCapture and remove the executable and optional XDG autostart:

```bash
pkill -f 'rustcapture-niri'
rm -f ~/.local/bin/rustcapture-niri
rm -f ~/.config/autostart/rustcapture-niri.desktop
```

Remove the corresponding Niri keyboard binding and manual startup entry,
if configured.

### GNOME

```bash
gnome-extensions disable rustcapture@local
rm -rf ~/.local/share/gnome-shell/extensions/rustcapture@local
```

Remove the custom shortcut from GNOME Settings.

Saved screenshots and recordings will not be deleted.

## Known Limitations

- Individual window selection is currently GNOME-only.
- Partial video regions spanning multiple monitors are not yet supported.
- Full multi-monitor recording is composed horizontally at native resolution.
- Video clipboard pasting depends on the receiving application.
- GNOME Shell compatibility varies between versions.
- Actual recording FPS depends on hardware performance.

## Credits

- GPU Screen Recorder
- GNOME Shell
- Niri
- GTK4
- FFmpeg
- Rust
- The Linux open-source community

## License

GPL-3.0-or-later