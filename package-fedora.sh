#!/usr/bin/env bash
# ==============================================================================
# NebulaWM Fedora Bundle Packager
# Packages NebulaWM (prebuilt binary, full Rust source tree, system session
# resources, extras/wallpapers, and portable user config) into a self-contained
# .tar.gz archive with an automated Fedora installer script.
# ==============================================================================
set -euo pipefail

PROJECT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
VERSION="$(awk -F'"' '/^version *= *"/ {print $2; exit}' "$PROJECT_DIR/Cargo.toml")"
BUNDLE_NAME="nebulawm-fedora-${VERSION}"
OUTPUT_TARBALL="${1:-$PROJECT_DIR/${BUNDLE_NAME}.tar.gz}"

STAGE_ROOT="$(mktemp -d "${TMPDIR:-/tmp}/nebulawm-pkg.XXXXXX")"
STAGE_DIR="$STAGE_ROOT/$BUNDLE_NAME"
trap 'rm -rf "$STAGE_ROOT"' EXIT

echo "==> Packaging NebulaWM v${VERSION} for Fedora..."
mkdir -p "$STAGE_DIR"/{prebuilt/lib,user-config,source}

# 1. Pre-compiled binary (stripped copy for compact distribution)
BIN_SRC="$PROJECT_DIR/target/release/nebulawm"
if [ ! -f "$BIN_SRC" ] && [ -f "$HOME/.local/bin/nebulawm" ]; then
    BIN_SRC="$HOME/.local/bin/nebulawm"
fi
if [ ! -f "$BIN_SRC" ]; then
    echo "==> Release binary not found; building with cargo build --release..."
    (cd "$PROJECT_DIR" && cargo build --release)
    BIN_SRC="$PROJECT_DIR/target/release/nebulawm"
fi

echo "==> Copying and stripping prebuilt binary from $BIN_SRC..."
cp -- "$BIN_SRC" "$STAGE_DIR/prebuilt/nebulawm"
strip --strip-debug "$STAGE_DIR/prebuilt/nebulawm" 2>/dev/null || true
chmod 755 "$STAGE_DIR/prebuilt/nebulawm"

# Bundle libdisplay-info.so.3 as a fallback in case the target Fedora release
# only ships libdisplay-info.so.2 in its base repositories.
for libpath in /usr/lib64/libdisplay-info.so.3 /usr/lib/libdisplay-info.so.3; do
    if [ -e "$libpath" ]; then
        cp -L -- "$libpath" "$STAGE_DIR/prebuilt/lib/libdisplay-info.so.3"
        chmod 755 "$STAGE_DIR/prebuilt/lib/libdisplay-info.so.3"
        break
    fi
done

# 2. Full Rust source tree (excluding target/ and any existing tarballs)
echo "==> Copying full Rust source tree, resources, and extras..."
tar -C "$PROJECT_DIR" \
    --exclude='./target' \
    --exclude='./*.tar.gz' \
    --exclude='./.git' \
    -cf - . | tar -C "$STAGE_DIR/source" -xf -

# 3. User configuration (~/.config/nebulawm) with portable paths
USER_CFG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/nebulawm"
echo "==> Preparing portable user configuration..."
if [ -f "$USER_CFG_DIR/config.toml" ]; then
    sed \
        -e 's|/usr/share/driftwm/wallpapers/|/usr/share/nebulawm/wallpapers/|g' \
        -e 's|exec /home/[^/]*/\.local/bin/nebulawm|exec nebulawm|g' \
        -e 's|exec ~/.local/bin/nebulawm|exec nebulawm|g' \
        "$USER_CFG_DIR/config.toml" > "$STAGE_DIR/user-config/config.toml"
else
    cp -- "$PROJECT_DIR/config.reference.toml" "$STAGE_DIR/user-config/config.toml"
fi

if [ -f "$USER_CFG_DIR/README.md" ]; then
    sed \
        -e 's|~/.local/bin/nebulawm|nebulawm|g' \
        "$USER_CFG_DIR/README.md" > "$STAGE_DIR/user-config/README.md"
fi

