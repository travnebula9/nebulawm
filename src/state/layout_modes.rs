//! Compositor policy for NebulaWM's four switchable layout modes:
//! - [`LayoutMode::Canvas`]: Unbounded 2D plane (DriftWM).
//! - [`LayoutMode::Scrolling`]: Horizontal scrollable tiling strip of columns (Niri).
//! - [`LayoutMode::Tiling`]: Master-stack dynamic viewport tiling (Hyprland / DWM).
//! - [`LayoutMode::Monocle`]: Full-viewport stacked deck (Hyprland Monocle).

use smithay::{
    desktop::Window,
    reexports::wayland_server::Resource,
    utils::{Logical, Point, Size},
    wayland::seat::WaylandFocus,
};

use driftwm::config::Direction;
use driftwm::layout::modes::{
    LayoutMode, LayoutModeTarget, ScrollingColumn, TiledPlacement, compute_monocle_layout,
    compute_scrolling_layout, compute_tiling_layout, next_preset_width,
    scrolling_camera_x_for_column,
};
use driftwm::stage::ElementId;
use driftwm::window_ext::WindowExt;

use super::{DriftWm, StageWindow, ZoomAnimationAnchor, output_state};

impl DriftWm {
    /// Whether `window` is eligible to participate in the tiled Scrolling or
    /// Monocle layout (live client window, not pinned/floating, not fullscreen,
    /// not a widget, and not a child/modal dialog).
    pub fn is_tileable_window(&self, window: &Window) -> bool {
        let Some(wl_surface) = window.wl_surface() else {
            return false;
        };
        if !wl_surface.is_alive() {
            return false;
        }
        if self.is_pinned(window)
            || self.is_window_fullscreen(window)
            || window.is_widget()
            || window.parent_surface().is_some()
            || self.hidden_by_deferred_adopt(&StageWindow::Client(window.clone()))
        {
            return false;
        }
        true
    }

    /// Snapshot `window`'s current canvas position and size into
    /// `saved_canvas_rects` if not already recorded, so returning to
    /// [`LayoutMode::Canvas`] restores its original 2D canvas placement.
    fn snapshot_canvas_rect_if_needed(&mut self, window: &Window) {
        let Some(id) = self.stage.id_of(window) else {
            return;
        };
        if self.saved_canvas_rects.contains_key(&id) {
            return;
        }
        let Some(pos) = self.stage.position_of(window) else {
            return;
        };
        let size = self
            .stage
            .restore_size(window)
            .unwrap_or_else(|| super::configured_window_size(window));
        self.saved_canvas_rects.insert(id, (pos, size));
    }

    /// Reconcile `self.scrolling_columns` with the currently mapped tileable
    /// windows on the stage.
    pub fn reconcile_scrolling_columns(&mut self) {
        let eligible: Vec<(ElementId, Window)> = self
            .stage
            .windows()
            .filter_map(|sw| sw.client())
            .filter(|w| self.is_tileable_window(w))
            .filter_map(|w| self.stage.id_of(w).map(|id| (id, w.clone())))
            .collect();

        let eligible_ids: std::collections::HashSet<ElementId> =
            eligible.iter().map(|(id, _)| *id).collect();

        // Purge removed/ineligible windows from existing columns
        for col in &mut self.scrolling_columns {
            col.windows.retain(|id| eligible_ids.contains(id));
        }
        self.scrolling_columns.retain(|col| !col.windows.is_empty());

        // Find focused window's column index so new windows insert beside it (Niri behavior)
        let focused_id = self.focused_window().and_then(|w| self.stage.id_of(&w));

        for (id, win) in eligible {
            let already_in_strip = self
                .scrolling_columns
                .iter()
                .any(|col| col.windows.contains(&id));
            if !already_in_strip {
                self.snapshot_canvas_rect_if_needed(&win);
                let insert_idx = focused_id
                    .and_then(|fid| {
                        self.scrolling_columns
                            .iter()
                            .position(|col| col.windows.contains(&fid))
                            .map(|idx| idx + 1)
                    })
                    .unwrap_or(self.scrolling_columns.len());
                self.scrolling_columns
                    .insert(insert_idx, ScrollingColumn::single(id));
            }
        }
    }

