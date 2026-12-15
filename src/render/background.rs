use smithay::backend::allocator::Fourcc;
use smithay::backend::renderer::element::{Kind, utils::RescaleRenderElement};
use smithay::backend::renderer::gles::{
    GlesRenderer, GlesTexture, Uniform, element::PixelShaderElement,
};
use smithay::output::Output;
use smithay::utils::{Logical, Physical, Point, Rectangle, Size};

use driftwm::config::{BackgroundKind, WallpaperMode};

use super::elements::{OutputRenderElements, TileShaderElement};
use super::shaders::{
    BG_UNIFORMS, compile_textured_bg_shader, compile_tile_bg_mirror_shader, compile_tile_bg_shader,
    compile_wallpaper_bg_shader,
};

/// The per-output canvas background, one variant per background mode. Owns its
/// opaque-region policy (via [`bg_opaque_regions`]) so construction and the
/// per-frame [`BackgroundElement::update`] derive opacity the same way — a
/// `resize` can never silently flip the element back to opaque.
pub struct BackgroundElement {
    kind: BgKind,
    /// Composite with alpha so whatever sits below shows through. Sourced from
    /// the image's alpha channel (textures) or `transparent_shader` (shaders).
    transparent: bool,
}

enum BgKind {
    /// `type = "none"`. A sentinel that emits nothing — present (rather than an
    /// empty `cached_bg`) so the lazy per-frame re-init doesn't keep re-firing.
    None,
    /// Procedural `PixelShaderElement` — dot grid or a `type = "shader"` source.
    Shader(PixelShaderElement),
    /// Image tiled across the canvas (`tile_bg.glsl`), scrolls with the camera.
    Tile {
        elem: TileShaderElement,
        scale: f64,
        bg_color: (f32, f32, f32),
    },
    /// Single image fitted/tiled to the viewport, fixed (does not scroll/zoom).
    Wallpaper {
        elem: TileShaderElement,
        mode: WallpaperMode,
        scale: f64,
        bg_color: (f32, f32, f32),
        last_output_size: Size<i32, Logical>,
        last_usable_area: Rectangle<i32, Logical>,
    },
    /// `type = "shader"` sampling a bound `texture` (`compile_textured_bg_shader`).
    TexturedShader(TileShaderElement),
}

/// Opaque regions for a background covering `area`: the whole area unless it
/// composites with alpha. Single source of truth shared by element construction
/// and the per-frame resize, so the two can't disagree.
fn bg_opaque_regions(
    transparent: bool,
    area: Rectangle<i32, Logical>,
) -> Option<Vec<Rectangle<i32, Logical>>> {
    if transparent { None } else { Some(vec![area]) }
}

/// UV affine transform `(u_uv_scale, u_uv_offset)` mapping output-spanning
/// `v_coords` in `[0, 1]` to texture coordinates for `WallpaperMode`.
/// Coordinates outside `[0, 1]` render solid black bars (used by `Fit` and
/// `Center` when the image is smaller than the output).
///
/// `Fit` and `Center` position and size the image within `usable_area` (the
/// monitor region excluding bars/panels such as the top bar), while `Fill` and
/// `Stretch` span the full `output_size`.
pub(super) fn wallpaper_uv_transform(
    mode: WallpaperMode,
    tex_w: i32,
    tex_h: i32,
    output_size: Size<i32, Logical>,
    usable_area: Rectangle<i32, Logical>,
    scale: f64,
) -> ((f32, f32), (f32, f32)) {
    let tw = tex_w.max(1) as f64;
    let th = tex_h.max(1) as f64;
    let ow = output_size.w.max(1) as f64;
    let oh = output_size.h.max(1) as f64;
    let (rx, ry, rw, rh) = if usable_area.size.w > 0 && usable_area.size.h > 0 {
        (
            usable_area.loc.x as f64,
            usable_area.loc.y as f64,
            usable_area.size.w as f64,
            usable_area.size.h as f64,
        )
    } else {
        (0.0, 0.0, ow, oh)
    };
    let tex_aspect = tw / th;

    let (img_x0, img_y0, img_w, img_h) = match mode {
        WallpaperMode::Fill => {
            let out_aspect = ow / oh;
            let (w, h) = if tex_aspect > out_aspect {
                (oh * tex_aspect, oh)
            } else {
                (ow, ow / tex_aspect)
            };
            ((ow - w) * 0.5, (oh - h) * 0.5, w, h)
        }
        WallpaperMode::Fit => {
            let usable_aspect = rw / rh;
            let (w, h) = if tex_aspect > usable_aspect {
                (rw, rw / tex_aspect)
            } else {
                (rh * tex_aspect, rh)
            };
            (rx + (rw - w) * 0.5, ry + (rh - h) * 0.5, w, h)
        }
        WallpaperMode::Stretch | WallpaperMode::Tile => (0.0, 0.0, ow, oh),
        WallpaperMode::Center => {
            let s = scale.max(0.05);
            let w = tw * s;
            let h = th * s;
            (rx + (rw - w) * 0.5, ry + (rh - h) * 0.5, w, h)
        }
    };

    let sx = ow / img_w.max(1e-6);
    let sy = oh / img_h.max(1e-6);
    let ox = -img_x0 / img_w.max(1e-6);
    let oy = -img_y0 / img_h.max(1e-6);
    ((sx as f32, sy as f32), (ox as f32, oy as f32))
}

pub(super) fn bg_color_rgb(color: [u8; 4]) -> (f32, f32, f32) {
    (
        color[0] as f32 / 255.0,
        color[1] as f32 / 255.0,
        color[2] as f32 / 255.0,
    )
}

pub(super) fn wallpaper_uv_uniforms(
    mode: WallpaperMode,
    tex_w: i32,
    tex_h: i32,
    output_size: Size<i32, Logical>,
    usable_area: Rectangle<i32, Logical>,
    scale: f64,
    bg_color: (f32, f32, f32),
) -> Vec<Uniform<'static>> {
    let (uv_scale, uv_offset) =
        wallpaper_uv_transform(mode, tex_w, tex_h, output_size, usable_area, scale);
    vec![
        Uniform::new("u_uv_scale", uv_scale),
        Uniform::new("u_uv_offset", uv_offset),
        Uniform::new("u_bg_color", bg_color),
    ]
}