# 4. Generate Fedora installer script (install-fedora.sh)
cat > "$STAGE_DIR/install-fedora.sh" << 'EOF'
#!/usr/bin/env bash
# ==============================================================================
# NebulaWM Installer for Fedora Linux
# Installs runtime/build dependencies via dnf, installs the NebulaWM compositor
# binary (prebuilt or compiled from source), Wayland session files, systemd user
# units, shader wallpapers, extras, and user configuration.
# ==============================================================================
set -euo pipefail

BUNDLE_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
MODE="auto"          # auto | prebuilt | build | uninstall
INSTALL_DEPS=1
INSTALL_CONFIG=1
INSTALL_EXTRAS=1

usage() {
    cat << 'USAGE'
Usage: ./install-fedora.sh [OPTIONS]

Options:
  --prebuilt        Install using the included pre-compiled binary (default if compatible)
  --build           Compile NebulaWM natively from the included Rust source tree on Fedora
  --no-deps         Skip `sudo dnf install` dependency installation
  --no-config       Do not install/update ~/.config/nebulawm/config.toml
  --no-extras       Do not copy extras (quickshell, scripts, waybar, fuzzel, swaync) to ~/.config/nebulawm/extras
  --uninstall       Uninstall NebulaWM system files
  -h, --help        Show this help message
USAGE
}

while [ $# -gt 0 ]; do
    case "$1" in
        --prebuilt)    MODE="prebuilt" ;;
        --build)       MODE="build" ;;
        --no-deps)     INSTALL_DEPS=0 ;;
        --no-config)   INSTALL_CONFIG=0 ;;
        --no-extras)   INSTALL_EXTRAS=0 ;;
        --uninstall)   MODE="uninstall" ;;
        -h|--help)     usage; exit 0 ;;
        *)             echo "Unknown option: $1" >&2; usage; exit 1 ;;
    esac
    shift
done

# Determine the target regular user (when invoked with or without sudo)
if [ "${EUID:-$(id -u)}" -eq 0 ]; then
    SUDO=""
    TARGET_USER="${SUDO_USER:-root}"
else
    SUDO="sudo"
    TARGET_USER="${USER:-$(id -un)}"
fi
TARGET_HOME="$(getent passwd "$TARGET_USER" | cut -d: -f6)"
if [ -z "$TARGET_HOME" ]; then
    TARGET_HOME="$HOME"
fi

run_as_user() {
    if [ "${EUID:-$(id -u)}" -eq 0 ] && [ "$TARGET_USER" != "root" ]; then
        sudo -u "$TARGET_USER" -- "$@"
    else
        "$@"
    fi
}

if [ "$MODE" = "uninstall" ]; then
    echo "==> Uninstalling NebulaWM system files..."
    $SUDO make -C "$BUNDLE_DIR/source" uninstall
    $SUDO rm -rf /usr/share/driftwm/wallpapers
    $SUDO rm -f /usr/local/lib64/libdisplay-info.so.3
    $SUDO ldconfig 2>/dev/null || true
    run_as_user rm -f -- "$TARGET_HOME/.local/bin/nebulawm" "$TARGET_HOME/.local/bin/nebulawm-session"
    echo "==> NebulaWM system files removed. (User config in $TARGET_HOME/.config/nebulawm was preserved.)"
    exit 0
fi

# ------------------------------------------------------------------------------
# 1. Install Fedora Runtime Dependencies via DNF
# ------------------------------------------------------------------------------
if [ "$INSTALL_DEPS" -eq 1 ] && command -v dnf >/dev/null 2>&1; then
    echo "==> Installing Fedora runtime libraries via dnf..."
    RUNTIME_PKGS=(
        gtk4
        libadwaita
        glib2
        libdisplay-info
        libseat
        libinput
        libxkbcommon
        mesa-libgbm
        mesa-libEGL
        libdrm
        systemd-libs
        wayland-libs-client
        wayland-libs-server
        wayland-libs-cursor
        wayland-libs-egl
        pixman
    )
    $SUDO dnf install -y "${RUNTIME_PKGS[@]}"

    echo "==> Installing recommended Wayland session & companion tools..."
    SESSION_PKGS=(
        xdg-desktop-portal
        xdg-desktop-portal-gtk
        xdg-desktop-portal-wlr
        xorg-x11-server-Xwayland
        wl-clipboard
        grim
        slurp
        brightnessctl
        playerctl
        swaync
        fuzzel
        swaylock
        swayidle
        jq
        libnotify
    )
    # Use --skip-unavailable (DNF5 / Fedora 41+) or fallback so optional tools don't block install
    $SUDO dnf install -y --skip-unavailable "${SESSION_PKGS[@]}" 2>/dev/null || \
        $SUDO dnf install -y --skip-broken "${SESSION_PKGS[@]}" || true

    # xwayland-satellite may be in standard repos on newer Fedora
    $SUDO dnf install -y xwayland-satellite 2>/dev/null || true