    /// Switch the active layout mode (`Canvas`, `Scrolling`, or `Monocle`).
    pub fn set_layout_mode(&mut self, target: LayoutModeTarget) {
        let new_mode = target.resolve(self.layout_mode);
        if new_mode == self.layout_mode {
            return;
        }
        let old_mode = self.layout_mode;
        tracing::info!(
            "Switching layout mode: {} -> {}",
            old_mode.as_str(),
            new_mode.as_str()
        );

        // Leaving Canvas mode: snapshot all tileable window rects and camera/zoom
        if old_mode == LayoutMode::Canvas {
            let windows: Vec<Window> = self
                .stage
                .windows()
                .filter_map(|sw| sw.client().cloned())
                .filter(|w| self.is_tileable_window(w))
                .collect();
            for w in &windows {
                self.snapshot_canvas_rect_if_needed(w);
            }
            if let Some(output) = self.active_output() {
                let os = output_state(&output);
                self.saved_canvas_camera = Some((os.camera, os.zoom));
            }
        }

        self.layout_mode = new_mode;

        if new_mode == LayoutMode::Canvas {
            self.restore_canvas_layout();
        } else {
            self.sync_active_layout(true);
        }
        self.mark_all_dirty();
    }

    /// Restore all windows and the viewport camera to their saved 2D canvas
    /// positions when returning to [`LayoutMode::Canvas`].
    fn restore_canvas_layout(&mut self) {
        let saved: Vec<(ElementId, (Point<i32, Logical>, Size<i32, Logical>))> =
            self.saved_canvas_rects.drain().collect();

        for (id, (pos, size)) in saved {
            let Some(window) = self
                .stage
                .window_by_id(id)
                .and_then(|sw| sw.client().cloned())
            else {
                continue;
            };
            if self.is_pinned(&window) || self.is_window_fullscreen(&window) {
                continue;
            }
            self.drop_owed_recenter(&window);
            self.animate_window_geometry(&window, size, Some(pos));
            self.send_size_configure(&window, size);
            self.stage
                .set_position(&StageWindow::Client(window.clone()), pos);
            self.stage.clear_fit(&window);
            self.stage.clear_fill(&window);
            self.refresh_stable_snap_rect(&StageWindow::Client(window));
        }

        if let Some((saved_cam, saved_zoom)) = self.saved_canvas_camera.take()
            && let Some(output) = self.active_output()
        {
            let usable_center = self.usable_center_screen_on(&output);
            let mut os = output_state(&output);
            os.momentum.stop();
            os.camera_target = Some(saved_cam);
            os.zoom_target = Some(saved_zoom);
            os.zoom_animation_anchor = Some(ZoomAnimationAnchor {
                canvas: Point::from((
                    saved_cam.x + usable_center.x / saved_zoom,
                    saved_cam.y + usable_center.y / saved_zoom,
                )),
                screen: usable_center,
            });
        }
    }