pub(super) fn wallpaper_tile_uniforms(
    tex_w: i32,
    tex_h: i32,
    output_size: Size<i32, Logical>,
    usable_area: Rectangle<i32, Logical>,
    scale: f64,
    bg_color: (f32, f32, f32),
) -> Vec<Uniform<'static>> {
    let s = scale.max(0.05);
    let tile_w = (tex_w.max(1) as f64 * s).max(1.0);
    let tile_h = (tex_h.max(1) as f64 * s).max(1.0);
    let origin_x = if usable_area.size.w > 0 {
        usable_area.loc.x as f64
    } else {
        0.0
    };
    let origin_y = if usable_area.size.h > 0 {
        usable_area.loc.y as f64
    } else {
        0.0
    };
    // Cancel tile_bg.glsl's `+ floor(u_tile_size * 0.5)` canvas-origin centering
    // and align tile (0, 0) with the usable area's top-left (below any top bar).
    let cam_x = -origin_x - (tile_w * 0.5).floor();
    let cam_y = -origin_y - (tile_h * 0.5).floor();
    vec![
        Uniform::new("u_camera", (cam_x as f32, cam_y as f32)),
        Uniform::new("u_tile_size", (tile_w as f32, tile_h as f32)),
        Uniform::new(
            "u_output_size",
            (output_size.w as f32, output_size.h as f32),
        ),
        Uniform::new("u_bg_color", bg_color),
    ]
}

fn effective_usable_area(
    state: &crate::state::DriftWm,
    output: &Output,
    output_size: Size<i32, Logical>,
) -> Rectangle<i32, Logical> {
    let usable = state.usable_area_on(output);
    if usable.size.w > 0 && usable.size.h > 0 {
        usable
    } else {
        Rectangle::from_size(output_size)
    }
}

fn effective_usable_area_by_name(
    state: &crate::state::DriftWm,
    output_name: &str,
    output_size: Size<i32, Logical>,
) -> Rectangle<i32, Logical> {
    state
        .space
        .outputs()
        .find(|o| o.name() == output_name)
        .map(|o| effective_usable_area(state, o, output_size))
        .unwrap_or_else(|| Rectangle::from_size(output_size))
}

/// Per-frame viewport inputs for [`BackgroundElement::update`].
struct BgFrame {
    canvas_area: Rectangle<i32, Logical>,
    output_size: Size<i32, Logical>,
    usable_area: Rectangle<i32, Logical>,
    canvas_w: i32,
    canvas_h: i32,
    camera: Point<f64, Logical>,
    zoom: f64,
    camera_moved: bool,
    zoom_changed: bool,
    uniforms_stale: bool,
    time_secs: f32,
}

impl BackgroundElement {
    /// True for the camera-scrolling tiled image, whose uniforms move on every
    /// camera/zoom change — the winit backend forces a full redraw for it.
    pub fn is_tile(&self) -> bool {
        matches!(self.kind, BgKind::Tile { .. })
    }

    /// The render element for this frame, z-ordered as the canvas background.
    pub fn render_element(&self, zoom: f64) -> Option<OutputRenderElements> {
        let origin = Point::<i32, Physical>::from((0, 0));
        Some(match &self.kind {
            BgKind::None => return None,
            BgKind::Shader(e) => OutputRenderElements::Background(
                RescaleRenderElement::from_element(e.clone(), origin, zoom),
            ),
            // Tile and textured-shader share the canvas-sized, zoom-rescaled path.
            BgKind::Tile { elem: e, .. } | BgKind::TexturedShader(e) => {
                OutputRenderElements::TileBg(RescaleRenderElement::from_element(
                    e.clone(),
                    origin,
                    zoom,
                ))
            }
            // Viewport-fixed: already in output coords, no zoom rescale.
            BgKind::Wallpaper { elem: e, .. } => OutputRenderElements::WallpaperBg(e.clone()),
        })
    }

    /// Resize to the current viewport and refresh the uniforms each mode
    /// consumes. Opacity is re-derived from `self.transparent` every frame, so
    /// it survives the resize regardless of what the previous frame set.
    fn update(&mut self, f: &BgFrame) {
        let transparent = self.transparent;
        match &mut self.kind {
            BgKind::None => {}
            BgKind::Shader(e) => {
                e.resize(f.canvas_area, bg_opaque_regions(transparent, f.canvas_area));
                if f.uniforms_stale {
                    e.update_uniforms(vec![
                        Uniform::new("u_camera", (f.camera.x as f32, f.camera.y as f32)),
                        Uniform::new("u_time", f.time_secs),
                        Uniform::new("u_zoom", f.zoom as f32),
                    ]);
                }
            }
            BgKind::Tile {
                elem: e,
                scale,
                bg_color,
            } => {
                e.resize(f.canvas_area, bg_opaque_regions(transparent, f.canvas_area));
                if f.camera_moved || f.zoom_changed {
                    let s = scale.max(0.05);
                    let tile_w = (e.tex_w as f64 * s).max(1.0) as f32;
                    let tile_h = (e.tex_h as f64 * s).max(1.0) as f32;
                    e.update_uniforms(vec![
                        Uniform::new("u_camera", (f.camera.x as f32, f.camera.y as f32)),
                        Uniform::new("u_tile_size", (tile_w, tile_h)),
                        Uniform::new("u_output_size", (f.canvas_w as f32, f.canvas_h as f32)),
                        Uniform::new("u_bg_color", *bg_color),
                    ]);
                }
            }
            BgKind::Wallpaper {
                elem: e,
                mode,
                scale,
                bg_color,
                last_output_size,
                last_usable_area,
            } => {
                // Viewport-fixed: size to the output (not the canvas), and only
                // push uniforms when output dimensions or usable area (top bar /
                // panels) change. A stable CommitCounter across pans/zooms keeps
                // wallpaper mode free during canvas navigation — blur and
                // elements above aren't damaged for background reasons.
                let output_area = Rectangle::from_size(f.output_size);
                e.resize(output_area, bg_opaque_regions(transparent, output_area));
                if f.output_size != *last_output_size || f.usable_area != *last_usable_area {
                    *last_output_size = f.output_size;
                    *last_usable_area = f.usable_area;
                    let uniforms = match *mode {
                        WallpaperMode::Tile => wallpaper_tile_uniforms(
                            e.tex_w,
                            e.tex_h,
                            f.output_size,
                            f.usable_area,
                            *scale,
                            *bg_color,
                        ),
                        other => wallpaper_uv_uniforms(
                            other,
                            e.tex_w,
                            e.tex_h,
                            f.output_size,
                            f.usable_area,
                            *scale,
                            *bg_color,
                        ),
                    };
                    e.update_uniforms(uniforms);
                }
            }
            BgKind::TexturedShader(e) => {
                // Scrolls/zooms like the plain shader bg. `u_output_size` co-varies
                // with zoom (= output / zoom), so also refresh on zoom_changed even
                // when the shader reads no camera/zoom/time uniform.
                e.resize(f.canvas_area, bg_opaque_regions(transparent, f.canvas_area));
                if f.uniforms_stale || f.zoom_changed {
                    e.update_uniforms(vec![
                        Uniform::new("u_camera", (f.camera.x as f32, f.camera.y as f32)),
                        Uniform::new("u_time", f.time_secs),
                        Uniform::new("u_zoom", f.zoom as f32),
                        Uniform::new("u_output_size", (f.canvas_w as f32, f.canvas_h as f32)),
                        Uniform::new("u_texture_size", (e.tex_w as f32, e.tex_h as f32)),
                    ]);
                }
            }
        }
    }
}

