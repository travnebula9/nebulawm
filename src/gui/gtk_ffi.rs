//! Safe, ergonomic Rust helpers wrapping GTK4 and Libadwaita C APIs.

#![allow(unsafe_op_in_unsafe_fn, dead_code)]

use std::ffi::{CStr, CString, c_char, c_double, c_int, c_uint, c_void};
use std::ptr;

pub type GtkWidget = c_void;
pub type GtkApplication = c_void;
pub type GObject = c_void;
pub type GtkTextBuffer = c_void;

pub const GTK_ORIENTATION_HORIZONTAL: c_int = 0;
pub const GTK_ORIENTATION_VERTICAL: c_int = 1;

pub const GTK_ALIGN_FILL: c_int = 0;
pub const GTK_ALIGN_START: c_int = 1;
pub const GTK_ALIGN_END: c_int = 2;
pub const GTK_ALIGN_CENTER: c_int = 3;

pub const GTK_POLICY_AUTOMATIC: c_int = 1;
pub const GTK_POLICY_NEVER: c_int = 2;

pub const GTK_STACK_TRANSITION_TYPE_CROSSFADE: c_int = 1;
pub const GTK_STYLE_PROVIDER_PRIORITY_APPLICATION: c_uint = 600;

pub const GDK_SHIFT_MASK: c_uint = 1 << 0;
pub const GDK_CONTROL_MASK: c_uint = 1 << 2;
pub const GDK_ALT_MASK: c_uint = 1 << 3;
pub const GDK_SUPER_MASK: c_uint = 1 << 26;
pub const GDK_META_MASK: c_uint = 1 << 28;

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct GdkRGBA {
    pub red: f32,
    pub green: f32,
    pub blue: f32,
    pub alpha: f32,
}

#[repr(C, align(8))]
#[derive(Copy, Clone)]
pub struct GtkTextIter {
    _opaque: [u64; 10],
}

impl Default for GtkTextIter {
    fn default() -> Self {
        Self {
            _opaque: [0u64; 10],
        }
    }
}

