//! Simplified GTK4 / Libadwaita configuration GUI for NebulaWM.
//!
//! Launch via `nebulawm settings` (or `nebulawm gui`). Changes are validated and
//! written to `config.toml` automatically for instant hot-reload.

#![allow(unsafe_op_in_unsafe_fn, clippy::too_many_arguments)]

pub mod gtk_ffi;
pub mod model;

use std::cell::{Cell, RefCell};
use std::ptr;
use std::rc::Rc;

use gtk_ffi::*;
use model::{BindingStatus, PRESET_ACTIONS, SettingsModel};
use toml::Table;

const APP_CSS: &str = r#"
.section-title {
    font-size: 14.5px;
    font-weight: 700;
    margin-top: 4px;
}
.row-title {
    font-weight: 600;
    font-size: 13.5px;
}
.row-subtitle {
    font-size: 12px;
    opacity: 0.70;
}
.card-frame {
    border-radius: 10px;
}
.combo-badge {
    font-family: monospace;
    font-weight: 700;
    padding: 3px 8px;
    border-radius: 6px;
    background: alpha(@theme_fg_color, 0.10);
}
.action-badge {
    font-family: monospace;
    font-size: 12px;
    opacity: 0.85;
}
.status-modified {
    font-size: 11px;
    font-weight: 700;
    color: @accent_color;
}
.status-unbound {
    font-size: 11px;
    font-weight: 700;
    color: @warning_color;
}
"#;

struct GuiState {
    model: RefCell<SettingsModel>,
    main_window: *mut GtkWidget,
    file_dialog_cancellable: Cell<*mut std::ffi::c_void>,
    suppress_signals: Cell<bool>,
    toml_buffer: *mut GtkTextBuffer,
    toml_feedback: *mut GtkWidget,
    kb_feedback: RefCell<*mut GtkWidget>,
    keybindings_list_box: RefCell<*mut GtkWidget>,
    keybind_filter_entry: RefCell<*mut GtkWidget>,
    keybind_combo_entry: RefCell<*mut GtkWidget>,
    keybind_action_entry: RefCell<*mut GtkWidget>,
    recording_key: Cell<bool>,
    record_btn: RefCell<*mut GtkWidget>,
    rebuild_callbacks: RefCell<Vec<Box<dyn Fn()>>>,
}

impl GuiState {
    unsafe fn sync_toml_preview(&self) {
        if self.toml_buffer.is_null() {
            return;
        }
        let text = self.model.borrow().to_toml_string();
        self.suppress_signals.set(true);
        set_text_buffer_text(self.toml_buffer, &text);
        self.suppress_signals.set(false);
    }

    unsafe fn on_setting_changed(&self) {
        self.sync_toml_preview();
        let _ = self.model.borrow().save();
    }

    unsafe fn refresh_all_views(&self) {
        self.suppress_signals.set(true);
        for cb in self.rebuild_callbacks.borrow().iter() {
            cb();
        }
        self.suppress_signals.set(false);
        self.sync_toml_preview();
    }

    unsafe fn set_kb_feedback(&self, msg: &str) {
        let lbl = *self.kb_feedback.borrow();
        if !lbl.is_null() {
            gtk_label_set_text(lbl, cstr(msg).as_ptr());
            gtk_widget_set_visible(lbl, i32::from(!msg.is_empty()));
        }
    }
}

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    unsafe {
        adw_init();
        let app_id = cstr("org.nebulawm.Settings");
        let app = gtk_application_new(app_id.as_ptr(), 0);
        if app.is_null() {
            return Err("Failed to initialize GTK4 application".into());
        }

        connect_signal(app, "activate", move |app_ptr| {
            build_main_window(app_ptr);
        });

        let status = g_application_run(app, 0, ptr::null_mut());
        g_object_unref(app);
        if status != 0 {
            return Err(format!("GTK application exited with code {status}").into());
        }
    }
    Ok(())
}