/// Update the cached background element for the current camera/zoom.
/// Returns (camera_moved, zoom_changed, animated) for the caller's damage
/// logic. `animated` reports whether this call advanced the animation —
/// callers can't re-check `background_animation_due` afterwards because the
/// stamp below has already consumed the tick.
pub fn update_background_element(
    state: &mut crate::state::DriftWm,
    output: &Output,
    cur_camera: Point<f64, Logical>,
    cur_zoom: f64,
    last_rendered_camera: Point<f64, Logical>,
    last_rendered_zoom: f64,
) -> (bool, bool, bool) {
    let camera_moved = cur_camera != last_rendered_camera;
    let zoom_changed = cur_zoom != last_rendered_zoom;
    let output_name = output.name();
    let output_size = crate::state::output_logical_size(output);
    let usable_area = effective_usable_area(state, output, output_size);
    let canvas_w = (output_size.w as f64 / cur_zoom).ceil() as i32;
    let canvas_h = (output_size.h as f64 / cur_zoom).ceil() as i32;
    let canvas_area = Rectangle::from_size((canvas_w, canvas_h).into());

    // Only push uniforms the shader actually consumes — update_uniforms bumps
    // the element's CommitCounter, which would damage the full-screen bg every
    // frame and force re-composition of every element above (blur especially).
    // Animated shaders advance only when their fps budget allows; between
    // ticks the CommitCounter stays put and the compositor reuses the last
    // composited result instead of re-evaluating the shader every frame.
    let animate_due = state.background_animation_due(&output_name);
    if animate_due {
        state
            .render
            .background_last_animate
            .insert(output_name.clone(), std::time::Instant::now());
    }
    let uniforms_stale = (camera_moved && state.render.background_uses_camera)
        || (zoom_changed && state.render.background_uses_zoom)
        || animate_due;

    let frame = BgFrame {
        canvas_area,
        output_size,
        usable_area,
        canvas_w,
        canvas_h,
        camera: cur_camera,
        zoom: cur_zoom,
        camera_moved,
        zoom_changed,
        uniforms_stale,
        time_secs: state.start_time.elapsed().as_secs_f32(),
    };
    if let Some(bg) = state.render.cached_bg.get_mut(&output_name) {
        bg.update(&frame);
    }
    (camera_moved, zoom_changed, animate_due)
}

/// Compile background shader and/or load tile/wallpaper image.
/// Called at startup and on config reload (lazy re-init).
/// On failure, falls back to `DEFAULT_SHADER` — never leaves background uninitialized.
pub fn init_background(
    state: &mut crate::state::DriftWm,
    renderer: &mut GlesRenderer,
    initial_size: Size<i32, Logical>,
    output_name: &str,
) {
    // Don't reset the background_uses_*/is_animated flags here: on a
    // second-monitor cache hit the shader branch reuses the cached compiled
    // shader and skips re-derivation, so a reset would freeze animated /
    // stall pan-driven shaders on the new output. Each init branch is
    // responsible for setting the flags on its own success path.
    // `None` means this output reused a cached compiled shader and reached no
    // fresh verdict, so the error set by the output that first compiled it must
    // be left untouched (a second-monitor cache hit must not clear it).
    let outcome: Option<Result<(), String>> =
        match state.config.background.kind.clone() {
            BackgroundKind::Tile(path) if is_tiff_path(&path) => Some(
                tile_chunks_or_shader_fallback(state, renderer, initial_size, output_name, &path),
            ),
            BackgroundKind::Tile(path) => texture_or_shader_fallback(
                state,
                renderer,
                initial_size,
                output_name,
                &path,
                TextureBgMode::Tile,
            ),
            BackgroundKind::Wallpaper(path) => texture_or_shader_fallback(
                state,
                renderer,
                initial_size,
                output_name,
                &path,
                TextureBgMode::Wallpaper,
            ),
            // Textured shaders render live — the chunk-bake path can't sample a
            // runtime texture.
            BackgroundKind::Shader {
                path,
                texture: Some(texture),
            } => Some(textured_shader_or_fallback(
                state,
                renderer,
                initial_size,
                output_name,
                &path,
                &texture,
            )),
            BackgroundKind::Shader {
                path,
                texture: None,
            } => shader_no_texture_dispatch(state, renderer, initial_size, output_name, &path),
            BackgroundKind::None => {
                init_none_bg(state, output_name);
                Some(Ok(()))
            }
            BackgroundKind::Default => init_shader_bg(state, renderer, initial_size, output_name),
        };

    match outcome {
        Some(Ok(())) => state.clear_error(crate::state::ErrorSource::Background),
        Some(Err(msg)) => state.set_error(crate::state::ErrorSource::Background, msg),
        None => {}
    }
}

/// `type = "none"`: cache a [`BgKind::None`] sentinel so the lazy re-init stops
/// re-firing. Reset shader-mode flags so a prior animated bg stops forcing
/// per-frame redraws.
fn init_none_bg(state: &mut crate::state::DriftWm, output_name: &str) {
    state.render.background_is_animated = false;
    state.render.background_uses_camera = false;
    state.render.background_uses_zoom = false;
    state.render.cached_bg.insert(
        output_name.to_string(),
        BackgroundElement {
            kind: BgKind::None,
            transparent: false,
        },
    );
}

