# NebulaWM Security Audit & Patch Write-Up

Date: 2026-12-11  
Scope: Compositor core, IPC server, Wayland protocol handlers, session lock enforcement, render/SHM capture paths, TIFF tile decoding, GTK4 settings GUI, and session launcher script.

---

## Summary of Patched Vulnerabilities

| # | Severity | Area | Summary |
|---|----------|------|---------|
| 1 | High | Session Lock / Screen Capture | Toplevel `ext-image-copy-capture` continued rendering live window pixels while locked |
| 2 | High | Session Lock / IPC | IPC commands (`screenshot`, `action`, `state`, `close`, `focus`, etc.) bypassed `session_lock` |
| 3 | High | Memory Safety / SHM Capture | Unchecked integer arithmetic before `unsafe` `ptr::copy_nonoverlapping` in `copy_to_shm` |
| 4 | Medium | Memory Safety / GTK4 FFI | Unaligned `GtkTextIter` FFI struct (UB), async `GtkFileDialog` dangling pointer risk, and `GuiState` `Rc` cycle |
| 5 | Medium | File Handling / Config GUI | Predictable symlink-following `config.toml.tmp` with default umask in `SettingsModel::save` |
| 6 | Medium | Session Lock / Wayland Protocols | `ForeignToplevelHandler` and `ExtWorkspaceHandler` accepted window/layout/bookmark mutations while locked |
| 7 | Medium | Session Lock / Keyboard | Locked media-key handler permitted `Action::Exec` in addition to `Action::Spawn` |
| 8 | Medium | Protocol Robustness / DoS | Client-reachable `.unwrap()` panics and zero-area/overflow edge cases in `zwlr_screencopy` |
| 9 | Medium | Shell Quoting / Session Wrapper | Unquoted `"$0 $@"` interpolation in `resources/nebulawm-session` |
| 10 | Low / Hardening | Access Control | Fail-open defaults in `client_is_unrestricted` and `KeyboardShortcutsInhibitHandler` |
| 11 | Low / Hardening | IPC Socket Directory | IPC socket parent directory created with default umask instead of `0700` |
| 12 | Low / Hardening | TIFF Decoder | Unchecked integer arithmetic and missing per-block cap in `TiffSource::read_block` |

---

## Detailed Findings & Patches

### 1. Toplevel Capture Screen-Content Leak While Locked (High)
- **File**: `src/render/capture.rs` (`render_toplevel_captures`)
- **Cause**: Unlike output captures (`render_screencopy` and `render_capture_frames`), which receive lock-filtered elements from `compose_frame`, `render_toplevel_captures` rendered client toplevel surface trees directly without checking `state.session_lock.is_locked()`. A background screen-recording session could continue capturing live window contents while the session was locked.
- **Patch**: Added an early `state.session_lock.is_locked()` gate at the start of `render_toplevel_captures` that skips promoting waiting toplevel frames and fails any already-queued toplevel capture frames with `FailureReason::Unknown`.

### 2. IPC Session-Lock Bypass (High)
- **File**: `src/ipc/mod.rs` (`dispatch`, `allowed_while_locked`)
- **Cause**: `dispatch()` executed every IPC request regardless of lock state — including `Screenshot` (which runs `compose_capture_elements` and writes unlocked window pixels to disk), `Action` (arbitrary `exec`/`spawn`/`quit`), `Close`, `Focus`, and `State`.
- **Patch**: Added an `if state.session_lock.is_locked() && !allowed_while_locked(&request)` check at the top of `dispatch()` returning `Err("session is locked")`. Only safe read-only lock-screen queries (`Request::Cursor`, which already converts coordinates under lock, and `Request::Layout`) remain allowed while locked.

### 3. Unchecked Arithmetic Guarding `unsafe` SHM Buffer Copy (High)
- **File**: `src/render/capture.rs` (`copy_to_shm`)
- **Cause**: `copy_to_shm` computed `rows - 1`, cast signed `i32` `data.offset` and `data.stride` directly to `usize`, and evaluated `offset + stride * (rows - 1) + row_len` and `row_len * rows` using unchecked arithmetic before calling `unsafe { std::ptr::copy_nonoverlapping(...) }`. In release builds, wrapping arithmetic or `rows == 0` could bypass the `end > pool_len` bounds check.
- **Patch**: Validated `size.w > 0 && size.h > 0`, `data.offset >= 0`, and `data.stride >= 0`; converted all dimensions via `usize::try_from`; and computed `row_len`, `total_src`, and `end` exclusively with `checked_mul` and `checked_add`.