#[link(name = "adwaita-1")]
#[link(name = "gtk-4")]
#[link(name = "gio-2.0")]
#[link(name = "gobject-2.0")]
#[link(name = "glib-2.0")]
unsafe extern "C" {
    pub fn adw_init();
    pub fn gtk_application_new(app_id: *const c_char, flags: c_int) -> *mut GtkApplication;
    pub fn g_application_run(
        app: *mut GtkApplication,
        argc: c_int,
        argv: *mut *mut c_char,
    ) -> c_int;
    pub fn g_object_ref(obj: *mut c_void) -> *mut c_void;
    pub fn g_object_unref(obj: *mut c_void);

    pub fn g_signal_connect_data(
        instance: *mut c_void,
        detailed_signal: *const c_char,
        c_handler: *const c_void,
        data: *mut c_void,
        destroy_data: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
        connect_flags: c_int,
    ) -> std::ffi::c_ulong;

    pub fn gtk_application_window_new(app: *mut GtkApplication) -> *mut GtkWidget;
    pub fn gtk_window_new() -> *mut GtkWidget;
    pub fn gtk_window_set_title(window: *mut GtkWidget, title: *const c_char);
    pub fn gtk_window_set_default_size(window: *mut GtkWidget, width: c_int, height: c_int);
    pub fn gtk_window_set_child(window: *mut GtkWidget, child: *mut GtkWidget);
    pub fn gtk_window_set_titlebar(window: *mut GtkWidget, titlebar: *mut GtkWidget);
    pub fn gtk_window_set_transient_for(window: *mut GtkWidget, parent: *mut GtkWidget);
    pub fn gtk_window_set_modal(window: *mut GtkWidget, modal: c_int);
    pub fn gtk_window_present(window: *mut GtkWidget);
    pub fn gtk_window_destroy(window: *mut GtkWidget);

    pub fn gtk_header_bar_new() -> *mut GtkWidget;
    pub fn gtk_header_bar_pack_start(bar: *mut GtkWidget, child: *mut GtkWidget);
    pub fn gtk_header_bar_pack_end(bar: *mut GtkWidget, child: *mut GtkWidget);
    pub fn gtk_header_bar_set_title_widget(bar: *mut GtkWidget, widget: *mut GtkWidget);

    pub fn gtk_box_new(orientation: c_int, spacing: c_int) -> *mut GtkWidget;
    pub fn gtk_box_append(b: *mut GtkWidget, child: *mut GtkWidget);
    pub fn gtk_box_remove(b: *mut GtkWidget, child: *mut GtkWidget);

    pub fn gtk_paned_new(orientation: c_int) -> *mut GtkWidget;
    pub fn gtk_paned_set_start_child(paned: *mut GtkWidget, child: *mut GtkWidget);
    pub fn gtk_paned_set_end_child(paned: *mut GtkWidget, child: *mut GtkWidget);
    pub fn gtk_paned_set_position(paned: *mut GtkWidget, position: c_int);
    pub fn gtk_paned_set_shrink_start_child(paned: *mut GtkWidget, shrink: c_int);
    pub fn gtk_paned_set_resize_start_child(paned: *mut GtkWidget, resize: c_int);

    pub fn gtk_stack_new() -> *mut GtkWidget;
    pub fn gtk_stack_add_titled(
        stack: *mut GtkWidget,
        child: *mut GtkWidget,
        name: *const c_char,
        title: *const c_char,
    ) -> *mut c_void;
    pub fn gtk_stack_set_transition_type(stack: *mut GtkWidget, transition: c_int);

    pub fn gtk_stack_sidebar_new() -> *mut GtkWidget;
    pub fn gtk_stack_sidebar_set_stack(sidebar: *mut GtkWidget, stack: *mut GtkWidget);

    pub fn gtk_scrolled_window_new() -> *mut GtkWidget;
    pub fn gtk_scrolled_window_set_child(sw: *mut GtkWidget, child: *mut GtkWidget);
    pub fn gtk_scrolled_window_set_policy(
        sw: *mut GtkWidget,
        hscrollbar_policy: c_int,
        vscrollbar_policy: c_int,
    );

    pub fn gtk_label_new(str: *const c_char) -> *mut GtkWidget;
    pub fn gtk_label_set_text(label: *mut GtkWidget, str: *const c_char);
    pub fn gtk_label_set_xalign(label: *mut GtkWidget, xalign: f32);
    pub fn gtk_label_set_wrap(label: *mut GtkWidget, wrap: c_int);

    pub fn gtk_button_new_with_label(label: *const c_char) -> *mut GtkWidget;
    pub fn gtk_button_set_label(button: *mut GtkWidget, label: *const c_char);

    pub fn gtk_switch_new() -> *mut GtkWidget;
    pub fn gtk_switch_set_active(sw: *mut GtkWidget, is_active: c_int);
    pub fn gtk_switch_get_active(sw: *mut GtkWidget) -> c_int;

    pub fn gtk_scale_new_with_range(
        orientation: c_int,
        min: c_double,
        max: c_double,
        step: c_double,
    ) -> *mut GtkWidget;
    pub fn gtk_scale_set_draw_value(scale: *mut GtkWidget, draw_value: c_int);
    pub fn gtk_scale_set_digits(scale: *mut GtkWidget, digits: c_int);
    pub fn gtk_range_get_value(range: *mut GtkWidget) -> c_double;
    pub fn gtk_range_set_value(range: *mut GtkWidget, value: c_double);

    pub fn gtk_spin_button_new_with_range(
        min: c_double,
        max: c_double,
        step: c_double,
    ) -> *mut GtkWidget;
    pub fn gtk_spin_button_get_value(spin: *mut GtkWidget) -> c_double;
    pub fn gtk_spin_button_set_value(spin: *mut GtkWidget, value: c_double);
    pub fn gtk_spin_button_set_digits(spin: *mut GtkWidget, digits: c_uint);

    pub fn gtk_entry_new() -> *mut GtkWidget;
    pub fn gtk_entry_set_placeholder_text(entry: *mut GtkWidget, text: *const c_char);
    pub fn gtk_search_entry_new() -> *mut GtkWidget;
    pub fn gtk_search_entry_set_placeholder_text(entry: *mut GtkWidget, text: *const c_char);
    pub fn gtk_editable_get_text(editable: *mut GtkWidget) -> *const c_char;
    pub fn gtk_editable_set_text(editable: *mut GtkWidget, text: *const c_char);

    pub fn gtk_string_list_new(strings: *const *const c_char) -> *mut c_void;
    pub fn gtk_string_list_append(list: *mut c_void, string: *const c_char);
    pub fn gtk_drop_down_new(model: *mut c_void, expression: *mut c_void) -> *mut GtkWidget;
    pub fn gtk_drop_down_set_selected(dropdown: *mut GtkWidget, position: c_uint);
    pub fn gtk_drop_down_get_selected(dropdown: *mut GtkWidget) -> c_uint;

    pub fn gtk_frame_new(label: *const c_char) -> *mut GtkWidget;
    pub fn gtk_frame_set_child(frame: *mut GtkWidget, child: *mut GtkWidget);
    pub fn gtk_separator_new(orientation: c_int) -> *mut GtkWidget;

    pub fn gtk_text_view_new() -> *mut GtkWidget;
    pub fn gtk_text_view_get_buffer(tv: *mut GtkWidget) -> *mut GtkTextBuffer;
    pub fn gtk_text_view_set_monospace(tv: *mut GtkWidget, monospace: c_int);
    pub fn gtk_text_view_set_editable(tv: *mut GtkWidget, editable: c_int);
    pub fn gtk_text_view_set_top_margin(tv: *mut GtkWidget, margin: c_int);
    pub fn gtk_text_view_set_bottom_margin(tv: *mut GtkWidget, margin: c_int);
    pub fn gtk_text_view_set_left_margin(tv: *mut GtkWidget, margin: c_int);
    pub fn gtk_text_view_set_right_margin(tv: *mut GtkWidget, margin: c_int);
    pub fn gtk_text_buffer_set_text(buffer: *mut GtkTextBuffer, text: *const c_char, len: c_int);
    pub fn gtk_text_buffer_get_start_iter(buffer: *mut GtkTextBuffer, iter: *mut GtkTextIter);
    pub fn gtk_text_buffer_get_end_iter(buffer: *mut GtkTextBuffer, iter: *mut GtkTextIter);
    pub fn gtk_text_buffer_get_text(
        buffer: *mut GtkTextBuffer,
        start: *const GtkTextIter,
        end: *const GtkTextIter,
        include_hidden_chars: c_int,
    ) -> *mut c_char;
    pub fn g_free(mem: *mut c_void);

    pub fn gtk_widget_set_hexpand(widget: *mut GtkWidget, expand: c_int);
    pub fn gtk_widget_set_vexpand(widget: *mut GtkWidget, expand: c_int);
    pub fn gtk_widget_set_margin_start(widget: *mut GtkWidget, margin: c_int);
    pub fn gtk_widget_set_margin_end(widget: *mut GtkWidget, margin: c_int);
    pub fn gtk_widget_set_margin_top(widget: *mut GtkWidget, margin: c_int);
    pub fn gtk_widget_set_margin_bottom(widget: *mut GtkWidget, margin: c_int);
    pub fn gtk_widget_add_css_class(widget: *mut GtkWidget, css_class: *const c_char);
    pub fn gtk_widget_remove_css_class(widget: *mut GtkWidget, css_class: *const c_char);
    pub fn gtk_widget_set_size_request(widget: *mut GtkWidget, width: c_int, height: c_int);
    pub fn gtk_widget_set_visible(widget: *mut GtkWidget, visible: c_int);
    pub fn gtk_widget_set_sensitive(widget: *mut GtkWidget, sensitive: c_int);
    pub fn gtk_widget_set_valign(widget: *mut GtkWidget, align: c_int);
    pub fn gtk_widget_set_halign(widget: *mut GtkWidget, align: c_int);
    pub fn gtk_widget_set_tooltip_text(widget: *mut GtkWidget, text: *const c_char);
    pub fn gtk_widget_get_first_child(widget: *mut GtkWidget) -> *mut GtkWidget;

    pub fn gtk_css_provider_new() -> *mut c_void;
    pub fn gtk_css_provider_load_from_string(provider: *mut c_void, string: *const c_char);
    pub fn gtk_style_context_add_provider_for_display(
        display: *mut c_void,
        provider: *mut c_void,
        priority: c_uint,
    );
    pub fn gdk_display_get_default() -> *mut c_void;
    pub fn gdk_keyval_name(keyval: c_uint) -> *const c_char;
    pub fn gtk_event_controller_key_new() -> *mut c_void;
    pub fn gtk_widget_add_controller(widget: *mut GtkWidget, controller: *mut c_void);

    pub fn gdk_rgba_parse(rgba: *mut GdkRGBA, spec: *const c_char) -> c_int;
    pub fn gtk_color_dialog_new() -> *mut c_void;
    pub fn gtk_color_dialog_set_with_alpha(dialog: *mut c_void, with_alpha: c_int);
    pub fn gtk_color_dialog_button_new(dialog: *mut c_void) -> *mut GtkWidget;
    pub fn gtk_color_dialog_button_get_rgba(button: *mut GtkWidget) -> *const GdkRGBA;
    pub fn gtk_color_dialog_button_set_rgba(button: *mut GtkWidget, color: *const GdkRGBA);

    pub fn gtk_file_dialog_new() -> *mut c_void;
    pub fn gtk_file_dialog_set_title(dialog: *mut c_void, title: *const c_char);
    pub fn gtk_file_dialog_open(
        dialog: *mut c_void,
        parent: *mut GtkWidget,
        cancellable: *mut c_void,
        callback: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void)>,
        user_data: *mut c_void,
    );
    pub fn gtk_file_dialog_open_finish(
        dialog: *mut c_void,
        result: *mut c_void,
        error: *mut *mut c_void,
    ) -> *mut c_void;
    pub fn g_file_get_path(file: *mut c_void) -> *mut c_char;
    pub fn g_error_free(error: *mut c_void);
    pub fn g_cancellable_new() -> *mut c_void;
    pub fn g_cancellable_cancel(cancellable: *mut c_void);
    pub fn g_cancellable_is_cancelled(cancellable: *mut c_void) -> c_int;
}