unsafe fn build_main_window(app: *mut GtkApplication) {
    let display = gdk_display_get_default();
    if !display.is_null() {
        let provider = gtk_css_provider_new();
        gtk_css_provider_load_from_string(provider, cstr(APP_CSS).as_ptr());
        gtk_style_context_add_provider_for_display(
            display,
            provider,
            GTK_STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        g_object_unref(provider);
    }

    let (initial_model, _) = SettingsModel::load().unwrap_or_else(|_| {
        (
            SettingsModel {
                path: driftwm::config::config_path(),
                table: Table::new(),
            },
            Vec::new(),
        )
    });

    let win = gtk_application_window_new(app);
    gtk_window_set_title(win, cstr("NebulaWM Settings").as_ptr());
    gtk_window_set_default_size(win, 880, 640);

    let toml_tv = gtk_text_view_new();
    gtk_text_view_set_monospace(toml_tv, 1);
    gtk_text_view_set_top_margin(toml_tv, 12);
    gtk_text_view_set_bottom_margin(toml_tv, 12);
    gtk_text_view_set_left_margin(toml_tv, 12);
    gtk_text_view_set_right_margin(toml_tv, 12);
    let toml_buffer = gtk_text_view_get_buffer(toml_tv);

    let toml_feedback = gtk_label_new(ptr::null());
    gtk_label_set_xalign(toml_feedback, 0.0);
    add_css_class(toml_feedback, "row-subtitle");

    let file_dialog_cancellable = g_cancellable_new();
    let state = Rc::new(GuiState {
        model: RefCell::new(initial_model),
        main_window: win,
        file_dialog_cancellable: Cell::new(file_dialog_cancellable),
        suppress_signals: Cell::new(false),
        toml_buffer,
        toml_feedback,
        kb_feedback: RefCell::new(ptr::null_mut()),
        keybindings_list_box: RefCell::new(ptr::null_mut()),
        keybind_filter_entry: RefCell::new(ptr::null_mut()),
        keybind_combo_entry: RefCell::new(ptr::null_mut()),
        keybind_action_entry: RefCell::new(ptr::null_mut()),
        recording_key: Cell::new(false),
        record_btn: RefCell::new(ptr::null_mut()),
        rebuild_callbacks: RefCell::new(Vec::new()),
    });

    // Clean, minimal header bar
    let header = gtk_header_bar_new();

    let reset_all_btn = gtk_button_new_with_label(cstr("Reset Defaults").as_ptr());
    add_css_class(reset_all_btn, "destructive-action");
    {
        let st = Rc::clone(&state);
        connect_signal(reset_all_btn, "clicked", move |_| {
            st.model.borrow_mut().reset_all_to_defaults();
            st.refresh_all_views();
            st.on_setting_changed();
        });
    }
    gtk_header_bar_pack_end(header, reset_all_btn);

    let reload_btn = gtk_button_new_with_label(cstr("Reload").as_ptr());
    {
        let st = Rc::clone(&state);
        connect_signal(reload_btn, "clicked", move |_| {
            let path = st.model.borrow().path.clone();
            if let Ok((m, _)) = SettingsModel::load_from_path(path) {
                *st.model.borrow_mut() = m;
                st.refresh_all_views();
            }
        });
    }
    gtk_header_bar_pack_end(header, reload_btn);

    gtk_window_set_titlebar(win, header);

    // Key press controller for recording keybindings
    {
        let st = Rc::clone(&state);
        connect_key_pressed(win, move |keyval, _keycode, mods| {
            if !st.recording_key.get() {
                return false;
            }
            let mod_key = st.model.borrow().get_string(&["mod_key"], "super");
            if let Some(combo) = gdk_key_to_combo(keyval, mods, &mod_key) {
                st.recording_key.set(false);
                let btn = *st.record_btn.borrow();
                if !btn.is_null() {
                    gtk_button_set_label(btn, cstr("Record").as_ptr());
                    remove_css_class(btn, "suggested-action");
                }
                let entry = *st.keybind_combo_entry.borrow();
                if !entry.is_null() {
                    set_entry_text(entry, &combo);
                }
                st.set_kb_feedback("");
                return true;
            }
            false
        });
    }

    // Sidebar + Stack layout (4 core tabs)
    let paned = gtk_paned_new(GTK_ORIENTATION_HORIZONTAL);
    gtk_widget_set_hexpand(paned, 1);
    gtk_widget_set_vexpand(paned, 1);
    gtk_paned_set_position(paned, 185);
    gtk_paned_set_shrink_start_child(paned, 0);
    gtk_paned_set_resize_start_child(paned, 0);

    let stack = gtk_stack_new();
    gtk_stack_set_transition_type(stack, GTK_STACK_TRANSITION_TYPE_CROSSFADE);
    gtk_widget_set_hexpand(stack, 1);
    gtk_widget_set_vexpand(stack, 1);

    let sidebar = gtk_stack_sidebar_new();
    gtk_stack_sidebar_set_stack(sidebar, stack);
    gtk_widget_set_size_request(sidebar, 180, -1);

    gtk_paned_set_start_child(paned, sidebar);
    gtk_paned_set_end_child(paned, stack);

    add_stack_page(
        stack,
        "general",
        "General & Layout",
        build_general_page(&state),
    );
    add_stack_page(
        stack,
        "keybindings",
        "Keybindings",
        build_keybindings_page(&state),
    );
    add_stack_page(
        stack,
        "appearance",
        "Appearance",
        build_appearance_page(&state),
    );
    add_stack_page(
        stack,
        "raw_toml",
        "Raw TOML",
        build_raw_toml_page(&state, toml_tv),
    );

    state.sync_toml_preview();
    {
        let st = Rc::clone(&state);
        connect_signal(win, "destroy", move |_| {
            let canc = st.file_dialog_cancellable.replace(ptr::null_mut());
            if !canc.is_null() {
                g_cancellable_cancel(canc);
                g_object_unref(canc);
            }
            // Break the Rc<GuiState> cycle held by rebuild callbacks so GuiState
            // drops cleanly when the window is destroyed.
            st.rebuild_callbacks.borrow_mut().clear();
        });
    }
    gtk_window_set_child(win, paned);
    gtk_window_present(win);
}

unsafe fn add_stack_page(
    stack: *mut GtkWidget,
    name: &str,
    title: &str,
    content_vbox: *mut GtkWidget,
) {
    let sw = gtk_scrolled_window_new();
    gtk_scrolled_window_set_policy(sw, GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
    gtk_widget_set_hexpand(sw, 1);
    gtk_widget_set_vexpand(sw, 1);
    set_margins(content_vbox, 12, 20, 6, 6);
    gtk_scrolled_window_set_child(sw, content_vbox);
    gtk_stack_add_titled(stack, sw, cstr(name).as_ptr(), cstr(title).as_ptr());
}

// ============================================================================
// Control Binding Helpers
// ============================================================================

unsafe fn bind_switch_row(
    state: &Rc<GuiState>,
    card: *mut GtkWidget,
    title: &str,
    subtitle: &str,
    path: &'static [&'static str],
    default: bool,
) -> *mut GtkWidget {
    let sw = gtk_switch_new();
    let initial = state.model.borrow().get_bool(path, default);
    gtk_switch_set_active(sw, i32::from(initial));

    {
        let st = Rc::clone(state);
        connect_notify(sw, "notify::active", move |w| {
            if st.suppress_signals.get() {
                return;
            }
            let val = gtk_switch_get_active(w) != 0;
            st.model.borrow_mut().set_bool(path, val, default);
            st.on_setting_changed();
        });
    }
    {
        let st = Rc::clone(state);
        state.rebuild_callbacks.borrow_mut().push(Box::new(move || {
            let v = st.model.borrow().get_bool(path, default);
            gtk_switch_set_active(sw, i32::from(v));
        }));
    }
    append_setting_row(card, title, subtitle, sw)
}

unsafe fn bind_float_row(
    state: &Rc<GuiState>,
    card: *mut GtkWidget,
    title: &str,
    subtitle: &str,
    path: &'static [&'static str],
    default: f64,
    min: f64,
    max: f64,
    step: f64,
    digits: u32,
) -> *mut GtkWidget {
    let spin = gtk_spin_button_new_with_range(min, max, step);
    gtk_spin_button_set_digits(spin, digits);
    let initial = state.model.borrow().get_float(path, default);
    gtk_spin_button_set_value(spin, initial);

    {
        let st = Rc::clone(state);
        connect_signal(spin, "value-changed", move |w| {
            if st.suppress_signals.get() {
                return;
            }
            let val = gtk_spin_button_get_value(w);
            st.model.borrow_mut().set_float(path, val, default);
            st.on_setting_changed();
        });
    }
    {
        let st = Rc::clone(state);
        state.rebuild_callbacks.borrow_mut().push(Box::new(move || {
            let v = st.model.borrow().get_float(path, default);
            gtk_spin_button_set_value(spin, v);
        }));
    }

    append_setting_row(card, title, subtitle, spin)
}