### 4. GTK4 FFI Undefined Behavior & Async Callback Lifecycle (Medium)
- **Files**: `src/gui/gtk_ffi.rs`, `src/gui/mod.rs`
- **Causes**:
  - `GtkTextIter` was declared as `#[repr(C)] struct GtkTextIter { _opaque: [u8; 80] }` (1-byte alignment), violating C ABI pointer-alignment requirements when passed to `gtk_text_buffer_get_start_iter` / `gtk_text_buffer_get_end_iter`.
  - `open_file_dialog` invoked an async callback capturing raw widget pointer `entry: *mut GtkWidget` with no `GCancellable` tied to the window lifecycle.
  - `GuiState.rebuild_callbacks` captured `Rc<GuiState>`, creating a reference cycle that prevented `GuiState` from dropping on window close.
- **Patches**:
  - Updated `GtkTextIter` to `#[repr(C, align(8))]` with `_opaque: [u64; 10]`.
  - Added `GCancellable` (`g_cancellable_new`, `g_cancellable_cancel`, `g_cancellable_is_cancelled`, `g_object_ref`) to `GuiState` and `open_file_dialog`; the callback now verifies `!cancelled` before touching widgets.
  - Connected the settings window's `"destroy"` signal to cancel pending file dialogs and clear `rebuild_callbacks`, breaking the `Rc` cycle.

### 5. Predictable Temp File & Permissive Mode in Settings Save (Medium)
- **File**: `src/gui/model.rs` (`SettingsModel::save`)
- **Cause**: `SettingsModel::save` used `std::fs::write` on a fixed `config.toml.tmp` path, which follows pre-existing symlinks, applies default umask (potentially exposing `[env]` values in `config.toml`), and races across concurrent saves.
- **Patch**: Switched `SettingsModel::save` to reuse `driftwm::session::write_private` with a PID-suffixed temp path (`config.toml.<pid>.tmp`), opening with `create_new(true)` and mode `0o600` before atomic rename.

### 6. Wayland Window & Workspace Actions Permitted While Locked (Medium)
- **File**: `src/handlers/mod.rs` (`ForeignToplevelHandler`, `ExtWorkspaceHandler`)
- **Cause**: `ForeignToplevelHandler` (`activate`, `close`, `set_fullscreen`, `unset_fullscreen`, `set_maximized`, `unset_maximized`) and `ExtWorkspaceHandler` (`workspace_activate`, `workspace_create`, `workspace_remove`) did not check `self.session_lock.is_locked()`.
- **Patch**: Added early returns when `self.session_lock.is_locked()` across all mutating methods on both handlers.

### 7. Locked Media-Key `Action::Exec` Restriction (Medium)
- **File**: `src/input/keyboard.rs` (`on_keyboard`)
- **Cause**: While locked, media/brightness keybindings permitted both `Action::Spawn` and `Action::Exec` via `sh -c`.
- **Patch**: Restricted locked media/brightness execution to `Action::Spawn` only, preventing interactive `Action::Exec` app launches while locked.

### 8. Client-Reachable Panics & Overflow Guards in `zwlr_screencopy` (Medium)
- **Files**: `src/protocols/screencopy.rs`, `src/render/capture.rs`
- **Cause**: `output.current_mode().unwrap()` and `queues.get_mut(manager).unwrap()` could panic the compositor on edge-case output/manager states; `CaptureOutputRegion` did not reject zero-area clamped rects or check stride multiplication overflow.
- **Patch**: Replaced `.unwrap()` calls with graceful failure (`frame.failed()` / early return), rejected zero-area regions after clamping/transform, and used checked `u32`/`i32` multiplication for stride validation.

### 9. Shell Interpolation in `nebulawm-session` (Medium)
- **File**: `resources/nebulawm-session`
- **Cause**: `exec "$SHELL" -l -c "$0 $@"` interpolated `$0` and `$@` directly into the `-c` command string, allowing word splitting or command injection if paths/arguments contain spaces or shell metacharacters.
- **Patch**: Passed `"$0"` and `"$@"` as positional arguments with separate safe invocations for `fish` (`exec "$SHELL" -l -c 'exec $argv' -- "$0" "$@"`) and POSIX shells (`exec "${SHELL:-/bin/sh}" -l -c 'exec "$@"' -- "$0" "$@"`).

