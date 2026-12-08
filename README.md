# RustCapture

RustCapture is a lightweight, open-source screenshot and screen recording tool for Linux, inspired by GNOME's native capture interface.

It uses direct DRM/KMS capture and hardware-accelerated encoding through GPU Screen Recorder to achieve smooth 60 FPS recording at native resolution with minimal performance overhead.

## Features

- Native-resolution screenshots and video recording.
- Hardware-accelerated 60 FPS recording.
- Region, window, monitor and fullscreen selection.
- Resizable and movable selection area.
- Multi-monitor support.
- Configurable video bitrate (10–80 Mbps).
- System audio recording with ON/OFF toggle.
- Live recording timer and FPS indicator.
- Automatic saving and clipboard copying.
- Configurable keyboard shortcut.
- Persistent recording preferences.

## Compatibility

Currently, RustCapture is designed for **GNOME Wayland** and has been tested on Fedora 45.

It is open source, and you are free to modify, improve or adapt it for your preferred Linux distribution, desktop environment or compositor, including KDE Plasma, Hyprland, Sway and others.

## Installation

### 1. Install dependencies

**Fedora**

```bash
sudo dnf install git flatpak
```

**Ubuntu / Debian**

```bash
sudo apt update
sudo apt install git flatpak
```

**Arch Linux / Manjaro**

```bash
sudo pacman -S --needed git flatpak
```

**openSUSE**

```bash
sudo zypper install git flatpak
```

### 2. Install the recording backend

Add Flathub:

```bash
sudo flatpak remote-add --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo
```

Install GPU Screen Recorder:

```bash
flatpak install --system flathub com.dec05eba.gpu_screen_recorder
```

### 3. Clone the repository

```bash
git clone //REPO_LINK//
cd rustcapture
```

### 4. Install RustCapture

```bash
mkdir -p ~/.local/share/gnome-shell/extensions/rustcapture@local

cp extensions/gnome/* ~/.local/share/gnome-shell/extensions/rustcapture@local/

mkdir -p ~/Pictures/Screenshots ~/Videos/Screencasts
```

Log out and log back in.

Enable the extension:

```bash
gnome-extensions enable rustcapture@local
```

### 5. Configure the keyboard shortcut

Navigate to:

**Settings → Keyboard → View and Customize Shortcuts → Custom Shortcuts**

Add a new shortcut:

**Name:** RustCapture

**Command:**

```bash
gdbus call --session --dest org.gnome.Shell --object-path /io/github/rustcapture/Overlay --method io.github.rustcapture.Overlay.Toggle
```

**Shortcut:** `Super + Shift + S` (or any shortcut of your choice).

## Usage

| Action | Control |
|--------|---------|
| Open capture overlay | Super + Shift + S |
| Cancel capture | Escape |
| Capture screenshot / Start recording | Enter or capture button |
| Stop recording | Super + Shift + S or recording indicator |
| Paste captured content | Ctrl + V |

In video mode, click the quality selector to change the recording bitrate and use the audio toggle to enable or disable system audio.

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

## Recording Quality

| Preset | Bitrate |
|--------|---------|
| Standard | 10 Mbps |
| High | 20 Mbps |
| Very High | 30 Mbps |
| Ultra | 50 Mbps |
| Maximum | 80 Mbps |

All presets target 60 FPS. Actual performance depends on hardware, display refresh rate and capture conditions.

## Updating

From the repository directory:

```bash
git pull
gnome-extensions disable rustcapture@local
cp extensions/gnome/* ~/.local/share/gnome-shell/extensions/rustcapture@local/
```

Log out and log back in, then enable the extension again:

```bash
gnome-extensions enable rustcapture@local
```

## Uninstallation

```bash
gnome-extensions disable rustcapture@local
rm -rf ~/.local/share/gnome-shell/extensions/rustcapture@local
```

Remove the custom keyboard shortcut from GNOME Settings.

Your saved screenshots and recordings will remain untouched.

## Notes

- The current implementation uses GNOME Shell APIs and GPU Screen Recorder.
- Compiling the Rust executable is not required for the current GNOME release.
- Direct KMS capture may require authorization for its capture helper.
- Video clipboard copying uses file URIs and depends on application support.
- Cross-monitor recording and mixed-DPI configurations require further testing.

## Contributing

Feel free to fork, modify and improve this project.

Contributions, bug reports, compositor ports and feature suggestions are welcome.

## License

GPL-3.0-or-later

## Credits

- GPU Screen Recorder
- GNOME Shell
- The Linux open-source community# RustCapture