unsafe fn bind_int_row(
    state: &Rc<GuiState>,
    card: *mut GtkWidget,
    title: &str,
    subtitle: &str,
    path: &'static [&'static str],
    default: i64,
    min: i64,
    max: i64,
    step: i64,
) {
    let spin = gtk_spin_button_new_with_range(min as f64, max as f64, step as f64);
    gtk_spin_button_set_digits(spin, 0);
    let initial = state.model.borrow().get_int(path, default);
    gtk_spin_button_set_value(spin, initial as f64);

    {
        let st = Rc::clone(state);
        connect_signal(spin, "value-changed", move |w| {
            if st.suppress_signals.get() {
                return;
            }
            let val = gtk_spin_button_get_value(w).round() as i64;
            st.model.borrow_mut().set_int(path, val, default);
            st.on_setting_changed();
        });
    }
    {
        let st = Rc::clone(state);
        state.rebuild_callbacks.borrow_mut().push(Box::new(move || {
            let v = st.model.borrow().get_int(path, default);
            gtk_spin_button_set_value(spin, v as f64);
        }));
    }

    append_setting_row(card, title, subtitle, spin);
}

unsafe fn bind_dropdown_row(
    state: &Rc<GuiState>,
    card: *mut GtkWidget,
    title: &str,
    subtitle: &str,
    path: &'static [&'static str],
    options: &'static [&'static str],
    default: &'static str,
) {
    let cur = state.model.borrow().get_string(path, default);
    let idx = options.iter().position(|&o| o == cur).unwrap_or(0);
    let dd = make_dropdown(options, idx);

    {
        let st = Rc::clone(state);
        connect_notify(dd, "notify::selected", move |w| {
            if st.suppress_signals.get() {
                return;
            }
            let sel = gtk_drop_down_get_selected(w) as usize;
            if let Some(&val) = options.get(sel) {
                st.model.borrow_mut().set_string(path, val, default);
                st.on_setting_changed();
            }
        });
    }
    {
        let st = Rc::clone(state);
        state.rebuild_callbacks.borrow_mut().push(Box::new(move || {
            let c = st.model.borrow().get_string(path, default);
            let i = options.iter().position(|&o| o == c).unwrap_or(0);
            gtk_drop_down_set_selected(dd, i as u32);
        }));
    }

    append_setting_row(card, title, subtitle, dd);
}

unsafe fn bind_labeled_dropdown_row<F: Fn() + 'static>(
    state: &Rc<GuiState>,
    card: *mut GtkWidget,
    title: &str,
    subtitle: &str,
    path: &'static [&'static str],
    options: &'static [(&'static str, &'static str)],
    default: &'static str,
    on_change: F,
) -> *mut GtkWidget {
    let cur = state.model.borrow().get_string(path, default);
    let idx = options.iter().position(|&(val, _)| val == cur).unwrap_or(0);
    let labels: Vec<&str> = options.iter().map(|&(_, lbl)| lbl).collect();
    let dd = make_dropdown(&labels, idx);

    {
        let st = Rc::clone(state);
        connect_notify(dd, "notify::selected", move |w| {
            if st.suppress_signals.get() {
                return;
            }
            let sel = gtk_drop_down_get_selected(w) as usize;
            if let Some(&(val, _)) = options.get(sel) {
                st.model.borrow_mut().set_string(path, val, default);
                on_change();
                st.on_setting_changed();
            }
        });
    }
    {
        let st = Rc::clone(state);
        state.rebuild_callbacks.borrow_mut().push(Box::new(move || {
            let c = st.model.borrow().get_string(path, default);
            let i = options.iter().position(|&(val, _)| val == c).unwrap_or(0);
            gtk_drop_down_set_selected(dd, i as u32);
        }));
    }

    append_setting_row(card, title, subtitle, dd)
}