### 10. Fail-Closed Security Context Checks (Low / Hardening)
- **Files**: `src/state/mod.rs` (`client_is_unrestricted`), `src/handlers/mod.rs` (`KeyboardShortcutsInhibitHandler::new_inhibitor`)
- **Cause**: Both checks defaulted to allowing privileged access (`is_none_or` / `unwrap_or(true)`) if a client lacked attached `ClientState`.
- **Patch**: Switched both to fail closed (`is_some_and(|d| !d.is_restricted)` and `unwrap_or(false)`).

### 11. IPC Socket Directory Permissions (Low / Hardening)
- **File**: `src/ipc/mod.rs` (`IpcServer::with_cap`)
- **Cause**: Creating the socket parent directory used `create_dir_all` (default umask `0755`) prior to `UnixListener::bind` + `chmod 0600`.
- **Patch**: Created missing parent directories with `DirBuilderExt::mode(0o700)` so non-owner local users cannot traverse the socket directory during bind.

### 12. Checked Arithmetic & Size Cap in Pyramidal TIFF Decoding (Low / Hardening)
- **File**: `src/render/tile_chunks_tiff.rs` (`TiffSource::read_block`)
- **Cause**: Unchecked `u32`/`usize` multiplication on TIFF header tile/image dimensions when computing block dimensions, tile indices, and buffer allocation size.
- **Patch**: Replaced arithmetic with checked/saturating operations and enforced `MAX_WHOLE_LOD_DIM` per block side before allocating.

---

## Remaining Architectural Notes (Informational)
- **Synchronous `cmd_screenshot` PNG encoding**: `Request::Screenshot` (`src/render/screenshot.rs`) still runs synchronously on the main compositor thread (capped at `16384×16384`, ~1 GiB max RGBA). Because the IPC socket is restricted to the owning user (`0600` inside a `0700` directory) and blocked while the session is locked, this is low-risk for normal single-user desktop sessions; moving PNG encoding onto a worker thread can be done as a future responsiveness improvement.
- **`IdleNotifierState` global filtering**: Pinned smithay (`4cf0b620`) exposes `IdleNotifierState::new` without a global client filter; idle notifications for sandboxed clients remain governed by smithay's default global visibility.

---

## Pass 2 — Comprehensive Audit & Patches (2026-12-15)

Scope: Full audit across `unsafe`/FFI, Wayland protocol handlers, session-lock isolation, rendering/blur/text/TIFF pipelines, IPC/persistence/startup environment, DRM/libseat backends, GTK4 settings GUI, and shell/packaging/extras scripts.

### Summary of Pass 2 Patched Vulnerabilities