pub unsafe fn parse_hex_to_rgba(hex: &str) -> GdkRGBA {
    let mut rgba = GdkRGBA {
        red: 0.2,
        green: 0.2,
        blue: 0.2,
        alpha: 1.0,
    };
    let c = cstr(hex.trim());
    let _ = gdk_rgba_parse(&mut rgba, c.as_ptr());
    rgba
}

pub fn rgba_to_hex(rgba: &GdkRGBA) -> String {
    let r = (rgba.red.clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (rgba.green.clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (rgba.blue.clamp(0.0, 1.0) * 255.0).round() as u8;
    let a = (rgba.alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

pub fn cstr(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

pub unsafe fn add_css_class(w: *mut GtkWidget, cls: &str) {
    let c = cstr(cls);
    gtk_widget_add_css_class(w, c.as_ptr());
}

pub unsafe fn remove_css_class(w: *mut GtkWidget, cls: &str) {
    let c = cstr(cls);
    gtk_widget_remove_css_class(w, c.as_ptr());
}

pub unsafe fn set_margins(w: *mut GtkWidget, top: i32, bottom: i32, start: i32, end: i32) {
    gtk_widget_set_margin_top(w, top);
    gtk_widget_set_margin_bottom(w, bottom);
    gtk_widget_set_margin_start(w, start);
    gtk_widget_set_margin_end(w, end);
}

pub unsafe fn clear_box(b: *mut GtkWidget) {
    loop {
        let child = gtk_widget_get_first_child(b);
        if child.is_null() {
            break;
        }
        gtk_box_remove(b, child);
    }
}

pub unsafe fn get_entry_text(entry: *mut GtkWidget) -> String {
    let ptr = gtk_editable_get_text(entry);
    if ptr.is_null() {
        return String::new();
    }
    CStr::from_ptr(ptr).to_string_lossy().into_owned()
}

pub unsafe fn set_entry_text(entry: *mut GtkWidget, text: &str) {
    let c = cstr(text);
    gtk_editable_set_text(entry, c.as_ptr());
}

pub unsafe fn get_text_buffer_text(buffer: *mut GtkTextBuffer) -> String {
    let mut start = GtkTextIter::default();
    let mut end = GtkTextIter::default();
    gtk_text_buffer_get_start_iter(buffer, &mut start);
    gtk_text_buffer_get_end_iter(buffer, &mut end);
    let raw = gtk_text_buffer_get_text(buffer, &start, &end, 0);
    if raw.is_null() {
        return String::new();
    }
    let s = CStr::from_ptr(raw).to_string_lossy().into_owned();
    g_free(raw as *mut c_void);
    s
}

pub unsafe fn set_text_buffer_text(buffer: *mut GtkTextBuffer, text: &str) {
    let c = cstr(text);
    gtk_text_buffer_set_text(buffer, c.as_ptr(), -1);
}

pub unsafe fn make_dropdown(items: &[&str], selected: usize) -> *mut GtkWidget {
    let list = gtk_string_list_new(ptr::null());
    for item in items {
        let c = cstr(item);
        gtk_string_list_append(list, c.as_ptr());
    }
    let dd = gtk_drop_down_new(list, ptr::null_mut());
    gtk_drop_down_set_selected(dd, selected as c_uint);
    dd
}

struct FileDialogCallbackData {
    cb: Box<dyn FnOnce(String)>,
    cancellable: *mut c_void,
}

unsafe extern "C" fn trampoline_file_dialog_open(
    source_object: *mut c_void,
    result: *mut c_void,
    user_data: *mut c_void,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let data = Box::from_raw(user_data as *mut FileDialogCallbackData);
        let mut err: *mut c_void = ptr::null_mut();
        let file = gtk_file_dialog_open_finish(source_object, result, &mut err);
        if !err.is_null() {
            g_error_free(err);
        }
        let cancelled =
            !data.cancellable.is_null() && g_cancellable_is_cancelled(data.cancellable) != 0;
        if !file.is_null() {
            if !cancelled {
                let raw_path = g_file_get_path(file);
                if !raw_path.is_null() {
                    let path = CStr::from_ptr(raw_path).to_string_lossy().into_owned();
                    g_free(raw_path as *mut c_void);
                    (data.cb)(path);
                }
            }
            g_object_unref(file);
        }
        if !data.cancellable.is_null() {
            g_object_unref(data.cancellable);
        }
    }));
}

pub unsafe fn open_file_dialog<F: FnOnce(String) + 'static>(
    parent: *mut GtkWidget,
    cancellable: *mut c_void,
    title: &str,
    on_selected: F,
) {
    let dialog = gtk_file_dialog_new();
    gtk_file_dialog_set_title(dialog, cstr(title).as_ptr());
    if !cancellable.is_null() {
        g_object_ref(cancellable);
    }
    let boxed = Box::new(FileDialogCallbackData {
        cb: Box::new(on_selected),
        cancellable,
    });
    gtk_file_dialog_open(
        dialog,
        parent,
        cancellable,
        Some(trampoline_file_dialog_open),
        Box::into_raw(boxed) as *mut c_void,
    );
    g_object_unref(dialog);
}

type VoidCallback = Box<dyn Fn(*mut GtkWidget)>;

unsafe extern "C" fn trampoline_widget(widget: *mut GtkWidget, data: *mut c_void) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let cb = &*(data as *const VoidCallback);
        cb(widget);
    }));
}