unsafe fn bind_file_path_row<F: Fn(&str) + 'static>(
    state: &Rc<GuiState>,
    card: *mut GtkWidget,
    title: &str,
    subtitle: &str,
    path: &'static [&'static str],
    default: &'static str,
    placeholder: &str,
    dialog_title: &'static str,
    on_picked: F,
) -> *mut GtkWidget {
    let hbox = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
    let entry = gtk_entry_new();
    gtk_entry_set_placeholder_text(entry, cstr(placeholder).as_ptr());
    gtk_widget_set_size_request(entry, 210, -1);
    let cur = state.model.borrow().get_string(path, default);
    set_entry_text(entry, &cur);

    let browse_btn = gtk_button_new_with_label(cstr("Browse...").as_ptr());

    {
        let st = Rc::clone(state);
        connect_signal(entry, "changed", move |w| {
            if st.suppress_signals.get() {
                return;
            }
            let val = get_entry_text(w);
            st.model.borrow_mut().set_string(path, val.trim(), default);
            st.on_setting_changed();
        });
    }
    {
        let st = Rc::clone(state);
        let on_picked = Rc::new(on_picked);
        connect_signal(browse_btn, "clicked", move |_| {
            let st2 = Rc::clone(&st);
            let on_picked2 = Rc::clone(&on_picked);
            open_file_dialog(
                st.main_window,
                st.file_dialog_cancellable.get(),
                dialog_title,
                move |chosen| {
                    st2.suppress_signals.set(true);
                    set_entry_text(entry, &chosen);
                    st2.suppress_signals.set(false);
                    st2.model.borrow_mut().set_string(path, &chosen, default);
                    on_picked2(&chosen);
                    st2.on_setting_changed();
                },
            );
        });
    }
    {
        let st = Rc::clone(state);
        state.rebuild_callbacks.borrow_mut().push(Box::new(move || {
            let c = st.model.borrow().get_string(path, default);
            set_entry_text(entry, &c);
        }));
    }

    gtk_box_append(hbox, entry);
    gtk_box_append(hbox, browse_btn);
    append_setting_row(card, title, subtitle, hbox)
}

unsafe fn bind_color_row(
    state: &Rc<GuiState>,
    card: *mut GtkWidget,
    title: &str,
    subtitle: &str,
    path: &'static [&'static str],
    default: &'static str,
) -> *mut GtkWidget {
    bind_color_row_alpha(state, card, title, subtitle, path, default, true)
}

unsafe fn bind_color_row_alpha(
    state: &Rc<GuiState>,
    card: *mut GtkWidget,
    title: &str,
    subtitle: &str,
    path: &'static [&'static str],
    default: &'static str,
    with_alpha: bool,
) -> *mut GtkWidget {
    let dialog = gtk_color_dialog_new();
    gtk_color_dialog_set_with_alpha(dialog, i32::from(with_alpha));
    let color_btn = gtk_color_dialog_button_new(dialog);

    let initial_hex = state.model.borrow().get_string(path, default);
    let initial_rgba = parse_hex_to_rgba(&initial_hex);
    gtk_color_dialog_button_set_rgba(color_btn, &initial_rgba);

    {
        let st = Rc::clone(state);
        connect_notify(color_btn, "notify::rgba", move |w| {
            if st.suppress_signals.get() {
                return;
            }
            let ptr = gtk_color_dialog_button_get_rgba(w);
            if !ptr.is_null() {
                let mut rgba = *ptr;
                if !with_alpha {
                    rgba.alpha = 1.0;
                }
                let hex = rgba_to_hex(&rgba);
                st.model.borrow_mut().set_string(path, &hex, default);
                st.on_setting_changed();
            }
        });
    }
    {
        let st = Rc::clone(state);
        state.rebuild_callbacks.borrow_mut().push(Box::new(move || {
            let hex = st.model.borrow().get_string(path, default);
            let rgba = parse_hex_to_rgba(&hex);
            gtk_color_dialog_button_set_rgba(color_btn, &rgba);
        }));
    }

    append_setting_row(card, title, subtitle, color_btn)
}

// ============================================================================
// PAGE 1: GENERAL & LAYOUT
// ============================================================================