| # | Severity | Area | Summary |
|---|----------|------|---------|
| 13 | High | Session Lock / DnD | Cross-client & lock-screen DnD grab hijack and arbitrary `dnd_icon` overlay over lock screen |
| 14 | High | Session Lock / IME | Mid-lock `zwp_input_method_v2.grab_keyboard` password interception & lockout |
| 15 | High | Session Lock / IPC & State | `Request::Subscribe` bypassed `dispatch()` lock check; `broadcast_state_event` and `write_state_file_if_dirty` streamed live window titles while locked |
| 16 | High | Blur / GPU OOM & Overflow | Unprivileged Wayland client GPU VRAM exhaustion & `i32` overflows in `ext-background-effect` blur |
| 17 | High | Text / Event-Loop DoS | Unbounded, unsanitized window titles caused `O(N log N)` `Shaping::Advanced` CPU freeze and multi-line `\n` truncation bypass |
| 18 | High | Concurrency / UB | `unsafe { std::env::set_var(...) }` and `sd_notify::notify(true, ...)` mutated `environ` after spawning background threads |
| 19 | High | Memory Safety / GTK4 GUI | Deterministic `SIGABRT` crash (`RefCell::borrow_mut` held across `match` scrutinee inside `extern "C"` callback) and missing `catch_unwind` FFI guards |
| 20 | High | Scripts / Local RCE | Bash arithmetic injection (code execution) and `/tmp` symlink overwrite in `extras/scripts/battery_notify.sh` |
| 21 | Medium | Session Lock / Screen Capture | Output captures (`zwlr_screencopy` & `ext-image-copy-capture`) not gated on `is_locked()`; missed `output.current_mode().unwrap()` panic & unvalidated DMA-BUF dimensions |
| 22 | Medium | Session Lock / XDG & Layers | Restricted clients could mutate fullscreen/fit/move/resize, mint `xdg_activation` tokens, or alter lock cursor while locked |
| 23 | Medium | Protocol Panics & Overflows | Client-reachable `.unwrap()` panics (`foreign_toplevel`, `virtual_keyboard`), `key + 8` `u32` overflow, `wl_region` `i32` overflows (`region.rs`, `compositor.rs`, `render/mod.rs`, `render/layers.rs`), non-ASCII UTF-8 `parse_color` panic, unclamped `blur_radius` shift overflow, and `suspended.rs` label overflow |
| 24 | Medium | Output Management | Unbounded `scale` OOM/CPU freeze (`decoration_scale`), cross-head `SetMode` confusion, `ClientId` collision on multi-bind, and missing lock gate |
| 25 | Medium | Protocol Queue DoS | Unbounded `pending_screencopies`, `pending_captures` (with destroyed-frame leak), and `ext_workspace` pending operation queues |
| 26 | Medium | Session Lock Lifecycle | Multi-monitor lock keyboard-focus stranding on output disconnect/surface destroy, stale idle inhibit while locked, and uncleaned transient lock state |
| 27 | Medium | GTK4 FFI Type Safety | `gtk_entry_set_placeholder_text` called on `GtkSearchEntry*` (invalid GTK4 cast), `g_signal_connect_data` return type, CSS provider ref leak, and `SettingsModel::set_path` panic |
| 28 | Medium | TIFF & Asset Loaders | Unpatched `TiffSource::read_whole_lod` overflows/2× peak RAM, 268M-tile synchronous hang (`1×1` tiles), `tile_chunks.rs` `i32` overflows, unbounded shader/image reads, and default-shader `.expect()` panics |
| 29 | Medium | Screenshot & IPC Hardening | World-readable (`0644`) screenshot temp files downgrading `StdoutCapture`'s `0600` mode, predictable temp names, `dpi_scale` floor, IPC batch write-timeout DoS, directory `0700` enforcement, and `WAYLAND_DISPLAY` socket path traversal |
| 30 | Medium | Scripts & Packaging | Unpatched shell interpolation in `resources/driftwm-session`; `package-fedora.sh` single-quote breakout, `0644` config mode, and root `rm -f` on user path; `spotlight.sh` `sh -c` on `.desktop` `Exec=`; `wvkbd-toggle.sh` `/tmp` PID signaling; `Network.qml` Wi-Fi password in `/proc/<pid>/cmdline` and SSID injection |
| 31 | Low / Hardening | Session / Persistence | Bounded `session.json` read (4 MiB) & entry count cap (512), temp-file cleanup on `write_private` error, `0700` parent dirs, and PID-suffixed runtime state temp file |
| 32 | Low / Hardening | Backend & Subprocesses | Libseat `session.close` on skipped candidate GPUs, `gamma.rs` `len <= 1` divide-by-zero guard, `/bin/sh` + `NOTIFY_SOCKET` stripping + `prepare_child` on startup subprocesses |
| 33 | Low / Hardening | Lock Defense-in-Depth | Clipboard/primary-selection focus cleared while locked, `GammaControlHandler::set_gamma` blocked while locked, VT-switch keypress intercepted while locked, and `decorations.rs` negative-`px` scanline guard |

---

### Detailed Pass 2 Findings & Patches

#### 13. Cross-Client & Lock-Screen DnD Grab Hijack + Arbitrary Lock Overlay (High)
- **Files**: `src/handlers/mod.rs` (`WaylandDndGrabHandler::dnd_requested`, `SessionLockHandler::lock`), `src/render/cursor.rs` (`build_cursor_elements`)
- **Cause**: `dnd_requested` did not check `session_lock.is_locked()`, did not reject compositor grabs (`start_data.focus.is_none()`), and did not verify `icon` belonged to the focused client. Combined with `build_cursor_elements` rendering `state.dnd_icon` unconditionally over the lock surface, a background/restricted client guessing a sequential click serial could hijack grabs and render an arbitrary surface over the lock screen.
- **Patch**: Rejected `dnd_requested` (calling `source.cancel()`) whenever locked, when `start_data.focus` is `None`, or when `dnd_icon` does not match `focus.0.same_client_as(...)`. Cleared `self.dnd_icon = None` on lock and gated `dnd_icon` rendering in `cursor.rs` on `!state.session_lock.is_locked()`.