fn is_tiff_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".tif") || lower.ends_with(".tiff")
}

fn tile_chunks_or_shader_fallback(
    state: &mut crate::state::DriftWm,
    renderer: &mut GlesRenderer,
    initial_size: Size<i32, Logical>,
    output_name: &str,
    path: &str,
) -> Result<(), String> {
    match init_tile_chunks_bg(state, renderer, path, output_name) {
        Ok(()) => Ok(()),
        Err(msg) => {
            tracing::error!("{msg}, using default shader");
            init_shader_bg(state, renderer, initial_size, output_name);
            Err(msg)
        }
    }
}

/// Tiles load lazily — first ~5-10 frames after init/reload render blank
/// until the budget fills the visible set (no coarser-LOD fallback cold).
fn init_tile_chunks_bg(
    state: &mut crate::state::DriftWm,
    renderer: &mut GlesRenderer,
    path: &str,
    output_name: &str,
) -> Result<(), String> {
    use crate::render::tile_chunks::BgChunkCache;
    use crate::render::tile_chunks_tiff::TiffSource;

    let source = TiffSource::open(path).map_err(|e| format!("tile bg '{path}': {e}"))?;
    if state.render.chunk_bg_shader.is_none() {
        const SRC: &str = include_str!("../shaders/chunk_bg.glsl");
        state.render.chunk_bg_shader = Some(
            renderer
                .compile_custom_texture_shader(SRC, &[])
                .map_err(|e| format!("tile bg '{path}': chunk_bg shader compile: {e}"))?,
        );
    }
    // Fallback plane reuses `tile_bg.glsl` (shared with single-texture tile
    // mode) so wrap is shader-driven instead of one element per `(kx, ky)`.
    if state.render.tile_shader.is_none() {
        state.render.tile_shader = compile_tile_bg_shader(renderer);
    }
    let chunk_shader = state.render.chunk_bg_shader.as_ref().unwrap().clone();
    let fallback_shader = state
        .render
        .tile_shader
        .as_ref()
        .ok_or_else(|| format!("tile bg '{path}': tile_bg shader compile failed"))?
        .clone();
    let budget_bytes = state.config.background.cache_budget_mb as u64 * 1024 * 1024;
    let cache = BgChunkCache::new_from_tiff(
        source,
        std::path::PathBuf::from(path),
        chunk_shader,
        fallback_shader,
        renderer,
        state.loop_signal.clone(),
        budget_bytes,
    )
    .map_err(|e| format!("tile bg '{path}': {e}"))?;
    // Chunked path manages its own elements + uniforms; clear shader-mode
    // flags so a previously-animated shader bg doesn't keep forcing the
    // background-damage path.
    state.render.background_is_animated = false;
    state.render.background_uses_camera = false;
    state.render.background_uses_zoom = false;
    state
        .render
        .cached_tile_chunks
        .insert(output_name.to_string(), cache);
    Ok(())
}

enum ShaderBakeOutcome {
    /// Eligible and the cache was built for this output.
    Baked,
    /// Not a rigid `u_camera`-only shader — caller renders it live.
    Ineligible,
    /// Eligible but reading/compiling failed — caller renders live + reports.
    Failed(String),
}

/// `cache_shader` dispatch for a `Shader` background. Failed and ineligible
/// both fall through to `init_shader_bg` so the screen is never blank.
fn shader_chunks_or_live(
    state: &mut crate::state::DriftWm,
    renderer: &mut GlesRenderer,
    initial_size: Size<i32, Logical>,
    output_name: &str,
    path: &str,
) -> Option<Result<(), String>> {
    match try_init_shader_chunks(state, renderer, output_name, path) {
        ShaderBakeOutcome::Baked => Some(Ok(())),
        ShaderBakeOutcome::Failed(msg) => {
            init_shader_bg(state, renderer, initial_size, output_name);
            Some(Err(msg))
        }
        ShaderBakeOutcome::Ineligible => init_shader_bg(state, renderer, initial_size, output_name),
    }
}

fn try_init_shader_chunks(
    state: &mut crate::state::DriftWm,
    renderer: &mut GlesRenderer,
    output_name: &str,
    path: &str,
) -> ShaderBakeOutcome {
    use crate::render::ShaderChunkCache;

    let src = match read_shader_file(path) {
        Ok(s) => s,
        Err(e) => return ShaderBakeOutcome::Failed(format!("background shader '{path}': {e}")),
    };
    // Eligible = rigid function of canvas: u_camera present, no u_time/u_zoom.
    // A no-u_camera shader is screen-fixed (already cheap); baking it into
    // canvas chunks would make it wrongly scroll. Parallax isn't detectable
    // here (substring match) and is a documented user footgun — see config docs.
    let uses_camera = references_uniform(&src, "vec2", "u_camera");
    let animated = references_uniform(&src, "float", "u_time");
    let uses_zoom = references_uniform(&src, "float", "u_zoom");
    if !uses_camera || animated || uses_zoom {
        return ShaderBakeOutcome::Ineligible;
    }

    let shader = if let Some(ref cached) = state.render.background_shader {
        cached.clone()
    } else {
        match renderer.compile_custom_pixel_shader(&src, BG_UNIFORMS) {
            Ok(s) => {
                state.render.background_shader = Some(s.clone());
                s
            }
            Err(e) => {
                return ShaderBakeOutcome::Failed(format!(
                    "background shader '{path}': compile error: {e}"
                ));
            }
        }
    };

    if state.render.chunk_bg_shader.is_none() {
        const SRC: &str = include_str!("../shaders/chunk_bg.glsl");
        match renderer.compile_custom_texture_shader(SRC, &[]) {
            Ok(s) => state.render.chunk_bg_shader = Some(s),
            Err(e) => {
                return ShaderBakeOutcome::Failed(format!(
                    "background shader '{path}': chunk_bg compile error: {e}"
                ));
            }
        }
    }
    let chunk_bg = state.render.chunk_bg_shader.as_ref().unwrap().clone();

    let output_scale = state
        .space
        .outputs()
        .find(|o| o.name() == output_name)
        .map(|o| o.current_scale().fractional_scale())
        .unwrap_or(1.0);

    let budget_bytes = state.config.background.cache_budget_mb as u64 * 1024 * 1024;
    // Chunked path manages its own elements + uniforms; clear shader-mode flags
    // so a prior animated/pan shader doesn't keep forcing the bg-damage path.
    state.render.background_is_animated = false;
    state.render.background_uses_camera = false;
    state.render.background_uses_zoom = false;
    state.render.cached_shader_chunks.insert(
        output_name.to_string(),
        ShaderChunkCache::new(shader, chunk_bg, output_scale, budget_bytes),
    );
    ShaderBakeOutcome::Baked
}

