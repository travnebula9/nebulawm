//! Configuration data model for the NebulaWM settings GUI.
//!
//! Manipulates a `toml::Table` backed by `~/.config/driftwm/config.toml` (or the
//! path overridden via `--config`), preserving any unrecognized user tables while
//! exposing typed getters/setters and built-in defaults for core options.

use std::collections::BTreeMap;
use std::path::PathBuf;

use toml::{Table, Value};

/// Built-in default keybindings in display order.
pub const DEFAULT_KEYBINDINGS: &[(&str, &str, &str)] = &[
    ("mod+return", "exec-terminal", "Launch terminal"),
    ("mod+d", "exec-launcher", "Launch application launcher"),
    ("mod+q", "close-window", "Close focused window"),
    ("mod+shift+q", "suspend-window", "Suspend focused window"),
    ("mod+f", "toggle-fullscreen", "Toggle fullscreen"),
    ("mod+m", "fit-window-snapped", "Fit window + snap cluster"),
    ("mod+shift+m", "fit-window", "Fit focused window"),
    (
        "mod+t",
        "toggle-pin-to-screen",
        "Pin/unpin window to screen",
    ),
    ("mod+c", "center-window", "Center focused window"),
    (
        "mod+x",
        "focus-center",
        "Focus & center window under pointer",
    ),
    (
        "mod+a",
        "home-toggle",
        "Jump to canvas origin (0, 0) and back",
    ),
    (
        "mod+l",
        "set-layout-mode cycle",
        "Cycle layout mode (Canvas / Scrolling / Tiling / Monocle)",
    ),
    ("mod+up", "focus-nearest up", "Focus nearest window up"),
    (
        "mod+down",
        "focus-nearest down",
        "Focus nearest window down",
    ),
    (
        "mod+left",
        "focus-nearest left",
        "Focus nearest window left",
    ),
    (
        "mod+right",
        "focus-nearest right",
        "Focus nearest window right",
    ),
    ("mod+shift+up", "move-to-snap up", "Move window to snap up"),
    (
        "mod+shift+down",
        "move-to-snap down",
        "Move window to snap down",
    ),
    (
        "mod+shift+left",
        "move-to-snap left",
        "Move window to snap left",
    ),
    (
        "mod+shift+right",
        "move-to-snap right",
        "Move window to snap right",
    ),
    ("mod+ctrl+up", "pan-viewport up", "Pan viewport up"),
    ("mod+ctrl+down", "pan-viewport down", "Pan viewport down"),
    ("mod+ctrl+left", "pan-viewport left", "Pan viewport left"),
    ("mod+ctrl+right", "pan-viewport right", "Pan viewport right"),
    ("alt+tab", "cycle-windows forward", "Cycle windows forward"),
    (
        "alt+shift+tab",
        "cycle-windows backward",
        "Cycle windows backward",
    ),
    ("mod+equal", "zoom-in", "Zoom in"),
    ("mod+minus", "zoom-out", "Zoom out"),
    ("mod+0", "zoom-reset", "Reset zoom to 100%"),
    ("mod+w", "zoom-to-fit", "Zoom out to show all windows"),
    ("mod+shift+w", "zoom-to-fit-snapped", "Zoom to snap cluster"),
    ("mod+1", "go-to-bookmark 1", "Jump to bookmark 1"),
    ("mod+2", "go-to-bookmark 2", "Jump to bookmark 2"),
    ("mod+3", "go-to-bookmark 3", "Jump to bookmark 3"),
    ("mod+4", "go-to-bookmark 4", "Jump to bookmark 4"),
    ("mod+shift+1", "set-bookmark 1", "Save bookmark 1"),
    ("mod+shift+2", "set-bookmark 2", "Save bookmark 2"),
    ("mod+shift+3", "set-bookmark 3", "Save bookmark 3"),
    ("mod+shift+4", "set-bookmark 4", "Save bookmark 4"),
    (
        "mod+alt+up",
        "send-to-output up",
        "Send window to output up",
    ),
    (
        "mod+alt+down",
        "send-to-output down",
        "Send window to output down",
    ),
    (
        "mod+alt+left",
        "send-to-output left",
        "Send window to output left",
    ),
    (
        "mod+alt+right",
        "send-to-output right",
        "Send window to output right",
    ),
    ("mod+Escape", "spawn noctalia msg lock", "Lock screen"),
    ("mod+ctrl+shift+q", "quit", "Exit compositor"),
    (
        "XF86AudioRaiseVolume",
        "spawn wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%+",
        "Volume up",
    ),
    (
        "XF86AudioLowerVolume",
        "spawn wpctl set-volume @DEFAULT_AUDIO_SINK@ 5%-",
        "Volume down",
    ),
    (
        "XF86AudioMute",
        "spawn wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle",
        "Mute audio",
    ),
    (
        "XF86MonBrightnessUp",
        "spawn brightnessctl set +5%",
        "Brightness up",
    ),
    (
        "XF86MonBrightnessDown",
        "spawn brightnessctl set 5%-",
        "Brightness down",
    ),
    (
        "XF86AudioPlay",
        "spawn playerctl play-pause",
        "Media play/pause",
    ),
    ("XF86AudioNext", "spawn playerctl next", "Media next track"),
    (
        "XF86AudioPrev",
        "spawn playerctl previous",
        "Media previous track",
    ),
    (
        "Print",
        "spawn grim - | wl-copy",
        "Full screenshot to clipboard",
    ),
    (
        "shift+Print",
        "spawn grim -g \"$(slurp -d)\" - | wl-copy",
        "Region screenshot to clipboard",
    ),
];

