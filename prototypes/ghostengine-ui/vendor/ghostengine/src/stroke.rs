//! CPU rasterization of stroked vector paths.
//!
//! The implementation evaluates stroke coverage at pixel centers and blends each
//! covered pixel once. This avoids dark seams where adjacent segments overlap.

use crate::{Color, FlattenedPath, Framebuffer, Path, PathError, Rect, Transform2D, Vector};

/// Shape used to terminate an open stroked contour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrokeCap {
    /// Ends exactly at the contour endpoint.
    Butt,
    /// Extends the contour by half the stroke width.
    Square,
    /// Adds a semicircular end with radius half the stroke width.
    Round,
}

/// Shape used to connect adjacent stroked segments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrokeJoin {
    /// Circular join matching the union of round segment ends.
    Round,
    /// Connects the outer edges with a straight bevel.
    Bevel,
    /// Extends the outer edges to their intersection, subject to the miter limit.
    Miter,
}

/// Stroke parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StrokeStyle {
    pub width: f32,
    pub cap: StrokeCap,
    pub join: StrokeJoin,
    pub miter_limit: f32,
}

impl StrokeStyle {
    #[must_use]
    pub const fn new(width: f32) -> Self {
        Self {
            width,
            cap: StrokeCap::Butt,
            join: StrokeJoin::Round,
            miter_limit: 4.0,
        }
    }

    #[must_use]
    pub const fn with_cap(mut self, cap: StrokeCap) -> Self {
        self.cap = cap;
        self
    }

    #[must_use]
    pub const fn with_join(mut self, join: StrokeJoin) -> Self {
        self.join = join;
        self
    }

    /// Sets the maximum miter length divided by the stroke radius.
    #[must_use]
    pub const fn with_miter_limit(mut self, limit: f32) -> Self {
        self.miter_limit = limit;
        self
    }
}

#[derive(Debug, Clone, Copy)]
struct StrokeOptions {
    clip: Rect,
    antialias: bool,
}

/// Reusable heap storage for repeated path-stroke operations.
///
/// The scratch value is caller-owned and may be kept alongside a renderer.
/// Clearing it preserves vector capacities; release drops retained allocations.
/// A scratch value must not be used concurrently by multiple rendering calls.
#[derive(Debug)]
pub struct StrokeScratch {
    segments: Vec<StrokeSegment>,
    joins: Vec<PreparedJoin>,
    row_segments_x: Vec<StrokeSegment>,
    row_joins_x: Vec<PreparedJoin>,
    pixel_segments: Vec<StrokeSegment>,
    pixel_joins: Vec<PreparedJoin>,
    flattened: FlattenedPath,
    transformed: FlattenedPath,
    // Source-over lookup tables are expensive to rebuild and often reused for
    // many paths drawn with the same stroke color in a frame.
    opaque_blend_color: Option<Color>,
    opaque_r: [[u8; 256]; 17],
    opaque_g: [[u8; 256]; 17],
    opaque_b: [[u8; 256]; 17],
}

impl Default for StrokeScratch {
    fn default() -> Self {
        Self {
            segments: Vec::new(),
            joins: Vec::new(),
            row_segments_x: Vec::new(),
            row_joins_x: Vec::new(),
            pixel_segments: Vec::new(),
            pixel_joins: Vec::new(),
            flattened: FlattenedPath::default(),
            transformed: FlattenedPath::default(),
            opaque_blend_color: None,
            opaque_r: [[0; 256]; 17],
            opaque_g: [[0; 256]; 17],
            opaque_b: [[0; 256]; 17],
        }
    }
}

// Convenience stroke APIs reuse one scratch arena per thread. Explicit scratch
// APIs remain available when callers need deterministic ownership and memory control.
thread_local! {
    static DEFAULT_STROKE_SCRATCH: std::cell::RefCell<StrokeScratch> =
        std::cell::RefCell::new(StrokeScratch::default());
}

const DEFAULT_STROKE_SCRATCH_BUDGET: usize = 8 * 1024 * 1024;

fn with_default_stroke_scratch<R>(render: impl FnOnce(&mut StrokeScratch) -> R) -> Option<R> {
    DEFAULT_STROKE_SCRATCH
        .try_with(|cell| {
            let Ok(mut scratch) = cell.try_borrow_mut() else {
                return None;
            };
            let result = render(&mut scratch);
            scratch.clear();
            if scratch.allocated_bytes() > DEFAULT_STROKE_SCRATCH_BUDGET {
                scratch.release();
            }
            Some(result)
        })
        .ok()
        .flatten()
}

impl StrokeScratch {
    /// Returns logical capacity retained by all stroke geometry work buffers.
    #[must_use]
    pub fn allocated_bytes(&self) -> usize {
        self.segments
            .capacity()
            .saturating_mul(core::mem::size_of::<StrokeSegment>())
            .saturating_add(
                self.joins
                    .capacity()
                    .saturating_mul(core::mem::size_of::<PreparedJoin>()),
            )
            .saturating_add(
                self.row_segments_x
                    .capacity()
                    .saturating_mul(core::mem::size_of::<StrokeSegment>()),
            )
            .saturating_add(
                self.row_joins_x
                    .capacity()
                    .saturating_mul(core::mem::size_of::<PreparedJoin>()),
            )
            .saturating_add(
                self.pixel_segments
                    .capacity()
                    .saturating_mul(core::mem::size_of::<StrokeSegment>()),
            )
            .saturating_add(
                self.pixel_joins
                    .capacity()
                    .saturating_mul(core::mem::size_of::<PreparedJoin>()),
            )
            .saturating_add(self.flattened.allocated_bytes())
            .saturating_add(self.transformed.allocated_bytes())
    }

    /// Clears prepared geometry while retaining all backing allocations.
    pub fn clear(&mut self) {
        self.segments.clear();
        self.joins.clear();
        self.row_segments_x.clear();
        self.row_joins_x.clear();
        self.pixel_segments.clear();
        self.pixel_joins.clear();
        self.flattened.clear_for_reuse();
        self.transformed.clear_for_reuse();
    }

    /// Releases every retained stroke work-buffer allocation.
    pub fn release(&mut self) {
        self.clear();
        self.segments.shrink_to_fit();
        self.joins.shrink_to_fit();
        self.row_segments_x.shrink_to_fit();
        self.row_joins_x.shrink_to_fit();
        self.pixel_segments.shrink_to_fit();
        self.pixel_joins.shrink_to_fit();
        self.flattened.release();
        self.transformed.release();
    }

    /// Releases retained storage only when it exceeds the supplied byte budget.
    pub fn trim_to_budget(&mut self, budget_bytes: usize) -> usize {
        let before = self.allocated_bytes();
        if before > budget_bytes {
            self.release();
        }
        before.saturating_sub(self.allocated_bytes())
    }
}

/// Errors returned by path stroking.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrokeError {
    InvalidWidth,
    InvalidTransform,
    /// A scoped worker could not reserve its handle storage.
    AllocationFailed,
    /// A scoped rasterization worker panicked while processing its row band.
    WorkerPanicked,
    /// The operating system refused to start a scoped rasterization worker.
    WorkerSpawnFailed,
    Path(PathError),
}

impl From<PathError> for StrokeError {
    fn from(value: PathError) -> Self {
        Self::Path(value)
    }
}

/// Flattens and strokes a path using a transform and pixel-space stroke width.
///
/// Width is measured after transformation. Curves use the supplied flattening
/// tolerance. Open contours honor the selected cap; joins honor the selected style.
/// Pixels receive one source-over blend even when multiple segments overlap.
pub fn stroke_path(
    target: &mut Framebuffer,
    path: &Path,
    transform: Transform2D,
    style: StrokeStyle,
    color: Color,
    tolerance: f32,
) -> Result<(), StrokeError> {
    let clip = Rect::new(0, 0, target.width(), target.height());
    stroke_path_clipped(target, path, transform, style, color, tolerance, clip)
}

/// Strokes a path using reusable caller-owned geometry buffers.
pub fn stroke_path_with_scratch(
    target: &mut Framebuffer,
    path: &Path,
    transform: Transform2D,
    style: StrokeStyle,
    color: Color,
    tolerance: f32,
    scratch: &mut StrokeScratch,
) -> Result<(), StrokeError> {
    let clip = Rect::new(0, 0, target.width(), target.height());
    stroke_path_clipped_with_scratch(
        target, path, transform, style, color, tolerance, clip, scratch,
    )
}

/// Strokes a path while restricting pixel writes to a framebuffer-space viewport.
///
/// Geometry and stroke width are evaluated exactly as in the regular stroke API;
/// the viewport only limits rasterization, without changing cap or join geometry.
pub fn stroke_path_clipped(
    target: &mut Framebuffer,
    path: &Path,
    transform: Transform2D,
    style: StrokeStyle,
    color: Color,
    tolerance: f32,
    clip: Rect,
) -> Result<(), StrokeError> {
    if let Some(result) = with_default_stroke_scratch(|scratch| {
        stroke_path_clipped_with_scratch(
            target, path, transform, style, color, tolerance, clip, scratch,
        )
    }) {
        result
    } else {
        stroke_path_clipped_with_scratch(
            target,
            path,
            transform,
            style,
            color,
            tolerance,
            clip,
            &mut StrokeScratch::default(),
        )
    }
}

