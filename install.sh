#!/usr/bin/env bash

set -Eeuo pipefail

ROOT="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"

BIN_DIR="$HOME/.local/bin"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}"
DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"

UUID="rustcapture@local"
FLATPAK_ID="com.dec05eba.gpu_screen_recorder"

DESKTOP=""
SKIP_DEPS=false

info() {
    printf '\033[1;36m%s\033[0m\n' "$*"
}

success() {
    printf '\033[1;32m%s\033[0m\n' "$*"
}

fail() {
    printf '\033[1;31mError: %s\033[0m\n' "$*" >&2
    exit 1
}

has() {
    command -v "$1" >/dev/null 2>&1
}

usage() {
    cat <<EOF
RustCapture installer

Usage:
  ./install.sh
  ./install.sh --niri
  ./install.sh --gnome
  ./install.sh --skip-deps

Options:
  --niri       Install Niri backend
  --gnome      Install GNOME backend
  --skip-deps  Skip system package installation
  --help       Show help
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --niri)
            DESKTOP="niri"
            ;;
        --gnome)
            DESKTOP="gnome"
            ;;
        --skip-deps)
            SKIP_DEPS=true
            ;;
        --help|-h)
            usage
            exit 0
            ;;
        *)
            fail "Unknown option: $1"
            ;;
    esac

    shift
done

if [[ "$EUID" -eq 0 ]]; then
    fail "Run this installer as your normal user, not with sudo."
fi

detect_desktop() {
    if [[ -n "$DESKTOP" ]]; then
        return
    fi

    local session
    session="${XDG_CURRENT_DESKTOP:-}:${XDG_SESSION_DESKTOP:-}:${DESKTOP_SESSION:-}"
    session="${session,,}"

    if [[ "$session" == *niri* ]] ||
       [[ -n "${NIRI_SOCKET:-}" ]]; then

        DESKTOP="niri"

    elif [[ "$session" == *gnome* ]]; then

        DESKTOP="gnome"

    else
        fail "Unsupported desktop. RustCapture currently supports GNOME and Niri."
    fi
}

detect_package_manager() {
    if has pacman; then
        PKG_MANAGER="pacman"

    elif has dnf; then
        PKG_MANAGER="dnf"

    elif has apt-get; then
        PKG_MANAGER="apt"

    elif has zypper; then
        PKG_MANAGER="zypper"

    else
        PKG_MANAGER="unknown"
    fi
}

install_packages() {
    if [[ $# -eq 0 ]]; then
        return
    fi

    case "$PKG_MANAGER" in
        pacman)
            sudo pacman -S --needed "$@"
            ;;
        dnf)
            sudo dnf install "$@"
            ;;
        apt)
            sudo apt-get update
            sudo apt-get install "$@"
            ;;
        zypper)
            sudo zypper install "$@"
            ;;
        *)
            fail "Install dependencies manually and rerun with --skip-deps."
            ;;
    esac
}

require_commands() {
    local command

    for command in "$@"; do
        has "$command" ||
            fail "Required command not found: $command"
    done
}

install_gnome_dependencies() {
    [[ "$SKIP_DEPS" == true ]] && return

    local packages=()

    has flatpak || packages+=(flatpak)

    if ! has ffmpeg; then
        case "$PKG_MANAGER" in
            dnf)
                packages+=(ffmpeg-free)
                ;;
            *)
                packages+=(ffmpeg)
                ;;
        esac
    fi

    install_packages "${packages[@]}"
}

install_niri_dependencies() {
    [[ "$SKIP_DEPS" == true ]] && return

    case "$PKG_MANAGER" in
        pacman)
            local packages=(
                gtk4
                gtk4-layer-shell
                grim
                wl-clipboard
                gpu-screen-recorder
                ffmpeg
                libnotify
                pkgconf
                gcc
            )

            if ! has cargo; then
                packages+=(rust)
            fi

            install_packages "${packages[@]}"
            ;;

        dnf)
            local packages=(
                gtk4-devel
                gtk4-layer-shell-devel
                grim
                wl-clipboard
                libnotify
                pkgconf-pkg-config
                gcc
            )

            has cargo || packages+=(rust cargo)
            has ffmpeg || packages+=(ffmpeg-free)

            install_packages "${packages[@]}"
            ;;

        apt)
            local packages=(
                libgtk-4-dev
                libgtk4-layer-shell-dev
                grim
                wl-clipboard
                libnotify-bin
                pkg-config
                build-essential
                ffmpeg
            )

            has cargo || packages+=(rustc cargo)

            install_packages "${packages[@]}"
            ;;

        *)
            info "Install Niri dependencies manually."
            info "Then rerun using --skip-deps."
            exit 1
            ;;
    esac
}