/// Common preset actions for the GUI action picker dropdown.
pub const PRESET_ACTIONS: &[(&str, &str)] = &[
    ("exec-terminal", "Launch Terminal"),
    ("exec-launcher", "Launch App Launcher"),
    ("close-window", "Close Focused Window"),
    ("suspend-window", "Suspend Focused Window"),
    ("toggle-fullscreen", "Toggle Fullscreen"),
    ("set-layout-mode cycle", "Cycle Layout Mode"),
    ("toggle-floating", "Toggle Floating / Tiling"),
    ("fit-window", "Fit Window to Screen"),
    ("fit-window-snapped", "Fit Window + Snap Cluster"),
    ("fill-window", "Fill Free Space Around Window"),
    ("toggle-pin-to-screen", "Pin/Unpin Window to Screen"),
    ("center-window", "Center Focused Window"),
    ("focus-center", "Focus & Center Under Pointer"),
    ("home-toggle", "Jump to Origin & Back"),
    ("zoom-in", "Zoom In"),
    ("zoom-out", "Zoom Out"),
    ("zoom-reset", "Reset Zoom to 100%"),
    ("zoom-to-fit", "Zoom to Fit All Windows"),
    ("cycle-windows forward", "Cycle Windows Forward"),
    ("cycle-windows backward", "Cycle Windows Backward"),
    ("focus-nearest up", "Focus Nearest Up"),
    ("focus-nearest down", "Focus Nearest Down"),
    ("focus-nearest left", "Focus Nearest Left"),
    ("focus-nearest right", "Focus Nearest Right"),
    ("move-to-snap up", "Move to Snap Up"),
    ("move-to-snap down", "Move to Snap Down"),
    ("move-to-snap left", "Move to Snap Left"),
    ("move-to-snap right", "Move to Snap Right"),
    ("reload-config", "Reload Configuration"),
    ("quit", "Quit Compositor"),
    ("none", "Unbind Key (none)"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BindingStatus {
    Default,
    Modified { default_action: String },
    Custom,
    Unbound { default_action: String },
}

#[derive(Clone, Debug)]
pub struct BindingRow {
    pub combo: String,
    pub action: String,
    pub description: String,
    pub status: BindingStatus,
}

pub struct SettingsModel {
    pub path: PathBuf,
    pub table: Table,
}

impl SettingsModel {
    pub fn load() -> Result<(Self, Vec<String>), String> {
        Self::load_from_path(driftwm::config::config_path())
    }

    pub fn load_from_path(path: PathBuf) -> Result<(Self, Vec<String>), String> {
        if !path.exists() {
            return Ok((
                Self {
                    path,
                    table: Table::new(),
                },
                Vec::new(),
            ));
        }
        let contents = std::fs::read_to_string(&path)
            .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        Self::from_toml_str(path, &contents)
    }

    pub fn from_toml_str(path: PathBuf, contents: &str) -> Result<(Self, Vec<String>), String> {
        let (_, warnings) = driftwm::config::Config::from_toml_collect(contents)
            .map_err(|e| format!("TOML parse error: {e}"))?;
        let table: Table = toml::from_str(contents).map_err(|e| format!("TOML error: {e}"))?;
        Ok((Self { path, table }, warnings))
    }

    pub fn to_toml_string(&self) -> String {
        let mut cleaned = self.table.clone();
        Self::prune_empty_tables(&mut cleaned);
        if cleaned.is_empty() {
            "# NebulaWM configuration\n# All settings currently use built-in defaults.\n"
                .to_string()
        } else {
            let body = toml::to_string_pretty(&cleaned).unwrap_or_default();
            format!("# NebulaWM configuration\n\n{body}")
        }
    }

    #[cfg(test)]
    pub fn validate(&self) -> Result<Vec<String>, String> {
        let toml_str = self.to_toml_string();
        let (_cfg, warnings) =
            driftwm::config::Config::from_toml_collect(&toml_str).map_err(|e| e.to_string())?;
        Ok(warnings)
    }

    pub fn save(&self) -> Result<Vec<String>, String> {
        let toml_str = self.to_toml_string();
        let (_cfg, warnings) =
            driftwm::config::Config::from_toml_collect(&toml_str).map_err(|e| e.to_string())?;

        if let Some(parent) = self.path.parent()
            && !parent.exists()
        {
            let mut builder = std::fs::DirBuilder::new();
            builder.recursive(true);
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            builder
                .create(parent)
                .map_err(|e| format!("Failed to create directory {}: {e}", parent.display()))?;
        }

        let mut tmp = self.path.as_os_str().to_owned();
        tmp.push(format!(".{}.tmp", std::process::id()));
        let tmp_path = PathBuf::from(tmp);
        driftwm::session::write_private(&tmp_path, &self.path, toml_str.as_bytes(), false)
            .map_err(|e| format!("Failed to save {}: {e}", self.path.display()))?;

        Ok(warnings)
    }

    pub fn reset_all_to_defaults(&mut self) {
        self.table.clear();
    }

    fn prune_empty_tables(table: &mut Table) {
        let keys: Vec<String> = table.keys().cloned().collect();
        for k in keys {
            if let Some(Value::Table(sub)) = table.get_mut(&k) {
                Self::prune_empty_tables(sub);
                if sub.is_empty() && k != "bookmarks" {
                    table.remove(&k);
                }
            }
        }
    }

    fn get_path(&self, path: &[&str]) -> Option<&Value> {
        let mut cur: &Table = &self.table;
        for (i, segment) in path.iter().enumerate() {
            let val = cur.get(*segment)?;
            if i + 1 == path.len() {
                return Some(val);
            }
            cur = val.as_table()?;
        }
        None
    }

    fn set_path(&mut self, path: &[&str], value: Value) {
        let mut cur: &mut Table = &mut self.table;
        for (i, segment) in path.iter().enumerate() {
            if i + 1 == path.len() {
                cur.insert((*segment).to_string(), value);
                return;
            }
            let slot = cur
                .entry((*segment).to_string())
                .or_insert_with(|| Value::Table(Table::new()));
            if !slot.is_table() {
                *slot = Value::Table(Table::new());
            }
            cur = slot.as_table_mut().unwrap();
        }
    }

    pub fn remove_path(&mut self, path: &[&str]) {
        if path.is_empty() {
            return;
        }
        let mut cur: &mut Table = &mut self.table;
        for segment in &path[..path.len() - 1] {
            let Some(next) = cur.get_mut(*segment).and_then(Value::as_table_mut) else {
                return;
            };
            cur = next;
        }
        cur.remove(path[path.len() - 1]);
        Self::prune_empty_tables(&mut self.table);
    }

    pub fn get_string(&self, path: &[&str], default: &str) -> String {
        self.get_path(path)
            .and_then(Value::as_str)
            .unwrap_or(default)
            .to_string()
    }

    pub fn set_string(&mut self, path: &[&str], val: &str, default: &str) {
        if val == default {
            self.remove_path(path);
        } else {
            self.set_path(path, Value::String(val.to_string()));
        }
    }

    pub fn get_bool(&self, path: &[&str], default: bool) -> bool {
        self.get_path(path)
            .and_then(Value::as_bool)
            .unwrap_or(default)
    }

    pub fn set_bool(&mut self, path: &[&str], val: bool, default: bool) {
        if val == default {
            self.remove_path(path);
        } else {
            self.set_path(path, Value::Boolean(val));
        }
    }

    pub fn get_int(&self, path: &[&str], default: i64) -> i64 {
        self.get_path(path)
            .and_then(|v| v.as_integer().or_else(|| v.as_float().map(|f| f as i64)))
            .unwrap_or(default)
    }

    pub fn set_int(&mut self, path: &[&str], val: i64, default: i64) {
        if val == default {
            self.remove_path(path);
        } else {
            self.set_path(path, Value::Integer(val));
        }
    }

    pub fn get_float(&self, path: &[&str], default: f64) -> f64 {
        self.get_path(path)
            .and_then(|v| v.as_float().or_else(|| v.as_integer().map(|i| i as f64)))
            .unwrap_or(default)
    }

    pub fn set_float(&mut self, path: &[&str], val: f64, default: f64) {
        let rounded = (val * 1000.0).round() / 1000.0;
        if (rounded - default).abs() < 1e-6 {
            self.remove_path(path);
        } else {
            self.set_path(path, Value::Float(rounded));
        }
    }

    pub fn is_default_category_disabled(&self, category: &str) -> bool {
        self.get_path(&["bindings", "disable_defaults"])
            .and_then(Value::as_array)
            .is_some_and(|arr| arr.iter().any(|v| v.as_str() == Some(category)))
    }

    pub fn keybinding_rows(&self) -> Vec<BindingRow> {
        let user_map: BTreeMap<String, String> = self
            .get_path(&["keybindings"])
            .and_then(Value::as_table)
            .map(|t| {
                t.iter()
                    .filter_map(|(k, v)| v.as_str().map(|s| (k.to_lowercase(), s.to_string())))
                    .collect()
            })
            .unwrap_or_default();

        let defaults_disabled = self.is_default_category_disabled("keys");
        let mut rows = Vec::new();
        let mut seen = std::collections::HashSet::new();

        for &(combo, def_action, desc) in DEFAULT_KEYBINDINGS {
            let key_lower = combo.to_lowercase();
            seen.insert(key_lower.clone());
            if let Some(user_act) = user_map.get(&key_lower) {
                if user_act.trim().eq_ignore_ascii_case("none") {
                    rows.push(BindingRow {
                        combo: combo.to_string(),
                        action: "none".to_string(),
                        description: desc.to_string(),
                        status: BindingStatus::Unbound {
                            default_action: def_action.to_string(),
                        },
                    });
                } else if user_act == def_action {
                    rows.push(BindingRow {
                        combo: combo.to_string(),
                        action: def_action.to_string(),
                        description: desc.to_string(),
                        status: BindingStatus::Default,
                    });
                } else {
                    rows.push(BindingRow {
                        combo: combo.to_string(),
                        action: user_act.clone(),
                        description: desc.to_string(),
                        status: BindingStatus::Modified {
                            default_action: def_action.to_string(),
                        },
                    });
                }
            } else if defaults_disabled {
                rows.push(BindingRow {
                    combo: combo.to_string(),
                    action: "none".to_string(),
                    description: desc.to_string(),
                    status: BindingStatus::Unbound {
                        default_action: def_action.to_string(),
                    },
                });
            } else {
                rows.push(BindingRow {
                    combo: combo.to_string(),
                    action: def_action.to_string(),
                    description: desc.to_string(),
                    status: BindingStatus::Default,
                });
            }
        }

        if let Some(t) = self.get_path(&["keybindings"]).and_then(Value::as_table) {
            for (k, v) in t {
                if !seen.contains(&k.to_lowercase())
                    && let Some(act) = v.as_str()
                {
                    rows.push(BindingRow {
                        combo: k.clone(),
                        action: act.to_string(),
                        description: "Custom shortcut".to_string(),
                        status: BindingStatus::Custom,
                    });
                }
            }
        }

        rows
    }

    pub fn set_keybinding(&mut self, combo: &str, action: &str) -> Result<(), String> {
        let combo = combo.trim();
        let action = action.trim();
        if combo.is_empty() {
            return Err("Key combination cannot be empty".into());
        }
        let mod_key = match self.get_string(&["mod_key"], "super").as_str() {
            "alt" => driftwm::config::ModKey::Alt,
            "mod3" => driftwm::config::ModKey::Mod3,
            _ => driftwm::config::ModKey::Super,
        };
        if driftwm::config::parse_key_combo(combo, mod_key).is_err()
            && driftwm::config::parse_tap_combo(combo, mod_key).is_none()
        {
            return Err(format!(
                "Invalid key combo '{combo}' (expected e.g. 'mod+return', 'ctrl+alt+t', or 'XF86AudioMute')"
            ));
        }
        if !action.eq_ignore_ascii_case("none") {
            driftwm::config::parse_action(action)?;
        }

        if let Some(t) = self
            .table
            .get_mut("keybindings")
            .and_then(Value::as_table_mut)
        {
            let existing: Vec<String> = t
                .keys()
                .filter(|k| k.eq_ignore_ascii_case(combo))
                .cloned()
                .collect();
            for k in existing {
                t.remove(&k);
            }
        }

        let default_match = DEFAULT_KEYBINDINGS
            .iter()
            .find(|(c, _, _)| c.eq_ignore_ascii_case(combo));

        if let Some(&(canon_combo, def_act, _)) = default_match {
            if action == def_act && !self.is_default_category_disabled("keys") {
                self.remove_path(&["keybindings", canon_combo]);
            } else {
                self.set_path(
                    &["keybindings", canon_combo],
                    Value::String(action.to_string()),
                );
            }
        } else {
            self.set_path(&["keybindings", combo], Value::String(action.to_string()));
        }
        Self::prune_empty_tables(&mut self.table);
        Ok(())
    }

    pub fn reset_keybinding(&mut self, combo: &str) {
        if let Some(t) = self
            .table
            .get_mut("keybindings")
            .and_then(Value::as_table_mut)
        {
            let matching: Vec<String> = t
                .keys()
                .filter(|k| k.eq_ignore_ascii_case(combo))
                .cloned()
                .collect();
            for k in matching {
                t.remove(&k);
            }
        }
        Self::prune_empty_tables(&mut self.table);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_model_roundtrips_cleanly() {
        let model = SettingsModel {
            path: PathBuf::from("/tmp/test-nebulawm-config.toml"),
            table: Table::new(),
        };
        assert!(model.validate().unwrap().is_empty());
        assert_eq!(model.get_string(&["mod_key"], "super"), "super");
        assert_eq!(model.get_float(&["effects", "animation_speed"], 0.5), 0.5);
    }

    #[test]
    fn modifying_and_resetting_settings_validates_against_compositor_parser() {
        let mut model = SettingsModel {
            path: PathBuf::from("/tmp/test-nebulawm-config.toml"),
            table: Table::new(),
        };

        model.set_string(&["mod_key"], "alt", "super");
        model.set_string(&["default_layout"], "scrolling", "canvas");
        model.set_bool(&["focus_follows_mouse"], true, false);
        model.set_float(&["effects", "animation_speed"], 0.75, 0.5);
        model.set_float(&["navigation", "drift"], 0.7, 0.5);
        model.set_float(&["snap", "gap"], 16.0, 12.0);
        model.set_int(&["decorations", "corner_radius"], 14, 10);

        model
            .set_keybinding("mod+return", "exec alacritty")
            .expect("valid keybinding");
        model
            .set_keybinding("mod+g", "fill-window")
            .expect("valid custom keybinding");

        let warnings = model.validate().expect("generated TOML must be valid");
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

        let toml_out = model.to_toml_string();
        let (reloaded, reload_warnings) =
            SettingsModel::from_toml_str(model.path.clone(), &toml_out).unwrap();
        assert!(reload_warnings.is_empty());
        assert_eq!(reloaded.get_string(&["mod_key"], "super"), "alt");
        assert_eq!(
            reloaded.get_float(&["effects", "animation_speed"], 0.5),
            0.75
        );

        model.set_string(&["mod_key"], "super", "super");
        model.reset_keybinding("mod+return");
        assert_eq!(model.get_string(&["mod_key"], "super"), "super");
    }

    #[test]
    fn wallpaper_mode_scale_and_mirror_roundtrip_cleanly() {
        let mut model = SettingsModel {
            path: PathBuf::from("/tmp/test-nebulawm-wallpaper.toml"),
            table: Table::new(),
        };

        model.set_string(&["background", "type"], "wallpaper", "default");
        model.set_string(&["background", "path"], "~/Pictures/logo.jpg", "");
        model.set_string(&["background", "wallpaper_mode"], "fit", "fill");
        model.set_string(&["background", "color"], "#112233", "#000000");
        model.set_float(&["background", "wallpaper_scale"], 0.25, 1.0);
        model.set_bool(&["background", "mirror_tile"], true, false);

        let warnings = model.validate().expect("wallpaper TOML must be valid");
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");

        let toml_out = model.to_toml_string();
        let (reloaded, reload_warnings) =
            SettingsModel::from_toml_str(model.path.clone(), &toml_out).unwrap();
        assert!(reload_warnings.is_empty());
        assert_eq!(
            reloaded.get_string(&["background", "wallpaper_mode"], "fill"),
            "fit"
        );
        assert_eq!(
            reloaded.get_float(&["background", "wallpaper_scale"], 1.0),
            0.25
        );
        assert!(reloaded.get_bool(&["background", "mirror_tile"], false));

        model.set_string(&["background", "wallpaper_mode"], "tile", "fill");
        let warnings = model.validate().expect("tile wallpaper TOML must be valid");
        assert!(warnings.is_empty(), "unexpected warnings: {warnings:?}");
    }

    #[test]
    fn save_writes_config_atomically_with_private_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let dir =
            std::env::temp_dir().join(format!("nebulawm-gui-model-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cfg_path = dir.join("config.toml");

        let mut model = SettingsModel {
            path: cfg_path.clone(),
            table: Table::new(),
        };
        model.set_string(&["background", "wallpaper_mode"], "fit", "fill");
        model.save().expect("save succeeds");

        let mode = std::fs::metadata(&cfg_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "saved config.toml must have 0600 permissions");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_path_overwrites_non_table_intermediate_without_panicking() {
        let mut model = SettingsModel {
            path: PathBuf::from("/tmp/unused-config.toml"),
            table: Table::new(),
        };
        model
            .table
            .insert("background".into(), Value::String("corrupt".into()));
        model.set_string(&["background", "wallpaper_mode"], "fit", "fill");
        assert_eq!(
            model.get_string(&["background", "wallpaper_mode"], "fill"),
            "fit"
        );
    }
}