unsafe fn build_general_page(state: &Rc<GuiState>) -> *mut GtkWidget {
    let page = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);

    // 1. Core Behavior
    let (core_outer, core_card) = make_section_card("General", None);
    bind_dropdown_row(
        state,
        core_card,
        "Modifier Key",
        "Primary compositor key used for 'mod+...' shortcuts",
        &["mod_key"],
        &["super", "alt", "mod3"],
        "super",
    );
    bind_dropdown_row(
        state,
        core_card,
        "Default Layout Mode",
        "Startup layout mode (cycle at runtime with Mod+L)",
        &["default_layout"],
        &["canvas", "scrolling", "tiling", "monocle"],
        "canvas",
    );
    bind_switch_row(
        state,
        core_card,
        "Noctalia Desktop Shell",
        "Automatically launch the Noctalia bar and shell on startup",
        &["noctalia_shell"],
        true,
    );
    bind_switch_row(
        state,
        core_card,
        "Focus Follows Mouse",
        "Move keyboard focus to windows under the pointer",
        &["focus_follows_mouse"],
        false,
    );
    gtk_box_append(page, core_outer);

    // 2. Placement & Snapping
    let (snap_outer, snap_card) = make_section_card("Placement & Snapping", None);
    bind_dropdown_row(
        state,
        snap_card,
        "New Window Placement",
        "Where new windows open on the canvas",
        &["window_placement"],
        &["auto", "center", "cursor"],
        "auto",
    );
    bind_switch_row(
        state,
        snap_card,
        "Magnetic Window Snapping",
        "Snap windows to neighboring edges while dragging",
        &["snap", "enabled"],
        true,
    );
    bind_float_row(
        state,
        snap_card,
        "Window Gap (px)",
        "Space between snapped and tiled windows",
        &["snap", "gap"],
        12.0,
        0.0,
        64.0,
        1.0,
        0,
    );
    bind_float_row(
        state,
        snap_card,
        "Outer Screen Gap (px)",
        "Margin from screen edges",
        &["snap", "outer_gap"],
        12.0,
        0.0,
        64.0,
        1.0,
        0,
    );
    gtk_box_append(page, snap_outer);

    // 3. Feel & Input
    let (nav_outer, nav_card) = make_section_card("Animations & Input", None);
    bind_float_row(
        state,
        nav_card,
        "Window Animation Speed",
        "0.05 = slow, 0.5 = default, 1.0 = instant",
        &["effects", "animation_speed"],
        0.5,
        0.05,
        1.0,
        0.05,
        2,
    );
    bind_float_row(
        state,
        nav_card,
        "Camera Panning Lerp Speed",
        "How fast the camera glides toward focused windows",
        &["navigation", "camera_speed"],
        0.3,
        0.05,
        1.0,
        0.05,
        2,
    );
    bind_float_row(
        state,
        nav_card,
        "Trackpad Momentum (Drift)",
        "Inertia coast after flicking the trackpad (0.0 = off)",
        &["navigation", "drift"],
        0.5,
        0.0,
        0.98,
        0.05,
        2,
    );
    bind_switch_row(
        state,
        nav_card,
        "Trackpad Natural Scrolling",
        "Content follows finger movement direction",
        &["input", "trackpad", "natural_scroll"],
        true,
    );
    gtk_box_append(page, nav_outer);

    page
}

// ============================================================================
// PAGE 2: KEYBINDINGS
// ============================================================================

unsafe fn build_keybindings_page(state: &Rc<GuiState>) -> *mut GtkWidget {
    let page = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);

    // 1. Compact Quick Editor
    let (editor_outer, editor_card) = make_section_card("Set Shortcut", None);

    let combo_hbox = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
    let combo_entry = gtk_entry_new();
    gtk_entry_set_placeholder_text(combo_entry, cstr("e.g. mod+return").as_ptr());
    gtk_widget_set_size_request(combo_entry, 170, -1);

    let record_btn = gtk_button_new_with_label(cstr("Record").as_ptr());
    {
        let st = Rc::clone(state);
        connect_signal(record_btn, "clicked", move |btn| {
            let now_rec = !st.recording_key.get();
            st.recording_key.set(now_rec);
            if now_rec {
                gtk_button_set_label(btn, cstr("Press Key...").as_ptr());
                add_css_class(btn, "suggested-action");
            } else {
                gtk_button_set_label(btn, cstr("Record").as_ptr());
                remove_css_class(btn, "suggested-action");
            }
        });
    }
    gtk_box_append(combo_hbox, combo_entry);
    gtk_box_append(combo_hbox, record_btn);
    append_setting_row(
        editor_card,
        "Shortcut",
        "Record a key chord or type it",
        combo_hbox,
    );

    let preset_labels: Vec<&str> = std::iter::once("Preset...")
        .chain(PRESET_ACTIONS.iter().map(|(_, label)| *label))
        .collect();
    let preset_dd = make_dropdown(&preset_labels, 0);

    let action_hbox = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 6);
    let action_entry = gtk_entry_new();
    gtk_entry_set_placeholder_text(action_entry, cstr("Action or 'exec <cmd>'").as_ptr());
    gtk_widget_set_size_request(action_entry, 190, -1);

    {
        connect_notify(preset_dd, "notify::selected", move |dd| {
            let idx = gtk_drop_down_get_selected(dd) as usize;
            if idx > 0
                && let Some(&(act_cmd, _)) = PRESET_ACTIONS.get(idx - 1)
            {
                set_entry_text(action_entry, act_cmd);
            }
        });
    }

    let apply_kb_btn = gtk_button_new_with_label(cstr("Save").as_ptr());
    add_css_class(apply_kb_btn, "suggested-action");
    {
        let st = Rc::clone(state);
        connect_signal(apply_kb_btn, "clicked", move |_| {
            let combo = get_entry_text(combo_entry);
            let act = get_entry_text(action_entry);
            // Drop the mutable borrow before `populate_keybindings_list` /
            // `on_setting_changed` immutably borrow `st.model`.
            let result = st.model.borrow_mut().set_keybinding(&combo, &act);
            match result {
                Ok(()) => {
                    st.set_kb_feedback("");
                    populate_keybindings_list(&st);
                    st.on_setting_changed();
                }
                Err(e) => {
                    st.set_kb_feedback(&e);
                }
            }
        });
    }

    gtk_box_append(action_hbox, preset_dd);
    gtk_box_append(action_hbox, action_entry);
    gtk_box_append(action_hbox, apply_kb_btn);
    append_setting_row(
        editor_card,
        "Action",
        "Pick a preset or enter a custom command",
        action_hbox,
    );

    let kb_feedback = gtk_label_new(ptr::null());
    gtk_label_set_xalign(kb_feedback, 0.0);
    set_margins(kb_feedback, 4, 6, 14, 14);
    add_css_class(kb_feedback, "status-unbound");
    gtk_widget_set_visible(kb_feedback, 0);
    gtk_box_append(editor_card, kb_feedback);

    *state.kb_feedback.borrow_mut() = kb_feedback;
    *state.keybind_combo_entry.borrow_mut() = combo_entry;
    *state.keybind_action_entry.borrow_mut() = action_entry;
    *state.record_btn.borrow_mut() = record_btn;
    gtk_box_append(page, editor_outer);

    // 2. Shortcuts List
    let (list_outer, list_card) = make_section_card("Shortcuts", None);

    let filter_entry = gtk_search_entry_new();
    gtk_search_entry_set_placeholder_text(filter_entry, cstr("Filter shortcuts...").as_ptr());
    gtk_widget_set_hexpand(filter_entry, 1);
    append_setting_row(list_card, "Search", "", filter_entry);

    let list_vbox = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
    gtk_box_append(list_card, list_vbox);

    *state.keybindings_list_box.borrow_mut() = list_vbox;
    *state.keybind_filter_entry.borrow_mut() = filter_entry;

    {
        let st = Rc::clone(state);
        connect_signal(filter_entry, "search-changed", move |_| {
            populate_keybindings_list(&st);
        });
    }
    {
        let st = Rc::clone(state);
        state.rebuild_callbacks.borrow_mut().push(Box::new(move || {
            populate_keybindings_list(&st);
        }));
    }

    populate_keybindings_list(state);
    gtk_box_append(page, list_outer);
    page
}