install_gnome() {
    info "Installing GNOME backend..."

    local source="$ROOT/extensions/gnome"
    local destination="$DATA_DIR/gnome-shell/extensions/$UUID"

    [[ -f "$source/metadata.json" ]] ||
        fail "GNOME extension source not found."

    install_gnome_dependencies

    require_commands \
        flatpak \
        ffmpeg \
        gnome-extensions \
        gdbus

    if ! flatpak info --system "$FLATPAK_ID" \
        >/dev/null 2>&1; then

        info "Installing GPU Screen Recorder..."

        sudo flatpak remote-add \
            --system \
            --if-not-exists \
            flathub \
            https://flathub.org/repo/flathub.flatpakrepo

        sudo flatpak install \
            --system \
            flathub \
            "$FLATPAK_ID"
    fi

    if [[ -d "$destination" ]]; then
        gnome-extensions disable "$UUID" \
            >/dev/null 2>&1 || true
    fi

    mkdir -p "$destination"

    cp -a "$source/." "$destination/"

    success "GNOME extension installed successfully."

    cat <<EOF

Complete the installation:

1. Log out and log back in.

2. Run:

   gnome-extensions enable $UUID

3. Open GNOME Settings:
   Keyboard > View and Customize Shortcuts > Custom Shortcuts

4. Add a shortcut with this command:

   gdbus call --session --dest org.gnome.Shell --object-path /io/github/rustcapture/Overlay --method io.github.rustcapture.Overlay.Toggle

5. Choose any available keyboard shortcut.
   Recommended: Super + Shift + S

Your existing keyboard shortcuts have not been modified.

EOF
}

configure_niri_autostart() {
    local destination="$CONFIG_DIR/autostart/rustcapture-niri.desktop"

    if [[ -f "$destination" ]]; then
        info "RustCapture autostart is already configured."
        return
    fi

    if [[ ! -t 0 ]]; then
        return
    fi

    local answer

    read -r -p \
        "Start RustCapture automatically on login? [y/N]: " \
        answer

    case "${answer,,}" in
        y|yes)
            mkdir -p "$CONFIG_DIR/autostart"

            cat > "$destination" <<EOF
[Desktop Entry]
Type=Application
Name=RustCapture
Comment=Screenshot and screen recording service
Exec="$BIN_DIR/rustcapture-niri" --gapplication-service
Terminal=false
StartupNotify=false
OnlyShowIn=niri;
EOF

            success "XDG autostart configured."
            ;;

        *)
            info "Autostart skipped."
            ;;
    esac
}

install_niri() {
    info "Installing Niri backend..."

    [[ -f "$ROOT/src/bin/rustcapture-niri.rs" ]] ||
        fail "Niri source code not found."

    [[ -f "$ROOT/src/bin/niri_overlay/mod.rs" ]] ||
        fail "Niri overlay module not found."

    install_niri_dependencies

    require_commands \
        cargo \
        niri \
        grim \
        wl-copy \
        ffmpeg \
        pkg-config

    if ! has gpu-screen-recorder; then
        echo
        echo "The Niri backend requires native GPU Screen Recorder."
        echo "Install a compatible native version from your distribution"
        echo "or the upstream project, then rerun this installer."
        echo
        echo "https://git.dec05eba.com/gpu-screen-recorder/"
        exit 1
    fi

    info "Building RustCapture..."

    cd "$ROOT"

    cargo build \
        --release \
        --locked \
        --bin rustcapture-niri

    mkdir -p "$BIN_DIR"

    # Replace the executable atomically without overwriting
    # the inode of a running RustCapture process.
    local temporary

    temporary="$(mktemp "$BIN_DIR/.rustcapture-niri.XXXXXX")"

    if ! install -m 755 \
        "$ROOT/target/release/rustcapture-niri" \
        "$temporary"; then

        rm -f "$temporary"
        fail "Unable to install RustCapture executable."
    fi

    mv -f "$temporary" "$BIN_DIR/rustcapture-niri"

    success "Niri executable installed successfully."

    configure_niri_autostart

    cat <<EOF

Test RustCapture:

    $BIN_DIR/rustcapture-niri

Configure your keyboard shortcut manually.

Open your Niri keybindings configuration and add the
following inside the binds block:

    Mod+Shift+S {
        spawn "$BIN_DIR/rustcapture-niri";
    }

Replace an existing binding only if desired.

Validate the configuration with:

    niri validate

If your Niri session does not support XDG autostart,
you can optionally add this to your startup configuration:

    spawn-at-startup "$BIN_DIR/rustcapture-niri" "--gapplication-service"

Use only one autostart method.

Your existing configuration and keyboard shortcuts
have not been modified.

Log out and back in if an older RustCapture daemon
is still running.

EOF
}

main() {
    echo
    info "RustCapture Installer"
    echo "--------------------------------"

    detect_desktop
    detect_package_manager

    if [[ "${XDG_SESSION_TYPE:-}" == "x11" ]]; then
        fail "RustCapture currently requires a Wayland session."
    fi

    info "Desktop: $DESKTOP"
    info "Package manager: $PKG_MANAGER"

    mkdir -p \
        "$HOME/Pictures/Screenshots" \
        "$HOME/Videos/Screencasts" \
        "$HOME/.config/rustcapture"

    case "$DESKTOP" in
        gnome)
            install_gnome
            ;;
        niri)
            install_niri
            ;;
    esac

    echo
    success "RustCapture installation complete!"
    echo
}

main