# NebulaWM

**NebulaWM** is a hybrid Wayland compositor that unifies four window management paradigms into a single compositor with native **Noctalia** desktop shell integration:

1. **Canvas Mode (`canvas`)** — DriftWM's unbounded 2D floating plane with smooth camera panning, pinch/scroll zoom, and edge snapping.
2. **Scrolling Mode (`scrolling`)** — Niri's horizontal scrollable strip of columns with multi-window vertical stacks, preset column width cycling, and `consume-or-expel`.
3. **Tiling Mode (`tiling`)** — Master-Stack dynamic screen tiling where the primary window occupies the left Master pane and additional windows stack evenly on the right.
4. **Monocle Mode (`monocle`)** — Hyprland's full-viewport stacked deck layout where windows fill the usable area (respecting layer-shell bars and gaps) and cycle cleanly in place.

---

## Features

### 1. Multi-Paradigm Layout Engine
- **Non-Destructive Canvas Snapshots:** Switching from `Canvas` to `Scrolling`, `Tiling`, or `Monocle` snapshots every window's 2D canvas coordinates, size, and camera/zoom state. Returning to `Canvas` restores all windows and your camera to their exact 2D positions with smooth animations.
- **Niri Scrolling Strip (`scrolling`):**
  - Windows are organized into horizontal columns (`ScrollingColumn`).
  - Each column can hold a single window or multiple vertically stacked windows.
  - Cycle column widths through `1/3`, `1/2`, `2/3`, and `1.0` of the usable viewport width (`cycle-column-width`).
  - Consume a single-window column into an adjacent column or expel a stacked window into its own column (`consume-or-expel left|right`).
  - Focusing off-screen columns smoothly scrolls the horizontal camera just enough to bring the column into view.
- **Master-Stack Dynamic Tiling (`tiling`):**
  - Fits all tileable windows within the active viewport without off-screen scrolling.
  - A single window fills the usable area; with 2+ windows, the primary window occupies the left Master pane while secondary windows stack vertically on the right.
  - Cycle the Master pane width ratio (`1/3`, `1/2`, `2/3`) with `Super + R` / `Super + Shift + R`.
  - Promote any stack window to the Master pane or reorder the stack with `Super + Shift + Arrows`.
- **Hyprland Monocle Deck (`monocle`):**
  - Every tileable window fills the active output's usable area (inset by `snap.outer_gap`).
  - Directional focus (`Mod+Left/Right/Up/Down` or `Mod+H/J/K`) cycles through the monocle stack and raises the active window to the top.
- **Floating Overlay Layer:**
  - Individual windows can be floated/pinned above the active `Scrolling`, `Tiling`, or `Monocle` layout with `toggle-floating` (`Super + Shift + T`).
  - Switch focus between the floating overlay and the tiled layout with `focus-floating-tiling` (`Super + Shift + V`).

### 2. Native Noctalia Shell Integration
- **Auto-Spawn:** Automatically starts `noctalia` on compositor startup when `noctalia_shell = true` (enabled by default).
- **Bar Workspace & Mode Sync (`ext-workspace-v1`):** Bookmarks named `canvas`, `scrolling`, `tiling`, and `monocle` sync directly with Noctalia's bar workspace module — clicking them in the Noctalia bar switches the active layout mode and highlights the current mode.
- **Lock-Screen Media & Brightness Keys:** Volume, microphone, media playback, and brightness keys (`XF86Audio*`, `XF86MonBrightness*`) dispatch to `noctalia msg ...` even while the session is locked (`ext-session-lock-v1`).

---

## Keybindings Reference

### Layout Mode Switching
| Keybinding | Action | Description |
| :--- | :--- | :--- |
| `Super + L` | `set-layout-mode cycle` | Cycle layout modes: `Canvas` → `Scrolling` → `Tiling` → `Monocle` |
| `Super + Shift + L` | `set-layout-mode prev` | Cycle layout modes in reverse |
| `Super + Space` | `set-layout-mode cycle` | Cycle layout modes: `Canvas` → `Scrolling` → `Tiling` → `Monocle` |
| `Super + Shift + Space` | `set-layout-mode prev` | Cycle layout modes in reverse |
| `Super + N` | `set-layout-mode toggle-scrolling` | Toggle between **Niri Scrolling** and **Canvas** |
| `Super + /` | `set-layout-mode toggle-monocle` | Toggle **Hyprland Monocle** deck |
| `Super + F1` | `set-layout-mode canvas` | Switch directly to **Canvas** mode |
| `Super + F2` | `set-layout-mode scrolling` | Switch directly to **Niri Scrolling** mode |
| `Super + F3` | `set-layout-mode tiling` | Switch directly to **Master-Stack Tiling** mode |
| `Super + F4` | `set-layout-mode monocle` | Switch directly to **Hyprland Monocle** mode |