#### 14. Mid-Lock `zwp_input_method_v2.grab_keyboard` Interception & Lockout (High)
- **File**: `src/input/keyboard.rs` (`on_keyboard`)
- **Cause**: Smithay allows an unrestricted IME client to install an `InputMethodKeyboardGrab` after the session locks without a compositor rejection hook, capturing typed lock-screen passwords or preventing unlock.
- **Patch**: Added a guard in the locked branch of `on_keyboard`: if `keyboard.is_grabbed() && self.popup_grab.is_none()`, immediately call `keyboard.unset_grab(self)` before forwarding input.

#### 15. IPC `Subscribe` Session-Lock Bypass & Live Locked State Leak (High)
- **Files**: `src/ipc/mod.rs` (`serve_connection`, `subscribe`, `broadcast_state_event`), `src/state/persistence.rs` (`write_state_file_if_dirty`)
- **Cause**: `serve_connection()` handled `Request::Subscribe` before `dispatch()`, bypassing patch #2 and immediately emitting `Event::State(state_info(state))` with live window titles, `app_id`s, and PIDs. `broadcast_state_event()` and `write_state_file_if_dirty()` also ran unconditionally while locked.
- **Patch**: Rejected `Request::Subscribe` with `Err("session is locked")` while locked in both `serve_connection()` and `subscribe()`, and gated `broadcast_state_event()` and `write_state_file_if_dirty()` on `!session_lock.is_locked()`.

#### 16. GPU VRAM Exhaustion & `i32` Overflows in `ext-background-effect` Blur (High)
- **Files**: `src/render/blur.rs` (`pad_extent`, `padded_rect`, `blur_pad`, `quantized_extent`, `blur_pass`, `render_blur`), `src/config/parse_helpers.rs` (`parse_effects_config`)
- **Cause**: `BlurCache` allocated up to four full-size RGBA8 textures directly from client-controlled geometry without capping dimensions or pixel area (allowing multi-GiB VRAM exhaustion via `wp_viewport`), and `quantized_extent`/`pad_extent`/`blur_pad`/`blur_pass` used unchecked arithmetic and unclamped shift counts.
- **Patch**: Capped per-window blur texture dimensions (`output_size.max().clamp(4096, 8192)`) and pixel area (`max(2× output area, 4096²)`), clamped `effects.blur_radius` to `0..=16`, guarded mip shift counts (`<= 30`), and switched `pad_extent`/`padded_rect`/`quantized_extent` to checked/saturating math.

#### 17. Main-Thread CPU Exhaustion & Multi-Line Bypass via Untrusted Window Titles (High)
- **Files**: `src/text.rs` (`sanitize_single_line`, `measure`, `fit_text`), `src/decorations.rs` (`WindowDecoration::update`, `draw_line`)
- **Cause**: Raw client titles (including large XWayland `WM_NAME` strings) ran `O(N log N)` `Shaping::Advanced` binary search synchronously on the main render thread, and embedded `\n` newlines bypassed single-line width truncation.
- **Patch**: Added `sanitize_single_line` capping single-line UI text to `512` characters and stripping/replacing control/newline characters before storing in `WindowDecoration` or shaping in `measure`/`fit_text`. Also guarded `draw_line` against negative `px`/`py` scanline wrap.

#### 18. Multi-Threaded `environ` Data Race / UB at Startup (High)
- **Files**: `src/main.rs`, `src/state/reload.rs`, `src/state/mod.rs`, `src/xwayland.rs`
- **Cause**: `main.rs` executed `unsafe { std::env::set_var(...) }` and `sd_notify::notify(true, ...)` (which calls `unsetenv`) after spawning background threads (`driftwm-font-warm`, `driftwm-desktop-entry-warm`, and backend threads) that concurrently read `environ` via `getenv`/`var_os`.
- **Patch**: Removed all post-thread `std::env::set_var` calls (propagating `WAYLAND_DISPLAY` and `XDG_SESSION_*` exclusively via `data.config.child_env` and explicit `Command::envs(...)`, preserved across config reloads in `src/state/reload.rs`), switched to `sd_notify::notify(false, ...)`, and stripped `NOTIFY_SOCKET` on spawned child processes.

