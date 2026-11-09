//! Multi-paradigm layout modes for NebulaWM:
//! - [`LayoutMode::Canvas`]: Unbounded 2D floating plane with camera pan & zoom (DriftWM).
//! - [`LayoutMode::Scrolling`]: Horizontal scrollable strip of columns (Niri).
//! - [`LayoutMode::Tiling`]: Master-stack dynamic screen tiling (Hyprland / DWM style).
//! - [`LayoutMode::Monocle`]: Full-viewport stacked deck (Hyprland Monocle).

use serde::{Deserialize, Serialize};

use crate::stage::ElementId;

/// Active viewport layout mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayoutMode {
    #[default]
    Canvas,
    Scrolling,
    Tiling,
    Monocle,
}

impl LayoutMode {
    pub fn as_str(self) -> &'static str {
        match self {
            LayoutMode::Canvas => "canvas",
            LayoutMode::Scrolling => "scrolling",
            LayoutMode::Tiling => "tiling",
            LayoutMode::Monocle => "monocle",
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "canvas" | "drift" | "float" | "floating" => Ok(LayoutMode::Canvas),
            "scrolling" | "niri" | "strip" | "columns" => Ok(LayoutMode::Scrolling),
            "tiling" | "tile" | "master" | "dwindle" | "bsp" | "grid" => Ok(LayoutMode::Tiling),
            "monocle" | "deck" | "max" => Ok(LayoutMode::Monocle),
            other => Err(format!(
                "expected canvas, scrolling, tiling, or monocle, got '{other}'"
            )),
        }
    }

    pub fn next(self) -> Self {
        match self {
            LayoutMode::Canvas => LayoutMode::Scrolling,
            LayoutMode::Scrolling => LayoutMode::Tiling,
            LayoutMode::Tiling => LayoutMode::Monocle,
            LayoutMode::Monocle => LayoutMode::Canvas,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            LayoutMode::Canvas => LayoutMode::Monocle,
            LayoutMode::Scrolling => LayoutMode::Canvas,
            LayoutMode::Tiling => LayoutMode::Scrolling,
            LayoutMode::Monocle => LayoutMode::Tiling,
        }
    }
}

/// Target for `set-layout-mode` action and IPC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutModeTarget {
    Canvas,
    Scrolling,
    Tiling,
    Monocle,
    CycleNext,
    CyclePrev,
    ToggleMonocle,
    ToggleScrolling,
    ToggleTiling,
}

impl LayoutModeTarget {
    pub fn resolve(self, current: LayoutMode) -> LayoutMode {
        match self {
            LayoutModeTarget::Canvas => LayoutMode::Canvas,
            LayoutModeTarget::Scrolling => LayoutMode::Scrolling,
            LayoutModeTarget::Tiling => LayoutMode::Tiling,
            LayoutModeTarget::Monocle => LayoutMode::Monocle,
            LayoutModeTarget::CycleNext => current.next(),
            LayoutModeTarget::CyclePrev => current.prev(),
            LayoutModeTarget::ToggleMonocle => {
                if current == LayoutMode::Monocle {
                    LayoutMode::Tiling
                } else {
                    LayoutMode::Monocle
                }
            }
            LayoutModeTarget::ToggleScrolling => {
                if current == LayoutMode::Scrolling {
                    LayoutMode::Canvas
                } else {
                    LayoutMode::Scrolling
                }
            }
            LayoutModeTarget::ToggleTiling => {
                if current == LayoutMode::Tiling {
                    LayoutMode::Canvas
                } else {
                    LayoutMode::Tiling
                }
            }
        }
    }

    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "canvas" | "drift" | "float" | "floating" => Ok(LayoutModeTarget::Canvas),
            "scrolling" | "niri" | "strip" | "columns" => Ok(LayoutModeTarget::Scrolling),
            "tiling" | "tile" | "master" | "dwindle" | "bsp" | "grid" => {
                Ok(LayoutModeTarget::Tiling)
            }
            "monocle" | "deck" => Ok(LayoutModeTarget::Monocle),
            "cycle" | "next" | "cycle-next" => Ok(LayoutModeTarget::CycleNext),
            "prev" | "previous" | "cycle-prev" => Ok(LayoutModeTarget::CyclePrev),
            "toggle-monocle" => Ok(LayoutModeTarget::ToggleMonocle),
            "toggle-scrolling" => Ok(LayoutModeTarget::ToggleScrolling),
            "toggle-tiling" => Ok(LayoutModeTarget::ToggleTiling),
            other => Err(format!(
                "set-layout-mode: expected canvas, scrolling, tiling, monocle, cycle, prev, toggle-tiling, toggle-monocle, or toggle-scrolling, got '{other}'"
            )),
        }
    }
}