unsafe fn populate_keybindings_list(state: &Rc<GuiState>) {
    let list_vbox = *state.keybindings_list_box.borrow();
    if list_vbox.is_null() {
        return;
    }
    clear_box(list_vbox);

    let filter = {
        let fe = *state.keybind_filter_entry.borrow();
        if fe.is_null() {
            String::new()
        } else {
            get_entry_text(fe).to_lowercase()
        }
    };

    let rows = state.model.borrow().keybinding_rows();
    for item in rows {
        if !filter.is_empty()
            && !item.combo.to_lowercase().contains(&filter)
            && !item.action.to_lowercase().contains(&filter)
            && !item.description.to_lowercase().contains(&filter)
        {
            continue;
        }

        let sep = gtk_separator_new(GTK_ORIENTATION_HORIZONTAL);
        gtk_box_append(list_vbox, sep);

        let row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
        set_margins(row, 7, 7, 14, 14);

        let combo_lbl = gtk_label_new(cstr(&item.combo).as_ptr());
        add_css_class(combo_lbl, "combo-badge");
        gtk_widget_set_valign(combo_lbl, GTK_ALIGN_CENTER);
        gtk_box_append(row, combo_lbl);

        let mid_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 1);
        gtk_widget_set_hexpand(mid_box, 1);
        gtk_widget_set_valign(mid_box, GTK_ALIGN_CENTER);

        let desc_lbl = gtk_label_new(cstr(&item.description).as_ptr());
        gtk_label_set_xalign(desc_lbl, 0.0);
        add_css_class(desc_lbl, "row-title");
        gtk_box_append(mid_box, desc_lbl);

        let act_lbl = gtk_label_new(cstr(&item.action).as_ptr());
        gtk_label_set_xalign(act_lbl, 0.0);
        add_css_class(act_lbl, "action-badge");
        gtk_box_append(mid_box, act_lbl);
        gtk_box_append(row, mid_box);

        if !matches!(item.status, BindingStatus::Default) {
            let (badge_txt, cls) = match &item.status {
                BindingStatus::Modified { .. } => ("Modified", "status-modified"),
                BindingStatus::Custom => ("Custom", "status-modified"),
                BindingStatus::Unbound { .. } => ("Unbound", "status-unbound"),
                BindingStatus::Default => ("", ""),
            };
            let st_lbl = gtk_label_new(cstr(badge_txt).as_ptr());
            add_css_class(st_lbl, cls);
            gtk_widget_set_valign(st_lbl, GTK_ALIGN_CENTER);
            gtk_box_append(row, st_lbl);
        }

        let edit_btn = gtk_button_new_with_label(cstr("Edit").as_ptr());
        gtk_widget_set_valign(edit_btn, GTK_ALIGN_CENTER);
        {
            let st = Rc::clone(state);
            let c_str = item.combo.clone();
            let a_str = item.action.clone();
            connect_signal(edit_btn, "clicked", move |_| {
                let ce = *st.keybind_combo_entry.borrow();
                let ae = *st.keybind_action_entry.borrow();
                if !ce.is_null() {
                    set_entry_text(ce, &c_str);
                }
                if !ae.is_null() {
                    set_entry_text(ae, &a_str);
                }
            });
        }
        gtk_box_append(row, edit_btn);

        if matches!(item.status, BindingStatus::Default) {
            let unbind_btn = gtk_button_new_with_label(cstr("Unbind").as_ptr());
            gtk_widget_set_valign(unbind_btn, GTK_ALIGN_CENTER);
            {
                let st = Rc::clone(state);
                let c_str = item.combo.clone();
                connect_signal(unbind_btn, "clicked", move |_| {
                    let _ = st.model.borrow_mut().set_keybinding(&c_str, "none");
                    populate_keybindings_list(&st);
                    st.on_setting_changed();
                });
            }
            gtk_box_append(row, unbind_btn);
        } else {
            let lbl = if matches!(item.status, BindingStatus::Custom) {
                "Delete"
            } else {
                "Reset"
            };
            let reset_btn = gtk_button_new_with_label(cstr(lbl).as_ptr());
            gtk_widget_set_valign(reset_btn, GTK_ALIGN_CENTER);
            {
                let st = Rc::clone(state);
                let c_str = item.combo.clone();
                connect_signal(reset_btn, "clicked", move |_| {
                    st.model.borrow_mut().reset_keybinding(&c_str);
                    populate_keybindings_list(&st);
                    st.on_setting_changed();
                });
            }
            gtk_box_append(row, reset_btn);
        }

        gtk_box_append(list_vbox, row);
    }
}