#### 19. Deterministic `SIGABRT` Crash & Unprotected FFI Trampolines in GTK4 Settings GUI (High)
- **Files**: `src/gui/mod.rs` (`apply_kb_btn`), `src/gui/gtk_ffi.rs` (`trampoline_*`, `connect_*`)
- **Cause**: `match st.model.borrow_mut().set_keybinding(&combo, &act)` held the `RefMut` borrow across the entire `match` block; on `Ok(())`, `populate_keybindings_list(&st)` called `st.model.borrow()`, panicking across an `extern "C"` boundary (`SIGABRT`).
- **Patch**: Bound `let result = st.model.borrow_mut().set_keybinding(&combo, &act);` before matching so the mutable borrow drops first, wrapped all GTK `extern "C"` trampolines in `std::panic::catch_unwind`, fixed `g_signal_connect_data` return type to `c_ulong`, and reclaimed boxed closures if signal connection returns `0`.

#### 20. Local Code Execution & Symlink Overwrite in `extras/scripts/battery_notify.sh` (High)
- **File**: `extras/scripts/battery_notify.sh`
- **Cause**: Stored cooldown timestamps in a predictable `/tmp/driftwm-battery-notify` directory and evaluated file contents inside Bash `$((now - last))` arithmetic expansion (allowing arbitrary command execution by another local user) as well as symlink-following writes.
- **Patch**: Removed all `/tmp` file usage and stored cooldown timestamps directly in shell variables (`LAST_LOW`, `LAST_CRITICAL`) inside the daemon loop.

#### 21. Output Screen Capture Lock Gate, Mode `.unwrap()` Panic & DMA-BUF Validation (Medium)
- **Files**: `src/render/capture.rs` (`render_screencopy`, `render_capture_frames`, `render_toplevel_captures`)
- **Cause**: `render_screencopy` and `render_capture_frames` did not gate on `state.session_lock.is_locked()`, leaking unlocked frames during `Pending` and lock-screen activity while `Locked`. `render_capture_frames` also retained an unchecked `output.current_mode().unwrap()`, skipped `!frame.is_alive()` checks, and did not verify `dmabuf.size() == capture.buffer_size`.
- **Patch**: Added early `state.session_lock.is_locked()` gates failing/dropping queued output captures, replaced `output.current_mode().unwrap()` with graceful failure, skipped dead frames, and validated `dmabuf.size() == capture.buffer_size` (returning `FailureReason::BufferConstraints` on mismatch).

#### 22. Locked Session State Mutations via XDG Shell, Activation & Layer Shell (Medium)
- **Files**: `src/handlers/xdg_shell.rs`, `src/handlers/mod.rs` (`XdgActivationHandler`), `src/handlers/compositor.rs`, `src/handlers/layer_shell.rs`
- **Cause**: Restricted clients could invoke `fullscreen_request`, `maximize_request`, `move_request`, `resize_request`, `xdg_activation_v1`, or map new windows/layers while locked to overwrite camera/zoom, steal post-unlock focus, or change the lock-screen cursor.
- **Patch**: Guarded all window state/grab requests (`fullscreen`/`unfullscreen`/`maximize`/`unmaximize` send an unchanged configure; `move`/`resize` no-op), rejected `XdgActivationHandler::{token_created, request_activation}` while locked, and suppressed first-commit focus/navigation/cursor mutations while locked.

#### 23. Client-Reachable Panics & Unchecked Integer Overflows (Medium)
- **Files**: `src/protocols/foreign_toplevel.rs`, `src/protocols/virtual_keyboard.rs`, `src/region.rs`, `src/handlers/compositor.rs`, `src/render/mod.rs`, `src/render/layers.rs`, `src/config/parse_helpers.rs`, `src/render/suspended.rs`, `src/state/reload.rs`, `src/ipc/mod.rs`
- **Patches**:
  - Replaced `.unwrap()` in `foreign_toplevel.rs:328` (`create_resource`) and `virtual_keyboard.rs:578` (`Seat::from_resource`) with graceful early returns.
  - Replaced `key + 8` in `virtual_keyboard.rs:278` with `key.checked_add(8)`.
  - Rewrote `region::decompose` in `i64` filtering `w <= 0 || h <= 0`, and hardened blur-region projection (`render/mod.rs`, `render/layers.rs`) and `opaque_region` corner subtraction (`compositor.rs`) with overflow-safe arithmetic.
  - Added `hex.is_ascii()` check in `parse_color()` preventing panics on multi-byte UTF-8 strings (e.g. `#€€`).
  - Clamped `suspended.rs` label dimensions to `4096` with checked byte-size math, clamped `zoom_fit_padding` in `resolve_screenshot_region`, and used checked/clamped mHz conversion in `apply_output_rules_after_reload`.