/// Try the configured image; on failure fall back to the default shader but
/// report the image error (the image is what the user asked for). Always
/// returns a verdict (the image is loaded fresh per call, never cached).
fn texture_or_shader_fallback(
    state: &mut crate::state::DriftWm,
    renderer: &mut GlesRenderer,
    initial_size: Size<i32, Logical>,
    output_name: &str,
    path: &str,
    mode: TextureBgMode,
) -> Option<Result<(), String>> {
    match try_init_texture_bg(state, renderer, initial_size, output_name, path, mode) {
        Ok(()) => Some(Ok(())),
        Err(msg) => {
            init_shader_bg(state, renderer, initial_size, output_name);
            Some(Err(msg))
        }
    }
}

#[derive(Copy, Clone)]
enum TextureBgMode {
    Tile,
    Wallpaper,
}

/// `Ok` on success. On failure the caller falls back to shader mode; the error
/// string is surfaced on the error bar.
fn try_init_texture_bg(
    state: &mut crate::state::DriftWm,
    renderer: &mut GlesRenderer,
    initial_size: Size<i32, Logical>,
    output_name: &str,
    path: &str,
    mode: TextureBgMode,
) -> Result<(), String> {
    // The `image` crate is built PNG/JPEG-only; TIFF is handled solely in tile mode.
    if matches!(mode, TextureBgMode::Wallpaper) && is_tiff_path(path) {
        return Err(format!(
            "wallpaper '{path}': TIFF isn't supported in wallpaper mode (PNG/JPEG only) \
             — use [background] type = \"tile\" for TIFF images"
        ));
    }

    let (texture, w, h, _) = load_image_to_texture(renderer, path)?;

    let wallpaper_mode = state.config.background.wallpaper_mode;
    let scale = state.config.background.wallpaper_scale;
    let bg_color = bg_color_rgb(state.config.background.color);
    let uses_tile_shader = matches!(mode, TextureBgMode::Tile)
        || (matches!(mode, TextureBgMode::Wallpaper) && wallpaper_mode == WallpaperMode::Tile);
    let mirror = uses_tile_shader && state.config.background.mirror_tile;
    let shader_slot = match (uses_tile_shader, mirror) {
        (true, false) => &mut state.render.tile_shader,
        (true, true) => &mut state.render.tile_mirror_shader,
        (false, _) => &mut state.render.wallpaper_shader,
    };
    if shader_slot.is_none() {
        *shader_slot = match (uses_tile_shader, mirror) {
            (true, false) => compile_tile_bg_shader(renderer),
            (true, true) => compile_tile_bg_mirror_shader(renderer),
            (false, _) => compile_wallpaper_bg_shader(renderer),
        };
    }
    let Some(shader) = shader_slot.clone() else {
        let kind = match mode {
            TextureBgMode::Tile => "tile",
            TextureBgMode::Wallpaper => "wallpaper",
        };
        tracing::error!("{kind} shader compilation failed, using default shader");
        return Err(format!("background: {kind} shader failed to compile"));
    };

    let area = Rectangle::from_size(initial_size);
    let usable_area = effective_usable_area_by_name(state, output_name, initial_size);
    let uniforms = match mode {
        TextureBgMode::Tile => {
            let s = scale.max(0.05);
            let tile_w = (w as f64 * s).max(1.0) as f32;
            let tile_h = (h as f64 * s).max(1.0) as f32;
            vec![
                Uniform::new("u_camera", (0.0f32, 0.0f32)),
                Uniform::new("u_tile_size", (tile_w, tile_h)),
                Uniform::new(
                    "u_output_size",
                    (initial_size.w as f32, initial_size.h as f32),
                ),
                Uniform::new("u_bg_color", bg_color),
            ]
        }
        TextureBgMode::Wallpaper => match wallpaper_mode {
            WallpaperMode::Tile => {
                wallpaper_tile_uniforms(w, h, initial_size, usable_area, scale, bg_color)
            }
            other => wallpaper_uv_uniforms(other, w, h, initial_size, usable_area, scale, bg_color),
        },
    };
    // Both wallpaper_bg.glsl and tile_bg.glsl composite image alpha over
    // u_bg_color and emit alpha = 1.0, so the background element is always
    // opaque and occludes any external WlrLayer::Background surface (such as
    // Noctalia's default wallpaper) underneath.
    let transparent = false;
    let elem = TileShaderElement::new(
        shader,
        texture,
        w,
        h,
        area,
        bg_opaque_regions(transparent, area),
        1.0,
        uniforms,
        Kind::Unspecified,
    );
    let kind = match mode {
        TextureBgMode::Tile => BgKind::Tile {
            elem,
            scale,
            bg_color,
        },
        TextureBgMode::Wallpaper => BgKind::Wallpaper {
            elem,
            mode: wallpaper_mode,
            scale,
            bg_color,
            last_output_size: initial_size,
            last_usable_area: usable_area,
        },
    };
    state.render.cached_bg.insert(
        output_name.to_string(),
        BackgroundElement { kind, transparent },
    );
    // Clear stale flags from a prior shader-mode bg — otherwise they'd
    // force every-frame redraws or push uniforms into a texture program
    // that doesn't declare them.
    state.render.background_is_animated = false;
    state.render.background_uses_camera = false;
    state.render.background_uses_zoom = false;
    Ok(())
}

/// Compile a user shader as a texture shader and bind the configured image so
/// it can sample `tex`. On any failure (shader read/compile or image load) fall
/// back to the dot grid — not the user's source, which samples an unbound `tex`
/// and would just draw black.
fn textured_shader_or_fallback(
    state: &mut crate::state::DriftWm,
    renderer: &mut GlesRenderer,
    initial_size: Size<i32, Logical>,
    output_name: &str,
    path: &str,
    texture: &str,
) -> Result<(), String> {
    match try_init_textured_shader_bg(state, renderer, initial_size, output_name, path, texture) {
        Ok(()) => Ok(()),
        Err(msg) => {
            init_default_shader_bg(state, renderer, initial_size, output_name);
            Err(msg)
        }
    }
}

