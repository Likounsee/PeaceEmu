#![forbid(unsafe_code)]

//! GhostEngine's backend-independent CPU renderer and common application API.
//! The renderer core has no direct operating-system or graphics-API dependency.
//! Optional host features provide cross-platform window, input and presentation adapters.

pub mod cached_layer;
pub mod color;
pub mod components;
pub mod composition;
pub mod display_list;
pub mod effects;
pub mod focus;
pub mod framebuffer;
pub mod geometry;
pub mod headless;
pub mod host;
#[cfg(feature = "image-decoding")]
pub mod image;
pub mod input;
pub mod interaction;
pub mod layout;
pub mod mask;
pub mod mipmap;
pub mod path;
pub mod path_cache;
pub mod prelude;
pub mod profiler;
pub mod rasterizer;
pub mod render_options;
pub mod shaping;
mod simd;
pub mod stroke;
pub mod surface;
pub mod text;
pub mod texture;
pub mod texture_atlas;
pub mod texture_cache;
pub mod transform;
pub mod ui;

#[cfg(feature = "gpu-wgpu")]
mod gpu_tessellation;

#[cfg(feature = "gpu-wgpu")]
pub mod gpu;

#[cfg(feature = "native-input")]
pub mod native_input;

#[cfg(feature = "native-window")]
pub mod native_window;

#[cfg(feature = "native-input")]
pub use native_input::{NativeClipboard, NativeClipboardError, NativeInputAdapter};

#[cfg(feature = "native-window")]
pub use native_window::{NativeWindowError, NativeWindowSurface};

/// Cross-platform native desktop host facade.
///
/// Applications should use this name when they want GhostEngine to select the
/// current operating-system window/event/presentation implementation through
/// the native-window feature. The implementation is provided by
/// NativeWindowSurface (Winit + Softbuffer); the renderer itself remains
/// platform-independent.
#[cfg(feature = "native-window")]
pub type DesktopHost = NativeWindowSurface;