/// Strokes a clipped path using caller-owned reusable geometry buffers.
// These APIs expose explicit clipping, styling, color and reusable storage.
#[allow(clippy::too_many_arguments)]
pub fn stroke_path_clipped_with_scratch(
    target: &mut Framebuffer,
    path: &Path,
    transform: Transform2D,
    style: StrokeStyle,
    color: Color,
    tolerance: f32,
    clip: Rect,
    scratch: &mut StrokeScratch,
) -> Result<(), StrokeError> {
    stroke_path_impl(
        target,
        path,
        transform,
        style,
        color,
        tolerance,
        StrokeOptions {
            clip,
            antialias: false,
        },
        scratch,
    )
}

/// Strokes a path with 4x4 supersampled edge coverage.
pub fn stroke_path_aa(
    target: &mut Framebuffer,
    path: &Path,
    transform: Transform2D,
    style: StrokeStyle,
    color: Color,
    tolerance: f32,
) -> Result<(), StrokeError> {
    let _profile_scope = crate::profile_scope!("stroke::stroke_path_aa");
    let clip = Rect::new(0, 0, target.width(), target.height());
    stroke_path_aa_clipped(target, path, transform, style, color, tolerance, clip)
}

/// Antialiased path stroke using reusable caller-owned geometry buffers.
pub fn stroke_path_aa_with_scratch(
    target: &mut Framebuffer,
    path: &Path,
    transform: Transform2D,
    style: StrokeStyle,
    color: Color,
    tolerance: f32,
    scratch: &mut StrokeScratch,
) -> Result<(), StrokeError> {
    let clip = Rect::new(0, 0, target.width(), target.height());
    stroke_path_aa_clipped_with_scratch(
        target, path, transform, style, color, tolerance, clip, scratch,
    )
}

/// Antialiased path stroke restricted to a framebuffer-space viewport.
pub fn stroke_path_aa_clipped(
    target: &mut Framebuffer,
    path: &Path,
    transform: Transform2D,
    style: StrokeStyle,
    color: Color,
    tolerance: f32,
    clip: Rect,
) -> Result<(), StrokeError> {
    if let Some(result) = with_default_stroke_scratch(|scratch| {
        stroke_path_aa_clipped_with_scratch(
            target, path, transform, style, color, tolerance, clip, scratch,
        )
    }) {
        result
    } else {
        stroke_path_aa_clipped_with_scratch(
            target,
            path,
            transform,
            style,
            color,
            tolerance,
            clip,
            &mut StrokeScratch::default(),
        )
    }
}

/// Antialiased clipped stroke using caller-owned reusable geometry buffers.
// These APIs expose explicit clipping, styling, color and reusable storage.
#[allow(clippy::too_many_arguments)]
pub fn stroke_path_aa_clipped_with_scratch(
    target: &mut Framebuffer,
    path: &Path,
    transform: Transform2D,
    style: StrokeStyle,
    color: Color,
    tolerance: f32,
    clip: Rect,
    scratch: &mut StrokeScratch,
) -> Result<(), StrokeError> {
    stroke_path_impl(
        target,
        path,
        transform,
        style,
        color,
        tolerance,
        StrokeOptions {
            clip,
            antialias: true,
        },
        scratch,
    )
}

/// Strokes already flattened and transformed geometry without rebuilding its path.
/// The supplied geometry must be in framebuffer coordinates; stroke width remains in pixels.
pub fn stroke_prepared_path_clipped_with_scratch(
    target: &mut Framebuffer,
    geometry: &FlattenedPath,
    style: StrokeStyle,
    color: Color,
    clip: Rect,
    scratch: &mut StrokeScratch,
) -> Result<(), StrokeError> {
    stroke_prepared_path_impl(
        target,
        geometry,
        style,
        color,
        StrokeOptions {
            clip,
            antialias: false,
        },
        scratch,
    )
}

/// Antialiased stroke of already flattened and transformed framebuffer-space geometry.
pub fn stroke_prepared_path_aa_clipped_with_scratch(
    target: &mut Framebuffer,
    geometry: &FlattenedPath,
    style: StrokeStyle,
    color: Color,
    clip: Rect,
    scratch: &mut StrokeScratch,
) -> Result<(), StrokeError> {
    stroke_prepared_path_impl(
        target,
        geometry,
        style,
        color,
        StrokeOptions {
            clip,
            antialias: true,
        },
        scratch,
    )
}

#[allow(clippy::too_many_arguments)]
fn stroke_prepared_path_impl(
    target: &mut Framebuffer,
    geometry: &FlattenedPath,
    style: StrokeStyle,
    color: Color,
    options: StrokeOptions,
    scratch: &mut StrokeScratch,
) -> Result<(), StrokeError> {
    let width = target.width();
    let height = target.height();
    stroke_prepared_path_impl_rows(
        target.pixels_mut(),
        width,
        height,
        0,
        height,
        geometry,
        style,
        color,
        options,
        scratch,
    )
}

/// Strokes an antialiased path in parallel using disjoint mutable row bands.
///
/// Each worker runs the same scanline rasterizer over its own slice of framebuffer
/// storage. Geometry is evaluated in global framebuffer coordinates, so sampling,
/// clipping, and pixel blending remain identical to the sequential implementation.
/// Small targets use the sequential path to avoid thread overhead.
pub fn stroke_path_aa_parallel_with_threads(
    target: &mut Framebuffer,
    path: &Path,
    transform: Transform2D,
    style: StrokeStyle,
    color: Color,
    tolerance: f32,
    threads: usize,
) -> Result<(), StrokeError> {
    if threads <= 1 || u64::from(target.width()) * u64::from(target.height()) < 131_072 {
        return stroke_path_aa(target, path, transform, style, color, tolerance);
    }

    let width = target.width();
    let height = target.height();
    let width_usize = width as usize;
    let height_usize = height as usize;
    let worker_count = threads.min(height_usize).max(1);
    let rows_per_worker = height_usize.div_ceil(worker_count);
    let chunk_len = rows_per_worker * width_usize;
    let clip = Rect::new(0, 0, width, height);

    std::thread::scope(|scope| {
        let mut handles = Vec::new();
        handles
            .try_reserve_exact(worker_count)
            .map_err(|_| StrokeError::AllocationFailed)?;
        let mut spawn_failed = false;
        for (worker_index, pixels) in target.pixels_mut().chunks_mut(chunk_len).enumerate() {
            let row_start = worker_index * rows_per_worker;
            let row_end = (row_start + pixels.len() / width_usize).min(height_usize);
            let worker = move || {
                stroke_path_impl_rows(
                    pixels,
                    width,
                    height,
                    row_start as u32,
                    row_end as u32,
                    path,
                    transform,
                    style,
                    color,
                    tolerance,
                    StrokeOptions {
                        clip,
                        antialias: true,
                    },
                    &mut StrokeScratch::default(),
                )
            };
            match std::thread::Builder::new().spawn_scoped(scope, worker) {
                Ok(handle) => handles.push(handle),
                Err(_) => {
                    spawn_failed = true;
                    break;
                }
            }
        }
        let mut worker_error = None;
        for handle in handles {
            match handle.join() {
                Ok(Ok(())) => {}
                Ok(Err(error)) => {
                    worker_error.get_or_insert(error);
                }
                Err(_) => {
                    worker_error.get_or_insert(StrokeError::WorkerPanicked);
                }
            }
        }
        if let Some(error) = worker_error {
            return Err(error);
        }
        if spawn_failed {
            return Err(StrokeError::WorkerSpawnFailed);
        }
        Ok(())
    })
}

// These APIs expose explicit clipping, styling, color and reusable storage.
#[allow(clippy::too_many_arguments)]
fn stroke_path_impl(
    target: &mut Framebuffer,
    path: &Path,
    transform: Transform2D,
    style: StrokeStyle,
    color: Color,
    tolerance: f32,
    options: StrokeOptions,
    scratch: &mut StrokeScratch,
) -> Result<(), StrokeError> {
    let width = target.width();
    let height = target.height();
    stroke_path_impl_rows(
        target.pixels_mut(),
        width,
        height,
        0,
        height,
        path,
        transform,
        style,
        color,
        tolerance,
        options,
        scratch,
    )
}

#[allow(clippy::too_many_arguments)]
fn stroke_path_impl_rows(
    target: &mut [Color],
    target_width: u32,
    target_height: u32,
    row_origin: u32,
    row_end: u32,
    path: &Path,
    transform: Transform2D,
    style: StrokeStyle,
    color: Color,
    tolerance: f32,
    options: StrokeOptions,
    scratch: &mut StrokeScratch,
) -> Result<(), StrokeError> {
    if !transform.is_finite() {
        return Err(StrokeError::InvalidTransform);
    }
    let _profile_scope_stroke_flatten = crate::profile_scope!("stroke::flatten_transform");
    path.try_flatten_into(tolerance, &mut scratch.flattened)?;
    scratch
        .flattened
        .try_transformed_into(transform, &mut scratch.transformed)?;
    drop(_profile_scope_stroke_flatten);
    let geometry = std::mem::take(&mut scratch.transformed);
    let result = stroke_prepared_path_impl_rows(
        target,
        target_width,
        target_height,
        row_origin,
        row_end,
        &geometry,
        style,
        color,
        options,
        scratch,
    );
    scratch.transformed = geometry;
    result
}