// ============================================================================
// PAGE 3: APPEARANCE
// ============================================================================

unsafe fn build_appearance_page(state: &Rc<GuiState>) -> *mut GtkWidget {
    let page = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);

    // 1. Window Decorations
    let (dec_outer, dec_card) = make_section_card("Window Decorations", None);
    bind_dropdown_row(
        state,
        dec_card,
        "Decoration Mode",
        "\"client\" = app title bar; \"minimal\" = shadow & border only; \"none\" = no chrome",
        &["decorations", "default_mode"],
        &["client", "minimal", "none"],
        "client",
    );
    bind_int_row(
        state,
        dec_card,
        "Corner Radius (px)",
        "Rounded window corners (0 = sharp)",
        &["decorations", "corner_radius"],
        10,
        0,
        32,
        1,
    );
    bind_switch_row(
        state,
        dec_card,
        "Window Drop Shadow",
        "Render soft shadows beneath windows",
        &["decorations", "shadow"],
        true,
    );
    bind_int_row(
        state,
        dec_card,
        "Border Width (px)",
        "Window outline width (0 = no border)",
        &["decorations", "border_width"],
        0,
        0,
        16,
        1,
    );
    bind_color_row(
        state,
        dec_card,
        "Focused Border Color",
        "Active window outline color",
        &["decorations", "border_color_focused"],
        "#333333",
    );
    bind_color_row(
        state,
        dec_card,
        "Unfocused Border Color",
        "Inactive window outline color",
        &["decorations", "border_color"],
        "#333333",
    );
    bind_float_row(
        state,
        dec_card,
        "Unfocused Window Opacity",
        "Default opacity for inactive windows",
        &["decorations", "opacity"],
        1.0,
        0.1,
        1.0,
        0.05,
        2,
    );
    gtk_box_append(page, dec_outer);

    // 2. Wallpaper & Background
    let (wp_outer, wp_card) = make_section_card("Wallpaper & Background", None);
    let wp_mode_row: Rc<Cell<*mut GtkWidget>> = Rc::new(Cell::new(ptr::null_mut()));
    let wp_color_row: Rc<Cell<*mut GtkWidget>> = Rc::new(Cell::new(ptr::null_mut()));
    let wp_scale_row: Rc<Cell<*mut GtkWidget>> = Rc::new(Cell::new(ptr::null_mut()));
    let wp_mirror_row: Rc<Cell<*mut GtkWidget>> = Rc::new(Cell::new(ptr::null_mut()));

    let sync_wp_sensitivity: Rc<dyn Fn()> = {
        let st = Rc::clone(state);
        let mode_row = Rc::clone(&wp_mode_row);
        let color_row = Rc::clone(&wp_color_row);
        let scale_row = Rc::clone(&wp_scale_row);
        let mirror_row = Rc::clone(&wp_mirror_row);
        Rc::new(move || {
            let model = st.model.borrow();
            let bg_type = model.get_string(&["background", "type"], "default");
            let wp_mode = model.get_string(&["background", "wallpaper_mode"], "fill");
            drop(model);

            let is_wallpaper = bg_type == "wallpaper";
            let is_image = is_wallpaper || bg_type == "tile";
            let is_tiled = bg_type == "tile" || (is_wallpaper && wp_mode == "tile");
            let uses_scale = is_tiled || (is_wallpaper && wp_mode == "center");

            let set_sens = |cell: &Rc<Cell<*mut GtkWidget>>, enabled: bool| {
                let w = cell.get();
                if !w.is_null() {
                    gtk_widget_set_sensitive(w, i32::from(enabled));
                }
            };
            set_sens(&mode_row, is_wallpaper);
            set_sens(&color_row, is_image);
            set_sens(&scale_row, uses_scale);
            set_sens(&mirror_row, is_tiled);
        })
    };

    {
        let sync = Rc::clone(&sync_wp_sensitivity);
        bind_labeled_dropdown_row(
            state,
            wp_card,
            "Background Type",
            "Fixed screen wallpaper, scrolling canvas tile, dot grid, GLSL shader, or external daemon",
            &["background", "type"],
            &[
                ("default", "Default (Dot Grid)"),
                ("wallpaper", "Wallpaper (Fixed to Screen)"),
                ("tile", "Tile (Scrolls with Canvas)"),
                ("shader", "Custom GLSL Shader"),
                ("none", "None (External Daemon)"),
            ],
            "default",
            move || sync(),
        );
    }

    {
        let st = Rc::clone(state);
        let sync = Rc::clone(&sync_wp_sensitivity);
        bind_file_path_row(
            state,
            wp_card,
            "Wallpaper / Shader Path",
            "Image (PNG/JPEG/TIFF) or .glsl shader file",
            &["background", "path"],
            "",
            "~/Pictures/wallpaper.jpg",
            "Choose Wallpaper or Shader",
            move |chosen| {
                let cur_type = st
                    .model
                    .borrow()
                    .get_string(&["background", "type"], "default");
                if matches!(cur_type.as_str(), "default" | "none") {
                    let lower = chosen.to_ascii_lowercase();
                    let next_type = if lower.ends_with(".glsl") {
                        "shader"
                    } else if lower.ends_with(".tif") || lower.ends_with(".tiff") {
                        "tile"
                    } else {
                        "wallpaper"
                    };
                    st.model
                        .borrow_mut()
                        .set_string(&["background", "type"], next_type, "default");
                    st.refresh_all_views();
                } else {
                    sync();
                }
            },
        );
    }

    {
        let sync = Rc::clone(&sync_wp_sensitivity);
        let row = bind_labeled_dropdown_row(
            state,
            wp_card,
            "Wallpaper Fit Mode",
            "Fit & Center align to the usable screen area below bars/panels",
            &["background", "wallpaper_mode"],
            &[
                ("fill", "Fill (Crop to Screen)"),
                ("fit", "Fit Screen (Centered Below Bar)"),
                ("stretch", "Stretch to Screen"),
                ("center", "Center (Native Size)"),
                ("tile", "Tile Across Screen"),
            ],
            "fill",
            move || sync(),
        );
        wp_mode_row.set(row);
    }

    {
        let row = bind_color_row_alpha(
            state,
            wp_card,
            "Backdrop Fill Color",
            "Solid color behind transparent PNG wallpapers and Fit/Center bars",
            &["background", "color"],
            "#000000",
            false,
        );
        wp_color_row.set(row);
    }

    {
        let row = bind_float_row(
            state,
            wp_card,
            "Tile / Center Scale",
            "Scale multiplier for Tile and Center modes (lower to fit more tiles)",
            &["background", "wallpaper_scale"],
            1.0,
            0.05,
            4.0,
            0.05,
            2,
        );
        wp_scale_row.set(row);
    }

    {
        let row = bind_switch_row(
            state,
            wp_card,
            "Mirror Tile Edges",
            "Reflect alternating tiles so non-seamless images repeat cleanly",
            &["background", "mirror_tile"],
            false,
        );
        wp_mirror_row.set(row);
    }

    {
        let sync = Rc::clone(&sync_wp_sensitivity);
        state.rebuild_callbacks.borrow_mut().push(Box::new(move || {
            sync();
        }));
    }
    sync_wp_sensitivity();
    gtk_box_append(page, wp_outer);

    // 3. Backdrop Blur
    let (blur_outer, blur_card) = make_section_card("Backdrop Blur", None);
    bind_switch_row(
        state,
        blur_card,
        "Window Backdrop Blur",
        "Frosted glass Kawase blur behind windows",
        &["decorations", "blur"],
        false,
    );
    bind_int_row(
        state,
        blur_card,
        "Blur Radius (Passes)",
        "Number of Kawase blur passes",
        &["effects", "blur_radius"],
        5,
        1,
        10,
        1,
    );
    bind_float_row(
        state,
        blur_card,
        "Blur Strength",
        "Per-pass blur spread multiplier",
        &["effects", "blur_strength"],
        1.5,
        0.2,
        5.0,
        0.1,
        1,
    );
    gtk_box_append(page, blur_outer);

    page
}