/// Preset column width fractions for Niri-style scrolling columns.
pub const PRESET_COLUMN_WIDTHS: &[f64] = &[1.0 / 3.0, 0.5, 2.0 / 3.0, 1.0];

/// Default width fraction for a newly created scrolling column.
pub const DEFAULT_COLUMN_WIDTH: f64 = 0.5;

/// Cycle to the next or previous preset column width fraction.
pub fn next_preset_width(current: f64, backward: bool) -> f64 {
    let eps = 0.02;
    if !backward {
        for &w in PRESET_COLUMN_WIDTHS {
            if w > current + eps {
                return w;
            }
        }
        PRESET_COLUMN_WIDTHS[0]
    } else {
        for &w in PRESET_COLUMN_WIDTHS.iter().rev() {
            if w < current - eps {
                return w;
            }
        }
        *PRESET_COLUMN_WIDTHS.last().unwrap()
    }
}

/// One vertical column in the Niri-style horizontal scrolling strip.
#[derive(Clone, Debug, PartialEq)]
pub struct ScrollingColumn {
    pub windows: Vec<ElementId>,
    pub width_fraction: f64,
}

impl ScrollingColumn {
    pub fn single(id: ElementId) -> Self {
        Self {
            windows: vec![id],
            width_fraction: DEFAULT_COLUMN_WIDTH,
        }
    }
}

/// Computed outer frame rectangle (including SSD title bar and borders) in
/// canvas coordinates for a tiled window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TiledPlacement {
    pub id: ElementId,
    pub frame_x: i32,
    pub frame_y: i32,
    pub frame_w: i32,
    pub frame_h: i32,
}

/// Compute Niri-style horizontal scrolling column placements.
///
/// Columns are placed left-to-right starting at `x = outer_gap`, separated by
/// `snap_gap`. Within each column, windows are stacked vertically from
/// `usable_y + outer_gap` with height split evenly (separated by `snap_gap`).
pub fn compute_scrolling_layout(
    columns: &[ScrollingColumn],
    usable_w: i32,
    usable_h: i32,
    usable_y: i32,
    outer_gap: i32,
    snap_gap: i32,
) -> Vec<TiledPlacement> {
    let mut placements = Vec::new();
    let avail_w = (usable_w - 2 * outer_gap).max(100);
    let avail_h = (usable_h - 2 * outer_gap).max(100);
    let top_y = usable_y + outer_gap;
    let mut cursor_x = outer_gap;

    for col in columns {
        if col.windows.is_empty() {
            continue;
        }
        let frac = col.width_fraction.clamp(0.2, 1.0);
        let col_w = ((avail_w as f64 * frac).round() as i32).max(100);
        let n = col.windows.len() as i32;
        let total_gaps = snap_gap * (n - 1).max(0);
        let win_h = ((avail_h - total_gaps) / n).max(50);

        for (idx, &id) in col.windows.iter().enumerate() {
            let idx_i32 = idx as i32;
            let y = top_y + idx_i32 * (win_h + snap_gap);
            // Last window absorbs any integer division remainder
            let h = if idx_i32 == n - 1 {
                (top_y + avail_h - y).max(50)
            } else {
                win_h
            };
            placements.push(TiledPlacement {
                id,
                frame_x: cursor_x,
                frame_y: y,
                frame_w: col_w,
                frame_h: h,
            });
        }

        cursor_x += col_w + snap_gap;
    }

    placements
}