    /// Apply a list of computed [`TiledPlacement`] frame rects to the stage.
    fn apply_tiled_placements(&mut self, placements: &[TiledPlacement]) {
        for p in placements {
            let Some(window) = self
                .stage
                .window_by_id(p.id)
                .and_then(|sw| sw.client().cloned())
            else {
                continue;
            };
            let chrome = self.element_chrome(&window);
            let frame_size = Size::from((p.frame_w, p.frame_h));
            let content_size = chrome.content_size(frame_size);
            let content_size = Size::from((content_size.w.max(50), content_size.h.max(50)));
            let content_loc = chrome.content_loc(Point::from((p.frame_x, p.frame_y)));

            self.drop_owed_recenter(&window);
            self.animate_window_geometry(&window, content_size, Some(content_loc));
            self.send_size_configure(&window, content_size);
            self.stage
                .set_position(&StageWindow::Client(window.clone()), content_loc);
            self.stage.clear_fit(&window);
            self.stage.clear_fill(&window);
            if let Some(wl_surface) = window.wl_surface() {
                let bar = self.window_ssd_bar(&window);
                let bw = self.window_border_width(&wl_surface);
                let snap_rect = super::fit::snap_rect_at(content_loc, content_size, bar, bw);
                self.stable_snap_rects.insert(wl_surface.id(), snap_rect);
            }
        }
    }

    /// Recompute and apply the active layout mode (`Scrolling`, `Tiling`, or `Monocle`).
    /// No-op when in `Canvas` mode.
    pub fn sync_active_layout(&mut self, center_focused: bool) {
        match self.layout_mode {
            LayoutMode::Canvas => {}
            LayoutMode::Scrolling => {
                self.reconcile_scrolling_columns();
                let usable = self.get_usable_area();
                let outer_gap = self.config.snap_outer_gap.round() as i32;
                let snap_gap = self.config.snap_gap.round() as i32;

                let placements = compute_scrolling_layout(
                    &self.scrolling_columns,
                    usable.size.w,
                    usable.size.h,
                    usable.loc.y,
                    outer_gap,
                    snap_gap,
                );
                self.apply_tiled_placements(&placements);

                let focused_id = self
                    .focused_window()
                    .and_then(|w| self.stage.id_of(&w))
                    .or_else(|| {
                        self.scrolling_columns
                            .first()
                            .and_then(|c| c.windows.first().copied())
                    });

                let Some(output) = self.active_output() else {
                    return;
                };
                let current_cam_x = {
                    let os = output_state(&output);
                    os.camera_target.unwrap_or(os.camera).x
                };

                let target_cam_x = focused_id
                    .and_then(|fid| {
                        let col = self
                            .scrolling_columns
                            .iter()
                            .find(|c| c.windows.contains(&fid))?;
                        scrolling_camera_x_for_column(
                            &placements,
                            &col.windows,
                            current_cam_x,
                            usable.loc.x,
                            usable.size.w,
                            outer_gap,
                            center_focused,
                        )
                    })
                    .unwrap_or(0.0);

                let usable_center = self.usable_center_screen_on(&output);
                let target_cam = Point::from((target_cam_x, 0.0));
                let mut os = output_state(&output);
                os.momentum.stop();
                os.camera_target = Some(target_cam);
                os.zoom_target = Some(1.0);
                os.zoom_animation_anchor = Some(ZoomAnimationAnchor {
                    canvas: Point::from((
                        target_cam.x + usable_center.x,
                        target_cam.y + usable_center.y,
                    )),
                    screen: usable_center,
                });
            }
            LayoutMode::Tiling => {
                self.reconcile_scrolling_columns();
                let usable = self.get_usable_area();
                let outer_gap = self.config.snap_outer_gap.round() as i32;
                let snap_gap = self.config.snap_gap.round() as i32;

                let ids: Vec<ElementId> = self
                    .scrolling_columns
                    .iter()
                    .flat_map(|col| col.windows.iter().copied())
                    .collect();
                let master_fraction = self
                    .scrolling_columns
                    .first()
                    .map(|col| col.width_fraction)
                    .unwrap_or(0.5);

                let placements = compute_tiling_layout(
                    &ids,
                    master_fraction,
                    usable.loc.x,
                    usable.loc.y,
                    usable.size.w,
                    usable.size.h,
                    outer_gap,
                    snap_gap,
                );
                self.apply_tiled_placements(&placements);

                if let Some(output) = self.active_output() {
                    let usable_center = self.usable_center_screen_on(&output);
                    let target_cam = Point::from((0.0, 0.0));
                    let mut os = output_state(&output);
                    os.momentum.stop();
                    os.camera_target = Some(target_cam);
                    os.zoom_target = Some(1.0);
                    os.zoom_animation_anchor = Some(ZoomAnimationAnchor {
                        canvas: usable_center,
                        screen: usable_center,
                    });
                }
            }
            LayoutMode::Monocle => {
                self.reconcile_scrolling_columns();
                let usable = self.get_usable_area();
                let outer_gap = self.config.snap_outer_gap.round() as i32;

                let ids: Vec<ElementId> = self
                    .stage
                    .windows()
                    .filter_map(|sw| sw.client())
                    .filter(|w| self.is_tileable_window(w))
                    .filter_map(|w| self.stage.id_of(w))
                    .collect();

                let placements = compute_monocle_layout(
                    &ids,
                    0,
                    0,
                    usable.loc.x,
                    usable.loc.y,
                    usable.size.w,
                    usable.size.h,
                    outer_gap,
                );
                self.apply_tiled_placements(&placements);

                if let Some(focused) = self.focused_window()
                    && self.is_tileable_window(&focused)
                {
                    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
                    self.raise_and_focus(&focused, serial);
                }

                if let Some(output) = self.active_output() {
                    let usable_center = self.usable_center_screen_on(&output);
                    let target_cam = Point::from((0.0, 0.0));
                    let mut os = output_state(&output);
                    os.momentum.stop();
                    os.camera_target = Some(target_cam);
                    os.zoom_target = Some(1.0);
                    os.zoom_animation_anchor = Some(ZoomAnimationAnchor {
                        canvas: usable_center,
                        screen: usable_center,
                    });
                }
            }
        }
    }