unsafe extern "C" fn trampoline_notify(
    widget: *mut GtkWidget,
    _pspec: *mut c_void,
    data: *mut c_void,
) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let cb = &*(data as *const VoidCallback);
        cb(widget);
    }));
}

unsafe extern "C" fn drop_void_callback(data: *mut c_void, _closure: *mut c_void) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        drop(Box::from_raw(data as *mut VoidCallback));
    }));
}

pub unsafe fn connect_signal<F: Fn(*mut GtkWidget) + 'static>(
    widget: *mut c_void,
    signal: &str,
    cb: F,
) {
    let sig = cstr(signal);
    let raw = Box::into_raw(Box::new(Box::new(cb) as VoidCallback));
    let id = g_signal_connect_data(
        widget,
        sig.as_ptr(),
        trampoline_widget as *const c_void,
        raw as *mut c_void,
        Some(drop_void_callback),
        0,
    );
    if id == 0 {
        drop(Box::from_raw(raw));
    }
}

pub unsafe fn connect_notify<F: Fn(*mut GtkWidget) + 'static>(
    widget: *mut c_void,
    prop_signal: &str,
    cb: F,
) {
    let sig = cstr(prop_signal);
    let raw = Box::into_raw(Box::new(Box::new(cb) as VoidCallback));
    let id = g_signal_connect_data(
        widget,
        sig.as_ptr(),
        trampoline_notify as *const c_void,
        raw as *mut c_void,
        Some(drop_void_callback),
        0,
    );
    if id == 0 {
        drop(Box::from_raw(raw));
    }
}