#[allow(clippy::too_many_arguments)]
fn stroke_prepared_path_impl_rows(
    target: &mut [Color],
    target_width: u32,
    target_height: u32,
    row_origin: u32,
    row_end: u32,
    geometry: &FlattenedPath,
    style: StrokeStyle,
    color: Color,
    options: StrokeOptions,
    scratch: &mut StrokeScratch,
) -> Result<(), StrokeError> {
    let StrokeOptions { clip, antialias } = options;
    let StrokeScratch {
        segments,
        joins,
        row_segments_x,
        row_joins_x,
        pixel_segments,
        pixel_joins,
        opaque_blend_color,
        opaque_r,
        opaque_g,
        opaque_b,
        ..
    } = scratch;
    if !style.width.is_finite() || style.width <= 0.0 {
        return Err(StrokeError::InvalidWidth);
    }
    if style.join == StrokeJoin::Miter
        && (!style.miter_limit.is_finite() || style.miter_limit < 1.0)
    {
        return Err(StrokeError::InvalidWidth);
    }
    let Some(clip) = clip.intersection(Rect::new(0, 0, target_width, target_height)) else {
        return Ok(());
    };
    if target_width == 0 || target_height == 0 {
        return Ok(());
    }
    let clip_right = clip.x.saturating_add(clip.width);
    let clip_bottom = clip.y.saturating_add(clip.height);
    let radius = style.width * 0.5;
    // 4x4 coverage has only 17 possible alpha values; precompute them once.
    let coverage_alpha = core::array::from_fn::<u8, 17, _>(|covered| {
        (f32::from(color.a) * (covered as f32 / 16.0)).round() as u8
    });
    // Cache source-over results for all coverage levels and destination
    // channel values. Rebuild only when the source color changes; animated
    // paths commonly reuse one stroke color across many calls per frame.
    if *opaque_blend_color != Some(color) {
        for covered in 1..=16 {
            let alpha = u32::from(coverage_alpha[covered]);
            let inverse_alpha = 255 - alpha;
            for destination in 0..256 {
                let destination = destination as u32;
                opaque_r[covered][destination as usize] =
                    ((u32::from(color.r) * alpha + destination * inverse_alpha + 127) / 255) as u8;
                opaque_g[covered][destination as usize] =
                    ((u32::from(color.g) * alpha + destination * inverse_alpha + 127) / 255) as u8;
                opaque_b[covered][destination as usize] =
                    ((u32::from(color.b) * alpha + destination * inverse_alpha + 127) / 255) as u8;
            }
        }
        *opaque_blend_color = Some(color);
    }
    if !radius.is_finite() {
        return Err(StrokeError::InvalidWidth);
    }

    for contour in &geometry.subpaths {
        if contour.points.len() < 2 {
            continue;
        }
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for p in &contour.points {
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
        // Miter joins can extend well beyond the half-width of the stroke.
        // Expand the candidate bounds by the configured miter limit so long,
        // valid miters are not accidentally clipped before rasterization.
        let expand = if style.join == StrokeJoin::Miter {
            (radius * style.miter_limit).max(radius) + 1.0
        } else {
            radius + 1.0
        };
        let left = (min_x - expand)
            .floor()
            .max(clip.x as f32)
            .min(clip_right as f32) as u32;
        let top = (min_y - expand)
            .floor()
            .max(clip.y as f32)
            .min(clip_bottom as f32) as u32;
        let right = (max_x + expand)
            .ceil()
            .max(clip.x as f32)
            .min(clip_right as f32) as u32;
        let bottom = (max_y + expand)
            .ceil()
            .max(clip.y as f32)
            .min(clip_bottom as f32) as u32;
        if left >= right || top >= bottom {
            continue;
        }

        let segment_count = if contour.closed {
            contour.points.len()
        } else {
            contour.points.len() - 1
        };
        // Prepare segment vectors and cap projections once per contour instead
        // of rebuilding them for every pixel and every antialiasing sample.
        let _profile_scope_stroke_prepare = crate::profile_scope!("stroke::prepare_geometry");
        segments.clear();
        segments
            .try_reserve(segment_count)
            .map_err(|_| StrokeError::AllocationFailed)?;
        for i in 0..segment_count {
            let first = !contour.closed && i == 0;
            let last = !contour.closed && i + 1 == segment_count;
            let cap = if first || last {
                style.cap
            } else {
                StrokeCap::Butt
            };
            segments.push(StrokeSegment::new(
                contour.points[i],
                contour.points[(i + 1) % contour.points.len()],
                first,
                last,
                cap,
                radius,
            ));
        }

        let join_capacity = join_count(&contour.points, contour.closed);
        joins.clear();
        joins
            .try_reserve(join_capacity)
            .map_err(|_| StrokeError::AllocationFailed)?;
        for index in 0..join_capacity {
            let (previous, vertex, next) = join_points(&contour.points, contour.closed, index);
            if let Some(join) = PreparedJoin::new(
                previous,
                vertex,
                next,
                style.join,
                radius,
                style.miter_limit,
            ) {
                joins.push(join);
            }
        }

        // Unstable sorting is allocation-free; ordering ties are irrelevant
        // because coverage is a set union, not an order-dependent blend.
        segments.sort_unstable_by(|left, right| left.min_y.total_cmp(&right.min_y));
        joins.sort_unstable_by(|left, right| left.min_y.total_cmp(&right.min_y));
        let radius_squared = radius * radius;
        const SAMPLE_OFFSETS: [f32; 4] = [0.125, 0.375, 0.625, 0.875];
        // Reserve all active/pixel candidate buffers up front. Their lengths can
        // never exceed the total prepared geometry, so scan conversion does not
        // allocate while walking rows or pixels.
        row_segments_x.clear();
        row_segments_x
            .try_reserve(segments.len())
            .map_err(|_| StrokeError::AllocationFailed)?;
        row_joins_x.clear();
        row_joins_x
            .try_reserve(joins.len())
            .map_err(|_| StrokeError::AllocationFailed)?;
        pixel_segments.clear();
        pixel_segments
            .try_reserve(segments.len())
            .map_err(|_| StrokeError::AllocationFailed)?;
        pixel_joins.clear();
        pixel_joins
            .try_reserve(joins.len())
            .map_err(|_| StrokeError::AllocationFailed)?;
        drop(_profile_scope_stroke_prepare);
        let _profile_scope_stroke_raster = crate::profile_scope!("stroke::raster_scan");
        let mut next_segment = 0;
        let mut next_join = 0;
        for y in top.max(row_origin)..bottom.min(row_end) {
            // A segment whose vertical bounds do not overlap this pixel row
            // cannot contribute to any of its 4x4 coverage samples.
            let sample_top = y as f32 + 0.125;
            let sample_bottom = y as f32 + 0.875;
            let mut added_segments = false;
            while next_segment < segments.len() && segments[next_segment].min_y <= sample_bottom {
                row_segments_x.push(segments[next_segment]);
                next_segment += 1;
                added_segments = true;
            }
            // Keep the active scanline candidates x-sorted, but avoid the
            // repeated O(n) shifts from Vec::insert for every newly active
            // segment. Appending then sorting once per changed row is cheaper
            // for dense paths. Candidate order does not affect the coverage
            // union, which is accumulated as a bit mask.
            if added_segments {
                row_segments_x.sort_unstable_by(|left, right| left.min_x.total_cmp(&right.min_x));
            }
            row_segments_x.retain(|segment| segment.max_y >= sample_top);

            let mut added_joins = false;
            while next_join < joins.len() && joins[next_join].min_y <= sample_bottom {
                row_joins_x.push(joins[next_join]);
                next_join += 1;
                added_joins = true;
            }
            if added_joins {
                row_joins_x.sort_unstable_by(|left, right| left.min_x.total_cmp(&right.min_x));
            }
            row_joins_x.retain(|join| join.max_y >= sample_top);
            if row_segments_x.is_empty() && row_joins_x.is_empty() {
                continue;
            }
            // Both active lists are sorted by min_x and retain preserves
            // that order. Their first elements therefore provide the exact
            // left bound; only the right bound needs a full reduction.
            let mut row_min_x = row_segments_x
                .first()
                .map_or(f32::INFINITY, |segment| segment.min_x);
            let mut row_max_x = f32::NEG_INFINITY;
            for segment in row_segments_x.iter() {
                row_max_x = row_max_x.max(segment.max_x);
            }
            if let Some(join) = row_joins_x.first() {
                row_min_x = row_min_x.min(join.min_x);
            }
            for join in row_joins_x.iter() {
                row_max_x = row_max_x.max(join.max_x);
            }
            let row_left = (row_min_x - 1.0).floor().max(left as f32).min(right as f32) as u32;
            let row_right = (row_max_x + 1.0).ceil().max(left as f32).min(right as f32) as u32;
            if row_left >= row_right {
                continue;
            }
            let row_start = (y - row_origin) as usize * target_width as usize;
            let row_end = row_start + target_width as usize;
            let Some(row) = target.get_mut(row_start..row_end) else {
                continue;
            };
            // The four vertical sample coordinates are shared by every pixel
            // on this scanline, so calculate them once instead of per pixel.
            let sample_y = SAMPLE_OFFSETS.map(|offset| y as f32 + offset);
            // Sweep horizontally through the already x-sorted active geometry.
            // Candidates are added once and retired when their right edge passes.
            let mut next_pixel_segment = 0;
            let mut next_pixel_join = 0;
            pixel_segments.clear();
            pixel_joins.clear();

            let mut x = row_left;
            while x < row_right {
                // Sample one pixel in 128: enough to compare the three hot phases
                // without creating hundreds of thousands of profiler scopes per frame.
                if antialias {
                    let sample_left = x as f32 + 0.125;
                    let sample_right = x as f32 + 0.875;
                    while next_pixel_segment < row_segments_x.len()
                        && row_segments_x[next_pixel_segment].min_x <= sample_right
                    {
                        let segment = row_segments_x[next_pixel_segment];
                        next_pixel_segment += 1;
                        // A candidate whose right bound is already left of this
                        // pixel can never cover one of its samples; skip inserting
                        // it only to remove it in the expiration pass below.
                        if segment.max_x >= sample_left {
                            pixel_segments.push(segment);
                        }
                    }
                    // Candidate order is irrelevant during coverage tests. Remove
                    // expired geometry with swap_remove so advancing across a scanline
                    // does not shift the remaining candidates on every pixel.
                    let mut segment_index = 0;
                    while segment_index < pixel_segments.len() {
                        if pixel_segments[segment_index].max_x < sample_left {
                            pixel_segments.swap_remove(segment_index);
                        } else {
                            segment_index += 1;
                        }
                    }

                    while next_pixel_join < row_joins_x.len()
                        && row_joins_x[next_pixel_join].min_x <= sample_right
                    {
                        let join = row_joins_x[next_pixel_join];
                        next_pixel_join += 1;
                        if join.max_x >= sample_left {
                            pixel_joins.push(join);
                        }
                    }
                    let mut join_index = 0;
                    while join_index < pixel_joins.len() {
                        if pixel_joins[join_index].max_x < sample_left {
                            pixel_joins.swap_remove(join_index);
                        } else {
                            join_index += 1;
                        }
                    }
                }
                // A curved contour can have multiple disjoint intersections with
                // one scanline. row_left..row_right spans their outer bounds, so
                // jumping to the next geometry interval avoids visiting empty
                // pixels between distant branches of the same path.
                if antialias && pixel_segments.is_empty() && pixel_joins.is_empty() {
                    let next_segment_x = row_segments_x
                        .get(next_pixel_segment)
                        .map(|segment| segment.min_x);
                    let next_join_x = row_joins_x.get(next_pixel_join).map(|join| join.min_x);
                    let next_min_x = match (next_segment_x, next_join_x) {
                        (Some(segment_x), Some(join_x)) => segment_x.min(join_x),
                        (Some(segment_x), None) => segment_x,
                        (None, Some(join_x)) => join_x,
                        (None, None) => break,
                    };
                    let next_x = (next_min_x - 0.875).ceil();
                    if !next_x.is_finite() {
                        break;
                    }
                    x = (next_x as u32).max(x.saturating_add(1)).min(row_right);
                    continue;
                }
                let coverage = if antialias {
                    // Build the 4x4 coverage mask while checking the wide-stroke
                    // interior fast path in the same segment traversal. Previously
                    // edge pixels traversed the candidate list once for the fast-path
                    // search and again for exact sample coverage.
                    let sample_x = SAMPLE_OFFSETS.map(|offset| x as f32 + offset);
                    let mut covered_mask = 0_u16;
                    for segment in pixel_segments.iter() {
                        if segment.fully_covers_pixel(x, y, radius_squared) {
                            covered_mask = u16::MAX;
                            break;
                        }

                        // Visit only samples that remain uncovered.
                        let mut remaining = !covered_mask;
                        while remaining != 0 {
                            let sample_index = remaining.trailing_zeros() as usize;
                            let bit = 1_u16 << sample_index;
                            remaining &= remaining - 1;
                            if segment.covers_within_radius_xy(
                                sample_x[sample_index & 3],
                                sample_y[sample_index >> 2],
                                radius_squared,
                            ) {
                                covered_mask |= bit;
                            }
                        }
                        if covered_mask == u16::MAX {
                            break;
                        }
                    }

                    if covered_mask != u16::MAX {
                        for join in pixel_joins.iter() {
                            let mut remaining = !covered_mask;
                            while remaining != 0 {
                                let sample_index = remaining.trailing_zeros() as usize;
                                let bit = 1_u16 << sample_index;
                                remaining &= remaining - 1;
                                if join.contains_xy(
                                    sample_x[sample_index & 3],
                                    sample_y[sample_index >> 2],
                                ) {
                                    covered_mask |= bit;
                                }
                            }
                            if covered_mask == u16::MAX {
                                break;
                            }
                        }
                    }

                    covered_mask.count_ones() as f32 / 16.0
                } else {
                    let sample = Vector::new(x as f32 + 0.5, y as f32 + 0.5);
                    let mut distance_squared = f32::INFINITY;
                    for segment in row_segments_x.iter() {
                        if segment.may_cover(sample) {
                            distance_squared =
                                distance_squared.min(segment.distance_squared(sample));
                        }
                    }
                    if distance_squared > radius_squared {
                        for join in row_joins_x.iter() {
                            if join.contains_xy(sample.x, sample.y) {
                                distance_squared = 0.0;
                                break;
                            }
                        }
                    }
                    // Preserve the legacy pixel-center coverage while delaying the
                    // square root until after the nearest segment has been selected.
                    let distance = distance_squared.sqrt();
                    (radius + 0.5 - distance).clamp(0.0, 1.0)
                };
                // Advance before any early exit below. This loop used to be a
                // range-based for loop, whose iterator advanced even when a
                // transparent pixel skipped blending; the manual while loop
                // must preserve that progress guarantee explicitly.
                let index = x as usize;
                x += 1;
                let alpha = if antialias {
                    coverage_alpha[(coverage * 16.0).round() as usize]
                } else {
                    (f32::from(color.a) * coverage).round() as u8
                };
                if alpha == 0 {
                    continue;
                }
                if alpha == u8::MAX {
                    row[index] = Color::rgba(color.r, color.g, color.b, alpha);
                } else if antialias && alpha != 0 && row[index].a == u8::MAX {
                    let covered = (coverage * 16.0).round() as usize;
                    row[index] = Color::rgb(
                        opaque_r[covered][row[index].r as usize],
                        opaque_g[covered][row[index].g as usize],
                        opaque_b[covered][row[index].b as usize],
                    );
                } else if alpha != 0 {
                    let src = Color::rgba(color.r, color.g, color.b, alpha);
                    row[index] = src.blend_over(row[index]);
                }
            }
        }
        drop(_profile_scope_stroke_raster);
    }
    Ok(())
}

#[derive(Debug, Clone, Copy)]
struct StrokeSegment {
    a: Vector,
    dx: f32,
    dy: f32,
    length_squared: f32,
    inverse_length_squared: f32,
    cross_limit_squared: f32,
    low: f32,
    high: f32,
    cap: StrokeCap,
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
}

impl StrokeSegment {
    fn new(a: Vector, b: Vector, first: bool, last: bool, cap: StrokeCap, radius: f32) -> Self {
        let dx = b.x - a.x;
        let dy = b.y - a.y;
        let length_squared = dx * dx + dy * dy;
        let extension = if cap == StrokeCap::Square && length_squared > f32::EPSILON {
            radius / length_squared.sqrt()
        } else {
            0.0
        };
        // A conservative axis-aligned bound avoids distance calculations for
        // samples that cannot intersect this segment's stroked area.
        let padding = if cap == StrokeCap::Square {
            radius * 2.0
        } else {
            radius
        };
        Self {
            a,
            dx,
            dy,
            length_squared,
            inverse_length_squared: if length_squared > f32::EPSILON {
                length_squared.recip()
            } else {
                0.0
            },
            cross_limit_squared: radius * radius * length_squared,
            low: if first { -extension } else { 0.0 },
            high: if last { 1.0 + extension } else { 1.0 },
            cap,
            min_x: a.x.min(b.x) - padding,
            min_y: a.y.min(b.y) - padding,
            max_x: a.x.max(b.x) + padding,
            max_y: a.y.max(b.y) + padding,
        }
    }

    #[inline]
    fn may_cover(self, point: Vector) -> bool {
        point.x >= self.min_x
            && point.x <= self.max_x
            && point.y >= self.min_y
            && point.y <= self.max_y
    }

    /// Uses convexity to prove that the complete pixel sample square is covered.
    #[inline]
    fn fully_covers_pixel(self, x: u32, y: u32, radius_squared: f32) -> bool {
        // The body of both butt- and round-capped segments is the
        // intersection of two linear strips: its longitudinal projection lies
        // in [0, length_squared], and its perpendicular cross product lies
        // within the stroke radius. The extrema of either linear expression
        // over the sample square are available directly, avoiding four point
        // constructions and coverage tests for the common segment interior.
        // This is a conservative fast path for round caps: endpoint pixels
        // simply fall through to the exact four-corner capsule test below.
        if matches!(self.cap, StrokeCap::Butt | StrokeCap::Round)
            && self.length_squared > f32::EPSILON
        {
            let relative_x = x as f32 + 0.5 - self.a.x;
            let relative_y = y as f32 + 0.5 - self.a.y;
            let extent = 0.375 * (self.dx.abs() + self.dy.abs());
            let projection = relative_x * self.dx + relative_y * self.dy;
            if projection - extent < 0.0 || projection + extent > self.length_squared {
                return false;
            }
            let cross = relative_x * self.dy - relative_y * self.dx;
            let maximum_cross = cross.abs() + extent;
            return maximum_cross * maximum_cross <= self.cross_limit_squared;
        }

        let left = x as f32 + 0.125;
        let right = x as f32 + 0.875;
        let top = y as f32 + 0.125;
        let bottom = y as f32 + 0.875;
        [
            Vector::new(left, top),
            Vector::new(right, top),
            Vector::new(left, bottom),
            Vector::new(right, bottom),
        ]
        .into_iter()
        .all(|point| self.may_cover(point) && self.covers_within_radius(point, radius_squared))
    }

    /// Tests coverage without constructing the nearest point for the common
    /// butt-capped segment case. The squared cross product gives the exact
    /// perpendicular-distance comparison for projections inside the segment.
    #[inline]
    fn covers_within_radius(self, point: Vector, radius_squared: f32) -> bool {
        self.covers_within_radius_xy(point.x, point.y, radius_squared)
    }

    #[inline]
    fn covers_within_radius_xy(self, x: f32, y: f32, radius_squared: f32) -> bool {
        // The active scanline/pixel lists are conservative: a segment can
        // overlap a pixel while a particular supersample still lies outside
        // its bounding box. Reject those samples before doing projection and
        // nearest-point arithmetic (especially valuable for diagonal round
        // caps, which otherwise execute the full distance calculation).
        if x < self.min_x || x > self.max_x || y < self.min_y || y > self.max_y {
            return false;
        }

        if self.length_squared > f32::EPSILON {
            let relative_x = x - self.a.x;
            let relative_y = y - self.a.y;
            let projection = relative_x * self.dx + relative_y * self.dy;

            if self.cap == StrokeCap::Butt {
                // Keep the projection unnormalized: comparing its dot product
                // directly with [0, length_squared] avoids a reciprocal multiply
                // for every supersample. The perpendicular-distance threshold is
                // prepared once when the segment is built.
                if projection < 0.0 || projection > self.length_squared {
                    return false;
                }
                let cross = relative_x * self.dy - relative_y * self.dx;
                return cross * cross <= self.cross_limit_squared;
            }

            if self.cap == StrokeCap::Round {
                // Most samples lie alongside the segment body. Compare the
                // squared cross product directly there, avoiding the reciprocal,
                // clamping, nearest-point reconstruction and second distance
                // calculation used by distance_squared. Only cap samples need
                // the endpoint-circle distance.
                if projection <= 0.0 {
                    return relative_x * relative_x + relative_y * relative_y <= radius_squared;
                }
                if projection >= self.length_squared {
                    let end_x = self.a.x + self.dx;
                    let end_y = self.a.y + self.dy;
                    let dx = x - end_x;
                    let dy = y - end_y;
                    return dx * dx + dy * dy <= radius_squared;
                }
                let cross = relative_x * self.dy - relative_y * self.dx;
                return cross * cross <= self.cross_limit_squared;
            }
        }
        self.distance_squared(Vector::new(x, y)) <= radius_squared
    }

    #[inline]
    fn distance_squared(self, point: Vector) -> f32 {
        if self.length_squared <= f32::EPSILON {
            let dx = point.x - self.a.x;
            let dy = point.y - self.a.y;
            return dx * dx + dy * dy;
        }
        let mut t = ((point.x - self.a.x) * self.dx + (point.y - self.a.y) * self.dy)
            * self.inverse_length_squared;
        if self.cap == StrokeCap::Butt && !(0.0..=1.0).contains(&t) {
            return f32::INFINITY;
        }
        if self.cap == StrokeCap::Round {
            t = t.clamp(0.0, 1.0);
        } else {
            t = t.clamp(self.low, self.high);
        }
        let nearest_x = self.a.x + t * self.dx;
        let nearest_y = self.a.y + t * self.dy;
        let dx = point.x - nearest_x;
        let dy = point.y - nearest_y;
        dx * dx + dy * dy
    }
}

fn join_count(points: &[Vector], closed: bool) -> usize {
    if closed {
        points.len()
    } else {
        points.len().saturating_sub(2)
    }
}

fn join_points(points: &[Vector], closed: bool, index: usize) -> (Vector, Vector, Vector) {
    if closed {
        let vertex_index = index % points.len();
        (
            points[(vertex_index + points.len() - 1) % points.len()],
            points[vertex_index],
            points[(vertex_index + 1) % points.len()],
        )
    } else {
        (points[index], points[index + 1], points[index + 2])
    }
}

#[derive(Debug, Clone, Copy)]
struct PreparedTriangle {
    // Precomputed edge equations: cross(edge, point - origin).
    edges: [(f32, f32, f32); 3],
    min_x: f32,
    min_y: f32,
    max_x: f32,
    max_y: f32,
}

impl PreparedTriangle {
    fn new(vertices: [Vector; 3]) -> Self {
        let edges = core::array::from_fn(|index| {
            let a = vertices[index];
            let b = vertices[(index + 1) % vertices.len()];
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            (dy * a.x - dx * a.y, dx, -dy)
        });
        let min_x = vertices
            .iter()
            .map(|point| point.x)
            .fold(f32::INFINITY, f32::min);
        let min_y = vertices
            .iter()
            .map(|point| point.y)
            .fold(f32::INFINITY, f32::min);
        let max_x = vertices
            .iter()
            .map(|point| point.x)
            .fold(f32::NEG_INFINITY, f32::max);
        let max_y = vertices
            .iter()
            .map(|point| point.y)
            .fold(f32::NEG_INFINITY, f32::max);
        Self {
            edges,
            min_x,
            min_y,
            max_x,
            max_y,
        }
    }

    #[inline]
    fn contains_xy(self, x: f32, y: f32) -> bool {
        if x < self.min_x || x > self.max_x || y < self.min_y || y > self.max_y {
            return false;
        }
        let mut has_negative = false;
        let mut has_positive = false;
        for (constant, edge_x, edge_y) in self.edges {
            let cross = constant + edge_x * y + edge_y * x;
            has_negative |= cross < -1.0e-5;
            has_positive |= cross > 1.0e-5;
            if has_negative && has_positive {
                return false;
            }
        }
        true
    }
}

#[derive(Debug, Clone, Copy)]
struct PreparedJoin {
    vertex: Vector,
    radius_squared: f32,
    round: bool,
    bevel: PreparedTriangle,
    miter: Option<PreparedTriangle>,
    min_y: f32,
    max_y: f32,
    min_x: f32,
    max_x: f32,
}

impl PreparedJoin {
    fn new(
        previous: Vector,
        vertex: Vector,
        next: Vector,
        join: StrokeJoin,
        radius: f32,
        miter_limit: f32,
    ) -> Option<Self> {
        if join == StrokeJoin::Round {
            return Some(Self {
                vertex,
                radius_squared: radius * radius,
                round: true,
                bevel: PreparedTriangle::new([vertex; 3]),
                miter: None,
                min_y: vertex.y - radius,
                max_y: vertex.y + radius,
                min_x: vertex.x - radius,
                max_x: vertex.x + radius,
            });
        }
        let incoming = Vector::new(vertex.x - previous.x, vertex.y - previous.y);
        let outgoing = Vector::new(next.x - vertex.x, next.y - vertex.y);
        let in_length = incoming.x.hypot(incoming.y);
        let out_length = outgoing.x.hypot(outgoing.y);
        if in_length <= f32::EPSILON || out_length <= f32::EPSILON {
            return None;
        }
        let incoming = Vector::new(incoming.x / in_length, incoming.y / in_length);
        let outgoing = Vector::new(outgoing.x / out_length, outgoing.y / out_length);
        let cross = incoming.x * outgoing.y - incoming.y * outgoing.x;
        if cross.abs() <= 1.0e-5 {
            return None;
        }
        let side = if cross > 0.0 { -1.0 } else { 1.0 };
        let normal_in = Vector::new(-incoming.y * side, incoming.x * side);
        let normal_out = Vector::new(-outgoing.y * side, outgoing.x * side);
        let outer_in = Vector::new(
            vertex.x + normal_in.x * radius,
            vertex.y + normal_in.y * radius,
        );
        let outer_out = Vector::new(
            vertex.x + normal_out.x * radius,
            vertex.y + normal_out.y * radius,
        );
        let bevel_vertices = [vertex, outer_in, outer_out];
        let bevel = PreparedTriangle::new(bevel_vertices);
        let miter = if join == StrokeJoin::Miter {
            let bisector = Vector::new(normal_in.x + normal_out.x, normal_in.y + normal_out.y);
            let bisector_length = bisector.x.hypot(bisector.y);
            if bisector_length <= f32::EPSILON {
                None
            } else {
                let bisector =
                    Vector::new(bisector.x / bisector_length, bisector.y / bisector_length);
                let denominator = bisector.x * normal_out.x + bisector.y * normal_out.y;
                if denominator <= 1.0e-5 {
                    None
                } else {
                    let miter_length = radius / denominator;
                    if !miter_length.is_finite() || miter_length > radius * miter_limit {
                        None
                    } else {
                        let miter = Vector::new(
                            vertex.x + bisector.x * miter_length,
                            vertex.y + bisector.y * miter_length,
                        );
                        Some(PreparedTriangle::new([outer_in, miter, outer_out]))
                    }
                }
            }
        } else {
            None
        };
        let mut min_y = bevel.min_y;
        let mut max_y = bevel.max_y;
        let mut min_x = bevel.min_x;
        let mut max_x = bevel.max_x;
        if let Some(triangle) = miter {
            min_y = min_y.min(triangle.min_y);
            max_y = max_y.max(triangle.max_y);
            min_x = min_x.min(triangle.min_x);
            max_x = max_x.max(triangle.max_x);
        }
        Some(Self {
            vertex,
            radius_squared: radius * radius,
            round: false,
            bevel,
            miter,
            min_y,
            max_y,
            min_x,
            max_x,
        })
    }

    #[inline]
    fn contains_xy(self, x: f32, y: f32) -> bool {
        if x < self.min_x || x > self.max_x || y < self.min_y || y > self.max_y {
            return false;
        }
        if self.round {
            let dx = x - self.vertex.x;
            let dy = y - self.vertex.y;
            return dx * dx + dy * dy <= self.radius_squared;
        }
        self.bevel.contains_xy(x, y)
            || self
                .miter
                .is_some_and(|triangle| triangle.contains_xy(x, y))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        stroke_path, stroke_path_clipped, StrokeCap, StrokeError, StrokeJoin, StrokeStyle,
    };
    use crate::{Color, Framebuffer, Path, Rect, Transform2D, Vector};

    fn line() -> Path {
        let mut path = Path::new();
        path.move_to(Vector::new(3.0, 5.0))
            .line_to(Vector::new(9.0, 5.0));
        path
    }

    #[test]
    fn strokes_horizontal_path_with_requested_width() {
        let mut fb = Framebuffer::new(14, 12, Color::BLACK).unwrap();
        stroke_path(
            &mut fb,
            &line(),
            Transform2D::IDENTITY,
            StrokeStyle::new(4.0),
            Color::WHITE,
            0.2,
        )
        .unwrap();
        assert_eq!(fb.get_pixel(6, 4), Some(Color::WHITE));
        assert_eq!(fb.get_pixel(6, 5), Some(Color::WHITE));
        assert_eq!(fb.get_pixel(6, 6), Some(Color::WHITE));
        assert_eq!(fb.get_pixel(6, 2), Some(Color::BLACK));
    }

    #[test]
    fn round_cap_reaches_beyond_endpoint() {
        let mut butt = Framebuffer::new(14, 12, Color::BLACK).unwrap();
        let mut round = Framebuffer::new(14, 12, Color::BLACK).unwrap();
        stroke_path(
            &mut butt,
            &line(),
            Transform2D::IDENTITY,
            StrokeStyle::new(4.0),
            Color::WHITE,
            0.2,
        )
        .unwrap();
        stroke_path(
            &mut round,
            &line(),
            Transform2D::IDENTITY,
            StrokeStyle::new(4.0).with_cap(StrokeCap::Round),
            Color::WHITE,
            0.2,
        )
        .unwrap();
        assert_eq!(butt.get_pixel(2, 5), Some(Color::BLACK));
        assert_eq!(round.get_pixel(2, 5), Some(Color::WHITE));
    }

    #[test]
    fn transformed_stroke_is_clipped_to_target() {
        let mut fb = Framebuffer::new(8, 8, Color::BLACK).unwrap();
        let transform = Transform2D::translation(2.0, 1.0);
        stroke_path(
            &mut fb,
            &line(),
            transform,
            StrokeStyle::new(2.0),
            Color::RED,
            0.2,
        )
        .unwrap();
        assert!(fb.pixels().contains(&Color::RED));
    }

    #[test]
    fn clipped_stroke_never_writes_outside_viewport() {
        let mut fb = Framebuffer::new(14, 12, Color::BLACK).unwrap();
        stroke_path_clipped(
            &mut fb,
            &line(),
            Transform2D::IDENTITY,
            StrokeStyle::new(4.0).with_cap(StrokeCap::Round),
            Color::RED,
            0.2,
            Rect::new(5, 4, 2, 3),
        )
        .unwrap();
        let mut painted_inside = false;
        for y in 0..12 {
            for x in 0..14 {
                let inside = (5..7).contains(&x) && (4..7).contains(&y);
                let painted = fb.get_pixel(x, y) != Some(Color::BLACK);
                assert!(!painted || inside, "stroke escaped clip at ({x}, {y})");
                painted_inside |= painted;
            }
        }
        assert!(
            painted_inside,
            "stroke should paint at least part of the clip"
        );
    }

    #[test]
    fn empty_stroke_clip_is_noop() {
        let mut fb = Framebuffer::new(4, 4, Color::BLACK).unwrap();
        stroke_path_clipped(
            &mut fb,
            &line(),
            Transform2D::IDENTITY,
            StrokeStyle::new(2.0),
            Color::RED,
            0.2,
            Rect::new(8, 8, 2, 2),
        )
        .unwrap();
        assert!(fb.pixels().iter().all(|pixel| *pixel == Color::BLACK));
    }

    #[test]
    fn parallel_stroke_matches_sequential_for_every_cap_and_join_combination() {
        use super::{stroke_path_aa, stroke_path_aa_parallel_with_threads};

        let mut path = Path::new();
        path.move_to(Vector::new(24.25, 72.5))
            .line_to(Vector::new(180.75, 72.5))
            .line_to(Vector::new(220.5, 132.25))
            .quadratic_to(Vector::new(270.0, 190.0), Vector::new(320.25, 112.75))
            .cubic_to(
                Vector::new(350.0, 42.0),
                Vector::new(420.0, 180.0),
                Vector::new(590.5, 96.25),
            );
        let caps = [StrokeCap::Butt, StrokeCap::Square, StrokeCap::Round];
        let joins = [StrokeJoin::Round, StrokeJoin::Bevel, StrokeJoin::Miter];

        for cap in caps {
            for join in joins {
                let style = StrokeStyle::new(13.5)
                    .with_cap(cap)
                    .with_join(join)
                    .with_miter_limit(5.0);
                let mut sequential =
                    Framebuffer::new(640, 320, Color::rgba(17, 31, 47, 255)).unwrap();
                let mut parallel = sequential.clone();

                stroke_path_aa(
                    &mut sequential,
                    &path,
                    Transform2D::IDENTITY,
                    style,
                    Color::rgba(240, 80, 30, 191),
                    0.15,
                )
                .unwrap();
                stroke_path_aa_parallel_with_threads(
                    &mut parallel,
                    &path,
                    Transform2D::IDENTITY,
                    style,
                    Color::rgba(240, 80, 30, 191),
                    0.15,
                    4,
                )
                .unwrap();

                assert_eq!(
                    parallel.pixels(),
                    sequential.pixels(),
                    "parallel mismatch for cap {cap:?} and join {join:?}"
                );
            }
        }
    }

    #[test]
    fn invalid_stroke_inputs_leave_the_framebuffer_unchanged() {
        let mut target = Framebuffer::new(24, 24, Color::rgba(9, 17, 25, 255)).unwrap();
        let original = target.pixels().to_vec();

        assert_eq!(
            super::stroke_path(
                &mut target,
                &line(),
                Transform2D::IDENTITY,
                StrokeStyle::new(0.0),
                Color::WHITE,
                0.2,
            ),
            Err(StrokeError::InvalidWidth)
        );
        assert_eq!(target.pixels(), original);

        assert_eq!(
            super::stroke_path(
                &mut target,
                &line(),
                Transform2D::new(f32::NAN, 0.0, 0.0, 1.0, 0.0, 0.0),
                StrokeStyle::new(2.0),
                Color::WHITE,
                0.2,
            ),
            Err(StrokeError::InvalidTransform)
        );
        assert_eq!(target.pixels(), original);

        let mut invalid_path = Path::new();
        invalid_path.move_to(Vector::new(f32::INFINITY, 1.0));
        assert!(matches!(
            super::stroke_path(
                &mut target,
                &invalid_path,
                Transform2D::IDENTITY,
                StrokeStyle::new(2.0),
                Color::WHITE,
                0.2,
            ),
            Err(StrokeError::Path(crate::PathError::NonFiniteCoordinate))
        ));
        assert_eq!(target.pixels(), original);
    }

    #[test]
    fn parallel_antialiased_stroke_matches_sequential_pixels() {
        use super::stroke_path_aa_parallel_with_threads;

        let mut path = Path::new();
        path.move_to(Vector::new(12.25, 80.375))
            .line_to(Vector::new(590.75, 390.625));
        let transform = Transform2D::translation(3.25, 2.5).then(Transform2D::rotation(0.015));
        let style = StrokeStyle::new(7.5).with_cap(StrokeCap::Round);
        let mut sequential = Framebuffer::new(640, 480, Color::rgba(17, 31, 47, 255)).unwrap();
        let mut parallel = sequential.clone();

        super::stroke_path_aa(
            &mut sequential,
            &path,
            transform,
            style,
            Color::rgba(240, 80, 30, 190),
            0.2,
        )
        .unwrap();
        stroke_path_aa_parallel_with_threads(
            &mut parallel,
            &path,
            transform,
            style,
            Color::rgba(240, 80, 30, 190),
            0.2,
            4,
        )
        .unwrap();

        assert_eq!(parallel.pixels(), sequential.pixels());
    }

    #[test]
    fn antialiased_stroke_blends_partial_edge_coverage() {
        let mut path = Path::new();
        path.move_to(Vector::new(2.0, 3.25))
            .line_to(Vector::new(10.0, 3.25));
        let mut fb = Framebuffer::new(14, 9, Color::BLACK).unwrap();
        super::stroke_path_aa(
            &mut fb,
            &path,
            Transform2D::IDENTITY,
            StrokeStyle::new(2.0),
            Color::WHITE,
            0.2,
        )
        .unwrap();

        assert!(fb.pixels().iter().any(|pixel| pixel.r > 0 && pixel.r < 255));
        assert!(fb.pixels().contains(&Color::WHITE));
    }

    #[test]
    fn antialiased_caps_keep_butt_flat_and_extend_round_and_square() {
        let mut path = Path::new();
        path.move_to(Vector::new(4.25, 5.25))
            .line_to(Vector::new(10.25, 5.25));
        let mut butt = Framebuffer::new(16, 12, Color::BLACK).unwrap();
        let mut round = Framebuffer::new(16, 12, Color::BLACK).unwrap();
        let mut square = Framebuffer::new(16, 12, Color::BLACK).unwrap();

        for (target, cap) in [
            (&mut butt, StrokeCap::Butt),
            (&mut round, StrokeCap::Round),
            (&mut square, StrokeCap::Square),
        ] {
            super::stroke_path_aa(
                target,
                &path,
                Transform2D::IDENTITY,
                StrokeStyle::new(4.0).with_cap(cap),
                Color::WHITE,
                0.2,
            )
            .unwrap();
        }

        assert_eq!(butt.get_pixel(3, 5), Some(Color::BLACK));
        assert!(round.get_pixel(3, 5).unwrap().r > 0);
        assert!(square.get_pixel(3, 5).unwrap().r > 0);
    }

    #[test]
    fn antialiased_stroke_respects_clip_and_source_alpha() {
        let mut path = Path::new();
        path.move_to(Vector::new(3.0, 5.25))
            .line_to(Vector::new(9.0, 5.25));
        let mut fb = Framebuffer::new(14, 12, Color::BLACK).unwrap();
        super::stroke_path_aa_clipped(
            &mut fb,
            &path,
            Transform2D::IDENTITY,
            StrokeStyle::new(4.0).with_cap(StrokeCap::Round),
            Color::rgba(255, 0, 0, 128),
            0.2,
            Rect::new(5, 3, 2, 1),
        )
        .unwrap();

        for y in 0..12 {
            for x in 0..14 {
                let pixel = fb.get_pixel(x, y).unwrap();
                let inside = (5..7).contains(&x) && y == 3;
                if !inside {
                    assert_eq!(pixel, Color::BLACK);
                } else {
                    assert!(pixel.r <= 128);
                }
            }
        }
        assert!(fb.pixels().iter().any(|pixel| pixel.r > 0 && pixel.r < 128));
    }

    fn corner_path() -> Path {
        let mut path = Path::new();
        path.move_to(Vector::new(3.0, 10.0))
            .line_to(Vector::new(10.0, 10.0))
            .line_to(Vector::new(10.0, 3.0));
        path
    }

    #[test]
    fn round_join_fills_outer_corner_with_circular_coverage() {
        let mut fb = Framebuffer::new(16, 16, Color::BLACK).unwrap();
        stroke_path(
            &mut fb,
            &corner_path(),
            Transform2D::IDENTITY,
            StrokeStyle::new(6.0).with_join(StrokeJoin::Round),
            Color::WHITE,
            0.2,
        )
        .unwrap();
        assert_eq!(fb.get_pixel(12, 11), Some(Color::WHITE));
    }

    #[test]
    fn bevel_join_fills_outer_corner_without_round_bulge() {
        let mut fb = Framebuffer::new(16, 16, Color::BLACK).unwrap();
        stroke_path(
            &mut fb,
            &corner_path(),
            Transform2D::IDENTITY,
            StrokeStyle::new(6.0).with_join(StrokeJoin::Bevel),
            Color::WHITE,
            0.2,
        )
        .unwrap();
        assert!(fb.get_pixel(12, 12).unwrap() == Color::BLACK);
        assert!(fb.get_pixel(12, 11).unwrap() == Color::BLACK);
        assert!(fb.get_pixel(10, 12).unwrap() == Color::WHITE);
    }

    #[test]
    fn miter_join_extends_outer_corner_when_within_limit() {
        let mut bevel = Framebuffer::new(16, 16, Color::BLACK).unwrap();
        let mut miter = Framebuffer::new(16, 16, Color::BLACK).unwrap();
        stroke_path(
            &mut bevel,
            &corner_path(),
            Transform2D::IDENTITY,
            StrokeStyle::new(6.0).with_join(StrokeJoin::Bevel),
            Color::WHITE,
            0.2,
        )
        .unwrap();
        stroke_path(
            &mut miter,
            &corner_path(),
            Transform2D::IDENTITY,
            StrokeStyle::new(6.0).with_join(StrokeJoin::Miter),
            Color::WHITE,
            0.2,
        )
        .unwrap();
        assert!(miter.get_pixel(12, 12).unwrap() != bevel.get_pixel(12, 12).unwrap());
    }

    #[test]
    fn miter_join_falls_back_to_bevel_when_limit_is_exceeded() {
        let mut bevel = Framebuffer::new(16, 16, Color::BLACK).unwrap();
        let mut limited = Framebuffer::new(16, 16, Color::BLACK).unwrap();
        stroke_path(
            &mut bevel,
            &corner_path(),
            Transform2D::IDENTITY,
            StrokeStyle::new(6.0).with_join(StrokeJoin::Bevel),
            Color::WHITE,
            0.2,
        )
        .unwrap();
        stroke_path(
            &mut limited,
            &corner_path(),
            Transform2D::IDENTITY,
            StrokeStyle::new(6.0)
                .with_join(StrokeJoin::Miter)
                .with_miter_limit(1.0),
            Color::WHITE,
            0.2,
        )
        .unwrap();
        assert_eq!(limited.pixels(), bevel.pixels());
    }

    #[test]
    fn antialiased_miter_join_honors_style_and_limit() {
        // Fractional geometry ensures the miter edge crosses the supersample grid.
        let mut path = Path::new();
        path.move_to(Vector::new(3.25, 10.25))
            .line_to(Vector::new(10.25, 10.25))
            .line_to(Vector::new(10.25, 3.25));
        let mut bevel = Framebuffer::new(20, 20, Color::BLACK).unwrap();
        let mut miter = Framebuffer::new(20, 20, Color::BLACK).unwrap();
        let mut limited = Framebuffer::new(20, 20, Color::BLACK).unwrap();

        for (target, style) in [
            (
                &mut bevel,
                StrokeStyle::new(6.0).with_join(StrokeJoin::Bevel),
            ),
            (
                &mut miter,
                StrokeStyle::new(6.0).with_join(StrokeJoin::Miter),
            ),
            (
                &mut limited,
                StrokeStyle::new(6.0)
                    .with_join(StrokeJoin::Miter)
                    .with_miter_limit(1.0),
            ),
        ] {
            super::stroke_path_aa(
                target,
                &path,
                Transform2D::IDENTITY,
                style,
                Color::WHITE,
                0.2,
            )
            .unwrap();
        }

        assert_ne!(miter.pixels(), bevel.pixels());
        assert_eq!(limited.pixels(), bevel.pixels());
        assert!(miter
            .pixels()
            .iter()
            .any(|pixel| pixel.r > 0 && pixel.r < 255));
    }

    #[test]
    fn fast_full_pixel_coverage_is_conservative() {
        let segments = [
            super::StrokeSegment::new(
                Vector::new(2.25, 3.75),
                Vector::new(17.5, 12.125),
                false,
                false,
                StrokeCap::Butt,
                3.5,
            ),
            super::StrokeSegment::new(
                Vector::new(18.0, 2.0),
                Vector::new(4.0, 16.0),
                false,
                false,
                StrokeCap::Butt,
                2.25,
            ),
            super::StrokeSegment::new(
                Vector::new(3.0, 8.0),
                Vector::new(19.0, 8.0),
                false,
                false,
                StrokeCap::Butt,
                1.75,
            ),
            super::StrokeSegment::new(
                Vector::new(7.0, 3.0),
                Vector::new(7.0, 19.0),
                false,
                false,
                StrokeCap::Butt,
                4.0,
            ),
            super::StrokeSegment::new(
                Vector::new(2.25, 3.75),
                Vector::new(17.5, 12.125),
                false,
                false,
                StrokeCap::Round,
                3.5,
            ),
            super::StrokeSegment::new(
                Vector::new(18.0, 2.0),
                Vector::new(4.0, 16.0),
                false,
                false,
                StrokeCap::Round,
                2.25,
            ),
        ];

        for segment in segments {
            let radius_squared = segment.cross_limit_squared / segment.length_squared;
            for y in 0..22 {
                for x in 0..22 {
                    let left = x as f32 + 0.125;
                    let right = x as f32 + 0.875;
                    let top = y as f32 + 0.125;
                    let bottom = y as f32 + 0.875;
                    let reference = [
                        Vector::new(left, top),
                        Vector::new(right, top),
                        Vector::new(left, bottom),
                        Vector::new(right, bottom),
                    ]
                    .into_iter()
                    .all(|point| {
                        segment.may_cover(point)
                            && segment.covers_within_radius(point, radius_squared)
                    });
                    // This is a conservative fast path: false means the
                    // caller must run exact per-sample tests, not that the
                    // pixel is known to be partially covered. Floating-point
                    // rounding can therefore produce safe false negatives on
                    // different CPU architectures, but never a false positive.
                    assert!(
                        !segment.fully_covers_pixel(x, y, radius_squared) || reference,
                        "fast path claimed full coverage incorrectly at ({x}, {y})"
                    );
                }
            }
        }
    }

    #[test]
    fn segment_bounds_rejection_preserves_exact_sample_coverage() {
        let cases = [
            (
                StrokeCap::Butt,
                Vector::new(2.25, 3.75),
                Vector::new(17.5, 12.125),
            ),
            (
                StrokeCap::Round,
                Vector::new(2.25, 3.75),
                Vector::new(17.5, 12.125),
            ),
            (
                StrokeCap::Square,
                Vector::new(2.25, 3.75),
                Vector::new(17.5, 12.125),
            ),
            (
                StrokeCap::Round,
                Vector::new(8.0, 8.0),
                Vector::new(8.0, 8.0),
            ),
        ];

        for (cap, start, end) in cases {
            let segment = super::StrokeSegment::new(start, end, true, true, cap, 3.5);
            let radius_squared = 3.5_f32 * 3.5;
            for y in -4..24 {
                for x in -4..24 {
                    for offset_y in [0.125, 0.375, 0.625, 0.875] {
                        for offset_x in [0.125, 0.375, 0.625, 0.875] {
                            let sample_x = x as f32 + offset_x;
                            let sample_y = y as f32 + offset_y;
                            let expected = segment
                                .distance_squared(Vector::new(sample_x, sample_y))
                                <= radius_squared;
                            assert_eq!(
                                segment
                                    .covers_within_radius_xy(sample_x, sample_y, radius_squared,),
                                expected,
                                "coverage mismatch for {cap:?} at ({sample_x}, {sample_y})"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn fast_butt_segment_coverage_matches_distance_reference() {
        let segment = super::StrokeSegment::new(
            Vector::new(2.25, 3.75),
            Vector::new(17.5, 12.125),
            false,
            false,
            StrokeCap::Butt,
            3.5,
        );
        let radius_squared = 3.5_f32 * 3.5;
        for y in 0..20 {
            for x in 0..24 {
                for offset in [0.0, 0.125, 0.25, 0.5, 0.75, 0.875] {
                    let point = Vector::new(x as f32 + offset, y as f32 + offset);
                    assert_eq!(
                        segment.covers_within_radius(point, radius_squared),
                        segment.distance_squared(point) <= radius_squared,
                        "coverage mismatch at ({}, {})",
                        point.x,
                        point.y
                    );
                }
            }
        }
    }

    #[test]
    fn scanline_culling_preserves_segment_and_join_coverage() {
        let points = [
            Vector::new(2.0, 14.0),
            Vector::new(9.0, 5.0),
            Vector::new(14.0, 14.0),
            Vector::new(17.0, 3.0),
        ];
        let radius = 3.0;
        let radius_squared = radius * radius;
        let segments = [
            super::StrokeSegment::new(points[0], points[1], true, false, StrokeCap::Butt, radius),
            super::StrokeSegment::new(points[1], points[2], false, false, StrokeCap::Butt, radius),
            super::StrokeSegment::new(points[2], points[3], false, true, StrokeCap::Square, radius),
        ];
        let joins = [
            super::PreparedJoin::new(
                points[0],
                points[1],
                points[2],
                StrokeJoin::Miter,
                radius,
                4.0,
            )
            .unwrap(),
            super::PreparedJoin::new(
                points[1],
                points[2],
                points[3],
                StrokeJoin::Miter,
                radius,
                4.0,
            )
            .unwrap(),
        ];

        for y in 0..20 {
            let sample_top = y as f32 + 0.125;
            let sample_bottom = y as f32 + 0.875;
            let row_segments = segments
                .iter()
                .filter(|segment| segment.max_y >= sample_top && segment.min_y <= sample_bottom)
                .collect::<Vec<_>>();
            let row_joins = joins
                .iter()
                .filter(|join| join.max_y >= sample_top && join.min_y <= sample_bottom)
                .collect::<Vec<_>>();
            let row_min_x = row_segments
                .iter()
                .map(|segment| segment.min_x)
                .chain(row_joins.iter().map(|join| join.min_x))
                .fold(f32::INFINITY, f32::min);
            let row_max_x = row_segments
                .iter()
                .map(|segment| segment.max_x)
                .chain(row_joins.iter().map(|join| join.max_x))
                .fold(f32::NEG_INFINITY, f32::max);
            let row_left = (row_min_x - 1.0).floor() as i32;
            let row_right = (row_max_x + 1.0).ceil() as i32;

            for x in 0..20 {
                for offset_y in [0.125, 0.375, 0.625, 0.875, 0.5] {
                    for offset_x in [0.125, 0.375, 0.625, 0.875, 0.5] {
                        let sample = Vector::new(x as f32 + offset_x, y as f32 + offset_y);
                        let expected = segments
                            .iter()
                            .any(|segment| segment.distance_squared(sample) <= radius_squared)
                            || joins
                                .iter()
                                .any(|join| join.contains_xy(sample.x, sample.y));
                        let actual = row_segments.iter().any(|segment| {
                            segment.may_cover(sample)
                                && segment.distance_squared(sample) <= radius_squared
                        }) || row_joins
                            .iter()
                            .any(|join| join.contains_xy(sample.x, sample.y));

                        assert_eq!(
                            actual, expected,
                            "scanline culling changed coverage at ({}, {})",
                            sample.x, sample.y
                        );
                        if expected {
                            assert!(
                                x >= row_left && x < row_right,
                                "horizontal culling omitted coverage at ({}, {})",
                                sample.x,
                                sample.y
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn stroke_candidate_sort_order_preserves_exact_sample_coverage() {
        let radius = 2.75_f32;
        let radius_squared = radius * radius;
        let segments = [
            super::StrokeSegment::new(
                Vector::new(1.0, 2.0),
                Vector::new(15.0, 13.0),
                true,
                false,
                StrokeCap::Butt,
                radius,
            ),
            super::StrokeSegment::new(
                Vector::new(1.0, 14.0),
                Vector::new(15.0, 3.0),
                false,
                true,
                StrokeCap::Round,
                radius,
            ),
            super::StrokeSegment::new(
                Vector::new(5.0, 1.0),
                Vector::new(5.0, 17.0),
                false,
                false,
                StrokeCap::Square,
                radius,
            ),
            super::StrokeSegment::new(
                Vector::new(12.0, 1.0),
                Vector::new(2.0, 17.0),
                false,
                false,
                StrokeCap::Round,
                radius,
            ),
        ];

        // Reproduce the former per-insertion sorted vector and compare it with
        // append-then-sort, including equal-x bounds and unstable tie ordering.
        let mut inserted = Vec::new();
        for segment in segments {
            let position = inserted
                .binary_search_by(|active: &super::StrokeSegment| {
                    active.min_x.total_cmp(&segment.min_x)
                })
                .unwrap_or_else(|position| position);
            inserted.insert(position, segment);
        }
        let mut appended = segments.to_vec();
        appended.sort_unstable_by(|left, right| left.min_x.total_cmp(&right.min_x));

        for y in 0..20 {
            for x in 0..20 {
                let mut inserted_mask = 0_u16;
                let mut appended_mask = 0_u16;
                for sample_y in [0.125_f32, 0.375, 0.625, 0.875] {
                    for sample_x in [0.125_f32, 0.375, 0.625, 0.875] {
                        let bit_index =
                            ((sample_y * 4.0 - 0.5) as usize) * 4 + (sample_x * 4.0 - 0.5) as usize;
                        let px = x as f32 + sample_x;
                        let py = y as f32 + sample_y;
                        if inserted.iter().any(|segment: &super::StrokeSegment| {
                            segment.covers_within_radius_xy(px, py, radius_squared)
                        }) {
                            inserted_mask |= 1_u16 << bit_index;
                        }
                        if appended
                            .iter()
                            .any(|segment| segment.covers_within_radius_xy(px, py, radius_squared))
                        {
                            appended_mask |= 1_u16 << bit_index;
                        }
                    }
                }
                assert_eq!(
                    appended_mask, inserted_mask,
                    "candidate ordering changed coverage at pixel ({x}, {y})"
                );
            }
        }
    }

    #[test]
    fn reusable_scratch_matches_regular_strokes_and_retains_capacity() {
        let path = line();
        let style = StrokeStyle::new(5.5)
            .with_cap(StrokeCap::Round)
            .with_join(StrokeJoin::Miter);
        let mut scratch = super::StrokeScratch::default();
        let mut reference = Framebuffer::new(96, 64, Color::BLACK).unwrap();
        let mut reused = reference.clone();

        super::stroke_path_aa(
            &mut reference,
            &path,
            Transform2D::IDENTITY,
            style,
            Color::WHITE,
            0.2,
        )
        .unwrap();
        super::stroke_path_aa_with_scratch(
            &mut reused,
            &path,
            Transform2D::IDENTITY,
            style,
            Color::WHITE,
            0.2,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(reused.pixels(), reference.pixels());

        let retained = scratch.allocated_bytes();
        assert!(retained > 0);
        scratch.clear();
        assert_eq!(scratch.allocated_bytes(), retained);

        let mut second_reference = Framebuffer::new(96, 64, Color::BLACK).unwrap();
        let mut second_reused = second_reference.clone();
        let color = Color::rgba(30, 140, 230, 177);
        super::stroke_path_aa(
            &mut second_reference,
            &path,
            Transform2D::translation(3.0, 2.0),
            style,
            color,
            0.2,
        )
        .unwrap();
        super::stroke_path_aa_with_scratch(
            &mut second_reused,
            &path,
            Transform2D::translation(3.0, 2.0),
            style,
            color,
            0.2,
            &mut scratch,
        )
        .unwrap();
        assert_eq!(second_reused.pixels(), second_reference.pixels());
        assert_eq!(scratch.allocated_bytes(), retained);

        assert_eq!(scratch.trim_to_budget(retained), 0);
        assert!(scratch.trim_to_budget(0) > 0);
        assert_eq!(scratch.allocated_bytes(), 0);
    }

    #[test]
    fn invalid_width_is_rejected() {
        let mut fb = Framebuffer::new(4, 4, Color::BLACK).unwrap();
        assert_eq!(
            stroke_path(
                &mut fb,
                &line(),
                Transform2D::IDENTITY,
                StrokeStyle::new(f32::NAN),
                Color::WHITE,
                0.2,
            ),
            Err(StrokeError::InvalidWidth)
        );
    }
}