    /// Directional focus handler for `Scrolling`, `Tiling`, and `Monocle` modes.
    /// Returns `true` if handled by the active tiled layout mode, or `false`
    /// if `Canvas` mode should run its normal cone search.
    pub fn layout_focus_direction(&mut self, dir: &Direction) -> bool {
        match self.layout_mode {
            LayoutMode::Canvas => false,
            LayoutMode::Scrolling => {
                self.reconcile_scrolling_columns();
                if self.scrolling_columns.is_empty() {
                    return true;
                }
                let focused_id = self.focused_window().and_then(|w| self.stage.id_of(&w));
                let pos = focused_id.and_then(|fid| {
                    self.scrolling_columns
                        .iter()
                        .enumerate()
                        .find_map(|(ci, col)| {
                            col.windows
                                .iter()
                                .position(|&id| id == fid)
                                .map(|ri| (ci, ri))
                        })
                });

                let target_id = match (pos, dir) {
                    (Some((ci, ri)), Direction::Left) => {
                        if ci > 0 {
                            let prev_col = &self.scrolling_columns[ci - 1];
                            prev_col
                                .windows
                                .get(ri.min(prev_col.windows.len().saturating_sub(1)))
                                .copied()
                        } else {
                            None
                        }
                    }
                    (Some((ci, ri)), Direction::Right) => {
                        if ci + 1 < self.scrolling_columns.len() {
                            let next_col = &self.scrolling_columns[ci + 1];
                            next_col
                                .windows
                                .get(ri.min(next_col.windows.len().saturating_sub(1)))
                                .copied()
                        } else {
                            None
                        }
                    }
                    (Some((ci, ri)), Direction::Up) => {
                        if ri > 0 {
                            self.scrolling_columns[ci].windows.get(ri - 1).copied()
                        } else {
                            None
                        }
                    }
                    (Some((ci, ri)), Direction::Down) => {
                        let col = &self.scrolling_columns[ci];
                        if ri + 1 < col.windows.len() {
                            col.windows.get(ri + 1).copied()
                        } else {
                            None
                        }
                    }
                    (None, _) => self
                        .scrolling_columns
                        .first()
                        .and_then(|c| c.windows.first().copied()),
                    _ => None,
                };

                if let Some(tid) = target_id
                    && let Some(win) = self
                        .stage
                        .window_by_id(tid)
                        .and_then(|sw| sw.client().cloned())
                {
                    let serial = smithay::utils::SERIAL_COUNTER.next_serial();
                    self.raise_and_focus(&win, serial);
                    self.hover_follows_camera = false;
                    self.sync_active_layout(false);
                }
                true
            }
            LayoutMode::Tiling => {
                self.reconcile_scrolling_columns();
                let mut tileable: Vec<Window> = Vec::new();
                for col in &self.scrolling_columns {
                    for &id in &col.windows {
                        if let Some(w) = self
                            .stage
                            .window_by_id(id)
                            .and_then(|sw| sw.client().cloned())
                            && self.is_tileable_window(&w)
                        {
                            tileable.push(w);
                        }
                    }
                }
                if tileable.is_empty() {
                    return true;
                }
                let cur_idx = self
                    .focused_window()
                    .and_then(|fw| tileable.iter().position(|w| *w == fw))
                    .unwrap_or(0);
                let next_idx = if tileable.len() <= 1 {
                    0
                } else {
                    match dir {
                        Direction::Left => 0,
                        Direction::Right => {
                            if cur_idx == 0 {
                                1
                            } else {
                                cur_idx
                            }
                        }
                        Direction::Up => (cur_idx + tileable.len() - 1) % tileable.len(),
                        _ => (cur_idx + 1) % tileable.len(),
                    }
                };
                let target = tileable[next_idx].clone();
                let serial = smithay::utils::SERIAL_COUNTER.next_serial();
                self.raise_and_focus(&target, serial);
                self.hover_follows_camera = false;
                true
            }
            LayoutMode::Monocle => {
                let mut tileable: Vec<Window> = Vec::new();
                for col in &self.scrolling_columns {
                    for &id in &col.windows {
                        if let Some(w) = self
                            .stage
                            .window_by_id(id)
                            .and_then(|sw| sw.client().cloned())
                            && self.is_tileable_window(&w)
                        {
                            tileable.push(w);
                        }
                    }
                }
                if tileable.is_empty() {
                    return true;
                }
                let cur_idx = self
                    .focused_window()
                    .and_then(|fw| tileable.iter().position(|w| *w == fw))
                    .unwrap_or(0);
                let next_idx = match dir {
                    Direction::Left | Direction::Up => {
                        (cur_idx + tileable.len() - 1) % tileable.len()
                    }
                    _ => (cur_idx + 1) % tileable.len(),
                };
                let target = tileable[next_idx].clone();
                let serial = smithay::utils::SERIAL_COUNTER.next_serial();
                self.raise_and_focus(&target, serial);
                self.hover_follows_camera = false;
                true
            }
        }
    }