#### 24. `wlr-output-management` Hardening (Medium)
- **Files**: `src/protocols/output_management.rs`, `src/handlers/mod.rs` (`OutputManagementHandler::apply_output_config`)
- **Cause**: Unbounded `scale` allowed setting `decoration_scale = 1000` (1 GiB/window OOM), `SetMode` lacked head ownership checks, `clients` keyed by `ClientId` collided on multi-bind, and output changes were accepted while locked.
- **Patch**: Enforced `scale.is_finite() && (0.25..=10.0).contains(&scale)` across `SetScale`/`Test`/`apply_output_config`, verified `mode_data.output_name == *output_name` in `SetMode`, keyed `OutputManagementState::clients` by `ZwlrOutputManagerV1`, and rejected `apply_output_config` while locked.

#### 25. Unbounded Protocol Capture & Workspace Queues (Medium)
- **Files**: `src/handlers/mod.rs` (`ScreencopyHandler`, `ImageCopyCaptureHandler`), `src/protocols/ext_workspace.rs`
- **Patch**: Capped `pending_screencopies` and `pending_captures` at `64` (pruning dead frames and rejecting while locked), and capped `ext_workspace` pending operations (`256`) and workspace name lengths (`256` bytes).

#### 26. Session-Lock Lifecycle Hardening (Medium)
- **Files**: `src/state/output.rs`, `src/handlers/compositor.rs`, `src/state/mod.rs`, `src/handlers/mod.rs`
- **Patch**: Refocused a surviving lock surface via `focus_lock_surface()` when a lock surface's output disconnects or `wl_surface` is destroyed; forced `is_inhibited = false` in `refresh_idle_inhibit()` while locked; cleared `dnd_icon`, `pointer_pen`, `click_navigate`, and `pick` on lock entry.

#### 27. GTK4 FFI Type Safety & Config Model Robustness (Medium)
- **Files**: `src/gui/gtk_ffi.rs`, `src/gui/mod.rs`, `src/gui/model.rs`
- **Patch**: Declared and called `gtk_search_entry_set_placeholder_text` for `GtkSearchEntry*` (replacing the invalid `gtk_entry_set_placeholder_text` call), `g_object_unref`'d `gtk_css_provider_new()`, created config parent directories with `0o700`, and replaced `.expect(...)` in `SettingsModel::set_path` with safe table replacement.

#### 28. Pyramidal TIFF & Asset Loading Hardening (Medium)
- **Files**: `src/render/tile_chunks_tiff.rs`, `src/render/tile_chunks.rs`, `src/render/background.rs`, `src/render/capture_background.rs`
- **Patch**: Hardened `TiffSource::read_whole_lod` with `MAX_WHOLE_LOD_DIM`, checked arithmetic, and direct RGBA8 assembly (eliminating 2× peak RAM); enforced `MAX_TILES_PER_READ = 4096` in both `read_block` and `read_whole_lod` to block 268M-tile synchronous hangs; rejected `image_dims > i32::MAX` and used `checked_mul` in `tile_chunks.rs`; added bounded regular-file shader reads (`1 MiB`) and bounded `ImageReader` decoding (`16384²`, `256 MiB`); replaced default-shader `.expect()` panics with graceful error handling.