fi

# ------------------------------------------------------------------------------
# 2. Prepare or Build the NebulaWM Binary
# ------------------------------------------------------------------------------
PREBUILT_BIN="$BUNDLE_DIR/prebuilt/nebulawm"
BUILT_BIN=""

check_binary_works() {
    local bin="$1"
    [ -x "$bin" ] || return 1
    if ldd "$bin" 2>/dev/null | grep -q "not found"; then
        return 1
    fi
    "$bin" --version >/dev/null 2>&1 || "$bin" --help >/dev/null 2>&1
}

if [ "$MODE" != "build" ]; then
    # Check if only libdisplay-info.so.3 is missing on this Fedora release
    if [ -x "$PREBUILT_BIN" ] && ldd "$PREBUILT_BIN" 2>/dev/null | grep -q "libdisplay-info.so.3 => not found"; then
        if [ -f "$BUNDLE_DIR/prebuilt/lib/libdisplay-info.so.3" ]; then
            echo "==> Installing bundled compatibility libdisplay-info.so.3 to /usr/local/lib64..."
            $SUDO mkdir -p /usr/local/lib64
            $SUDO install -Dm755 "$BUNDLE_DIR/prebuilt/lib/libdisplay-info.so.3" /usr/local/lib64/libdisplay-info.so.3
            if [ ! -f /etc/ld.so.conf.d/local-lib64.conf ]; then
                echo "/usr/local/lib64" | $SUDO tee /etc/ld.so.conf.d/local-lib64.conf >/dev/null
            fi
            $SUDO ldconfig
        fi
    fi

    if check_binary_works "$PREBUILT_BIN"; then
        echo "==> Pre-compiled NebulaWM binary verified compatible with this system."
        BUILT_BIN="$PREBUILT_BIN"
    elif [ "$MODE" = "prebuilt" ]; then
        echo "ERROR: Pre-compiled binary has missing library dependencies on this system:" >&2
        ldd "$PREBUILT_BIN" | grep "not found" >&2 || true
        echo "Re-run with --build to compile natively for your Fedora version." >&2
        exit 1
    else
        echo "==> Pre-compiled binary requires native rebuild for this Fedora release; switching to source build..."
        MODE="build"
    fi
fi

if [ "$MODE" = "build" ]; then
    if [ "$INSTALL_DEPS" -eq 1 ] && command -v dnf >/dev/null 2>&1; then
        echo "==> Installing Fedora Rust & C development headers via dnf..."
        BUILD_PKGS=(
            cargo
            rust
            gcc
            make
            pkgconf-pkg-config
            gtk4-devel
            libadwaita-devel
            glib2-devel
            libdisplay-info-devel
            libseat-devel
            libinput-devel
            libxkbcommon-devel
            mesa-libgbm-devel
            mesa-libEGL-devel
            mesa-libGL-devel
            libdrm-devel
            systemd-devel
            wayland-devel
            wayland-protocols-devel
            pixman-devel
        )
        $SUDO dnf install -y "${BUILD_PKGS[@]}"
    fi

    echo "==> Building NebulaWM from source (cargo build --release)..."
    run_as_user bash -c 'cd -- "$1" && cargo build --release' _ "$BUNDLE_DIR/source"
    BUILT_BIN="$BUNDLE_DIR/source/target/release/nebulawm"