/// Compiled per output (no shared program slot), so it always returns a fresh
/// verdict — never the cache-hit `None` (see the top of [`init_background`]).
fn try_init_textured_shader_bg(
    state: &mut crate::state::DriftWm,
    renderer: &mut GlesRenderer,
    initial_size: Size<i32, Logical>,
    output_name: &str,
    path: &str,
    texture: &str,
) -> Result<(), String> {
    let src = read_shader_file(path).map_err(|e| format!("background shader '{path}': {e}"))?;
    let shader = compile_textured_bg_shader(renderer, &src)
        .map_err(|e| format!("background shader '{path}': {e}"))?;
    let (tex, w, h, _) = load_image_to_texture(renderer, texture)?;

    let area = Rectangle::from_size(initial_size);
    let time_secs = state.start_time.elapsed().as_secs_f32();
    let uniforms = vec![
        Uniform::new("u_camera", (0.0f32, 0.0f32)),
        Uniform::new("u_time", time_secs),
        Uniform::new("u_zoom", 1.0f32),
        Uniform::new(
            "u_output_size",
            (initial_size.w as f32, initial_size.h as f32),
        ),
        Uniform::new("u_texture_size", (w as f32, h as f32)),
    ];
    // A shader's output alpha (not the texture's) decides transparency, and a
    // shader is un-inspectable — so an explicit flag, not autodetect.
    let transparent = state.config.background.transparent_shader;
    let elem = TileShaderElement::new(
        shader,
        tex,
        w,
        h,
        area,
        bg_opaque_regions(transparent, area),
        1.0,
        uniforms,
        Kind::Unspecified,
    );

    state.render.background_is_animated = references_uniform(&src, "float", "u_time");
    state.render.background_uses_camera = references_uniform(&src, "vec2", "u_camera");
    state.render.background_uses_zoom = references_uniform(&src, "float", "u_zoom");
    state.render.cached_bg.insert(
        output_name.to_string(),
        BackgroundElement {
            kind: BgKind::TexturedShader(elem),
            transparent,
        },
    );
    Ok(())
}

/// Returns `(texture, width, height, has_transparency)`. `has_transparency`
/// drops the opaque fast path so sub-255-alpha pixels blend over the layer below.
/// Read a GLSL shader file with a regular-file check and 1 MiB ceiling so a
/// FIFO, `/dev/zero`, or multi-GiB file cannot stall or OOM the main thread.
pub(super) fn read_shader_file(path: &str) -> Result<String, String> {
    use std::io::Read as _;
    const MAX_SHADER_BYTES: u64 = 1024 * 1024;
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let meta = file.metadata().map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("not a regular file".into());
    }
    if meta.len() > MAX_SHADER_BYTES {
        return Err(format!("exceeds {MAX_SHADER_BYTES}-byte shader limit"));
    }
    let mut buf = String::new();
    file.take(MAX_SHADER_BYTES + 1)
        .read_to_string(&mut buf)
        .map_err(|e| e.to_string())?;
    if buf.len() as u64 > MAX_SHADER_BYTES {
        return Err(format!("exceeds {MAX_SHADER_BYTES}-byte shader limit"));
    }
    Ok(buf)
}

/// Decode a wallpaper image with explicit dimension and allocation caps so
/// decompression bombs cannot exhaust compositor memory.
pub(super) fn decode_bounded_rgba(path: &str) -> Result<image::RgbaImage, String> {
    const MAX_IMAGE_DIM: u32 = 16384;
    const MAX_DECODE_ALLOC: u64 = 256 * 1024 * 1024;
    let mut reader = image::ImageReader::open(path).map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIM);
    limits.max_image_height = Some(MAX_IMAGE_DIM);
    limits.max_alloc = Some(MAX_DECODE_ALLOC);
    reader.limits(limits);
    reader
        .decode()
        .map(|img| img.into_rgba8())
        .map_err(|e| e.to_string())
}

fn load_image_to_texture(
    renderer: &mut GlesRenderer,
    path: &str,
) -> Result<(GlesTexture, i32, i32, bool), String> {
    use smithay::backend::renderer::ImportMem;
    use smithay::utils::Buffer;

    let img = match decode_bounded_rgba(path) {
        Ok(img) => img,
        Err(e) => {
            tracing::error!("Failed to load image {path}: {e}, using default shader");
            return Err(format!("background image '{path}': {e}"));
        }
    };
    let (w, h) = img.dimensions();
    let (Ok(wi), Ok(hi)) = (i32::try_from(w), i32::try_from(h)) else {
        return Err(format!("background image '{path}': dimensions exceed i32"));
    };
    let raw = img.into_raw();
    let has_transparency = raw.as_chunks::<4>().0.iter().any(|px| px[3] < 255);
    match renderer.import_memory(
        &raw,
        Fourcc::Abgr8888,
        Size::<i32, Buffer>::from((wi, hi)),
        false,
    ) {
        Ok(texture) => Ok((texture, wi, hi, has_transparency)),
        Err(e) => {
            tracing::error!("Failed to upload texture from {path}: {e}, using default shader");
            Err(format!(
                "background image '{path}': upload failed (image likely too large) — \
                 gigapixel wallpapers need a tiled pyramidal TIFF"
            ))
        }
    }
}