### Niri Scrolling & Tiling Controls
| Keybinding | Action | Description |
| :--- | :--- | :--- |
| `Super + R` | `cycle-column-width` | Cycle column width (`1/3` → `1/2` → `2/3` → `1.0`) or Master split ratio |
| `Super + Shift + R` | `cycle-column-width prev` | Cycle column/master width backward |
| `Super + [` | `consume-or-expel left` | Consume window into left column or expel from stack |
| `Super + ]` | `consume-or-expel right` | Consume window into right column or expel from stack |
| `Super + Left / Right / Up / Down` | `focus-nearest <dir>` | Focus column/pane/window (or cycle deck in Monocle) |
| `Super + H / J / K` | `focus-nearest left/down/up` | Vim directional focus |
| `Super + Shift + Arrows` | `move-to-snap <dir>` | Swap columns/windows in Scrolling or promote to Master in Tiling |
| `Super + C` | `center-window` | Center the focused column on screen |

### Floating Overlay Controls
| Keybinding | Action | Description |
| :--- | :--- | :--- |
| `Super + Shift + T` | `toggle-floating` | Float/unfloat focused window above Scrolling/Tiling/Monocle |
| `Super + Shift + V` | `focus-floating-tiling` | Switch focus between floating overlay and tiled windows |
| `Super + P` | `toggle-pin-to-screen` | Pin/unpin window to screen space |

### Noctalia Shell & System Controls
| Keybinding | Action | Description |
| :--- | :--- | :--- |
| `Super + D` | `spawn noctalia msg panel-toggle launcher` | Toggle Noctalia application launcher |
| `Super + S` | `spawn noctalia msg panel-toggle control-center` | Toggle Noctalia control center |
| `Super + Shift + ,` | `spawn noctalia msg panel-toggle settings` | Toggle Noctalia settings panel |
| `Super + Shift + Return` | `spawn noctalia msg panel-toggle wallpaper` | Toggle Noctalia wallpaper selector |
| `Super + Escape` | `spawn noctalia msg lock` | Lock screen with Noctalia (`Super + L` switches layouts instead) |
| `Super + ,` | `exec ~/.local/bin/nebulawm settings` | Open NebulaWM graphical settings editor |
| `Super + Return` | `exec-terminal` | Launch terminal (`ghostty`, `alacritty`, `foot`, `kitty`, etc.) |
| `Super + Q` / `Super + W` | `close-window` | Close focused window |
| `Super + Shift + E` | `quit` | Exit NebulaWM |

---

## Running & CLI Usage

### Starting NebulaWM
- **Nested window (inside an existing Wayland/X11 session):**
  ```bash
  ~/.local/bin/nebulawm --backend winit
  ```
- **Direct TTY / Display Manager session:**
  ```bash
  ~/.local/bin/nebulawm
  ```
- **Validate configuration:**
  ```bash
  ~/.local/bin/nebulawm --check-config
  ```

### IPC Commands (`nebulawm msg`)
```bash
# Query current layout mode
nebulawm msg layout-mode

# Switch layout mode via IPC
nebulawm msg layout-mode scrolling
nebulawm msg layout-mode tiling
nebulawm msg layout-mode monocle
nebulawm msg layout-mode canvas
nebulawm msg layout-mode next

# Trigger any config action via IPC
nebulawm msg action "consume-or-expel left"
nebulawm msg action "cycle-column-width"
nebulawm msg action "toggle-floating"

# Inspect full compositor state (includes layout_mode, camera, zoom, windows)
nebulawm msg state
nebulawm msg --json state
```

---

## File Locations
- **Source Repository:** `/home/cipha/Projects/nebulawm`
- **Installed Binary:** `/home/cipha/.local/bin/nebulawm`
- **User Configuration:** `/home/cipha/.config/nebulawm/config.toml`
- **Full Reference Config:** `/home/cipha/Projects/nebulawm/config.reference.toml`

### Building & Installing from Source
```bash
cd /home/cipha/Projects/nebulawm
cargo build --release
install -Dm755 target/release/nebulawm ~/.local/bin/nebulawm
```
To install system-wide (including the display manager session entry `/usr/local/share/wayland-sessions/nebulawm.desktop`):
```bash
cd /home/cipha/Projects/nebulawm
sudo make install
```
