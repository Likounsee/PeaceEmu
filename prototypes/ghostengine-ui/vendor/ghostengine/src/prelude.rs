//! Convenient, stable imports for applications integrating GhostEngine.
//!
//! The crate root remains the complete public API. This module gathers the
//! common drawing, resource, UI and host types so consumers can build against
//! one concise GhostEngine surface without learning operating-system APIs.

pub use crate::{
    CachedLayer, ClipboardAction, Color, ComponentEvents, ComponentId, ComponentKey, ComponentKind,
    ComponentTree, ComponentTreeError, ContextMenuItem, ContextMenuShortcut, DisplayList,
    DisplayListRenderer, FocusManager, FontFace, Framebuffer, FramebufferError, HostBackend,
    HostCapabilities, HostError, HostEvent, HostPlatform, HostRunControl, HostWindowConfig,
    InputState, Insets, LayoutDirection, LayoutItem, Path, PlacedComponent, Point, Rect,
    ScrollViewport, ShapedText, StackLayout, StrokeStyle, SurfaceDescriptor, SurfaceError,
    TextInputEvent, Texture, TextureAtlas, TextureCache, Transform2D, UiComponent, UiTheme, Vector,
};

pub use crate::rasterizer::{fill_rect, fill_rect_clipped};

pub use crate::{draw_text, draw_texture, HeadlessHost, HeadlessHostError};

#[cfg(feature = "native-input")]
pub use crate::{NativeClipboard, NativeClipboardError};

#[cfg(feature = "native-window")]
pub use crate::{DesktopHost, NativeWindowError};

#[cfg(feature = "image-decoding")]
pub use crate::{
    decode_texture, decode_texture_with_options, ImageDecodeError, ImageDecodeOptions,
};

#[cfg(feature = "gpu-wgpu")]
pub use crate::gpu::{
    GpuAdapterInfo, GpuColor, GpuContext, GpuInitError, GpuOffscreenTarget, GpuPowerPreference,
    GpuRect, GpuRectInstance, GpuRenderError, GpuRequestOptions,
};