    /// Directional window/column move handler for `Scrolling`, `Tiling`, and `Monocle` modes.
    pub fn layout_move_direction(&mut self, dir: &Direction) -> bool {
        match self.layout_mode {
            LayoutMode::Canvas => false,
            LayoutMode::Tiling => {
                self.reconcile_scrolling_columns();
                let Some(focused_id) = self.focused_window().and_then(|w| self.stage.id_of(&w))
                else {
                    return true;
                };
                let flat: Vec<ElementId> = self
                    .scrolling_columns
                    .iter()
                    .flat_map(|col| col.windows.iter().copied())
                    .collect();
                let len = flat.len();
                if len <= 1 {
                    return true;
                }
                let Some(cur_idx) = flat.iter().position(|&id| id == focused_id) else {
                    return true;
                };
                let swap_idx = match dir {
                    Direction::Left | Direction::Right => {
                        if cur_idx == 0 {
                            1
                        } else {
                            0
                        }
                    }
                    Direction::Up => (cur_idx + len - 1) % len,
                    _ => (cur_idx + 1) % len,
                };
                if swap_idx != cur_idx {
                    let other_id = flat[swap_idx];
                    for col in &mut self.scrolling_columns {
                        for slot in &mut col.windows {
                            if *slot == focused_id {
                                *slot = other_id;
                            } else if *slot == other_id {
                                *slot = focused_id;
                            }
                        }
                    }
                    self.sync_active_layout(false);
                }
                true
            }
            LayoutMode::Scrolling | LayoutMode::Monocle => {
                self.reconcile_scrolling_columns();
                let Some(focused_id) = self.focused_window().and_then(|w| self.stage.id_of(&w))
                else {
                    return true;
                };
                let Some((ci, ri)) =
                    self.scrolling_columns
                        .iter()
                        .enumerate()
                        .find_map(|(ci, col)| {
                            col.windows
                                .iter()
                                .position(|&id| id == focused_id)
                                .map(|ri| (ci, ri))
                        })
                else {
                    return true;
                };

                let mut changed = false;
                match dir {
                    Direction::Left if ci > 0 => {
                        self.scrolling_columns.swap(ci, ci - 1);
                        changed = true;
                    }
                    Direction::Right if ci + 1 < self.scrolling_columns.len() => {
                        self.scrolling_columns.swap(ci, ci + 1);
                        changed = true;
                    }
                    Direction::Up if ri > 0 => {
                        self.scrolling_columns[ci].windows.swap(ri, ri - 1);
                        changed = true;
                    }
                    Direction::Down if ri + 1 < self.scrolling_columns[ci].windows.len() => {
                        self.scrolling_columns[ci].windows.swap(ri, ri + 1);
                        changed = true;
                    }
                    _ => {}
                }

                if changed {
                    self.sync_active_layout(false);
                }
                true
            }
        }
    }