// ============================================================================
// PAGE 4: RAW TOML
// ============================================================================

unsafe fn build_raw_toml_page(state: &Rc<GuiState>, toml_tv: *mut GtkWidget) -> *mut GtkWidget {
    let page = gtk_box_new(GTK_ORIENTATION_VERTICAL, 8);

    let (outer, card) = make_section_card(
        "Raw config.toml",
        Some("Edit TOML directly for advanced settings (window rules, outputs, gestures)."),
    );

    let btn_row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 10);
    let apply_raw_btn = gtk_button_new_with_label(cstr("Apply & Save TOML").as_ptr());
    add_css_class(apply_raw_btn, "suggested-action");

    {
        let st = Rc::clone(state);
        connect_signal(apply_raw_btn, "clicked", move |_| {
            let raw_text = get_text_buffer_text(st.toml_buffer);
            let path = st.model.borrow().path.clone();
            match SettingsModel::from_toml_str(path, &raw_text) {
                Ok((new_model, warnings)) => {
                    *st.model.borrow_mut() = new_model;
                    st.refresh_all_views();
                    let _ = st.model.borrow().save();
                    if warnings.is_empty() {
                        gtk_label_set_text(st.toml_feedback, cstr("Saved").as_ptr());
                    } else {
                        gtk_label_set_text(
                            st.toml_feedback,
                            cstr(&format!("Saved ({})", warnings.join("; "))).as_ptr(),
                        );
                    }
                }
                Err(e) => {
                    gtk_label_set_text(st.toml_feedback, cstr(&e).as_ptr());
                }
            }
        });
    }

    gtk_box_append(btn_row, state.toml_feedback);
    gtk_box_append(btn_row, apply_raw_btn);
    append_setting_row(
        card,
        "Direct Editor",
        "Validated before writing to disk",
        btn_row,
    );

    let sep = gtk_separator_new(GTK_ORIENTATION_HORIZONTAL);
    gtk_box_append(card, sep);

    gtk_widget_set_size_request(toml_tv, -1, 440);
    gtk_widget_set_hexpand(toml_tv, 1);
    gtk_widget_set_vexpand(toml_tv, 1);
    gtk_box_append(card, toml_tv);

    gtk_box_append(page, outer);
    page
}