/// Compute Master-Stack dynamic tiling placements (`LayoutMode::Tiling`).
///
/// - 1 window: fills the usable viewport (inset by `outer_gap`).
/// - 2+ windows: Window 0 occupies the left Master pane (`master_fraction` of
///   the available width), and windows `1..N` are stacked vertically on the
///   right with heights split evenly (separated by `snap_gap`).
pub fn compute_tiling_layout(
    windows: &[ElementId],
    master_fraction: f64,
    usable_x: i32,
    usable_y: i32,
    usable_w: i32,
    usable_h: i32,
    outer_gap: i32,
    snap_gap: i32,
) -> Vec<TiledPlacement> {
    if windows.is_empty() {
        return Vec::new();
    }
    let avail_x = usable_x + outer_gap;
    let avail_y = usable_y + outer_gap;
    let avail_w = (usable_w - 2 * outer_gap).max(100);
    let avail_h = (usable_h - 2 * outer_gap).max(100);

    if windows.len() == 1 {
        return vec![TiledPlacement {
            id: windows[0],
            frame_x: avail_x,
            frame_y: avail_y,
            frame_w: avail_w,
            frame_h: avail_h,
        }];
    }

    let frac = if master_fraction >= 0.95 {
        DEFAULT_COLUMN_WIDTH
    } else {
        master_fraction.clamp(0.25, 0.75)
    };
    let split_avail_w = (avail_w - snap_gap).max(200);
    let master_w = ((split_avail_w as f64 * frac).round() as i32).clamp(100, split_avail_w - 100);
    let stack_x = avail_x + master_w + snap_gap;
    let stack_w = (avail_w - master_w - snap_gap).max(100);

    let mut placements = Vec::with_capacity(windows.len());
    placements.push(TiledPlacement {
        id: windows[0],
        frame_x: avail_x,
        frame_y: avail_y,
        frame_w: master_w,
        frame_h: avail_h,
    });

    let stack = &windows[1..];
    let n = stack.len() as i32;
    let total_gaps = snap_gap * (n - 1).max(0);
    let win_h = ((avail_h - total_gaps) / n).max(50);

    for (idx, &id) in stack.iter().enumerate() {
        let idx_i32 = idx as i32;
        let y = avail_y + idx_i32 * (win_h + snap_gap);
        let h = if idx_i32 == n - 1 {
            (avail_y + avail_h - y).max(50)
        } else {
            win_h
        };
        placements.push(TiledPlacement {
            id,
            frame_x: stack_x,
            frame_y: y,
            frame_w: stack_w,
            frame_h: h,
        });
    }

    placements
}

/// Compute Hyprland-style monocle (deck) placements: every window fills the
/// active output's usable area (inset by `outer_gap`).
pub fn compute_monocle_layout(
    windows: &[ElementId],
    camera_x: i32,
    camera_y: i32,
    usable_x: i32,
    usable_y: i32,
    usable_w: i32,
    usable_h: i32,
    outer_gap: i32,
) -> Vec<TiledPlacement> {
    let frame_x = camera_x + usable_x + outer_gap;
    let frame_y = camera_y + usable_y + outer_gap;
    let frame_w = (usable_w - 2 * outer_gap).max(100);
    let frame_h = (usable_h - 2 * outer_gap).max(100);

    windows
        .iter()
        .map(|&id| TiledPlacement {
            id,
            frame_x,
            frame_y,
            frame_w,
            frame_h,
        })
        .collect()
}