type KeyPressCallback = Box<dyn Fn(c_uint, c_uint, c_uint) -> bool>;

unsafe extern "C" fn trampoline_key_pressed(
    _controller: *mut c_void,
    keyval: c_uint,
    keycode: c_uint,
    state: c_uint,
    data: *mut c_void,
) -> c_int {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let cb = &*(data as *const KeyPressCallback);
        i32::from(cb(keyval, keycode, state))
    }))
    .unwrap_or(0)
}

unsafe extern "C" fn drop_key_callback(data: *mut c_void, _closure: *mut c_void) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        drop(Box::from_raw(data as *mut KeyPressCallback));
    }));
}

pub unsafe fn connect_key_pressed<F: Fn(c_uint, c_uint, c_uint) -> bool + 'static>(
    widget: *mut GtkWidget,
    cb: F,
) {
    let controller = gtk_event_controller_key_new();
    let sig = cstr("key-pressed");
    let raw = Box::into_raw(Box::new(Box::new(cb) as KeyPressCallback));
    let id = g_signal_connect_data(
        controller,
        sig.as_ptr(),
        trampoline_key_pressed as *const c_void,
        raw as *mut c_void,
        Some(drop_key_callback),
        0,
    );
    if id == 0 {
        drop(Box::from_raw(raw));
    }
    gtk_widget_add_controller(widget, controller);
}