    /// Niri-style consume or expel window left/right in `Scrolling` mode.
    pub fn consume_or_expel(&mut self, dir: &Direction) {
        if self.layout_mode != LayoutMode::Scrolling {
            self.set_layout_mode(LayoutModeTarget::Scrolling);
        }
        self.reconcile_scrolling_columns();
        let Some(focused_id) = self.focused_window().and_then(|w| self.stage.id_of(&w)) else {
            return;
        };
        let Some((ci, ri)) = self
            .scrolling_columns
            .iter()
            .enumerate()
            .find_map(|(ci, col)| {
                col.windows
                    .iter()
                    .position(|&id| id == focused_id)
                    .map(|ri| (ci, ri))
            })
        else {
            return;
        };

        let col_len = self.scrolling_columns[ci].windows.len();
        if col_len > 1 {
            // Expel focused window into its own column to the left or right
            self.scrolling_columns[ci].windows.remove(ri);
            let insert_idx = match dir {
                Direction::Left => ci,
                _ => ci + 1,
            };
            self.scrolling_columns
                .insert(insert_idx, ScrollingColumn::single(focused_id));
            self.sync_active_layout(false);
        } else {
            // Single-window column: consume it into the neighbor column
            let target_ci = match dir {
                Direction::Left if ci > 0 => Some(ci - 1),
                Direction::Right if ci + 1 < self.scrolling_columns.len() => Some(ci + 1),
                _ => None,
            };
            if let Some(tci) = target_ci {
                self.scrolling_columns.remove(ci);
                let adj_ci = if tci > ci { tci - 1 } else { tci };
                self.scrolling_columns[adj_ci].windows.push(focused_id);
                self.sync_active_layout(false);
            }
        }
    }