#### 29. Screenshot Privacy & IPC Socket/Framing Hardening (Medium)
- **Files**: `src/render/screenshot.rs`, `src/ipc/mod.rs`, `src/ipc/protocol.rs`, `src/ipc/client.rs`
- **Patch**: Created screenshot temp files with `.mode(0o600)` and randomized nonces + retry loop, enforced `dpi_scale >= 0.01`, created `$XDG_RUNTIME_DIR/driftwm` with `0o700` across server and client (and enforced `set_permissions(0o700)` on existing dirs), shared a single `WRITE_TIMEOUT` batch deadline across pipelined commands in `serve_connection`, reduced `MAX_CONNECTIONS` (`128`) and `MAX_COMMAND_SIZE` (`256 KiB`), and rejected path traversal characters (`/`, `\`, `..`, `\0`) in `socket_path()`.

#### 30. Shell, Packaging & Extras Script Fixes (Medium)
- **Files**: `resources/driftwm-session`, `package-fedora.sh`, `extras/scripts/spotlight.sh`, `extras/waybar/wvkbd-toggle.sh`, `extras/quickshell/Network.qml`
- **Patches**:
  - Applied positional-argument login-shell `exec` quoting to `resources/driftwm-session`.
  - Fixed single-quote breakout (`bash -c 'cd -- "$1" ...' _ "$BUNDLE_DIR/source"`), enforced `0600` on installed/backed-up `config.toml`, and wrapped `--uninstall` user binary removal in `run_as_user` in `package-fedora.sh`.
  - Eliminated unquoted directory expansion, `awk -v` backslash interpretation, and `sh -c` execution of `.desktop` `Exec=` strings (using `gtk-launch` / safe `shlex`+`execvp`) in `extras/scripts/spotlight.sh`.
  - Removed `/tmp/wvkbd.pid` fallback and added numeric PID + `/proc/<pid>/comm` verification before signaling in `extras/waybar/wvkbd-toggle.sh`.
  - Switched `extras/quickshell/Network.qml` to escaped `nmcli -t -e yes` with ASCII `0x1e` delimiters, validated BSSIDs/UUIDs instead of raw SSID positional args, and passed Wi-Fi passphrases over stdin (`nmcli --ask`) while clearing `password.text` immediately.

#### 31–33. Persistence, Backend & Defense-in-Depth Hardening (Low)
- **Files**: `src/session.rs`, `src/state/session_store.rs`, `src/state/persistence.rs`, `src/backend/udev.rs`, `src/backend/gamma.rs`, `src/handlers/mod.rs`, `src/input/keyboard.rs`, `src/state/mod.rs`, `src/xwayland.rs`
- **Patches**:
  - Capped `session::read` at 4 MiB (regular file only) and `load_session` at 512 entries; cleaned up `tmp` on error in `write_private`; created parent dirs `0o700` and used PID-suffixed `state.<pid>.tmp`.
  - Closed skipped candidate GPU FDs via `session.close(...)` in `backend/udev.rs` and guarded `len <= 1` in `backend/gamma.rs`.
  - Cleared `data_device`/`primary_selection` focus while locked, blocked `GammaControlHandler::set_gamma` while locked, returned `FilterResult::Intercept(None)` on locked VT switches, used `/bin/sh` in `spawn_command`, and attached `prepare_child` to startup subprocess helpers.

---

## Verification

### Pass 1 (2026-12-11)
- Added regression tests covering locked IPC rejection, `ForeignToplevelHandler` / `ExtWorkspaceHandler` lock no-ops (`src/tests/session_lock.rs`), `SettingsModel::save` `0o600` permissions (`src/gui/model.rs`), and `GtkTextIter` size/alignment (`src/gui/gtk_ffi.rs`).

### Pass 2 (2026-12-15)
- Added regression tests covering:
  - Locked IPC `Request::Subscribe` rejection over a live Unix socket (`src/tests/session_lock.rs::ipc_subscribe_is_rejected_while_locked`).
  - `OutputManagementHandler::apply_output_config` scale bounds & lock rejection and locked `xdg_activation` token rejection (`src/tests/session_lock.rs::output_management_and_activation_are_hardened_and_blocked_while_locked`).
  - Overflow-safe `region::decompose` on extreme/non-positive rectangles (`src/region.rs`).
  - Control-character sanitization & length cap in `text::sanitize_single_line` (`src/text.rs`).
  - Non-ASCII UTF-8 color string safety (`#€€`) and `effects.blur_radius` clamping (`tests/config_toml_test.rs`).
  - `WAYLAND_DISPLAY` path-traversal rejection in `ipc::protocol::socket_path` (`src/ipc/protocol.rs`).
  - Non-table intermediate recovery in `SettingsModel::set_path` (`src/gui/model.rs`).
- Verified all checks:
  - `sh -n` / `bash -n` syntax validation on all 6 shell scripts: **passed**.
  - `cargo fmt --check`: **passed**.
  - `cargo clippy --all-targets`: **0 errors**, **0 warnings** in modified code.
  - `cargo test --lib`: **381 passed, 0 failed**.
  - `cargo test --test config_toml_test`: **59 passed, 0 failed**.
  - `cargo test --bin nebulawm -- session_lock gui:: ipc_ capture_pixels ext_workspace screenshot_write blur_pixels`: **119 passed, 0 failed**.
  - `cargo test --bin nebulawm -- --include-ignored capture_pixels blur_pixels screenshot_write`: **17 passed, 0 failed** (real Mesa surfaceless EGL pixel tests).