fi

# ------------------------------------------------------------------------------
# 3. Install System Binary, Session Entry, Systemd Units & Wallpapers
# ------------------------------------------------------------------------------
echo "==> Installing NebulaWM system-wide to /usr..."
mkdir -p "$BUNDLE_DIR/source/target/release"
if [ "$BUILT_BIN" != "$BUNDLE_DIR/source/target/release/nebulawm" ]; then
    cp -- "$BUILT_BIN" "$BUNDLE_DIR/source/target/release/nebulawm"
fi

$SUDO make -C "$BUNDLE_DIR/source" install

# Also create a compatibility symlink at /usr/share/driftwm/wallpapers
# so configs referencing either /usr/share/nebulawm or /usr/share/driftwm work.
$SUDO mkdir -p /usr/share/driftwm
if [ ! -e /usr/share/driftwm/wallpapers ]; then
    $SUDO ln -s /usr/share/nebulawm/wallpapers /usr/share/driftwm/wallpapers
fi

# Also install binary and session wrapper into ~/.local/bin for user convenience
echo "==> Installing user links in $TARGET_HOME/.local/bin..."
run_as_user mkdir -p "$TARGET_HOME/.local/bin"
run_as_user install -Dm755 "$BUILT_BIN" "$TARGET_HOME/.local/bin/nebulawm"
run_as_user install -Dm755 "$BUNDLE_DIR/source/resources/nebulawm-session" "$TARGET_HOME/.local/bin/nebulawm-session"

# ------------------------------------------------------------------------------
# 4. Install User Configuration & Extras (~/.config/nebulawm)
# ------------------------------------------------------------------------------
USER_CFG="$TARGET_HOME/.config/nebulawm"
TS="$(date +%Y%m%d-%H%M%S)"
run_as_user mkdir -p "$USER_CFG"

if [ "$INSTALL_CONFIG" -eq 1 ] && [ -f "$BUNDLE_DIR/user-config/config.toml" ]; then
    if [ -f "$USER_CFG/config.toml" ]; then
        run_as_user install -m 600 -- "$USER_CFG/config.toml" "$USER_CFG/config.toml.${TS}.bak"
        echo "==> Backed up existing config to $USER_CFG/config.toml.${TS}.bak"
    fi
    run_as_user install -Dm600 "$BUNDLE_DIR/user-config/config.toml" "$USER_CFG/config.toml"
    if [ -f "$BUNDLE_DIR/user-config/README.md" ]; then
        run_as_user install -Dm644 "$BUNDLE_DIR/user-config/README.md" "$USER_CFG/README.md"
    fi
    echo "==> Installed user configuration to $USER_CFG/config.toml"
fi

if [ "$INSTALL_EXTRAS" -eq 1 ] && [ -d "$BUNDLE_DIR/source/extras" ]; then
    echo "==> Installing extras (wallpapers, quickshell, scripts, waybar, fuzzel, swaync) to $USER_CFG/extras..."
    run_as_user mkdir -p "$USER_CFG/extras"
    run_as_user cp -r -- "$BUNDLE_DIR/source/extras/." "$USER_CFG/extras/"
    if [ -d "$BUNDLE_DIR/source/extras/wallpapers" ]; then
        run_as_user mkdir -p "$USER_CFG/wallpapers"
        run_as_user cp -r -- "$BUNDLE_DIR/source/extras/wallpapers/." "$USER_CFG/wallpapers/"
    fi
fi

# Reload systemd user daemon if running
run_as_user systemctl --user daemon-reload 2>/dev/null || true

# ------------------------------------------------------------------------------
# 5. Verify Installation
# ------------------------------------------------------------------------------
echo "==> Verifying installed NebulaWM configuration..."
if run_as_user /usr/bin/nebulawm --check-config; then
    echo ""
    echo "======================================================================"
    echo " NebulaWM installed successfully on Fedora!"
    echo "======================================================================"
    echo " - Compositor binary : /usr/bin/nebulawm (and ~/.local/bin/nebulawm)"
    echo " - Display Manager   : /usr/share/wayland-sessions/nebulawm.desktop"
    echo " - User Config       : $USER_CFG/config.toml"
    echo " - Reference Config  : /etc/nebulawm/config.reference.toml"
    echo " - Shader Wallpapers : /usr/share/nebulawm/wallpapers/"
    echo ""
    echo " Next steps:"
    echo "   • Select 'NebulaWM' from your Fedora login screen (GDM / SDDM)"
    echo "   • Or test nested in a window:  nebulawm --backend winit"
    echo "   • Open graphical settings:     nebulawm settings  (or Super + ,)"
    echo "======================================================================"