/// `None` on a cache hit (no fresh verdict — the prior compile's error state
/// stands); otherwise `Ok`/`Err` for a user shader that read+compiled or
/// failed. The built-in default shader always yields `Ok`.
fn init_shader_bg(
    state: &mut crate::state::DriftWm,
    renderer: &mut GlesRenderer,
    initial_size: Size<i32, Logical>,
    output_name: &str,
) -> Option<Result<(), String>> {
    // Reuse cached shader if already compiled (avoids redundant GPU work
    // when multiple outputs each need a background element).
    let mut outcome: Option<Result<(), String>> = None;
    let shader = if let Some(ref cached) = state.render.background_shader {
        cached.clone()
    } else {
        let mut err: Option<String> = None;
        let shader_source = match &state.config.background.kind {
            BackgroundKind::Shader { path, .. } => match read_shader_file(path) {
                Ok(src) => src,
                Err(e) => {
                    tracing::error!("Failed to read shader {path}: {e}, using default");
                    err = Some(format!("background shader '{path}': {e}"));
                    driftwm::config::DEFAULT_SHADER.to_string()
                }
            },
            _ => driftwm::config::DEFAULT_SHADER.to_string(),
        };

        let compiled = match renderer.compile_custom_pixel_shader(&shader_source, BG_UNIFORMS) {
            Ok(s) => s,
            Err(e) => {
                tracing::error!("Failed to compile shader: {e}, using default");
                err.get_or_insert_with(|| format!("background shader: compile error: {e}"));
                match renderer
                    .compile_custom_pixel_shader(driftwm::config::DEFAULT_SHADER, BG_UNIFORMS)
                {
                    Ok(s) => s,
                    Err(e2) => {
                        tracing::error!("Default background shader compile failed: {e2}");
                        return Some(Err(format!("default background shader: {e2}")));
                    }
                }
            }
        };

        state.render.background_is_animated = references_uniform(&shader_source, "float", "u_time");
        state.render.background_uses_camera =
            references_uniform(&shader_source, "vec2", "u_camera");
        state.render.background_uses_zoom = references_uniform(&shader_source, "float", "u_zoom");
        state.render.background_shader = Some(compiled.clone());
        outcome = Some(err.map_or(Ok(()), Err));
        compiled
    };

    let area = Rectangle::from_size(initial_size);
    let transparent = state.config.background.transparent_shader;
    let time_secs = state.start_time.elapsed().as_secs_f32();
    let elem = PixelShaderElement::new(
        shader,
        area,
        bg_opaque_regions(transparent, area),
        1.0,
        vec![
            Uniform::new("u_camera", (0.0f32, 0.0f32)),
            Uniform::new("u_time", time_secs),
            Uniform::new("u_zoom", 1.0f32),
        ],
        Kind::Unspecified,
    );
    state.render.cached_bg.insert(
        output_name.to_string(),
        BackgroundElement {
            kind: BgKind::Shader(elem),
            transparent,
        },
    );

    outcome
}

/// Dispatch a `type = "shader"` background with no `texture`. If the source
/// samples `tex`, the user meant to configure a `texture` but didn't — that
/// would render black, so report it and fall back to the dot grid instead of
/// silently compiling a tex-sampling shader with no texture bound. Otherwise
/// take the normal cached/live shader path.
fn shader_no_texture_dispatch(
    state: &mut crate::state::DriftWm,
    renderer: &mut GlesRenderer,
    initial_size: Size<i32, Logical>,
    output_name: &str,
    path: &str,
) -> Option<Result<(), String>> {
    if let Ok(src) = read_shader_file(path)
        && references_uniform(&src, "sampler2D", "tex")
    {
        init_default_shader_bg(state, renderer, initial_size, output_name);
        return Some(Err(format!(
            "background shader '{path}': samples `tex` but no `texture` is set — \
             add a `texture` path under [background]"
        )));
    }
    // The chunk-bake cache bakes the shader into opaque canvas textures, which
    // can't carry transparency — so `transparent_shader` forces the live path.
    if state.config.background.cache_shader && !state.config.background.transparent_shader {
        shader_chunks_or_live(state, renderer, initial_size, output_name, path)
    } else {
        init_shader_bg(state, renderer, initial_size, output_name)
    }
}

/// Render the built-in dot grid, ignoring the configured shader source — the
/// fallback when a `texture` shader can't be honored. Mirrors the cross-output
/// shader caching in [`init_shader_bg`].
fn init_default_shader_bg(
    state: &mut crate::state::DriftWm,
    renderer: &mut GlesRenderer,
    initial_size: Size<i32, Logical>,
    output_name: &str,
) {
    let shader = if let Some(ref cached) = state.render.background_shader {
        cached.clone()
    } else {
        let src = driftwm::config::DEFAULT_SHADER;
        let compiled = match renderer.compile_custom_pixel_shader(src, BG_UNIFORMS) {
            Ok(s) => s,
            Err(e) => {
                tracing::error!("Default background shader compile failed: {e}");
                return;
            }
        };
        state.render.background_is_animated = references_uniform(src, "float", "u_time");
        state.render.background_uses_camera = references_uniform(src, "vec2", "u_camera");
        state.render.background_uses_zoom = references_uniform(src, "float", "u_zoom");
        state.render.background_shader = Some(compiled.clone());
        compiled
    };

    let area = Rectangle::from_size(initial_size);
    let transparent = state.config.background.transparent_shader;
    let time_secs = state.start_time.elapsed().as_secs_f32();
    let elem = PixelShaderElement::new(
        shader,
        area,
        bg_opaque_regions(transparent, area),
        1.0,
        vec![
            Uniform::new("u_camera", (0.0f32, 0.0f32)),
            Uniform::new("u_time", time_secs),
            Uniform::new("u_zoom", 1.0f32),
        ],
        Kind::Unspecified,
    );
    state.render.cached_bg.insert(
        output_name.to_string(),
        BackgroundElement {
            kind: BgKind::Shader(elem),
            transparent,
        },
    );
}