/// Convert a GDK keyval + modifier bitmask into a `driftwm` keybinding combo string
/// (e.g. `"mod+shift+return"` or `"ctrl+alt+t"`). Returns `None` if only a bare modifier key is pressed.
pub unsafe fn gdk_key_to_combo(keyval: c_uint, state: c_uint, mod_key: &str) -> Option<String> {
    let name_ptr = gdk_keyval_name(keyval);
    if name_ptr.is_null() {
        return None;
    }
    let raw_name = CStr::from_ptr(name_ptr).to_string_lossy().into_owned();
    let lower = raw_name.to_lowercase();

    // Ignore pure modifier presses while recording a key chord
    if matches!(
        lower.as_str(),
        "shift_l"
            | "shift_r"
            | "control_l"
            | "control_r"
            | "alt_l"
            | "alt_r"
            | "super_l"
            | "super_r"
            | "meta_l"
            | "meta_r"
            | "hyper_l"
            | "hyper_r"
            | "iso_level3_shift"
    ) {
        return None;
    }

    let has_super = (state & (GDK_SUPER_MASK | GDK_META_MASK)) != 0;
    let has_alt = (state & GDK_ALT_MASK) != 0;
    let has_ctrl = (state & GDK_CONTROL_MASK) != 0;
    let has_shift = (state & GDK_SHIFT_MASK) != 0;

    let mut parts = Vec::new();
    if mod_key == "super" && has_super {
        parts.push("mod".to_string());
    } else if has_super {
        parts.push("super".to_string());
    }

    if mod_key == "alt" && has_alt {
        parts.push("mod".to_string());
    } else if has_alt {
        parts.push("alt".to_string());
    }

    if has_ctrl {
        parts.push("ctrl".to_string());
    }
    if has_shift {
        parts.push("shift".to_string());
    }

    let sym_name = match lower.as_str() {
        "return" | "kp_enter" => "return".to_string(),
        "escape" => "escape".to_string(),
        "tab" | "iso_left_tab" => "tab".to_string(),
        "space" => "space".to_string(),
        "backspace" => "BackSpace".to_string(),
        "up" => "up".to_string(),
        "down" => "down".to_string(),
        "left" => "left".to_string(),
        "right" => "right".to_string(),
        _ if raw_name.starts_with("XF86") || raw_name == "Print" => raw_name,
        _ => lower,
    };

    parts.push(sym_name);
    Some(parts.join("+"))
}