else
    echo "WARNING: nebulawm --check-config reported an issue. Check $USER_CFG/config.toml." >&2
fi
EOF
chmod 755 "$STAGE_DIR/install-fedora.sh"

# 5. Generate README-FEDORA.md inside the bundle
cat > "$STAGE_DIR/README-FEDORA.md" << 'EOF'
# NebulaWM — Fedora Installation Bundle

This bundle contains everything needed to install **NebulaWM** on a Fedora Linux system:
- **`install-fedora.sh`** — Automated installer for Fedora (installs `dnf` dependencies, compositor binary, Wayland session, systemd user units, wallpapers, extras, and user config).
- **`prebuilt/nebulawm`** — Stripped release binary for instant installation.
- **`source/`** — Complete Rust source tree, `Makefile`, `resources/`, and `extras/` (used automatically if you pass `--build` or if your Fedora version requires a native compile).
- **`user-config/config.toml`** — Your customized NebulaWM configuration with portable paths.

---

## Quick Install on Fedora

1. **Extract the bundle:**
   ```bash
   tar -xzf nebulawm-fedora-0.1.0.tar.gz
   cd nebulawm-fedora-0.1.0
   ```

2. **Run the Fedora installer:**
   ```bash
   ./install-fedora.sh
   ```
   *By default, `install-fedora.sh` installs required Fedora packages via `dnf`, verifies the prebuilt binary, and automatically falls back to building from source (`cargo build --release`) if any library ABI differs on your Fedora release.*

3. **Force a native Fedora compile from source (optional):**
   ```bash
   ./install-fedora.sh --build
   ```

4. **Uninstall (if needed):**
   ```bash
   ./install-fedora.sh --uninstall
   ```

---

## What Gets Installed

| Component | Destination Path |
| :--- | :--- |
| Compositor Binary | `/usr/bin/nebulawm` & `~/.local/bin/nebulawm` |
| Session Wrapper | `/usr/bin/nebulawm-session` & `~/.local/bin/nebulawm-session` |
| GDM / SDDM Session Entry | `/usr/share/wayland-sessions/nebulawm.desktop` |
| Desktop Settings App Entry | `/usr/share/applications/nebulawm-settings.desktop` |
| XDG Desktop Portal Config | `/usr/share/xdg-desktop-portal/nebulawm-portals.conf` |
| Systemd User Units | `/usr/lib/systemd/user/nebulawm.service` & `nebulawm-shutdown.target` |
| Reference Config | `/etc/nebulawm/config.reference.toml` |
| Shader Wallpapers | `/usr/share/nebulawm/wallpapers/` & `~/.config/nebulawm/wallpapers/` |
| User Configuration | `~/.config/nebulawm/config.toml` |
| Extras (Quickshell/Scripts) | `~/.config/nebulawm/extras/` |

---

## Noctalia Shell Note on Fedora

NebulaWM has `noctalia_shell = true` enabled by default in `config.toml`.
- If you use **Noctalia**, ensure `noctalia` is installed on `PATH` on your Fedora machine.
- If you want to run NebulaWM without Noctalia (or use Waybar/Quickshell instead), set `noctalia_shell = false` in `~/.config/nebulawm/config.toml`.
EOF

# 6. Create the .tar.gz archive
echo "==> Creating archive: $OUTPUT_TARBALL"
tar -C "$STAGE_ROOT" -czf "$OUTPUT_TARBALL" "$BUNDLE_NAME"
ls -lh "$OUTPUT_TARBALL"
echo "==> Done! Bundle ready at: $OUTPUT_TARBALL"