/// True if `src` declares `uniform <type> <name>` (with optional precision
/// qualifier). Drives the per-uniform damage gating in `update_background_element`.
fn references_uniform(src: &str, type_: &str, name: &str) -> bool {
    ["", "lowp ", "mediump ", "highp "]
        .iter()
        .any(|prec| src.contains(&format!("uniform {prec}{type_} {name}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn out(w: i32, h: i32) -> Size<i32, Logical> {
        Size::from((w, h))
    }

    fn full(w: i32, h: i32) -> Rectangle<i32, Logical> {
        Rectangle::from_size(out(w, h))
    }

    #[test]
    fn fill_matching_aspect_samples_whole_texture() {
        let (scale, offset) = wallpaper_uv_transform(
            WallpaperMode::Fill,
            1600,
            900,
            out(1920, 1080),
            full(1920, 1080),
            1.0,
        );
        assert!((scale.0 - 1.0).abs() < 1e-6);
        assert!((scale.1 - 1.0).abs() < 1e-6);
        assert!(offset.0.abs() < 1e-6);
        assert!(offset.1.abs() < 1e-6);
    }

    #[test]
    fn fill_wide_image_crops_sides_keeps_full_height() {
        let (scale, offset) = wallpaper_uv_transform(
            WallpaperMode::Fill,
            2000,
            1000,
            out(1920, 1080),
            full(1920, 1080),
            1.0,
        );
        assert!(scale.0 < 1.0);
        assert!((scale.1 - 1.0).abs() < 1e-6);
        assert!((offset.0 - (1.0 - scale.0) * 0.5).abs() < 1e-6);
        assert!(offset.1.abs() < 1e-6);
    }

    #[test]
    fn fill_tall_image_crops_top_bottom_keeps_full_width() {
        let (scale, offset) = wallpaper_uv_transform(
            WallpaperMode::Fill,
            1000,
            1000,
            out(1920, 1080),
            full(1920, 1080),
            1.0,
        );
        assert!((scale.0 - 1.0).abs() < 1e-6);
        assert!(scale.1 < 1.0);
        assert!(offset.0.abs() < 1e-6);
        assert!((offset.1 - (1.0 - scale.1) * 0.5).abs() < 1e-6);
    }

    #[test]
    fn fill_sampled_rect_matches_output_aspect() {
        let (scale, _) = wallpaper_uv_transform(
            WallpaperMode::Fill,
            1234,
            5678,
            out(1920, 1080),
            full(1920, 1080),
            1.0,
        );
        let sampled_w = 1234.0 * scale.0 as f64;
        let sampled_h = 5678.0 * scale.1 as f64;
        assert!((sampled_w / sampled_h - 1920.0 / 1080.0).abs() < 1e-5);
    }

    #[test]
    fn fit_square_image_on_widescreen_pillarboxes_cleanly() {
        // 2048x2048 on 1920x1080 -> full height (scale.1 == 1), pillarboxed horizontally (scale.0 == 16/9).
        let (scale, offset) = wallpaper_uv_transform(
            WallpaperMode::Fit,
            2048,
            2048,
            out(1920, 1080),
            full(1920, 1080),
            1.0,
        );
        let expected_sx = 1920.0f32 / 1080.0f32;
        assert!((scale.0 - expected_sx).abs() < 1e-5);
        assert!((scale.1 - 1.0).abs() < 1e-6);
        // Screen center maps to texture center (0.5, 0.5).
        assert!((0.5 * scale.0 + offset.0 - 0.5).abs() < 1e-5);
        assert!((0.5 * scale.1 + offset.1 - 0.5).abs() < 1e-5);
        // Left/right edges fall outside [0, 1] -> black bars.
        assert!(offset.0 < 0.0);
        assert!(scale.0 + offset.0 > 1.0);
    }

    #[test]
    fn fit_respects_top_bar_exclusive_zone() {
        // 2048x2048 on 1920x1080 with a 40px top bar -> usable area is (0, 40, 1920, 1040).
        // Image should be 1040x1040 centered horizontally at x=[440..1480] and vertically at y=[40..1080].
        let usable = Rectangle::new((0, 40).into(), (1920, 1040).into());
        let (scale, offset) =
            wallpaper_uv_transform(WallpaperMode::Fit, 2048, 2048, out(1920, 1080), usable, 1.0);
        let uv_at = |x: f32, y: f32| -> (f32, f32) {
            (
                (x / 1920.0) * scale.0 + offset.0,
                (y / 1080.0) * scale.1 + offset.1,
            )
        };
        // Top bar area (y = 20) is above image (uv.y < 0).
        assert!(uv_at(960.0, 20.0).1 < 0.0);
        // Bottom edge of top bar (y = 40) is top of image (uv.y == 0).
        assert!(uv_at(960.0, 40.0).1.abs() < 1e-5);
        // Bottom of screen (y = 1080) is bottom of image (uv.y == 1).
        assert!((uv_at(960.0, 1080.0).1 - 1.0).abs() < 1e-5);
        // Vertical center of usable area (y = 40 + 520 = 560) maps to texture center (0.5, 0.5).
        let center = uv_at(960.0, 560.0);
        assert!((center.0 - 0.5).abs() < 1e-5);
        assert!((center.1 - 0.5).abs() < 1e-5);
        // Left/right edges of image sit at x = 440 and x = 1480.
        assert!(uv_at(440.0, 560.0).0.abs() < 1e-5);
        assert!((uv_at(1480.0, 560.0).0 - 1.0).abs() < 1e-5);
    }

    #[test]
    fn fit_wide_image_on_square_letterboxes_cleanly() {
        let (scale, offset) = wallpaper_uv_transform(
            WallpaperMode::Fit,
            2000,
            1000,
            out(1000, 1000),
            full(1000, 1000),
            1.0,
        );
        assert!((scale.0 - 1.0).abs() < 1e-6);
        assert!((scale.1 - 2.0).abs() < 1e-6);
        assert!(offset.0.abs() < 1e-6);
        assert!((offset.1 - (-0.5)).abs() < 1e-6);
    }

    #[test]
    fn stretch_maps_full_texture_to_full_output() {
        let (scale, offset) = wallpaper_uv_transform(
            WallpaperMode::Stretch,
            2048,
            2048,
            out(1920, 1080),
            full(1920, 1080),
            1.0,
        );
        assert_eq!(scale, (1.0, 1.0));
        assert_eq!(offset, (0.0, 0.0));
    }

    #[test]
    fn center_respects_native_dimensions_scale_and_top_bar() {
        // 500x500 image at 1.0x on 1000x1000 output occupies middle 50%.
        let (scale, offset) = wallpaper_uv_transform(
            WallpaperMode::Center,
            500,
            500,
            out(1000, 1000),
            full(1000, 1000),
            1.0,
        );
        assert!((scale.0 - 2.0).abs() < 1e-6);
        assert!((scale.1 - 2.0).abs() < 1e-6);
        assert!((offset.0 - (-0.5)).abs() < 1e-6);
        assert!((offset.1 - (-0.5)).abs() < 1e-6);

        // At 0.5x scale on 2000x2000 image with a 100px top bar on 1000x1000:
        // image is 1000x1000 centered around y = 100 + 450 = 550.
        let usable = Rectangle::new((0, 100).into(), (1000, 900).into());
        let (scale2, offset2) = wallpaper_uv_transform(
            WallpaperMode::Center,
            2000,
            2000,
            out(1000, 1000),
            usable,
            0.5,
        );
        assert!((scale2.0 - 1.0).abs() < 1e-6);
        assert!((scale2.1 - 1.0).abs() < 1e-6);
        assert!(offset2.0.abs() < 1e-6);
        // Screen y = 550 (vy = 0.55) maps to texture center uv.y = 0.5.
        assert!((0.55 * scale2.1 + offset2.1 - 0.5).abs() < 1e-5);
    }
}