/// Create a titled section card container (`(outer_card, inner_vbox)`).
pub unsafe fn make_section_card(
    title: &str,
    subtitle: Option<&str>,
) -> (*mut GtkWidget, *mut GtkWidget) {
    let outer = gtk_box_new(GTK_ORIENTATION_VERTICAL, 6);
    set_margins(outer, 6, 12, 18, 18);

    let title_lbl = gtk_label_new(cstr(title).as_ptr());
    gtk_label_set_xalign(title_lbl, 0.0);
    add_css_class(title_lbl, "section-title");
    gtk_box_append(outer, title_lbl);

    if let Some(sub) = subtitle {
        let sub_lbl = gtk_label_new(cstr(sub).as_ptr());
        gtk_label_set_xalign(sub_lbl, 0.0);
        gtk_label_set_wrap(sub_lbl, 1);
        add_css_class(sub_lbl, "dim-label");
        gtk_box_append(outer, sub_lbl);
    }

    let frame = gtk_frame_new(ptr::null());
    add_css_class(frame, "card-frame");
    let inner = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
    gtk_frame_set_child(frame, inner);
    gtk_box_append(outer, frame);

    (outer, inner)
}

/// Create a horizontal setting row inside a section card with title, subtitle, and right-aligned control.
pub unsafe fn append_setting_row(
    card_vbox: *mut GtkWidget,
    title: &str,
    subtitle: &str,
    control: *mut GtkWidget,
) -> *mut GtkWidget {
    if !gtk_widget_get_first_child(card_vbox).is_null() {
        let sep = gtk_separator_new(GTK_ORIENTATION_HORIZONTAL);
        gtk_box_append(card_vbox, sep);
    }

    let row = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 16);
    set_margins(row, 10, 10, 14, 14);

    let text_box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 2);
    gtk_widget_set_hexpand(text_box, 1);
    gtk_widget_set_valign(text_box, GTK_ALIGN_CENTER);

    let t_lbl = gtk_label_new(cstr(title).as_ptr());
    gtk_label_set_xalign(t_lbl, 0.0);
    add_css_class(t_lbl, "row-title");
    gtk_box_append(text_box, t_lbl);

    if !subtitle.is_empty() {
        let s_lbl = gtk_label_new(cstr(subtitle).as_ptr());
        gtk_label_set_xalign(s_lbl, 0.0);
        gtk_label_set_wrap(s_lbl, 1);
        add_css_class(s_lbl, "row-subtitle");
        gtk_box_append(text_box, s_lbl);
    }

    gtk_widget_set_valign(control, GTK_ALIGN_CENTER);
    gtk_box_append(row, text_box);
    gtk_box_append(row, control);
    gtk_box_append(card_vbox, row);
    row
}

#[cfg(test)]
mod tests {
    use super::GtkTextIter;

    #[test]
    fn gtk_text_iter_is_pointer_aligned_and_80_bytes() {
        assert_eq!(std::mem::size_of::<GtkTextIter>(), 80);
        assert!(std::mem::align_of::<GtkTextIter>() >= std::mem::align_of::<*const ()>());
    }
}