    /// Cycle the focused column's width through `PRESET_COLUMN_WIDTHS` in
    /// `Scrolling` mode, or the Master pane split width in `Tiling` mode.
    pub fn cycle_column_width(&mut self, backward: bool) {
        match self.layout_mode {
            LayoutMode::Scrolling => {
                self.reconcile_scrolling_columns();
                let Some(focused_id) = self.focused_window().and_then(|w| self.stage.id_of(&w))
                else {
                    return;
                };
                if let Some(col) = self
                    .scrolling_columns
                    .iter_mut()
                    .find(|c| c.windows.contains(&focused_id))
                {
                    col.width_fraction = next_preset_width(col.width_fraction, backward);
                    self.sync_active_layout(false);
                }
            }
            LayoutMode::Tiling => {
                self.reconcile_scrolling_columns();
                if let Some(col) = self.scrolling_columns.first_mut() {
                    let mut next = next_preset_width(col.width_fraction, backward);
                    if next >= 0.95 {
                        next = next_preset_width(next, backward);
                    }
                    col.width_fraction = next;
                    self.sync_active_layout(false);
                }
            }
            LayoutMode::Canvas | LayoutMode::Monocle => {}
        }
    }

    /// Toggle the focused window between the floating screen overlay and the
    /// active tiled layout (`Scrolling` / `Monocle`).
    pub fn toggle_window_floating(&mut self) {
        let Some(window) = self.focused_window() else {
            return;
        };
        if window.is_widget() {
            return;
        }
        if self.stage.pin_of(&window).is_some() {
            self.unpin_window(&window, true);
            if self.layout_mode != LayoutMode::Canvas {
                self.sync_active_layout(false);
            }
        } else {
            // Restore saved canvas size before pinning so the floating window
            // doesn't stay stretched to a full column/monocle size.
            if self.layout_mode != LayoutMode::Canvas
                && let Some(id) = self.stage.id_of(&window)
                && let Some((_, saved_size)) = self.saved_canvas_rects.get(&id).copied()
            {
                let usable = self.get_usable_area();
                let chrome = self.element_chrome(&window);
                let cx = usable.loc.x + (usable.size.w - saved_size.w) / 2;
                let cy = usable.loc.y + (usable.size.h - saved_size.h) / 2 + chrome.bar / 2;
                let cam = self.camera();
                let z = self.zoom();
                let new_loc = Point::from((
                    (cam.x + cx as f64 / z).round() as i32,
                    (cam.y + cy as f64 / z).round() as i32,
                ));
                self.animate_window_geometry(&window, saved_size, Some(new_loc));
                self.send_size_configure(&window, saved_size);
                self.stage
                    .set_position(&StageWindow::Client(window.clone()), new_loc);
            }
            if let Err(e) = self.pin_window(&window) {
                tracing::warn!("toggle-floating failed: {e}");
            }
            if self.layout_mode != LayoutMode::Canvas {
                self.sync_active_layout(false);
            }
        }
    }

    /// Switch focus between the floating overlay (pinned windows) and the tiled
    /// layout windows.
    pub fn switch_focus_floating_tiling(&mut self) {
        let focused = self.focused_window();
        let currently_floating = focused.as_ref().is_some_and(|w| self.is_pinned(w));

        let target = if currently_floating {
            // Pick MRU non-pinned window, or top-most non-pinned window
            self.stage
                .focus_history()
                .iter()
                .filter_map(|sw| sw.client())
                .find(|w| !self.is_pinned(*w) && !w.is_widget())
                .cloned()
                .or_else(|| {
                    self.stage
                        .windows()
                        .rev()
                        .filter_map(|sw| sw.client())
                        .find(|w| !self.is_pinned(*w) && !w.is_widget())
                        .cloned()
                })
        } else {
            // Pick top-most pinned (floating overlay) window
            self.stage
                .windows()
                .rev()
                .filter_map(|sw| sw.client())
                .find(|w| self.is_pinned(*w) && !w.is_widget())
                .cloned()
        };

        if let Some(win) = target {
            let serial = smithay::utils::SERIAL_COUNTER.next_serial();
            self.raise_and_focus(&win, serial);
            self.hover_follows_camera = false;
        }
    }
}