/// Compute the target horizontal camera coordinate (`camera.x`) to reveal or
/// center a scrolling column on screen.
pub fn scrolling_camera_x_for_column(
    placements: &[TiledPlacement],
    column_windows: &[ElementId],
    current_camera_x: f64,
    usable_x: i32,
    usable_w: i32,
    outer_gap: i32,
    center: bool,
) -> Option<f64> {
    let first_id = *column_windows.first()?;
    let p = placements.iter().find(|p| p.id == first_id)?;

    let col_left = p.frame_x as f64;
    let col_right = (p.frame_x + p.frame_w) as f64;
    let col_center = (col_left + col_right) * 0.5;

    let view_left_offset = (usable_x + outer_gap) as f64;
    let view_right_offset = (usable_x + usable_w - outer_gap) as f64;
    let view_center_offset = usable_x as f64 + usable_w as f64 * 0.5;

    if center || (col_right - col_left) > (view_right_offset - view_left_offset) {
        return Some((col_center - view_center_offset).round());
    }

    let visible_left = current_camera_x + view_left_offset;
    let visible_right = current_camera_x + view_right_offset;

    if col_left < visible_left {
        Some((col_left - view_left_offset).round())
    } else if col_right > visible_right {
        Some((col_right - view_right_offset).round())
    } else {
        Some(current_camera_x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_mode_cycles_round_trip() {
        assert_eq!(LayoutMode::Canvas.next(), LayoutMode::Scrolling);
        assert_eq!(LayoutMode::Scrolling.next(), LayoutMode::Tiling);
        assert_eq!(LayoutMode::Tiling.next(), LayoutMode::Monocle);
        assert_eq!(LayoutMode::Monocle.next(), LayoutMode::Canvas);

        assert_eq!(LayoutMode::Canvas.prev(), LayoutMode::Monocle);
        assert_eq!(LayoutMode::Monocle.prev(), LayoutMode::Tiling);
        assert_eq!(LayoutMode::Tiling.prev(), LayoutMode::Scrolling);
        assert_eq!(LayoutMode::Scrolling.prev(), LayoutMode::Canvas);
    }

    #[test]
    fn tiling_layout_master_and_stack() {
        let single = compute_tiling_layout(&[ElementId(1)], 0.5, 0, 0, 1920, 1080, 10, 10);
        assert_eq!(single.len(), 1);
        assert_eq!(single[0].frame_x, 10);
        assert_eq!(single[0].frame_w, 1900);
        assert_eq!(single[0].frame_h, 1060);

        let three = compute_tiling_layout(
            &[ElementId(1), ElementId(2), ElementId(3)],
            0.5,
            0,
            0,
            1920,
            1080,
            10,
            10,
        );
        assert_eq!(three.len(), 3);
        assert_eq!(three[0].id, ElementId(1));
        assert_eq!(three[0].frame_x, 10);
        assert_eq!(three[0].frame_w, 945);
        assert_eq!(three[0].frame_h, 1060);

        assert_eq!(three[1].id, ElementId(2));
        assert_eq!(three[1].frame_x, 965);
        assert_eq!(three[1].frame_w, 945);
        assert_eq!(three[2].id, ElementId(3));
        assert_eq!(three[2].frame_x, 965);
        assert_eq!(three[1].frame_h + three[2].frame_h + 10, 1060);
    }

    #[test]
    fn preset_widths_cycle_both_directions() {
        let w0 = DEFAULT_COLUMN_WIDTH; // 0.5
        let w1 = next_preset_width(w0, false);
        assert!((w1 - 2.0 / 3.0).abs() < 1e-6);
        let w2 = next_preset_width(w1, false);
        assert!((w2 - 1.0).abs() < 1e-6);
        let w3 = next_preset_width(w2, false);
        assert!((w3 - 1.0 / 3.0).abs() < 1e-6);

        let b1 = next_preset_width(w0, true);
        assert!((b1 - 1.0 / 3.0).abs() < 1e-6);
    }

    #[test]
    fn scrolling_layout_stacks_columns_and_rows() {
        let cols = vec![
            ScrollingColumn {
                windows: vec![ElementId(1)],
                width_fraction: 0.5,
            },
            ScrollingColumn {
                windows: vec![ElementId(2), ElementId(3)],
                width_fraction: 0.5,
            },
        ];
        let placed = compute_scrolling_layout(&cols, 1920, 1080, 0, 10, 10);
        assert_eq!(placed.len(), 3);
        assert_eq!(placed[0].id, ElementId(1));
        assert_eq!(placed[0].frame_x, 10);
        assert_eq!(placed[0].frame_w, 950);
        assert_eq!(placed[0].frame_h, 1060);

        assert_eq!(placed[1].id, ElementId(2));
        assert_eq!(placed[1].frame_x, 970);
        assert_eq!(placed[2].id, ElementId(3));
        assert_eq!(placed[2].frame_x, 970);
        assert_eq!(placed[1].frame_h + placed[2].frame_h + 10, 1060);
    }

    #[test]
    fn monocle_layout_fills_usable_viewport() {
        let wins = vec![ElementId(10), ElementId(20)];
        let placed = compute_monocle_layout(&wins, 100, 50, 0, 30, 1920, 1050, 12);
        assert_eq!(placed.len(), 2);
        assert_eq!(placed[0], placed[1]. with_id(ElementId(10)));
        assert_eq!(placed[0].frame_x, 112);
        assert_eq!(placed[0].frame_y, 92);
        assert_eq!(placed[0].frame_w, 1896);
        assert_eq!(placed[0].frame_h, 1026);
    }

    impl TiledPlacement {
        fn with_id(mut self, id: ElementId) -> Self {
            self.id = id;
            self
        }
    }
}