pub use cached_layer::{CachedLayer, CachedLayerError};
pub use color::Color;
pub use components::{
    ClipboardAction, ComponentEvents, ComponentId, ComponentKey, ComponentKind, ComponentTree,
    ComponentTreeError, ContextMenuItem, ContextMenuShortcut, PlacedComponent, TextInputEvent,
    UiComponent,
};
pub use composition::{
    compose_layer_groups, compose_layer_groups_cached,
    compose_layer_groups_cached_in_damage_regions, compose_layer_groups_in_damage_regions,
    compose_layer_groups_with_scratch, compose_layers, compose_layers_auto,
    compose_layers_in_damage_regions, compose_layers_parallel_with_threads, BlendMode,
    DamageRegion, DamageRegionError, Layer, LayerGroup, LayerGroupCache, LayerGroupChild,
    LayerGroupDamageTracker, LayerGroupId, LayerGroupScratch,
};
pub use display_list::{DisplayList, DisplayListError, DisplayListRenderer, RenderStats};
pub use effects::{
    apply_box_blur, apply_gaussian_blur, draw_drop_shadow, try_apply_box_blur,
    try_apply_gaussian_blur, DropShadowOptions, EffectScratch,
};
pub use focus::FocusManager;
pub use framebuffer::{Framebuffer, FramebufferError};
pub use geometry::{Point, Rect, Vector};
pub use headless::{HeadlessHost, HeadlessHostError};
pub use host::{
    current_host_platform, HostBackend, HostCapabilities, HostError, HostEvent, HostPlatform,
    HostRunControl, HostWindowConfig,
};
#[cfg(feature = "image-decoding")]
pub use image::{
    decode_texture, decode_texture_into_cache, decode_texture_with_options,
    decode_texture_with_options_into_cache, ImageDecodeError, ImageDecodeOptions,
};
pub use input::InputState;
pub use interaction::{InteractionEvents, UiInteraction};
pub use layout::{Insets, LayoutDirection, LayoutError, LayoutItem, ScrollViewport, StackLayout};
pub use mask::apply_alpha_mask_clipped;
pub use mipmap::{
    draw_mipmapped_texture_clipped, draw_mipmapped_texture_clipped_with_options, MipmapChain,
};
pub use path::{
    fill_path_even_odd, fill_path_even_odd_aa, fill_path_even_odd_clipped, fill_path_non_zero,
    fill_path_non_zero_aa, fill_path_non_zero_aa_clipped, fill_path_non_zero_clipped,
    fill_transformed_path_even_odd, fill_transformed_path_even_odd_aa,
    fill_transformed_path_even_odd_aa_clipped, fill_transformed_path_even_odd_clipped,
    fill_transformed_path_non_zero, fill_transformed_path_non_zero_aa,
    fill_transformed_path_non_zero_aa_clipped, fill_transformed_path_non_zero_clipped,
    FlattenedPath, FlattenedSubpath, Path, PathError,
};
pub use path_cache::{PathGeometryCache, PathGeometryCacheError, PathGeometryCacheStats};
pub use profiler::{ProfileScope, Profiler};
pub use rasterizer::{
    blend_rect, blend_rect_clipped, blend_rect_parallel, blend_rect_parallel_with_threads,
    blend_rect_with_options, draw_arc_aa, draw_arc_aa_parallel, draw_arc_aa_parallel_with_threads,
    draw_arc_aa_with_scratch, draw_circle_aa, draw_circle_aa_parallel,
    draw_circle_aa_parallel_with_threads, draw_circle_aa_with_scratch, draw_ellipse_aa,
    draw_ellipse_aa_parallel, draw_ellipse_aa_parallel_with_threads, draw_ellipse_aa_with_scratch,
    draw_polygon_aa, draw_polygon_aa_with_scratch, draw_rect_aa, draw_rect_aa_with_scratch,
    draw_rounded_rect, draw_rounded_rect_aa, draw_rounded_rect_parallel,
    draw_rounded_rect_parallel_with_threads, draw_triangle_aa, draw_triangle_aa_with_scratch,
    fill_arc_aa, fill_arc_aa_parallel, fill_arc_aa_parallel_with_threads, fill_arc_aa_with_scratch,
    fill_circle_aa, fill_circle_aa_parallel, fill_circle_aa_parallel_with_threads,
    fill_circle_aa_with_scratch, fill_ellipse_aa_parallel, fill_ellipse_aa_parallel_with_threads,
    fill_ellipse_aa_with_scratch, fill_polygon_aa, fill_polygon_aa_parallel,
    fill_polygon_aa_parallel_auto_with_scratch, fill_polygon_aa_parallel_with_scratch,
    fill_polygon_aa_parallel_with_threads, fill_polygon_aa_with_scratch, fill_polygon_parallel,
    fill_polygon_parallel_auto_with_scratch, fill_polygon_parallel_with_scratch,
    fill_polygon_parallel_with_threads, fill_polygon_with_scratch, fill_rect_clipped,
    fill_rect_conic_gradient, fill_rect_conic_gradient_parallel,
    fill_rect_conic_gradient_parallel_with_threads, fill_rect_linear_gradient_parallel,
    fill_rect_linear_gradient_parallel_with_threads, fill_rect_parallel_with_threads,
    fill_rect_radial_gradient_parallel, fill_rect_radial_gradient_parallel_with_threads,
    fill_rects_clipped, fill_rounded_rect, fill_rounded_rect_aa, fill_rounded_rect_aa_parallel,
    fill_rounded_rect_aa_parallel_with_threads, fill_rounded_rect_parallel,
    fill_rounded_rect_parallel_with_threads, fill_transformed_rect_conic_gradient_clipped,
    fill_transformed_rect_linear_gradient_clipped, fill_transformed_rect_radial_gradient_clipped,
    fill_triangle_aa, fill_triangle_aa_with_scratch, try_draw_arc_aa_parallel_with_threads,
    try_draw_arc_aa_with_scratch, try_draw_circle_aa_parallel_with_threads,
    try_draw_circle_aa_with_scratch, try_draw_ellipse_aa_parallel_with_threads,
    try_draw_ellipse_aa_with_scratch, try_draw_polygon_aa, try_draw_polygon_aa_with_scratch,
    try_draw_rect_aa, try_draw_rect_aa_with_scratch, try_draw_triangle_aa,
    try_draw_triangle_aa_with_scratch, try_fill_arc_aa_parallel_with_threads,
    try_fill_arc_aa_with_scratch, try_fill_circle_aa_parallel_with_threads,
    try_fill_circle_aa_with_scratch, try_fill_ellipse_aa_parallel_with_threads,
    try_fill_ellipse_aa_with_scratch, try_fill_polygon_aa_parallel_auto_with_scratch,
    try_fill_polygon_aa_parallel_with_scratch, try_fill_polygon_aa_parallel_with_threads,
    try_fill_polygon_aa_with_scratch, try_fill_polygon_parallel_auto_with_scratch,
    try_fill_polygon_parallel_with_scratch, try_fill_polygon_parallel_with_threads,
    try_fill_polygon_with_scratch, Gradient, GradientError, GradientStop, RasterizerError,
    RasterizerScratch,
};
pub use render_options::RenderOptions;
pub use shaping::{
    resolve_bidi_runs, BidiRun, OpenTypeShaper, ShapedGlyph, ShapedText, ShapingError,
    TextDirection,
};
pub use stroke::{
    stroke_path, stroke_path_aa, stroke_path_aa_clipped, stroke_path_aa_clipped_with_scratch,
    stroke_path_aa_parallel_with_threads, stroke_path_aa_with_scratch, stroke_path_clipped,
    stroke_path_clipped_with_scratch, stroke_path_with_scratch,
    stroke_prepared_path_aa_clipped_with_scratch, stroke_prepared_path_clipped_with_scratch,
    StrokeCap, StrokeError, StrokeJoin, StrokeScratch, StrokeStyle,
};
pub use surface::{AlphaMode, ColorSpace, PixelFormat, SurfaceDescriptor, SurfaceError};
pub use text::{
    draw_text, draw_text_bidi_clipped, draw_text_box_clipped, draw_text_box_transformed_clipped,
    draw_text_box_with_fallback_bidi_shaped_clipped, draw_text_box_with_fallback_shaped_clipped,
    draw_text_clipped, draw_text_shaped_clipped, draw_text_shaped_transformed_clipped,
    draw_text_transformed_clipped, draw_text_with_fallback_bidi_clipped,
    draw_text_with_fallback_clipped, draw_text_with_fallback_shaped_clipped, measure_with_fallback,
    FontFace, FontFamily, GlyphCacheStats, TextAlign, TextLayoutOptions, TextMetrics,
};
pub use texture::{
    draw_texture, draw_texture_auto, draw_texture_clipped, draw_texture_clipped_auto,
    draw_texture_clipped_parallel_with_threads, draw_texture_clipped_with_options,
    draw_texture_clipped_with_scratch, draw_texture_nine_slice_clipped,
    draw_texture_nine_slice_clipped_with_scratch, draw_texture_region_clipped,
    draw_texture_region_clipped_with_scratch, draw_texture_transformed_clipped,
    draw_texture_transformed_clipped_parallel_with_threads,
    try_draw_texture_clipped_parallel_with_threads, try_draw_texture_clipped_with_scratch,
    try_draw_texture_region_clipped_with_scratch, try_draw_texture_transformed_clipped,
    try_draw_texture_transformed_clipped_parallel_with_threads, NineSliceMargins, Texture,
    TextureDrawError, TextureDrawScratch, TextureError, TextureFilter,
};
pub use texture_atlas::{
    draw_atlas_region_clipped, draw_atlas_region_clipped_with_scratch, AtlasRegion, TextureAtlas,
    TextureAtlasBuilder, TextureAtlasError,
};
pub use texture_cache::{TextureCache, TextureCacheError, TextureCacheStats, TextureHandle};
pub use transform::Transform2D;
pub use ui::{
    draw_button, draw_button_aa, draw_checkbox, draw_combo_box, draw_divider, draw_label,
    draw_label_clipped, draw_label_ellipsized, draw_label_with_fallback, draw_label_wrapped,
    draw_list, draw_panel, draw_panel_aa, draw_progress_bar, draw_radio_button, draw_slider,
    draw_switch, draw_tabs, draw_text_input, state_for_pointer, ComboBoxState, ListOptions,
    ListState, TabsState, TextInputOptions, TextInputState, UiTheme, WidgetState,
};
