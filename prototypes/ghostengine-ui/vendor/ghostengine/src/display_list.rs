//! Ordered CPU display lists.
//!
//! Applications record drawing commands first, then replay them into a
//! framebuffer. Each command captures the active clip rectangle, so later
//! clip-stack changes cannot affect commands that were already recorded.

use crate::path::{
    fill_flattened_path_even_odd_aa_clipped, fill_flattened_path_even_odd_clipped,
    fill_flattened_path_non_zero_aa_clipped, fill_flattened_path_non_zero_clipped, FlattenedPath,
    Path, PathError,
};
use crate::rasterizer::{
    draw_line, draw_line_aa_clipped, fill_rects_clipped,
    fill_transformed_rect_conic_gradient_clipped, fill_transformed_rect_linear_gradient_clipped,
    fill_transformed_rect_radial_gradient_clipped, Gradient,
};
use crate::shaping::{ShapedText, ShapingError};
use crate::stroke::{
    stroke_prepared_path_aa_clipped_with_scratch, stroke_prepared_path_clipped_with_scratch,
    StrokeError, StrokeScratch, StrokeStyle,
};
use crate::text::{
    draw_text_box_transformed_clipped, draw_text_shaped_transformed_clipped,
    prepare_bidi_shaped_text_box, prepare_shaped_text_box, FontFace, FontFamily, TextLayoutOptions,
};
use crate::texture::{
    draw_texture_clipped_with_scratch, draw_texture_nine_slice_clipped_with_scratch,
    draw_texture_region_clipped_with_scratch, draw_texture_transformed_clipped, NineSliceMargins,
    Texture, TextureDrawScratch, TextureFilter,
};
use crate::{Color, Framebuffer, Point, Rect, Transform2D};
use std::sync::Arc;

#[derive(Clone)]
struct SharedFont(Arc<FontFace>);

impl std::fmt::Debug for SharedFont {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("SharedFont(..)")
    }
}

impl PartialEq for SharedFont {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PathFillRule {
    EvenOdd,
    NonZero,
    EvenOddAntialiased,
    NonZeroAntialiased,
}

#[derive(Debug, Clone, PartialEq)]
enum Command {
    Clear(Color),
    FillRects {
        rectangles: Vec<Rect>,
        color: Color,
        clip: Rect,
    },
    StrokeRect {
        geometry: FlattenedPath,
        color: Color,
        clip: Rect,
    },
    Line {
        start: Point,
        end: Point,
        color: Color,
        antialias: bool,
        clip: Rect,
    },
    FillPath {
        geometry: FlattenedPath,
        color: Color,
        fill_rule: PathFillRule,
        clip: Rect,
    },
    StrokePath {
        geometry: FlattenedPath,
        style: StrokeStyle,
        color: Color,
        antialias: bool,
        clip: Rect,
    },
    DrawText {
        font: SharedFont,
        text: String,
        baseline: Point,
        transform: Transform2D,
        pixel_size: f32,
        color: Color,
        options: TextLayoutOptions,
        clip: Rect,
    },
    DrawShapedText {
        font: SharedFont,
        shaped: ShapedText,
        baseline: Point,
        transform: Transform2D,
        pixel_size: f32,
        color: Color,
        clip: Rect,
    },
    DrawTexture {
        texture: Arc<Texture>,
        destination: Rect,
        transform: Transform2D,
        filter: TextureFilter,
        clip: Rect,
    },
    DrawTextureRegion {
        texture: Arc<Texture>,
        source: Rect,
        destination: Rect,
        filter: TextureFilter,
        clip: Rect,
    },
    DrawNineSliceTexture {
        texture: Arc<Texture>,
        source: Rect,
        destination: Rect,
        margins: NineSliceMargins,
        filter: TextureFilter,
        clip: Rect,
    },
    LinearGradient {
        rect: Rect,
        start: crate::Vector,
        end: crate::Vector,
        transform: Transform2D,
        gradient: Gradient,
        clip: Rect,
    },
    RadialGradient {
        rect: Rect,
        center: crate::Vector,
        radius: f32,
        transform: Transform2D,
        gradient: Gradient,
        clip: Rect,
    },
    ConicGradient {
        rect: Rect,
        center: crate::Vector,
        start_angle: f32,
        transform: Transform2D,
        gradient: Gradient,
        clip: Rect,
    },
}

impl Command {
    fn clip(&self) -> Option<Rect> {
        match self {
            Self::Clear(_) => None,
            Self::FillRects { clip, .. }
            | Self::StrokeRect { clip, .. }
            | Self::Line { clip, .. }
            | Self::FillPath { clip, .. }
            | Self::StrokePath { clip, .. }
            | Self::DrawText { clip, .. }
            | Self::DrawShapedText { clip, .. }
            | Self::DrawTexture { clip, .. }
            | Self::DrawTextureRegion { clip, .. }
            | Self::DrawNineSliceTexture { clip, .. }
            | Self::LinearGradient { clip, .. }
            | Self::RadialGradient { clip, .. }
            | Self::ConicGradient { clip, .. } => Some(*clip),
        }
    }
}

/// Errors returned by fallible display-list capacity operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayListError {
    /// The requested command capacity cannot be represented or allocated.
    AllocationFailed,
    /// A transform contains non-finite values or composes to a non-finite matrix.
    InvalidTransform,
}

impl std::fmt::Display for DisplayListError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AllocationFailed => {
                formatter.write_str("could not reserve display-list command storage")
            }
            Self::InvalidTransform => {
                formatter.write_str("display-list transform must contain finite values")
            }
        }
    }
}

impl std::error::Error for DisplayListError {}

/// Summary of commands executed by one display-list replay.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RenderStats {
    pub commands_submitted: usize,
    pub commands_executed: usize,
    pub commands_skipped: usize,
}

/// Reusable replay context for applications that render display lists every frame.
///
/// The context retains texture-sampling workspace between calls. Keep one
/// instance alongside an application's render loop and use it to replay
/// successive display lists without rebuilding those temporary allocations.
#[derive(Debug, Default)]
pub struct DisplayListRenderer {
    texture_scratch: TextureDrawScratch,
    stroke_scratch: StrokeScratch,
}

impl DisplayListRenderer {
    /// Creates a replay context with empty reusable workspace.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns logical bytes held by reusable texture-sampling buffers.
    #[must_use]
    pub fn allocated_bytes(&self) -> usize {
        self.texture_scratch
            .allocated_bytes()
            .saturating_add(self.stroke_scratch.allocated_bytes())
    }

    /// Drops retained texture-sampling allocations.
    pub fn release(&mut self) {
        self.texture_scratch.release();
        self.stroke_scratch.release();
    }

    /// Releases retained sampling allocations when they exceed a budget.
    pub fn trim_to_budget(&mut self, budget_bytes: usize) -> usize {
        let texture_released = self.texture_scratch.trim_to_budget(budget_bytes);
        let remaining_budget = budget_bytes.saturating_sub(self.texture_scratch.allocated_bytes());
        let stroke_released = self.stroke_scratch.trim_to_budget(remaining_budget);
        texture_released.saturating_add(stroke_released)
    }

    /// Replays a display list into a framebuffer, retaining temporary storage.
    pub fn replay(&mut self, list: &DisplayList, target: &mut Framebuffer) -> RenderStats {
        let _profile_scope = crate::profile_scope!("display_list::renderer_replay");
        list.replay_with_workspaces(target, &mut self.texture_scratch, &mut self.stroke_scratch)
    }
}

/// A reusable, ordered list of CPU drawing operations.
///
/// The list owns no framebuffer or platform resources. Recording and replay
/// are separate, which makes command generation testable without opening a
/// window and allows applications to rebuild only the lists that changed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DisplayList {
    commands: Vec<Command>,
    clips: Vec<Rect>,
    transforms: Vec<Transform2D>,
}

impl DisplayList {
    /// Creates an empty list with no explicit clip restriction.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            commands: Vec::new(),
            clips: Vec::new(),
            transforms: Vec::new(),
        }
    }

    /// Creates an empty display list with room for at least the requested
    /// number of drawing commands, reporting capacity/allocation failures.
    pub fn try_with_capacity(command_capacity: usize) -> Result<Self, DisplayListError> {
        let mut commands = Vec::new();
        commands
            .try_reserve_exact(command_capacity)
            .map_err(|_| DisplayListError::AllocationFailed)?;
        Ok(Self {
            commands,
            clips: Vec::new(),
            transforms: Vec::new(),
        })
    }

    /// Creates an empty display list with room for at least the requested
    /// number of drawing commands.
    #[must_use]
    pub fn with_capacity(command_capacity: usize) -> Self {
        Self {
            commands: Vec::with_capacity(command_capacity),
            clips: Vec::new(),
            transforms: Vec::new(),
        }
    }

    /// Fallibly reserves room for additional drawing commands.
    ///
    /// On failure, the existing command list remains unchanged.
    pub fn try_reserve_commands(&mut self, additional: usize) -> Result<(), DisplayListError> {
        self.commands
            .try_reserve(additional)
            .map_err(|_| DisplayListError::AllocationFailed)
    }

    /// Fallibly reserves additional clip and transform stack entries.
    ///
    /// Reserve these before recording deeply nested drawing state when the
    /// maximum nesting depth is known. On failure, the active stack contents
    /// remain unchanged (either capacity may already have increased).
    pub fn try_reserve_stacks(
        &mut self,
        additional_clips: usize,
        additional_transforms: usize,
    ) -> Result<(), DisplayListError> {
        self.clips
            .try_reserve(additional_clips)
            .map_err(|_| DisplayListError::AllocationFailed)?;
        self.transforms
            .try_reserve(additional_transforms)
            .map_err(|_| DisplayListError::AllocationFailed)?;
        Ok(())
    }

    /// Returns the number of clip-stack entries that can be stored without
    /// growing the backing allocation.
    #[must_use]
    pub fn clip_stack_capacity(&self) -> usize {
        self.clips.capacity()
    }

    /// Returns the number of transform-stack entries that can be stored
    /// without growing the backing allocation.
    #[must_use]
    pub fn transform_stack_capacity(&self) -> usize {
        self.transforms.capacity()
    }

    /// Reserves room for at least the requested number of additional drawing
    /// commands without reallocating the command buffer.
    ///
    /// Call this before recording a frame when the approximate command count
    /// is known. The reservation is retained by clear() for later frames.
    pub fn reserve_commands(&mut self, additional: usize) {
        self.commands.reserve(additional);
    }

    /// Returns the number of drawing commands that can be recorded before
    /// the command buffer needs to grow.
    #[must_use]
    pub fn command_capacity(&self) -> usize {
        self.commands.capacity()
    }

    /// Returns logical bytes held by the three display-list backing vectors.
    /// This excludes heap allocations owned by individual commands.
    #[must_use]
    pub fn allocated_bytes(&self) -> usize {
        self.commands
            .capacity()
            .saturating_mul(core::mem::size_of::<Command>())
            .saturating_add(
                self.clips
                    .capacity()
                    .saturating_mul(core::mem::size_of::<Rect>()),
            )
            .saturating_add(
                self.transforms
                    .capacity()
                    .saturating_mul(core::mem::size_of::<Transform2D>()),
            )
    }

    /// Returns bytes retained by fill, path-stroke, and rectangle-outline geometry.
    ///
    /// The count uses each geometry buffer's allocated capacity, not only its
    /// initialized elements. It is reported separately from `allocated_bytes`,
    /// which accounts only for the display list's command and state-stack buffers.
    #[must_use]
    pub fn prepared_path_geometry_bytes(&self) -> usize {
        self.commands.iter().fold(0_usize, |total, command| {
            let geometry_bytes = match command {
                Command::FillPath { geometry, .. }
                | Command::StrokePath { geometry, .. }
                | Command::StrokeRect { geometry, .. } => geometry.allocated_bytes(),
                _ => 0,
            };
            total.saturating_add(geometry_bytes)
        })
    }

    /// Removes all commands and clip state while retaining allocated capacity.
    pub fn clear(&mut self) {
        self.commands.clear();
        self.clips.clear();
        self.transforms.clear();
    }

    /// Drops all retained command and stack allocations.
    pub fn release(&mut self) {
        self.clear();
        self.commands.shrink_to_fit();
        self.clips.shrink_to_fit();
        self.transforms.shrink_to_fit();
    }

    /// Releases all display-list backing storage when its logical footprint exceeds budget.
    pub fn trim_to_budget(&mut self, budget_bytes: usize) -> usize {
        let before = self.allocated_bytes();
        if before <= budget_bytes {
            return 0;
        }
        self.release();
        before.saturating_sub(self.allocated_bytes())
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// Adds a clip rectangle. Nested clips are intersected with their parent.
    /// An empty intersection remains empty until the matching pop.
    pub fn push_clip(&mut self, clip: Rect) {
        let effective = self
            .clips
            .last()
            .map_or(Some(clip), |parent| parent.intersection(clip));
        self.clips.push(effective.unwrap_or_default());
    }

    /// Fallibly pushes a clip rectangle without changing the stack on failure.
    ///
    /// Nested clips are intersected with their parent. An empty intersection
    /// remains empty until the matching pop.
    pub fn try_push_clip(&mut self, clip: Rect) -> Result<(), DisplayListError> {
        let effective = self
            .clips
            .last()
            .map_or(Some(clip), |parent| parent.intersection(clip));
        self.clips
            .try_reserve(1)
            .map_err(|_| DisplayListError::AllocationFailed)?;
        self.clips.push(effective.unwrap_or_default());
        Ok(())
    }

    /// Removes the most recently pushed clip. Returns false for an empty stack.
    pub fn pop_clip(&mut self) -> bool {
        self.clips.pop().is_some()
    }

    /// Pushes an affine transform for subsequent geometric drawing commands.
    /// Nested transforms are composed in push order:
    /// the existing transform is applied first, then the newly pushed transform.
    /// Non-finite matrices are rejected and leave the stack unchanged.
    pub fn push_transform(&mut self, transform: Transform2D) -> bool {
        if !transform.is_finite() {
            return false;
        }
        let combined = self
            .transforms
            .last()
            .copied()
            .unwrap_or(Transform2D::IDENTITY)
            .then(transform);
        if !combined.is_finite() {
            return false;
        }
        self.transforms.push(combined);
        true
    }

    /// Fallibly pushes a composed affine transform.
    ///
    /// Invalid transforms and allocation failures leave the active stack
    /// unchanged.
    pub fn try_push_transform(&mut self, transform: Transform2D) -> Result<(), DisplayListError> {
        if !transform.is_finite() {
            return Err(DisplayListError::InvalidTransform);
        }
        let combined = self
            .transforms
            .last()
            .copied()
            .unwrap_or(Transform2D::IDENTITY)
            .then(transform);
        if !combined.is_finite() {
            return Err(DisplayListError::InvalidTransform);
        }
        self.transforms
            .try_reserve(1)
            .map_err(|_| DisplayListError::AllocationFailed)?;
        self.transforms.push(combined);
        Ok(())
    }

    /// Removes the most recently pushed transform. Returns false for an empty stack.
    pub fn pop_transform(&mut self) -> bool {
        self.transforms.pop().is_some()
    }

    fn active_transform(&self) -> Transform2D {
        self.transforms
            .last()
            .copied()
            .unwrap_or(Transform2D::IDENTITY)
    }

    fn try_reserve_command_slot(&mut self) -> Result<(), DisplayListError> {
        self.commands
            .try_reserve(1)
            .map_err(|_| DisplayListError::AllocationFailed)
    }

    /// Fallibly records a full-framebuffer clear, ignoring the active clip.
    ///
    /// The display list is unchanged if command storage cannot be reserved.
    pub fn try_clear_color(&mut self, color: Color) -> Result<(), DisplayListError> {
        self.try_reserve_command_slot()?;
        self.commands.push(Command::Clear(color));
        Ok(())
    }

    /// Records a full-framebuffer clear. Clear deliberately ignores clip state. Clear deliberately ignores clip state.
    pub fn clear_color(&mut self, color: Color) {
        self.commands.push(Command::Clear(color));
    }

    /// Fallibly records a filled rectangle as a vector contour.
    pub fn try_fill_rect(&mut self, rect: Rect, color: Color) -> Result<(), PathError> {
        self.fill_path(rectangle_path(rect), Transform2D::IDENTITY, color, 0.25)
    }

    /// Records a filled rectangle as a transformed vector contour.
    /// Prefer try_fill_rect when allocation failures must be handled.
    pub fn fill_rect(&mut self, rect: Rect, color: Color) {
        let _ = self.try_fill_rect(rect, color);
    }

    /// Records multiple same-color rectangles as one batch command.
    ///
    /// Replay preserves the exact coverage of each rectangle while reducing
    /// display-list command dispatch for repeated UI primitives.
    pub fn fill_rects(&mut self, rectangles: &[Rect], color: Color) {
        if rectangles.is_empty() {
            return;
        }
        if let Some(clip) = self.active_clip() {
            self.commands.push(Command::FillRects {
                rectangles: rectangles.to_vec(),
                color,
                clip,
            });
        }
    }

    /// Fallibly records multiple same-color rectangles as one batch command.
    ///
    /// Both the command buffer and copied rectangle storage are reserved before
    /// the command is appended. If either reservation fails, the recorded
    /// display list remains unchanged.
    pub fn try_fill_rects(
        &mut self,
        rectangles: &[Rect],
        color: Color,
    ) -> Result<(), DisplayListError> {
        if rectangles.is_empty() {
            return Ok(());
        }
        let Some(clip) = self.active_clip() else {
            return Ok(());
        };

        self.commands
            .try_reserve(1)
            .map_err(|_| DisplayListError::AllocationFailed)?;

        let mut owned_rectangles = Vec::new();
        owned_rectangles
            .try_reserve_exact(rectangles.len())
            .map_err(|_| DisplayListError::AllocationFailed)?;
        owned_rectangles.extend_from_slice(rectangles);

        self.commands.push(Command::FillRects {
            rectangles: owned_rectangles,
            color,
            clip,
        });
        Ok(())
    }

    /// Fallibly records a one-pixel rectangle outline using the active transform.
    pub fn try_stroke_rect(&mut self, rect: Rect, color: Color) -> Result<(), StrokeError> {
        if rect.width == 0 || rect.height == 0 {
            return Ok(());
        }
        let Some(clip) = self.active_clip() else {
            return Ok(());
        };
        self.commands
            .try_reserve(1)
            .map_err(|_| StrokeError::AllocationFailed)?;
        let geometry = stroke_rectangle_path(rect)
            .flatten(0.25)?
            .transformed(self.active_transform())?;
        self.commands.push(Command::StrokeRect {
            geometry,
            color,
            clip,
        });
        Ok(())
    }

    /// Records a one-pixel rectangle outline using the active affine transform.
    /// Prefer try_stroke_rect when allocation failures must be handled.
    pub fn stroke_rect(&mut self, rect: Rect, color: Color) {
        let _ = self.try_stroke_rect(rect, color);
    }

    /// Records a filled triangle using the active transform and clip stack.
    pub fn fill_triangle(
        &mut self,
        a: Point,
        b: Point,
        c: Point,
        color: Color,
    ) -> Result<(), PathError> {
        self.fill_path(triangle_path(a, b, c), Transform2D::IDENTITY, color, 0.25)
    }

    /// Records a 4x4 supersampled antialiased triangle fill.
    pub fn fill_triangle_aa(
        &mut self,
        a: Point,
        b: Point,
        c: Point,
        color: Color,
    ) -> Result<(), PathError> {
        self.fill_path_aa(triangle_path(a, b, c), Transform2D::IDENTITY, color, 0.25)
    }

    /// Records a triangle outline using the active transform and clip stack.
    pub fn stroke_triangle(
        &mut self,
        a: Point,
        b: Point,
        c: Point,
        style: StrokeStyle,
        color: Color,
    ) -> Result<(), StrokeError> {
        self.stroke_path(
            triangle_path(a, b, c),
            Transform2D::IDENTITY,
            style,
            color,
            0.25,
        )
    }

    /// Records a 4x4 supersampled antialiased triangle outline.
    pub fn stroke_triangle_aa(
        &mut self,
        a: Point,
        b: Point,
        c: Point,
        style: StrokeStyle,
        color: Color,
    ) -> Result<(), StrokeError> {
        self.stroke_path_aa(
            triangle_path(a, b, c),
            Transform2D::IDENTITY,
            style,
            color,
            0.25,
        )
    }

    /// Fallibly records a one-pixel line. Its endpoints are transformed when recorded.
    ///
    /// The display list is unchanged if command storage cannot be reserved.
    pub fn try_line(
        &mut self,
        start: Point,
        end: Point,
        color: Color,
    ) -> Result<(), DisplayListError> {
        self.try_record_line(start, end, color, false)
    }

    /// Fallibly records a 4x supersampled antialiased line.
    pub fn try_line_aa(
        &mut self,
        start: Point,
        end: Point,
        color: Color,
    ) -> Result<(), DisplayListError> {
        self.try_record_line(start, end, color, true)
    }

    fn try_record_line(
        &mut self,
        start: Point,
        end: Point,
        color: Color,
        antialias: bool,
    ) -> Result<(), DisplayListError> {
        let Some(clip) = self.active_clip() else {
            return Ok(());
        };
        self.try_reserve_command_slot()?;
        let transform = self.active_transform();
        let start = transform.transform_point(crate::Vector::new(start.x as f32, start.y as f32));
        let end = transform.transform_point(crate::Vector::new(end.x as f32, end.y as f32));
        self.commands.push(Command::Line {
            start: Point::new(start.x.round() as i32, start.y.round() as i32),
            end: Point::new(end.x.round() as i32, end.y.round() as i32),
            color,
            antialias,
            clip,
        });
        Ok(())
    }

    /// Records a one-pixel line. Its endpoints are transformed when recorded.
    pub fn line(&mut self, start: Point, end: Point, color: Color) {
        if let Some(clip) = self.active_clip() {
            let transform = self.active_transform();
            let start =
                transform.transform_point(crate::Vector::new(start.x as f32, start.y as f32));
            let end = transform.transform_point(crate::Vector::new(end.x as f32, end.y as f32));
            self.commands.push(Command::Line {
                start: Point::new(start.x.round() as i32, start.y.round() as i32),
                end: Point::new(end.x.round() as i32, end.y.round() as i32),
                color,
                antialias: false,
                clip,
            });
        }
    }

    /// Records a one-pixel antialiased line using the active affine transform.
    /// Endpoints are transformed at record time, matching the regular line API.
    pub fn line_aa(&mut self, start: Point, end: Point, color: Color) {
        if let Some(clip) = self.active_clip() {
            let transform = self.active_transform();
            let start =
                transform.transform_point(crate::Vector::new(start.x as f32, start.y as f32));
            let end = transform.transform_point(crate::Vector::new(end.x as f32, end.y as f32));
            self.commands.push(Command::Line {
                start: Point::new(start.x.round() as i32, start.y.round() as i32),
                end: Point::new(end.x.round() as i32, end.y.round() as i32),
                color,
                antialias: true,
                clip,
            });
        }
    }

    /// Records a filled vector path. Geometry and transform are validated before
    /// the command is accepted, so replay does not silently discard invalid paths.
    pub fn fill_path(
        &mut self,
        path: Path,
        transform: Transform2D,
        color: Color,
        tolerance: f32,
    ) -> Result<(), PathError> {
        self.record_fill_path(path, transform, color, tolerance, PathFillRule::EvenOdd)
    }

    /// Records a filled path using the non-zero winding rule.
    ///
    /// Unlike even-odd filling, nested contours with the same winding direction
    /// remain filled. Geometry validation and active transforms match fill_path.
    pub fn fill_path_non_zero(
        &mut self,
        path: Path,
        transform: Transform2D,
        color: Color,
        tolerance: f32,
    ) -> Result<(), PathError> {
        self.record_fill_path(path, transform, color, tolerance, PathFillRule::NonZero)
    }

    /// Records a 4x4 supersampled antialiased path fill using even-odd coverage.
    pub fn fill_path_aa(
        &mut self,
        path: Path,
        transform: Transform2D,
        color: Color,
        tolerance: f32,
    ) -> Result<(), PathError> {
        self.record_fill_path(
            path,
            transform,
            color,
            tolerance,
            PathFillRule::EvenOddAntialiased,
        )
    }

    /// Records a 4x4 supersampled antialiased path fill using non-zero winding.
    pub fn fill_path_non_zero_aa(
        &mut self,
        path: Path,
        transform: Transform2D,
        color: Color,
        tolerance: f32,
    ) -> Result<(), PathError> {
        self.record_fill_path(
            path,
            transform,
            color,
            tolerance,
            PathFillRule::NonZeroAntialiased,
        )
    }

    fn record_fill_path(
        &mut self,
        path: Path,
        transform: Transform2D,
        color: Color,
        tolerance: f32,
        fill_rule: PathFillRule,
    ) -> Result<(), PathError> {
        let transform = transform.then(self.active_transform());
        let geometry = path.flatten(tolerance)?.try_transformed(transform)?;
        if let Some(clip) = self.active_clip() {
            self.commands
                .try_reserve(1)
                .map_err(|_| PathError::AllocationFailed)?;
            self.commands.push(Command::FillPath {
                geometry,
                color,
                fill_rule,
                clip,
            });
        }
        Ok(())
    }

    /// Records a filled ellipse. The curve is flattened to a 0.25-pixel tolerance.
    ///
    /// Ellipses use the same transform stack, clipping, and fill-rule behavior as paths.
    pub fn fill_ellipse(
        &mut self,
        center: Point,
        radius_x: u32,
        radius_y: u32,
        color: Color,
    ) -> Result<(), PathError> {
        if radius_x == 0 || radius_y == 0 {
            return Ok(());
        }
        self.fill_path(
            ellipse_path(center, radius_x, radius_y),
            Transform2D::IDENTITY,
            color,
            0.25,
        )
    }

    /// Records a 4x4 supersampled antialiased ellipse fill.
    pub fn fill_ellipse_aa(
        &mut self,
        center: Point,
        radius_x: u32,
        radius_y: u32,
        color: Color,
    ) -> Result<(), PathError> {
        if radius_x == 0 || radius_y == 0 {
            return Ok(());
        }
        self.fill_path_aa(
            ellipse_path(center, radius_x, radius_y),
            Transform2D::IDENTITY,
            color,
            0.25,
        )
    }

    /// Records a filled circle using the active transform and clip stack.
    pub fn fill_circle(
        &mut self,
        center: Point,
        radius: u32,
        color: Color,
    ) -> Result<(), PathError> {
        self.fill_ellipse(center, radius, radius, color)
    }

    /// Records a 4x4 supersampled antialiased circle fill.
    pub fn fill_circle_aa(
        &mut self,
        center: Point,
        radius: u32,
        color: Color,
    ) -> Result<(), PathError> {
        self.fill_ellipse_aa(center, radius, radius, color)
    }

    /// Records a filled rounded rectangle with a radius clamped to its dimensions.
    pub fn fill_rounded_rect(
        &mut self,
        rect: Rect,
        radius: u32,
        color: Color,
    ) -> Result<(), PathError> {
        if rect.width == 0 || rect.height == 0 {
            return Ok(());
        }
        if radius == 0 {
            self.fill_rect(rect, color);
            return Ok(());
        }
        self.fill_path(
            rounded_rect_path(rect, radius),
            Transform2D::IDENTITY,
            color,
            0.25,
        )
    }

    /// Records a 4x4 supersampled antialiased rounded-rectangle fill.
    pub fn fill_rounded_rect_aa(
        &mut self,
        rect: Rect,
        radius: u32,
        color: Color,
    ) -> Result<(), PathError> {
        if rect.width == 0 || rect.height == 0 {
            return Ok(());
        }
        if radius == 0 {
            self.fill_rect(rect, color);
            return Ok(());
        }
        self.fill_path_aa(
            rounded_rect_path(rect, radius),
            Transform2D::IDENTITY,
            color,
            0.25,
        )
    }

    /// Records an ellipse outline using the active transform and clip stack.
    pub fn stroke_ellipse(
        &mut self,
        center: Point,
        radius_x: u32,
        radius_y: u32,
        style: StrokeStyle,
        color: Color,
    ) -> Result<(), StrokeError> {
        if radius_x == 0 || radius_y == 0 {
            return Ok(());
        }
        self.stroke_path(
            ellipse_path(center, radius_x, radius_y),
            Transform2D::IDENTITY,
            style,
            color,
            0.25,
        )
    }

    /// Records an antialiased ellipse outline.
    pub fn stroke_ellipse_aa(
        &mut self,
        center: Point,
        radius_x: u32,
        radius_y: u32,
        style: StrokeStyle,
        color: Color,
    ) -> Result<(), StrokeError> {
        if radius_x == 0 || radius_y == 0 {
            return Ok(());
        }
        self.stroke_path_aa(
            ellipse_path(center, radius_x, radius_y),
            Transform2D::IDENTITY,
            style,
            color,
            0.25,
        )
    }

    /// Records a circle outline using the active transform and clip stack.
    pub fn stroke_circle(
        &mut self,
        center: Point,
        radius: u32,
        style: StrokeStyle,
        color: Color,
    ) -> Result<(), StrokeError> {
        self.stroke_ellipse(center, radius, radius, style, color)
    }

    /// Records an antialiased circle outline.
    pub fn stroke_circle_aa(
        &mut self,
        center: Point,
        radius: u32,
        style: StrokeStyle,
        color: Color,
    ) -> Result<(), StrokeError> {
        self.stroke_ellipse_aa(center, radius, radius, style, color)
    }

    /// Records a rounded-rectangle outline with its radius clamped to its dimensions.
    pub fn stroke_rounded_rect(
        &mut self,
        rect: Rect,
        radius: u32,
        style: StrokeStyle,
        color: Color,
    ) -> Result<(), StrokeError> {
        if rect.width == 0 || rect.height == 0 {
            return Ok(());
        }
        self.stroke_path(
            rounded_rect_path(rect, radius),
            Transform2D::IDENTITY,
            style,
            color,
            0.25,
        )
    }

    /// Records an antialiased rounded-rectangle outline.
    pub fn stroke_rounded_rect_aa(
        &mut self,
        rect: Rect,
        radius: u32,
        style: StrokeStyle,
        color: Color,
    ) -> Result<(), StrokeError> {
        if rect.width == 0 || rect.height == 0 {
            return Ok(());
        }
        self.stroke_path_aa(
            rounded_rect_path(rect, radius),
            Transform2D::IDENTITY,
            style,
            color,
            0.25,
        )
    }

    /// Records a stroked vector path. Stroke width is measured in framebuffer
    /// pixels after the combined local and active transforms are applied.
    pub fn stroke_path(
        &mut self,
        path: Path,
        transform: Transform2D,
        style: StrokeStyle,
        color: Color,
        tolerance: f32,
    ) -> Result<(), StrokeError> {
        self.record_stroke_path(path, transform, style, color, tolerance, false)
    }

    /// Records a 4x4 supersampled antialiased vector-path stroke.
    pub fn stroke_path_aa(
        &mut self,
        path: Path,
        transform: Transform2D,
        style: StrokeStyle,
        color: Color,
        tolerance: f32,
    ) -> Result<(), StrokeError> {
        self.record_stroke_path(path, transform, style, color, tolerance, true)
    }

    fn record_stroke_path(
        &mut self,
        path: Path,
        transform: Transform2D,
        style: StrokeStyle,
        color: Color,
        tolerance: f32,
        antialias: bool,
    ) -> Result<(), StrokeError> {
        if !style.width.is_finite() || style.width <= 0.0 {
            return Err(StrokeError::InvalidWidth);
        }
        let transform = transform.then(self.active_transform());
        if !transform.is_finite() {
            return Err(StrokeError::InvalidTransform);
        }
        let geometry = path.flatten(tolerance)?.transformed(transform)?;
        if let Some(clip) = self.active_clip() {
            self.commands
                .try_reserve(1)
                .map_err(|_| StrokeError::AllocationFailed)?;
            self.commands.push(Command::StrokePath {
                geometry,
                style,
                color,
                antialias,
                clip,
            });
        }
        Ok(())
    }

    /// Records a text run using a shared font face. OpenType shaping and paragraph-level
    /// bidirectional ordering are prepared while recording; replay rasterizes positioned
    /// glyph IDs with the active affine transform.
    /// Empty strings and invalid pixel sizes are ignored. Multiple commands can share one
    /// loaded font without copying its internal font data.
    pub fn draw_text(
        &mut self,
        font: Arc<FontFace>,
        text: impl Into<String>,
        baseline: Point,
        pixel_size: f32,
        color: Color,
    ) {
        self.draw_text_box(
            font,
            text,
            baseline,
            pixel_size,
            color,
            TextLayoutOptions::default(),
        );
    }

    /// Records a wrapped and aligned text block. OpenType shaping, bidirectional ordering,
    /// directional-run segmentation and line placement are prepared while recording. Replay only
    /// rasterizes the positioned glyph runs using the captured affine transform.
    pub fn draw_text_box(
        &mut self,
        font: Arc<FontFace>,
        text: impl Into<String>,
        baseline: Point,
        pixel_size: f32,
        color: Color,
        options: TextLayoutOptions,
    ) {
        let text = text.into();
        if text.is_empty()
            || !pixel_size.is_finite()
            || pixel_size <= 0.0
            || !options.line_spacing.is_finite()
            || options.line_spacing <= 0.0
            || options
                .max_width
                .is_some_and(|width| !width.is_finite() || width <= 0.0)
        {
            return;
        }
        if let Some(clip) = self.active_clip() {
            let transform = self.active_transform();
            if !transform.is_finite() || transform.inverse().is_none() {
                return;
            }

            // The normal display-list text API shapes and bidi-orders text while
            // recording. Replay therefore only rasterizes prepared glyph IDs and
            // never performs OpenType shaping in the frame loop.
            let family = FontFamily::new(Arc::clone(&font));
            match prepare_bidi_shaped_text_box(&family, &text, baseline, pixel_size, options) {
                Ok(prepared) if !prepared.lines.is_empty() => {
                    for line in prepared.lines {
                        for run in line.runs {
                            if run.shaped.glyphs.is_empty() {
                                continue;
                            }
                            let run_transform =
                                Transform2D::translation(run.offset_x, 0.0).then(transform);
                            self.commands.push(Command::DrawShapedText {
                                font: SharedFont(run.font),
                                shaped: run.shaped,
                                baseline: line.baseline,
                                transform: run_transform,
                                pixel_size,
                                color,
                                clip,
                            });
                        }
                    }
                }
                Ok(_) => {}
                Err(_) => {
                    // Keep malformed/unsupported shaping from dropping visible
                    // text: retain the established scalar-glyph renderer as a
                    // compatibility fallback for this command.
                    self.commands.push(Command::DrawText {
                        font: SharedFont(font),
                        text,
                        baseline,
                        transform,
                        pixel_size,
                        color,
                        options,
                        clip,
                    });
                }
            }
        }
    }

    /// Shapes and records a single OpenType text run.
    ///
    /// Shaping is performed once, while recording; replay only rasterizes the
    /// resulting glyph IDs. Newlines and wrapping are intentionally handled by
    /// the text-layout API rather than this single-run method.
    pub fn draw_shaped_text(
        &mut self,
        font: Arc<FontFace>,
        text: &str,
        baseline: Point,
        pixel_size: f32,
        color: Color,
    ) -> Result<(), ShapingError> {
        if !pixel_size.is_finite() || pixel_size <= 0.0 {
            return Err(ShapingError::InvalidPixelSize);
        }
        if text.is_empty() {
            return Ok(());
        }
        let shaped = font.shape_text(text, pixel_size)?;
        if shaped.glyphs.is_empty() {
            return Ok(());
        }
        if let Some(clip) = self.active_clip() {
            let transform = self.active_transform();
            if transform.is_finite() && transform.inverse().is_some() {
                self.commands.push(Command::DrawShapedText {
                    font: SharedFont(font),
                    shaped,
                    baseline,
                    transform,
                    pixel_size,
                    color,
                    clip,
                });
            }
        }
        Ok(())
    }

    /// Shapes, wraps and records a fallback-font text block once.
    ///
    /// Each fallback run is converted to glyph IDs while recording. Replaying
    /// the display list only rasterizes those glyph IDs and never reshapes text.
    pub fn draw_shaped_text_box(
        &mut self,
        family: Arc<FontFamily>,
        text: &str,
        baseline: Point,
        pixel_size: f32,
        color: Color,
        options: TextLayoutOptions,
    ) -> Result<(), ShapingError> {
        let prepared = prepare_shaped_text_box(&family, text, baseline, pixel_size, options)?;
        if prepared.lines.is_empty() {
            return Ok(());
        }
        if let Some(clip) = self.active_clip() {
            let transform = self.active_transform();
            if !transform.is_finite() || transform.inverse().is_none() {
                return Ok(());
            }
            for line in prepared.lines {
                for run in line.runs {
                    if run.shaped.glyphs.is_empty() {
                        continue;
                    }
                    let run_transform = Transform2D::translation(run.offset_x, 0.0).then(transform);
                    self.commands.push(Command::DrawShapedText {
                        font: SharedFont(run.font),
                        shaped: run.shaped,
                        baseline: line.baseline,
                        transform: run_transform,
                        pixel_size,
                        color,
                        clip,
                    });
                }
            }
        }
        Ok(())
    }

    /// Shapes, bidi-orders, wraps and records a fallback-font text block once.
    ///
    /// Directional runs and fallback-font spans are resolved while recording.
    /// Replay only rasterizes the prepared glyph IDs.
    pub fn draw_bidi_shaped_text_box(
        &mut self,
        family: Arc<FontFamily>,
        text: &str,
        baseline: Point,
        pixel_size: f32,
        color: Color,
        options: TextLayoutOptions,
    ) -> Result<(), ShapingError> {
        let prepared = prepare_bidi_shaped_text_box(&family, text, baseline, pixel_size, options)?;
        if prepared.lines.is_empty() {
            return Ok(());
        }
        if let Some(clip) = self.active_clip() {
            let transform = self.active_transform();
            if !transform.is_finite() || transform.inverse().is_none() {
                return Ok(());
            }
            for line in prepared.lines {
                for run in line.runs {
                    if run.shaped.glyphs.is_empty() {
                        continue;
                    }
                    let run_transform = Transform2D::translation(run.offset_x, 0.0).then(transform);
                    self.commands.push(Command::DrawShapedText {
                        font: SharedFont(run.font),
                        shaped: run.shaped,
                        baseline: line.baseline,
                        transform: run_transform,
                        pixel_size,
                        color,
                        clip,
                    });
                }
            }
        }
        Ok(())
    }

    /// Records an image command with its sampling mode, active transform and clip.
    ///
    /// The texture is moved into a shared allocation. Use draw_shared_texture
    /// when the same image is submitted by multiple commands or display lists.
    pub fn draw_texture(&mut self, texture: Texture, destination: Rect, filter: TextureFilter) {
        self.draw_shared_texture(Arc::new(texture), destination, filter);
    }

    /// Records an image command using shared texture storage.
    ///
    /// Cloning the Arc is constant-time and does not copy the pixel buffer.
    /// This is useful for applications that keep a texture asset alive and
    /// reference it from many frames or display lists.
    pub fn draw_shared_texture(
        &mut self,
        texture: Arc<Texture>,
        destination: Rect,
        filter: TextureFilter,
    ) {
        let _ = self.try_draw_shared_texture(texture, destination, filter);
    }

    /// Fallibly records an image command using shared texture storage.
    pub fn try_draw_shared_texture(
        &mut self,
        texture: Arc<Texture>,
        destination: Rect,
        filter: TextureFilter,
    ) -> Result<(), DisplayListError> {
        let Some(clip) = self.active_clip() else {
            return Ok(());
        };
        self.try_reserve_command_slot()?;
        self.commands.push(Command::DrawTexture {
            texture,
            destination,
            transform: self.active_transform(),
            filter,
            clip,
        });
        Ok(())
    }

    /// Records a clipped atlas-region texture draw.
    /// Returns false for invalid source bounds, empty destinations, or transforms.
    pub fn draw_texture_region(
        &mut self,
        texture: Arc<Texture>,
        source: Rect,
        destination: Rect,
        filter: TextureFilter,
    ) -> bool {
        self.try_draw_texture_region(texture, source, destination, filter)
            .unwrap_or(false)
    }

    /// Fallibly records a clipped atlas-region texture draw.
    pub fn try_draw_texture_region(
        &mut self,
        texture: Arc<Texture>,
        source: Rect,
        destination: Rect,
        filter: TextureFilter,
    ) -> Result<bool, DisplayListError> {
        if self.active_transform() != Transform2D::IDENTITY
            || source.width == 0
            || source.height == 0
            || destination.width == 0
            || destination.height == 0
            || u64::from(source.x) + u64::from(source.width) > u64::from(texture.width())
            || u64::from(source.y) + u64::from(source.height) > u64::from(texture.height())
            || u64::from(destination.x) + u64::from(destination.width) > u64::from(u32::MAX)
            || u64::from(destination.y) + u64::from(destination.height) > u64::from(u32::MAX)
        {
            return Ok(false);
        }
        let Some(clip) = self.active_clip() else {
            return Ok(false);
        };
        self.try_reserve_command_slot()?;
        self.commands.push(Command::DrawTextureRegion {
            texture,
            source,
            destination,
            filter,
            clip,
        });
        Ok(true)
    }

    /// Records a nine-slice texture for resizable UI panels.
    ///
    /// Nine-slice patches are axis-aligned in framebuffer coordinates. The active
    /// clip is captured, but an active affine transform is rejected rather than
    /// silently producing incorrectly scaled borders. Returns false when a
    /// non-identity transform is active or no visible clip exists.
    pub fn draw_nine_slice_texture(
        &mut self,
        texture: Arc<Texture>,
        source: Rect,
        destination: Rect,
        margins: NineSliceMargins,
        filter: TextureFilter,
    ) -> bool {
        self.try_draw_nine_slice_texture(texture, source, destination, margins, filter)
            .unwrap_or(false)
    }

    /// Fallibly records a nine-slice texture for resizable UI panels.
    pub fn try_draw_nine_slice_texture(
        &mut self,
        texture: Arc<Texture>,
        source: Rect,
        destination: Rect,
        margins: NineSliceMargins,
        filter: TextureFilter,
    ) -> Result<bool, DisplayListError> {
        if self.active_transform() != Transform2D::IDENTITY {
            return Ok(false);
        }
        let Some(clip) = self.active_clip() else {
            return Ok(false);
        };
        self.try_reserve_command_slot()?;
        self.commands.push(Command::DrawNineSliceTexture {
            texture,
            source,
            destination,
            margins,
            filter,
            clip,
        });
        Ok(true)
    }

    /// Fallibly records a linear-gradient rectangle.
    ///
    /// The display list is unchanged if command storage cannot be reserved.
    pub fn try_fill_linear_gradient(
        &mut self,
        rect: Rect,
        start: crate::Vector,
        end: crate::Vector,
        gradient: Gradient,
    ) -> Result<(), DisplayListError> {
        let Some(clip) = self.active_clip() else {
            return Ok(());
        };
        self.try_reserve_command_slot()?;
        self.commands.push(Command::LinearGradient {
            rect,
            start,
            end,
            transform: self.active_transform(),
            gradient,
            clip,
        });
        Ok(())
    }

    /// Fallibly records a radial-gradient rectangle.
    pub fn try_fill_radial_gradient(
        &mut self,
        rect: Rect,
        center: crate::Vector,
        radius: f32,
        gradient: Gradient,
    ) -> Result<(), DisplayListError> {
        let Some(clip) = self.active_clip() else {
            return Ok(());
        };
        self.try_reserve_command_slot()?;
        self.commands.push(Command::RadialGradient {
            rect,
            center,
            radius,
            transform: self.active_transform(),
            gradient,
            clip,
        });
        Ok(())
    }

    /// Fallibly records a conic-gradient rectangle.
    pub fn try_fill_conic_gradient(
        &mut self,
        rect: Rect,
        center: crate::Vector,
        start_angle: f32,
        gradient: Gradient,
    ) -> Result<(), DisplayListError> {
        let Some(clip) = self.active_clip() else {
            return Ok(());
        };
        self.try_reserve_command_slot()?;
        self.commands.push(Command::ConicGradient {
            rect,
            center,
            start_angle,
            transform: self.active_transform(),
            gradient,
            clip,
        });
        Ok(())
    }

    /// Records a linear-gradient rectangle. The rectangle and gradient coordinates
    /// are local to the active affine transform; clipping does not alter sampling.
    pub fn fill_linear_gradient(
        &mut self,
        rect: Rect,
        start: crate::Vector,
        end: crate::Vector,
        gradient: Gradient,
    ) {
        if let Some(clip) = self.active_clip() {
            self.commands.push(Command::LinearGradient {
                rect,
                start,
                end,
                transform: self.active_transform(),
                gradient,
                clip,
            });
        }
    }

    /// Records a radial-gradient rectangle. The center and radius are local to the
    /// active affine transform. The radius must be finite and positive;
    /// invalid radii are ignored during replay, matching the rasterizer contract.
    pub fn fill_radial_gradient(
        &mut self,
        rect: Rect,
        center: crate::Vector,
        radius: f32,
        gradient: Gradient,
    ) {
        if let Some(clip) = self.active_clip() {
            self.commands.push(Command::RadialGradient {
                rect,
                center,
                radius,
                transform: self.active_transform(),
                gradient,
                clip,
            });
        }
    }

    /// Records a conic-gradient rectangle. The center and start angle are local
    /// to the active affine transform. Angles are measured clockwise in framebuffer
    /// coordinates, matching the rasterizer's conic-gradient convention.
    pub fn fill_conic_gradient(
        &mut self,
        rect: Rect,
        center: crate::Vector,
        start_angle: f32,
        gradient: Gradient,
    ) {
        if let Some(clip) = self.active_clip() {
            self.commands.push(Command::ConicGradient {
                rect,
                center,
                start_angle,
                transform: self.active_transform(),
                gradient,
                clip,
            });
        }
    }

    /// Executes commands in submission order and returns basic replay counters.
    ///
    /// A temporary texture workspace is created for this replay. Applications
    /// rendering many frames should prefer `replay_with_scratch` to retain its
    /// allocations between frames.
    pub fn replay(&self, target: &mut Framebuffer) -> RenderStats {
        let _profile_scope = crate::profile_scope!("display_list::replay");
        let mut texture_scratch = TextureDrawScratch::default();
        let mut stroke_scratch = StrokeScratch::default();
        self.replay_with_workspaces(target, &mut texture_scratch, &mut stroke_scratch)
    }

    /// Replays commands while reusing caller-owned texture sampling storage.
    ///
    /// The workspace can be shared by successive replays targeting different
    /// framebuffers. This avoids repeatedly allocating the scanline sampling
    /// buffers used by identity-transform texture commands. Transformed texture
    /// commands continue to use the affine sampling path.
    pub fn replay_with_scratch(
        &self,
        target: &mut Framebuffer,
        scratch: &mut TextureDrawScratch,
    ) -> RenderStats {
        let mut stroke_scratch = StrokeScratch::default();
        self.replay_with_workspaces(target, scratch, &mut stroke_scratch)
    }

    /// Replays commands while reusing texture and vector-stroke workspaces.
    fn replay_with_workspaces(
        &self,
        target: &mut Framebuffer,
        scratch: &mut TextureDrawScratch,
        stroke_scratch: &mut StrokeScratch,
    ) -> RenderStats {
        let mut stats = RenderStats {
            commands_submitted: self.commands.len(),
            ..RenderStats::default()
        };

        let target_bounds = Rect::new(0, 0, target.width(), target.height());

        for command in &self.commands {
            // Commands retain the clip that was active when they were recorded.
            // Reject clips outside the destination before dispatching to paths,
            // strokes, text, gradients or texture samplers.
            if command
                .clip()
                .is_some_and(|clip| clip.intersection(target_bounds).is_none())
            {
                stats.commands_skipped += 1;
                continue;
            }

            let executed = match command {
                Command::Clear(color) => {
                    target.clear(*color);
                    true
                }
                Command::FillRects {
                    rectangles,
                    color,
                    clip,
                } => {
                    fill_rects_clipped(target, rectangles, *color, *clip);
                    !rectangles.is_empty()
                }
                Command::StrokeRect {
                    geometry,
                    color,
                    clip,
                } => stroke_prepared_path_clipped_with_scratch(
                    target,
                    geometry,
                    StrokeStyle::new(1.0),
                    *color,
                    *clip,
                    stroke_scratch,
                )
                .is_ok(),
                Command::Line {
                    start,
                    end,
                    color,
                    antialias,
                    clip,
                } => {
                    if *antialias {
                        draw_line_aa_clipped(target, *start, *end, *clip, *color)
                    } else if let Some((start, end)) = clip_line(*start, *end, *clip) {
                        draw_line(target, start, end, *color);
                        true
                    } else {
                        false
                    }
                }
                Command::FillPath {
                    geometry,
                    color,
                    fill_rule,
                    clip,
                } => {
                    let result = match fill_rule {
                        PathFillRule::EvenOdd => {
                            fill_flattened_path_even_odd_clipped(target, geometry, *color, *clip)
                        }
                        PathFillRule::NonZero => {
                            fill_flattened_path_non_zero_clipped(target, geometry, *color, *clip)
                        }
                        PathFillRule::EvenOddAntialiased => {
                            fill_flattened_path_even_odd_aa_clipped(target, geometry, *color, *clip)
                        }
                        PathFillRule::NonZeroAntialiased => {
                            fill_flattened_path_non_zero_aa_clipped(target, geometry, *color, *clip)
                        }
                    };
                    result.is_ok()
                }
                Command::StrokePath {
                    geometry,
                    style,
                    color,
                    antialias,
                    clip,
                } => {
                    let result = if *antialias {
                        stroke_prepared_path_aa_clipped_with_scratch(
                            target,
                            geometry,
                            *style,
                            *color,
                            *clip,
                            stroke_scratch,
                        )
                    } else {
                        stroke_prepared_path_clipped_with_scratch(
                            target,
                            geometry,
                            *style,
                            *color,
                            *clip,
                            stroke_scratch,
                        )
                    };
                    result.is_ok()
                }
                Command::DrawText {
                    font,
                    text,
                    baseline,
                    transform,
                    pixel_size,
                    color,
                    options,
                    clip,
                } => {
                    draw_text_box_transformed_clipped(
                        target,
                        &font.0,
                        text,
                        *baseline,
                        *pixel_size,
                        *color,
                        *clip,
                        *options,
                        *transform,
                    )
                    .line_count
                        > 0
                }
                Command::DrawShapedText {
                    font,
                    shaped,
                    baseline,
                    transform,
                    pixel_size,
                    color,
                    clip,
                } => {
                    draw_text_shaped_transformed_clipped(
                        target,
                        &font.0,
                        shaped,
                        *baseline,
                        *pixel_size,
                        *color,
                        *clip,
                        *transform,
                    )
                    .line_count
                        > 0
                }
                Command::DrawTexture {
                    texture,
                    destination,
                    transform,
                    filter,
                    clip,
                } => {
                    if *transform == Transform2D::IDENTITY {
                        let target_bounds = Rect::new(0, 0, target.width(), target.height());
                        let visible = destination
                            .intersection(*clip)
                            .and_then(|rect| rect.intersection(target_bounds))
                            .is_some_and(|rect| rect.width > 0 && rect.height > 0);
                        if visible {
                            draw_texture_clipped_with_scratch(
                                target,
                                texture,
                                *destination,
                                *filter,
                                *clip,
                                scratch,
                            );
                        }
                        visible
                    } else {
                        draw_texture_transformed_clipped(
                            target,
                            texture,
                            *destination,
                            *transform,
                            *filter,
                            *clip,
                        )
                    }
                }
                Command::DrawTextureRegion {
                    texture,
                    source,
                    destination,
                    filter,
                    clip,
                } => {
                    let visible = destination.intersection(*clip).is_some_and(|rect| {
                        rect.intersection(Rect::new(0, 0, target.width(), target.height()))
                            .is_some()
                    });
                    if visible {
                        draw_texture_region_clipped_with_scratch(
                            target,
                            texture,
                            *source,
                            *destination,
                            *filter,
                            *clip,
                            scratch,
                        );
                    }
                    visible
                }
                Command::DrawNineSliceTexture {
                    texture,
                    source,
                    destination,
                    margins,
                    filter,
                    clip,
                } => {
                    let visible = destination.width > 0
                        && destination.height > 0
                        && destination.intersection(*clip).is_some_and(|rect| {
                            rect.intersection(Rect::new(0, 0, target.width(), target.height()))
                                .is_some()
                        });
                    if visible {
                        draw_texture_nine_slice_clipped_with_scratch(
                            target,
                            texture,
                            *source,
                            *destination,
                            *margins,
                            *filter,
                            *clip,
                            scratch,
                        );
                    }
                    visible
                }
                Command::LinearGradient {
                    rect,
                    start,
                    end,
                    transform,
                    gradient,
                    clip,
                } => fill_transformed_rect_linear_gradient_clipped(
                    target, *rect, *transform, *start, *end, gradient, *clip,
                ),
                Command::RadialGradient {
                    rect,
                    center,
                    radius,
                    transform,
                    gradient,
                    clip,
                } => fill_transformed_rect_radial_gradient_clipped(
                    target, *rect, *transform, *center, *radius, gradient, *clip,
                ),
                Command::ConicGradient {
                    rect,
                    center,
                    start_angle,
                    transform,
                    gradient,
                    clip,
                } => fill_transformed_rect_conic_gradient_clipped(
                    target,
                    *rect,
                    *transform,
                    *center,
                    *start_angle,
                    gradient,
                    *clip,
                ),
            };
            if executed {
                stats.commands_executed += 1;
            } else {
                stats.commands_skipped += 1;
            }
        }
        stats
    }

    #[cfg(feature = "gpu-wgpu")]
    pub(crate) fn gpu_mixed_batches_into(
        &self,
        width: u32,
        height: u32,
        rectangles: &mut Vec<crate::gpu::GpuRectInstance>,
        triangles: &mut Vec<crate::gpu::GpuTriangle>,
        batches: &mut Vec<crate::gpu::GpuDisplayListBatch>,
        tessellation_scratch: &mut crate::gpu_tessellation::TessellationScratch,
        antialias_scratch: &mut GpuAntialiasScratch,
    ) -> Result<crate::gpu::GpuColor, crate::gpu::GpuRenderError> {
        rectangles.clear();
        triangles.clear();
        batches.clear();
        let target_bounds = Rect::new(0, 0, width, height);
        let mut clear_color = Color::TRANSPARENT;

        for command in &self.commands {
            let rectangle_start = rectangles.len();
            let triangle_start = triangles.len();
            match command {
                Command::Clear(color) => {
                    clear_color = *color;
                    rectangles.clear();
                    triangles.clear();
                    batches.clear();
                }
                Command::Line {
                    start,
                    end,
                    color,
                    antialias: false,
                    clip,
                } if start.x == end.x || start.y == end.y => {
                    let rect = if start.y == end.y {
                        if start.y < 0 || start.y as u32 >= height {
                            continue;
                        }
                        let left = start.x.min(end.x).max(0);
                        let right = start.x.max(end.x)
                            .min(width.saturating_sub(1).min(i32::MAX as u32) as i32);
                        if left > right {
                            continue;
                        }
                        Rect::new(
                            left as u32,
                            start.y as u32,
                            (i64::from(right) - i64::from(left) + 1) as u32,
                            1,
                        )
                    } else {
                        if start.x < 0 || start.x as u32 >= width {
                            continue;
                        }
                        let top = start.y.min(end.y).max(0);
                        let bottom = start.y.max(end.y)
                            .min(height.saturating_sub(1).min(i32::MAX as u32) as i32);
                        if top > bottom {
                            continue;
                        }
                        Rect::new(
                            start.x as u32,
                            top as u32,
                            1,
                            (i64::from(bottom) - i64::from(top) + 1) as u32,
                        )
                    };
                    if let Some(effective_clip) = clip.intersection(target_bounds) {
                        if let Some(clipped) = rect.intersection(effective_clip) {
                            rectangles.try_reserve(1).map_err(|_| {
                                crate::gpu::GpuRenderError::AllocationFailed {
                                    requested_bytes: rectangles.len().saturating_add(1)
                                        .saturating_mul(core::mem::size_of::<crate::gpu::GpuRectInstance>()),
                                }
                            })?;
                            rectangles.push(crate::gpu::GpuRectInstance::new(
                                crate::gpu::GpuRect::new(
                                    clipped.x as f32,
                                    clipped.y as f32,
                                    clipped.width as f32,
                                    clipped.height as f32,
                                ),
                                crate::gpu::GpuColor::from(*color),
                            ));
                        }
                    }
                }
                Command::Line { .. } => {
                    return Err(crate::gpu::GpuRenderError::UnsupportedDisplayListCommand);
                }
                Command::FillRects { rectangles: batch, color, clip } => {
                    let Some(effective_clip) = clip.intersection(target_bounds) else {
                        continue;
                    };
                    for rect in batch {
                        if let Some(clipped) = rect.intersection(effective_clip) {
                            rectangles.try_reserve(1).map_err(|_| {
                                crate::gpu::GpuRenderError::AllocationFailed {
                                    requested_bytes: rectangles.len().saturating_add(1)
                                        .saturating_mul(core::mem::size_of::<crate::gpu::GpuRectInstance>()),
                                }
                            })?;
                            rectangles.push(crate::gpu::GpuRectInstance::new(
                                crate::gpu::GpuRect::new(
                                    clipped.x as f32,
                                    clipped.y as f32,
                                    clipped.width as f32,
                                    clipped.height as f32,
                                ),
                                crate::gpu::GpuColor::from(*color),
                            ));
                        }
                    }
                }
                Command::FillPath { geometry, color, fill_rule, clip } => {
                    let Some(effective_clip) = clip.intersection(target_bounds) else {
                        continue;
                    };
                    if matches!(
                        fill_rule,
                        PathFillRule::EvenOddAntialiased | PathFillRule::NonZeroAntialiased
                    ) {
                        gpu_append_antialiased_path(
                            geometry,
                            *fill_rule,
                            effective_clip,
                            *color,
                            width,
                            height,
                            rectangles,
                            antialias_scratch,
                        )?;
                    } else if let Some(rect) = gpu_axis_aligned_quad(geometry) {
                        let left = rect.x.max(effective_clip.x as f32);
                        let top = rect.y.max(effective_clip.y as f32);
                        let right = (rect.x + rect.width)
                            .min(effective_clip.x.saturating_add(effective_clip.width) as f32);
                        let bottom = (rect.y + rect.height)
                            .min(effective_clip.y.saturating_add(effective_clip.height) as f32);
                        if right > left && bottom > top {
                            rectangles.try_reserve(1).map_err(|_| {
                                crate::gpu::GpuRenderError::AllocationFailed {
                                    requested_bytes: rectangles.len().saturating_add(1)
                                        .saturating_mul(core::mem::size_of::<crate::gpu::GpuRectInstance>()),
                                }
                            })?;
                            rectangles.push(crate::gpu::GpuRectInstance::new(
                                crate::gpu::GpuRect::new(left, top, right - left, bottom - top),
                                crate::gpu::GpuColor::from(*color),
                            ));
                        }
                    } else {
                        let rule = match fill_rule {
                            PathFillRule::EvenOdd => crate::gpu_tessellation::FillRule::EvenOdd,
                            PathFillRule::NonZero => crate::gpu_tessellation::FillRule::NonZero,
                            PathFillRule::EvenOddAntialiased | PathFillRule::NonZeroAntialiased => {
                                unreachable!()
                            }
                        };
                        let mesh = tessellation_scratch.tessellate(geometry, rule);
                        if effective_clip == target_bounds {
                            triangles.try_reserve(mesh.len()).map_err(|_| {
                                crate::gpu::GpuRenderError::AllocationFailed {
                                    requested_bytes: triangles.len().saturating_add(mesh.len())
                                        .saturating_mul(core::mem::size_of::<crate::gpu::GpuTriangle>()),
                                }
                            })?;
                            triangles.extend(mesh.iter().copied().map(|points| {
                                crate::gpu::GpuTriangle::new(points, crate::gpu::GpuColor::from(*color))
                            }));
                        } else {
                            gpu_append_clipped_mesh_triangles(
                                mesh,
                                effective_clip,
                                crate::gpu::GpuColor::from(*color),
                                triangles,
                            )?;
                        }
                    }
                }
                _ => return Err(crate::gpu::GpuRenderError::UnsupportedDisplayListCommand),
            }

            gpu_record_display_list_batch(
                batches,
                crate::gpu::GpuDisplayListBatch::Rectangles {
                    start: rectangle_start,
                    count: rectangles.len().saturating_sub(rectangle_start),
                },
            )?;
            gpu_record_display_list_batch(
                batches,
                crate::gpu::GpuDisplayListBatch::Triangles {
                    start: triangle_start,
                    count: triangles.len().saturating_sub(triangle_start),
                },
            )?;
        }

        Ok(crate::gpu::GpuColor::from(clear_color))
    }

    #[cfg(feature = "gpu-wgpu")]
    pub(crate) fn gpu_rect_instances_into(
        &self,
        width: u32,
        height: u32,
        rectangles: &mut Vec<crate::gpu::GpuRectInstance>,
        antialias_scratch: &mut GpuAntialiasScratch,
    ) -> Result<crate::gpu::GpuColor, crate::gpu::GpuRenderError> {
        rectangles.clear();
        let target_bounds = Rect::new(0, 0, width, height);
        let mut clear_color = Color::TRANSPARENT;
        antialias_scratch.coverage_rectangles.clear();
        antialias_scratch.active_runs.clear();
        antialias_scratch.next_runs.clear();

        for command in &self.commands {
            match command {
                Command::Clear(color) => {
                    // A clear discards every earlier drawing command.
                    clear_color = *color;
                    rectangles.clear();
                }
                Command::Line {
                    start,
                    end,
                    color,
                    antialias: false,
                    clip,
                } if start.x == end.x || start.y == end.y => {
                    let rect = if start.y == end.y {
                        if start.y < 0 || start.y as u32 >= height {
                            continue;
                        }
                        let left = start.x.min(end.x).max(0);
                        let right = start
                            .x
                            .max(end.x)
                            .min(width.saturating_sub(1).min(i32::MAX as u32) as i32);
                        if left > right {
                            continue;
                        }
                        Rect::new(
                            left as u32,
                            start.y as u32,
                            (i64::from(right) - i64::from(left) + 1) as u32,
                            1,
                        )
                    } else {
                        if start.x < 0 || start.x as u32 >= width {
                            continue;
                        }
                        let top = start.y.min(end.y).max(0);
                        let bottom = start
                            .y
                            .max(end.y)
                            .min(height.saturating_sub(1).min(i32::MAX as u32) as i32);
                        if top > bottom {
                            continue;
                        }
                        Rect::new(
                            start.x as u32,
                            top as u32,
                            1,
                            (i64::from(bottom) - i64::from(top) + 1) as u32,
                        )
                    };
                    let Some(effective_clip) = clip.intersection(target_bounds) else {
                        continue;
                    };
                    if let Some(clipped) = rect.intersection(effective_clip) {
                        rectangles.try_reserve(1).map_err(|_| {
                            crate::gpu::GpuRenderError::AllocationFailed {
                                requested_bytes: rectangles.len().saturating_add(1).saturating_mul(
                                    core::mem::size_of::<crate::gpu::GpuRectInstance>(),
                                ),
                            }
                        })?;
                        rectangles.push(crate::gpu::GpuRectInstance::new(
                            crate::gpu::GpuRect::new(
                                clipped.x as f32,
                                clipped.y as f32,
                                clipped.width as f32,
                                clipped.height as f32,
                            ),
                            crate::gpu::GpuColor::from(*color),
                        ));
                    }
                }
                Command::Line { .. } => {
                    return Err(crate::gpu::GpuRenderError::UnsupportedDisplayListCommand);
                }
                Command::FillPath {
                    geometry,
                    color,
                    fill_rule,
                    clip,
                } => {
                    let Some(effective_clip) = clip.intersection(target_bounds) else {
                        continue;
                    };
                    if matches!(
                        fill_rule,
                        PathFillRule::EvenOddAntialiased | PathFillRule::NonZeroAntialiased
                    ) {
                        gpu_append_antialiased_path(
                            geometry,
                            *fill_rule,
                            effective_clip,
                            *color,
                            width,
                            height,
                            rectangles,
                            antialias_scratch,
                        )?;
                    } else if let Some(rect) = gpu_axis_aligned_quad(geometry) {
                        let left = rect.x.max(effective_clip.x as f32);
                        let top = rect.y.max(effective_clip.y as f32);
                        let right = (rect.x + rect.width)
                            .min(effective_clip.x.saturating_add(effective_clip.width) as f32);
                        let bottom = (rect.y + rect.height)
                            .min(effective_clip.y.saturating_add(effective_clip.height) as f32);
                        if right > left && bottom > top {
                            rectangles.try_reserve(1).map_err(|_| {
                                crate::gpu::GpuRenderError::AllocationFailed {
                                    requested_bytes: rectangles
                                        .len()
                                        .saturating_add(1)
                                        .saturating_mul(core::mem::size_of::<
                                            crate::gpu::GpuRectInstance,
                                        >(
                                        )),
                                }
                            })?;
                            rectangles.push(crate::gpu::GpuRectInstance::new(
                                crate::gpu::GpuRect::new(left, top, right - left, bottom - top),
                                crate::gpu::GpuColor::from(*color),
                            ));
                        }
                    } else {
                        gpu_append_path_scanlines(
                            geometry,
                            *fill_rule,
                            effective_clip,
                            *color,
                            rectangles,
                            antialias_scratch,
                        )?;
                    }
                }
                Command::FillRects {
                    rectangles: batch,
                    color,
                    clip,
                } => {
                    let Some(effective_clip) = clip.intersection(target_bounds) else {
                        continue;
                    };
                    for rect in batch {
                        let Some(clipped) = rect.intersection(effective_clip) else {
                            continue;
                        };
                        rectangles.try_reserve(1).map_err(|_| {
                            crate::gpu::GpuRenderError::AllocationFailed {
                                requested_bytes: rectangles.len().saturating_add(1).saturating_mul(
                                    core::mem::size_of::<crate::gpu::GpuRectInstance>(),
                                ),
                            }
                        })?;
                        rectangles.push(crate::gpu::GpuRectInstance::new(
                            crate::gpu::GpuRect::new(
                                clipped.x as f32,
                                clipped.y as f32,
                                clipped.width as f32,
                                clipped.height as f32,
                            ),
                            crate::gpu::GpuColor::from(*color),
                        ));
                    }
                }
                _ => return Err(crate::gpu::GpuRenderError::UnsupportedDisplayListCommand),
            }
        }

        Ok(crate::gpu::GpuColor::from(clear_color))
    }

    #[cfg(all(feature = "gpu-wgpu", test))]
    pub(crate) fn gpu_rect_instances(
        &self,
        width: u32,
        height: u32,
    ) -> Result<(crate::gpu::GpuColor, Vec<crate::gpu::GpuRectInstance>), crate::gpu::GpuRenderError> {
        let mut rectangles = Vec::new();
        let mut scratch = GpuAntialiasScratch::default();
        let clear = self.gpu_rect_instances_into(width, height, &mut rectangles, &mut scratch)?;
        Ok((clear, rectangles))
    }

    #[cfg(feature = "gpu-wgpu")]
    pub(crate) fn gpu_triangles(
        &self,
        width: u32,
        height: u32,
    ) -> Result<(crate::gpu::GpuColor, Vec<crate::gpu::GpuTriangle>), crate::gpu::GpuRenderError> {
        let mut triangles = Vec::new();
        let clear_color = self.gpu_triangles_into(width, height, &mut triangles)?;
        Ok((clear_color, triangles))
    }

    #[cfg(feature = "gpu-wgpu")]
    pub(crate) fn gpu_triangles_into(
        &self,
        width: u32,
        height: u32,
        triangles: &mut Vec<crate::gpu::GpuTriangle>,
    ) -> Result<crate::gpu::GpuColor, crate::gpu::GpuRenderError> {
        let mut tessellation_scratch = crate::gpu_tessellation::TessellationScratch::default();
        let mut antialias_scratch = GpuAntialiasScratch::default();
        self.gpu_triangles_into_with_scratch(
            width,
            height,
            triangles,
            &mut tessellation_scratch,
            &mut antialias_scratch,
        )
    }

    #[cfg(feature = "gpu-wgpu")]
    pub(crate) fn gpu_triangles_into_with_scratch(
        &self,
        width: u32,
        height: u32,
        triangles: &mut Vec<crate::gpu::GpuTriangle>,
        tessellation_scratch: &mut crate::gpu_tessellation::TessellationScratch,
        antialias_scratch: &mut GpuAntialiasScratch,
    ) -> Result<crate::gpu::GpuColor, crate::gpu::GpuRenderError>
    {
        let target_bounds = Rect::new(0, 0, width, height);
        let mut clear_color = Color::TRANSPARENT;
        triangles.clear();

        for command in &self.commands {
            match command {
                Command::Clear(color) => {
                    clear_color = *color;
                    triangles.clear();
                }
                Command::Line {
                    start,
                    end,
                    color,
                    antialias: false,
                    clip,
                } if start.x == end.x || start.y == end.y => {
                    let rect = if start.y == end.y {
                        if start.y < 0 || start.y as u32 >= height {
                            continue;
                        }
                        let left = start.x.min(end.x).max(0);
                        let right = start
                            .x
                            .max(end.x)
                            .min(width.saturating_sub(1).min(i32::MAX as u32) as i32);
                        if left > right {
                            continue;
                        }
                        Rect::new(
                            left as u32,
                            start.y as u32,
                            (i64::from(right) - i64::from(left) + 1) as u32,
                            1,
                        )
                    } else {
                        if start.x < 0 || start.x as u32 >= width {
                            continue;
                        }
                        let top = start.y.min(end.y).max(0);
                        let bottom = start
                            .y
                            .max(end.y)
                            .min(height.saturating_sub(1).min(i32::MAX as u32) as i32);
                        if top > bottom {
                            continue;
                        }
                        Rect::new(
                            start.x as u32,
                            top as u32,
                            1,
                            (i64::from(bottom) - i64::from(top) + 1) as u32,
                        )
                    };
                    let Some(effective_clip) = clip.intersection(target_bounds) else {
                        continue;
                    };
                    if let Some(clipped) = rect.intersection(effective_clip) {
                        gpu_append_rect_triangles(
                            crate::gpu::GpuRect::new(
                                clipped.x as f32,
                                clipped.y as f32,
                                clipped.width as f32,
                                clipped.height as f32,
                            ),
                            crate::gpu::GpuColor::from(*color),
                            triangles,
                        )?;
                    }
                }
                Command::Line { .. } => {
                    return Err(crate::gpu::GpuRenderError::UnsupportedDisplayListCommand);
                }
                Command::FillPath {
                    geometry,
                    color,
                    fill_rule,
                    clip,
                } => {
                    let Some(effective_clip) = clip.intersection(target_bounds) else {
                        continue;
                    };
                    let gpu_color = crate::gpu::GpuColor::from(*color);
                    if matches!(
                        fill_rule,
                        PathFillRule::EvenOddAntialiased | PathFillRule::NonZeroAntialiased
                    ) {
                        let mut coverage =
                            core::mem::take(&mut antialias_scratch.coverage_rectangles);
                        coverage.clear();
                        let result = (|| {
                            gpu_append_antialiased_path(
                                geometry,
                                *fill_rule,
                                effective_clip,
                                *color,
                                width,
                                height,
                                &mut coverage,
                                antialias_scratch,
                            )?;
                            for rectangle in &coverage {
                                gpu_append_rect_triangles(
                                    rectangle.rect,
                                    rectangle.color,
                                    triangles,
                                )?;
                            }
                            Ok(())
                        })();
                        antialias_scratch.coverage_rectangles = coverage;
                        result?;
                    } else if let Some(rect) = gpu_axis_aligned_quad(geometry) {
                        let left = rect.x.max(effective_clip.x as f32);
                        let top = rect.y.max(effective_clip.y as f32);
                        let right = (rect.x + rect.width)
                            .min(effective_clip.x.saturating_add(effective_clip.width) as f32);
                        let bottom = (rect.y + rect.height)
                            .min(effective_clip.y.saturating_add(effective_clip.height) as f32);
                        if right > left && bottom > top {
                            gpu_append_rect_triangles(
                                crate::gpu::GpuRect::new(left, top, right - left, bottom - top),
                                gpu_color,
                                triangles,
                            )?;
                        }
                    } else {
                        let rule = match fill_rule {
                            PathFillRule::EvenOdd => crate::gpu_tessellation::FillRule::EvenOdd,
                            PathFillRule::NonZero => crate::gpu_tessellation::FillRule::NonZero,
                            PathFillRule::EvenOddAntialiased | PathFillRule::NonZeroAntialiased => {
                                unreachable!()
                            }
                        };
                        let mesh = tessellation_scratch.tessellate(geometry, rule);
                        if effective_clip == target_bounds {
                            triangles.try_reserve(mesh.len()).map_err(|_| {
                                crate::gpu::GpuRenderError::AllocationFailed {
                                    requested_bytes: triangles
                                        .len()
                                        .saturating_add(mesh.len())
                                        .saturating_mul(core::mem::size_of::<crate::gpu::GpuTriangle>()),
                                }
                            })?;
                            triangles.extend(
                                mesh.iter()
                                    .copied()
                                    .map(|points| crate::gpu::GpuTriangle::new(points, gpu_color)),
                            );
                        } else {
                            gpu_append_clipped_mesh_triangles(
                                mesh,
                                effective_clip,
                                gpu_color,
                                triangles,
                            )?;
                        }
                    }
                }
                Command::FillRects {
                    rectangles: batch,
                    color,
                    clip,
                } => {
                    let Some(effective_clip) = clip.intersection(target_bounds) else {
                        continue;
                    };
                    let gpu_color = crate::gpu::GpuColor::from(*color);
                    for rect in batch {
                        if let Some(clipped) = rect.intersection(effective_clip) {
                            gpu_append_rect_triangles(
                                crate::gpu::GpuRect::new(
                                    clipped.x as f32,
                                    clipped.y as f32,
                                    clipped.width as f32,
                                    clipped.height as f32,
                                ),
                                gpu_color,
                                triangles,
                            )?;
                        }
                    }
                }
                _ => return Err(crate::gpu::GpuRenderError::UnsupportedDisplayListCommand),
            }
        }

        Ok(crate::gpu::GpuColor::from(clear_color))
    }

    fn active_clip(&self) -> Option<Rect> {
        match self.clips.last().copied() {
            Some(clip) if clip.width == 0 || clip.height == 0 => None,
            Some(clip) => Some(clip),
            None => Some(Rect::new(0, 0, u32::MAX, u32::MAX)),
        }
    }
}

#[cfg(feature = "gpu-wgpu")]
fn gpu_record_display_list_batch(
    batches: &mut Vec<crate::gpu::GpuDisplayListBatch>,
    batch: crate::gpu::GpuDisplayListBatch,
) -> Result<(), crate::gpu::GpuRenderError> {
    match batch {
        crate::gpu::GpuDisplayListBatch::Rectangles { count: 0, .. }
        | crate::gpu::GpuDisplayListBatch::Triangles { count: 0, .. } => return Ok(()),
        _ => {}
    }
    if let Some(previous) = batches.last_mut() {
        match (previous, batch) {
            (
                crate::gpu::GpuDisplayListBatch::Rectangles { start, count },
                crate::gpu::GpuDisplayListBatch::Rectangles { start: next_start, count: next_count },
            ) if start.saturating_add(*count) == next_start => {
                *count = count.checked_add(next_count).ok_or(
                    crate::gpu::GpuRenderError::AllocationFailed { requested_bytes: usize::MAX },
                )?;
                return Ok(());
            }
            (
                crate::gpu::GpuDisplayListBatch::Triangles { start, count },
                crate::gpu::GpuDisplayListBatch::Triangles { start: next_start, count: next_count },
            ) if start.saturating_add(*count) == next_start => {
                *count = count.checked_add(next_count).ok_or(
                    crate::gpu::GpuRenderError::AllocationFailed { requested_bytes: usize::MAX },
                )?;
                return Ok(());
            }
            _ => {}
        }
    }
    batches.try_reserve(1).map_err(|_| {
        crate::gpu::GpuRenderError::AllocationFailed {
            requested_bytes: batches.len().saturating_add(1)
                .saturating_mul(core::mem::size_of::<crate::gpu::GpuDisplayListBatch>()),
        }
    })?;
    batches.push(batch);
    Ok(())
}

#[cfg(feature = "gpu-wgpu")]
fn gpu_append_clipped_mesh_triangles(
    mesh: &[[crate::Vector; 3]],
    clip: Rect,
    color: crate::gpu::GpuColor,
    output: &mut Vec<crate::gpu::GpuTriangle>,
) -> Result<(), crate::gpu::GpuRenderError> {
    let left = clip.x as f32;
    let top = clip.y as f32;
    let right = clip.x.saturating_add(clip.width) as f32;
    let bottom = clip.y.saturating_add(clip.height) as f32;
    // A triangle clipped against a rectangle has at most seven vertices.
    // Fixed-size scratch keeps this hot path allocation-free per triangle.
    for triangle in mesh {
        let mut polygon = [crate::Vector::new(0.0, 0.0); 8];
        let mut polygon_len = 3;
        polygon[..3].copy_from_slice(triangle);

        for boundary in 0..4 {
            if polygon_len == 0 {
                break;
            }
            let mut next = [crate::Vector::new(0.0, 0.0); 8];
            let mut next_len = 0;
            let inside = |point: crate::Vector| match boundary {
                0 => point.x >= left,
                1 => point.x <= right,
                2 => point.y >= top,
                _ => point.y <= bottom,
            };
            let intersect = |start: crate::Vector, end: crate::Vector| {
                if boundary < 2 {
                    let x = if boundary == 0 { left } else { right };
                    let delta = end.x - start.x;
                    let t = if delta == 0.0 {
                        0.0
                    } else {
                        (x - start.x) / delta
                    };
                    crate::Vector::new(x, start.y + (end.y - start.y) * t)
                } else {
                    let y = if boundary == 2 { top } else { bottom };
                    let delta = end.y - start.y;
                    let t = if delta == 0.0 {
                        0.0
                    } else {
                        (y - start.y) / delta
                    };
                    crate::Vector::new(start.x + (end.x - start.x) * t, y)
                }
            };

            let mut previous = polygon[polygon_len - 1];
            let mut previous_inside = inside(previous);
            for current in polygon[..polygon_len].iter().copied() {
                let current_inside = inside(current);
                if current_inside != previous_inside && next_len < next.len() {
                    next[next_len] = intersect(previous, current);
                    next_len += 1;
                }
                if current_inside && next_len < next.len() {
                    next[next_len] = current;
                    next_len += 1;
                }
                previous = current;
                previous_inside = current_inside;
            }
            polygon = next;
            polygon_len = next_len;
        }

        if polygon_len >= 3 {
            output.try_reserve(polygon_len - 2).map_err(|_| {
                crate::gpu::GpuRenderError::AllocationFailed {
                    requested_bytes: output
                        .len()
                        .saturating_add(polygon_len - 2)
                        .saturating_mul(core::mem::size_of::<crate::gpu::GpuTriangle>()),
                }
            })?;
            let first = polygon[0];
            for index in 1..(polygon_len - 1) {
                let points = [first, polygon[index], polygon[index + 1]];
                if points
                    .iter()
                    .all(|point| point.x.is_finite() && point.y.is_finite())
                {
                    output.push(crate::gpu::GpuTriangle::new(points, color));
                }
            }
        }
    }
    Ok(())
}

#[cfg(feature = "gpu-wgpu")]
fn gpu_append_rect_triangles(
    rect: crate::gpu::GpuRect,
    color: crate::gpu::GpuColor,
    output: &mut Vec<crate::gpu::GpuTriangle>,
) -> Result<(), crate::gpu::GpuRenderError> {
    let left = rect.x;
    let top = rect.y;
    let right = rect.x + rect.width;
    let bottom = rect.y + rect.height;
    let top_left = crate::Vector::new(left, top);
    let top_right = crate::Vector::new(right, top);
    let bottom_right = crate::Vector::new(right, bottom);
    let bottom_left = crate::Vector::new(left, bottom);

    output
        .try_reserve(2)
        .map_err(|_| crate::gpu::GpuRenderError::AllocationFailed {
            requested_bytes: output
                .len()
                .saturating_add(2)
                .saturating_mul(core::mem::size_of::<crate::gpu::GpuTriangle>()),
        })?;
    output.push(crate::gpu::GpuTriangle::new(
        [top_left, top_right, bottom_right],
        color,
    ));
    output.push(crate::gpu::GpuTriangle::new(
        [top_left, bottom_right, bottom_left],
        color,
    ));
    Ok(())
}

/// Converts a flattened vector fill into pixel-row spans for the initial GPU
/// path backend. Curves are already flattened by DisplayList recording; this
/// scan conversion handles concavity, multiple contours, and both fill rules.
#[cfg(feature = "gpu-wgpu")]
fn gpu_append_path_scanlines(
    geometry: &FlattenedPath,
    fill_rule: PathFillRule,
    clip: Rect,
    color: Color,
    output: &mut Vec<crate::gpu::GpuRectInstance>,
    scratch: &mut GpuAntialiasScratch,
) -> Result<(), crate::gpu::GpuRenderError> {
    let edge_capacity = geometry
        .subpaths
        .iter()
        .filter(|subpath| subpath.closed && subpath.points.len() >= 3)
        .try_fold(0_usize, |total, subpath| {
            total.checked_add(subpath.points.len())
        })
        .ok_or(crate::gpu::GpuRenderError::AllocationFailed {
            requested_bytes: usize::MAX,
        })?;
    let edges = &mut scratch.scanline_edges;
    edges.clear();
    edges.try_reserve_exact(edge_capacity).map_err(|_| {
        crate::gpu::GpuRenderError::AllocationFailed {
            requested_bytes: edge_capacity.saturating_mul(core::mem::size_of::<(
                f64,
                f64,
                f64,
                f64,
                i32,
            )>()),
        }
    })?;

    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for subpath in geometry
        .subpaths
        .iter()
        .filter(|subpath| subpath.closed && subpath.points.len() >= 3)
    {
        for index in 0..subpath.points.len() {
            let a = subpath.points[index];
            let b = subpath.points[(index + 1) % subpath.points.len()];
            if !a.x.is_finite() || !a.y.is_finite() || !b.x.is_finite() || !b.y.is_finite() {
                return Err(crate::gpu::GpuRenderError::UnsupportedDisplayListCommand);
            }
            min_y = min_y.min(a.y).min(b.y);
            max_y = max_y.max(a.y).max(b.y);
            if a.y == b.y {
                continue;
            }
            let (lower, upper) = if a.y < b.y { (a, b) } else { (b, a) };
            let slope = (f64::from(upper.x) - f64::from(lower.x))
                / (f64::from(upper.y) - f64::from(lower.y));
            edges.push((
                f64::from(lower.y),
                f64::from(upper.y),
                f64::from(lower.x),
                slope,
                if a.y < b.y { 1 } else { -1 },
            ));
        }
    }
    if edges.is_empty() {
        return Ok(());
    }

    let clip_bottom = clip.y.saturating_add(clip.height);
    let clip_right = clip.x.saturating_add(clip.width);
    let first_y = (min_y.floor().max(clip.y as f32).min(clip_bottom as f32)) as u32;
    let last_y = (max_y.ceil().max(clip.y as f32).min(clip_bottom as f32)) as u32;
    let intersections = &mut scratch.scanline_intersections;
    intersections.clear();
    intersections.try_reserve_exact(edges.len()).map_err(|_| {
        crate::gpu::GpuRenderError::AllocationFailed {
            requested_bytes: edges
                .len()
                .saturating_mul(core::mem::size_of::<(f64, i32)>()),
        }
    })?;
    let gpu_color = crate::gpu::GpuColor::from(color);
    let spans = &mut scratch.scanline_spans;
    spans.clear();
    spans.try_reserve_exact(edges.len() / 2 + 1).map_err(|_| {
        crate::gpu::GpuRenderError::AllocationFailed {
            requested_bytes: edges
                .len()
                .saturating_mul(core::mem::size_of::<(f64, f64)>()),
        }
    })?;

    // Merge identical spans on adjacent rows so large path interiors become
    // taller GPU instances instead of one rectangle per scanline.
    type ActiveSpan = (u32, u32, usize);
    let active_spans = &mut scratch.active_spans;
    let next_spans = &mut scratch.next_spans;
    active_spans.clear();
    next_spans.clear();

    for y in first_y..last_y {
        let sample_y = f64::from(y) + 0.5;
        intersections.clear();
        spans.clear();
        for &(edge_min_y, edge_max_y, min_x, slope, winding) in edges.iter() {
            if edge_min_y <= sample_y && sample_y < edge_max_y {
                intersections.push((min_x + (sample_y - edge_min_y) * slope, winding));
            }
        }
        intersections.sort_unstable_by(|left, right| left.0.total_cmp(&right.0));

        match fill_rule {
            PathFillRule::EvenOdd => {
                for pair in intersections.chunks_exact(2) {
                    spans.push((pair[0].0, pair[1].0));
                }
            }
            PathFillRule::NonZero => {
                let mut winding = 0_i32;
                let mut span_start = None;
                let mut index = 0;
                while index < intersections.len() {
                    let x = intersections[index].0;
                    let previous = winding;
                    while index < intersections.len() && intersections[index].0 == x {
                        winding += intersections[index].1;
                        index += 1;
                    }
                    if previous == 0 && winding != 0 {
                        span_start = Some(x);
                    } else if previous != 0 && winding == 0 {
                        if let Some(start) = span_start.take() {
                            spans.push((start, x));
                        }
                    }
                }
            }
            PathFillRule::EvenOddAntialiased | PathFillRule::NonZeroAntialiased => {
                return Err(crate::gpu::GpuRenderError::UnsupportedDisplayListCommand);
            }
        }

        next_spans.clear();
        let mut active_index = 0_usize;
        for &(span_left, span_right) in spans.iter() {
            let left = ((span_left - 0.5).ceil().max(f64::from(clip.x))) as u32;
            let right = ((span_right - 0.5).ceil().max(f64::from(clip.x))) as u32;
            let left = left.min(clip_right);
            let right = right.min(clip_right);
            if left >= right {
                continue;
            }

            while active_index < active_spans.len() && active_spans[active_index].0 < left {
                active_index += 1;
            }
            let matching_output = active_spans.get(active_index).and_then(
                |(active_left, active_right, output_index)| {
                    (*active_left == left && *active_right == right).then_some(*output_index)
                },
            );
            if let Some(output_index) = matching_output {
                output[output_index].rect.height += 1.0;
                next_spans.try_reserve(1).map_err(|_| {
                    crate::gpu::GpuRenderError::AllocationFailed {
                        requested_bytes: next_spans
                            .len()
                            .saturating_add(1)
                            .saturating_mul(core::mem::size_of::<ActiveSpan>()),
                    }
                })?;
                next_spans.push((left, right, output_index));
            } else {
                output.try_reserve(1).map_err(|_| {
                    crate::gpu::GpuRenderError::AllocationFailed {
                        requested_bytes: output
                            .len()
                            .saturating_add(1)
                            .saturating_mul(core::mem::size_of::<crate::gpu::GpuRectInstance>()),
                    }
                })?;
                let output_index = output.len();
                output.push(crate::gpu::GpuRectInstance::new(
                    crate::gpu::GpuRect::new(left as f32, y as f32, (right - left) as f32, 1.0),
                    gpu_color,
                ));
                next_spans.try_reserve(1).map_err(|_| {
                    crate::gpu::GpuRenderError::AllocationFailed {
                        requested_bytes: next_spans
                            .len()
                            .saturating_add(1)
                            .saturating_mul(core::mem::size_of::<ActiveSpan>()),
                    }
                })?;
                next_spans.push((left, right, output_index));
            }
        }
        core::mem::swap(active_spans, next_spans);
    }
    Ok(())
}

fn gpu_axis_aligned_quad(geometry: &FlattenedPath) -> Option<crate::gpu::GpuRect> {
    if geometry.subpaths.len() != 1 {
        return None;
    }
    let subpath = &geometry.subpaths[0];
    if !subpath.closed || subpath.points.len() != 4 {
        return None;
    }

    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for point in &subpath.points {
        if !point.x.is_finite() || !point.y.is_finite() {
            return None;
        }
        min_x = min_x.min(point.x);
        min_y = min_y.min(point.y);
        max_x = max_x.max(point.x);
        max_y = max_y.max(point.y);
    }
    if max_x <= min_x || max_y <= min_y {
        return None;
    }

    let mut corners = [false; 4];
    let mut order = [0_usize; 4];
    for (index, point) in subpath.points.iter().enumerate() {
        let corner = if point.x == min_x && point.y == min_y {
            0
        } else if point.x == max_x && point.y == min_y {
            1
        } else if point.x == min_x && point.y == max_y {
            2
        } else if point.x == max_x && point.y == max_y {
            3
        } else {
            return None;
        };
        if corners[corner] {
            return None;
        }
        corners[corner] = true;
        order[index] = corner;
    }
    if !corners.into_iter().all(|present| present)
        || (0..4).any(|index| (order[index] ^ order[(index + 1) % 4]) == 3)
    {
        return None;
    }

    Some(crate::gpu::GpuRect::new(
        min_x,
        min_y,
        max_x - min_x,
        max_y - min_y,
    ))
}

fn triangle_path(a: Point, b: Point, c: Point) -> Path {
    let mut path = Path::new();
    path.move_to(crate::Vector::new(a.x as f32, a.y as f32))
        .line_to(crate::Vector::new(b.x as f32, b.y as f32))
        .line_to(crate::Vector::new(c.x as f32, c.y as f32))
        .close();
    path
}

fn rectangle_path(rect: Rect) -> Path {
    let left = rect.x as f32;
    let top = rect.y as f32;
    let right = rect.x.saturating_add(rect.width) as f32;
    let bottom = rect.y.saturating_add(rect.height) as f32;
    let mut path = Path::new();
    path.move_to(crate::Vector::new(left, top))
        .line_to(crate::Vector::new(right, top))
        .line_to(crate::Vector::new(right, bottom))
        .line_to(crate::Vector::new(left, bottom))
        .close();
    path
}

fn stroke_rectangle_path(rect: Rect) -> Path {
    let left = rect.x as f32 + 0.5;
    let top = rect.y as f32 + 0.5;
    let right = rect.x.saturating_add(rect.width) as f32 - 0.5;
    let bottom = rect.y.saturating_add(rect.height) as f32 - 0.5;
    let mut path = Path::new();
    path.move_to(crate::Vector::new(left, top))
        .line_to(crate::Vector::new(right, top))
        .line_to(crate::Vector::new(right, bottom))
        .line_to(crate::Vector::new(left, bottom))
        .close();
    path
}

fn clip_line(start: Point, end: Point, clip: Rect) -> Option<(Point, Point)> {
    if clip.width == 0 || clip.height == 0 {
        return None;
    }
    let left = f64::from(clip.x);
    let top = f64::from(clip.y);
    let right = (u64::from(clip.x) + u64::from(clip.width) - 1) as f64;
    let bottom = (u64::from(clip.y) + u64::from(clip.height) - 1) as f64;
    let (x0, y0) = (f64::from(start.x), f64::from(start.y));
    let (dx, dy) = (f64::from(end.x) - x0, f64::from(end.y) - y0);
    let p = [-dx, dx, -dy, dy];
    let q = [x0 - left, right - x0, y0 - top, bottom - y0];
    let (mut enter, mut leave) = (0.0_f64, 1.0_f64);

    for index in 0..4 {
        if p[index] == 0.0 {
            if q[index] < 0.0 {
                return None;
            }
            continue;
        }
        let ratio = q[index] / p[index];
        if p[index] < 0.0 {
            enter = enter.max(ratio);
        } else {
            leave = leave.min(ratio);
        }
        if enter > leave {
            return None;
        }
    }

    let point = |amount: f64| {
        Point::new(
            (x0 + amount * dx).round().clamp(left, right) as i32,
            (y0 + amount * dy).round().clamp(top, bottom) as i32,
        )
    };
    Some((point(enter), point(leave)))
}

const CURVE_KAPPA: f32 = 0.552_284_8;

fn ellipse_path(center: Point, radius_x: u32, radius_y: u32) -> Path {
    let cx = center.x as f32;
    let cy = center.y as f32;
    let rx = radius_x as f32;
    let ry = radius_y as f32;
    let kx = rx * CURVE_KAPPA;
    let ky = ry * CURVE_KAPPA;
    let mut path = Path::new();
    path.move_to(crate::Vector::new(cx + rx, cy))
        .cubic_to(
            crate::Vector::new(cx + rx, cy + ky),
            crate::Vector::new(cx + kx, cy + ry),
            crate::Vector::new(cx, cy + ry),
        )
        .cubic_to(
            crate::Vector::new(cx - kx, cy + ry),
            crate::Vector::new(cx - rx, cy + ky),
            crate::Vector::new(cx - rx, cy),
        )
        .cubic_to(
            crate::Vector::new(cx - rx, cy - ky),
            crate::Vector::new(cx - kx, cy - ry),
            crate::Vector::new(cx, cy - ry),
        )
        .cubic_to(
            crate::Vector::new(cx + kx, cy - ry),
            crate::Vector::new(cx + rx, cy - ky),
            crate::Vector::new(cx + rx, cy),
        )
        .close();
    path
}

fn rounded_rect_path(rect: Rect, radius: u32) -> Path {
    let left = rect.x as f32;
    let top = rect.y as f32;
    let right = (u64::from(rect.x) + u64::from(rect.width)) as f32;
    let bottom = (u64::from(rect.y) + u64::from(rect.height)) as f32;
    let radius = radius.min(rect.width.min(rect.height) / 2) as f32;
    let k = radius * CURVE_KAPPA;
    let mut path = Path::new();
    path.move_to(crate::Vector::new(left + radius, top))
        .line_to(crate::Vector::new(right - radius, top))
        .cubic_to(
            crate::Vector::new(right - radius + k, top),
            crate::Vector::new(right, top + radius - k),
            crate::Vector::new(right, top + radius),
        )
        .line_to(crate::Vector::new(right, bottom - radius))
        .cubic_to(
            crate::Vector::new(right, bottom - radius + k),
            crate::Vector::new(right - radius + k, bottom),
            crate::Vector::new(right - radius, bottom),
        )
        .line_to(crate::Vector::new(left + radius, bottom))
        .cubic_to(
            crate::Vector::new(left + radius - k, bottom),
            crate::Vector::new(left, bottom - radius + k),
            crate::Vector::new(left, bottom - radius),
        )
        .line_to(crate::Vector::new(left, top + radius))
        .cubic_to(
            crate::Vector::new(left, top + radius - k),
            crate::Vector::new(left + radius - k, top),
            crate::Vector::new(left + radius, top),
        )
        .close();
    path
}

#[cfg(feature = "gpu-wgpu")]
#[derive(Default)]
pub(crate) struct GpuAntialiasScratch {
    coverage: Option<Framebuffer>,
    transformed_geometry: FlattenedPath,
    active_runs: Vec<(usize, usize, u8, usize)>,
    next_runs: Vec<(usize, usize, u8, usize)>,
    scanline_edges: Vec<(f64, f64, f64, f64, i32)>,
    scanline_intersections: Vec<(f64, i32)>,
    scanline_spans: Vec<(f64, f64)>,
    active_spans: Vec<(u32, u32, usize)>,
    next_spans: Vec<(u32, u32, usize)>,
    coverage_rectangles: Vec<crate::gpu::GpuRectInstance>,
}

#[cfg(feature = "gpu-wgpu")]
fn gpu_append_antialiased_path(
    geometry: &FlattenedPath,
    fill_rule: PathFillRule,
    clip: Rect,
    color: Color,
    width: u32,
    height: u32,
    output: &mut Vec<crate::gpu::GpuRectInstance>,
    scratch: &mut GpuAntialiasScratch,
) -> Result<(), crate::gpu::GpuRenderError> {
    if width == 0 || height == 0 || clip.width == 0 || clip.height == 0 || color.a == 0 {
        return Ok(());
    }

    // Restrict the temporary CPU coverage surface to the path's clipped bounds.
    // Small paths should not require a target-sized allocation.
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut has_closed_contour = false;
    for subpath in geometry
        .subpaths
        .iter()
        .filter(|subpath| subpath.closed && subpath.points.len() >= 3)
    {
        has_closed_contour = true;
        for point in &subpath.points {
            if !point.x.is_finite() || !point.y.is_finite() {
                return Err(crate::gpu::GpuRenderError::UnsupportedDisplayListCommand);
            }
            min_x = min_x.min(point.x);
            min_y = min_y.min(point.y);
            max_x = max_x.max(point.x);
            max_y = max_y.max(point.y);
        }
    }
    if !has_closed_contour {
        return Ok(());
    }

    let clip_right = clip.x.saturating_add(clip.width);
    let clip_bottom = clip.y.saturating_add(clip.height);
    let left = min_x.floor().max(clip.x as f32).min(clip_right as f32) as u32;
    let top = min_y.floor().max(clip.y as f32).min(clip_bottom as f32) as u32;
    let right = max_x.ceil().max(clip.x as f32).min(clip_right as f32) as u32;
    let bottom = max_y.ceil().max(clip.y as f32).min(clip_bottom as f32) as u32;
    if left >= right || top >= bottom {
        return Ok(());
    }

    geometry
        .try_transformed_into(
            Transform2D::translation(-(left as f32), -(top as f32)),
            &mut scratch.transformed_geometry,
        )
        .map_err(|_| crate::gpu::GpuRenderError::UnsupportedDisplayListCommand)?;
    let local_geometry = &scratch.transformed_geometry;
    let local_clip = Rect::new(0, 0, right - left, bottom - top);
    let requested_bytes = (local_clip.width as usize)
        .saturating_mul(local_clip.height as usize)
        .saturating_mul(core::mem::size_of::<Color>());
    let mut coverage = match scratch.coverage.as_mut() {
        Some(coverage) => {
            coverage
                .resize_and_clear(local_clip.width, local_clip.height, Color::TRANSPARENT)
                .map_err(|_| crate::gpu::GpuRenderError::AllocationFailed { requested_bytes })?;
            coverage
        }
        None => {
            scratch.coverage = Some(
                Framebuffer::new(local_clip.width, local_clip.height, Color::TRANSPARENT).map_err(
                    |_| crate::gpu::GpuRenderError::AllocationFailed { requested_bytes },
                )?,
            );
            scratch
                .coverage
                .as_mut()
                .ok_or(crate::gpu::GpuRenderError::AllocationFailed { requested_bytes })?
        }
    };

    let result = match fill_rule {
        PathFillRule::EvenOddAntialiased => {
            fill_flattened_path_even_odd_aa_clipped(coverage, local_geometry, color, local_clip)
        }
        PathFillRule::NonZeroAntialiased => fill_flattened_path_non_zero_aa_clipped(
            &mut coverage,
            local_geometry,
            color,
            local_clip,
        ),
        PathFillRule::EvenOdd | PathFillRule::NonZero => {
            return Err(crate::gpu::GpuRenderError::UnsupportedDisplayListCommand);
        }
    };
    result.map_err(|_| crate::gpu::GpuRenderError::AllocationFailed { requested_bytes })?;

    // Merge identical horizontal coverage runs on consecutive rows into
    // taller rectangles. This keeps large flat interiors compact in the GPU
    // batch while preserving per-pixel alpha transitions along curved edges.
    type ActiveRun = (usize, usize, u8, usize);
    scratch.active_runs.clear();
    scratch.next_runs.clear();
    let active_runs = &mut scratch.active_runs;
    let next_runs = &mut scratch.next_runs;
    let row_width = local_clip.width as usize;

    for (y, row) in coverage.pixels().chunks_exact(row_width).enumerate() {
        next_runs.clear();
        let mut run_start = 0_usize;
        let mut run_alpha = 0_u8;
        let mut active_index = 0_usize;

        for x in 0..=row_width {
            let alpha = row.get(x).map_or(0, |pixel| pixel.a);
            if alpha == run_alpha {
                continue;
            }

            if run_alpha != 0 {
                let run_width = x - run_start;
                while active_index < active_runs.len() && active_runs[active_index].0 < run_start {
                    active_index += 1;
                }
                let matching_output = active_runs.get(active_index).and_then(
                    |(start, width, alpha, output_index)| {
                        (*start == run_start && *width == run_width && *alpha == run_alpha)
                            .then_some(*output_index)
                    },
                );
                if let Some(output_index) = matching_output {
                    output[output_index].rect.height += 1.0;
                    next_runs.try_reserve(1).map_err(|_| {
                        crate::gpu::GpuRenderError::AllocationFailed {
                            requested_bytes: next_runs
                                .len()
                                .saturating_add(1)
                                .saturating_mul(core::mem::size_of::<ActiveRun>()),
                        }
                    })?;
                    next_runs.push((run_start, run_width, run_alpha, output_index));
                } else {
                    output.try_reserve(1).map_err(|_| {
                        crate::gpu::GpuRenderError::AllocationFailed {
                            requested_bytes:
                                output
                                    .len()
                                    .saturating_add(1)
                                    .saturating_mul(
                                        core::mem::size_of::<crate::gpu::GpuRectInstance>(),
                                    ),
                        }
                    })?;
                    let output_index = output.len();
                    output.push(crate::gpu::GpuRectInstance::new(
                        crate::gpu::GpuRect::new(
                            left.saturating_add(run_start as u32) as f32,
                            top.saturating_add(y as u32) as f32,
                            run_width as f32,
                            1.0,
                        ),
                        crate::gpu::GpuColor::from(Color::rgba(
                            color.r, color.g, color.b, run_alpha,
                        )),
                    ));
                    next_runs.try_reserve(1).map_err(|_| {
                        crate::gpu::GpuRenderError::AllocationFailed {
                            requested_bytes: next_runs
                                .len()
                                .saturating_add(1)
                                .saturating_mul(core::mem::size_of::<ActiveRun>()),
                        }
                    })?;
                    next_runs.push((run_start, run_width, run_alpha, output_index));
                }
            }

            run_start = x;
            run_alpha = alpha;
        }

        core::mem::swap(active_runs, next_runs);
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::DisplayList;
    use crate::{Color, Framebuffer, Path, Point, Rect, StrokeStyle, Transform2D};

    #[test]
    fn fallible_rect_and_texture_recording_preserves_order_and_rejects_invalid_regions() {
        use crate::{Texture, TextureFilter};
        use std::sync::Arc;
        let mut list = DisplayList::try_with_capacity(4).unwrap();
        list.try_fill_rect(Rect::new(1, 1, 3, 3), Color::RED)
            .unwrap();
        list.try_stroke_rect(Rect::new(0, 0, 6, 6), Color::WHITE)
            .unwrap();
        let texture = Arc::new(Texture::try_from_pixels(2, 2, &[Color::BLUE; 4]).unwrap());
        assert!(list
            .try_draw_texture_region(
                Arc::clone(&texture),
                Rect::new(0, 0, 2, 2),
                Rect::new(4, 4, 2, 2),
                TextureFilter::Nearest
            )
            .unwrap());
        assert!(!list
            .try_draw_texture_region(
                Arc::clone(&texture),
                Rect::new(1, 1, 2, 2),
                Rect::new(4, 4, 2, 2),
                TextureFilter::Nearest
            )
            .unwrap());
        let mut target = Framebuffer::new(8, 8, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);
        assert_eq!(stats.commands_submitted, 3);
        assert_eq!(stats.commands_executed, 3);
        assert_eq!(target.get_pixel(2, 2), Some(Color::RED));
        assert_eq!(target.get_pixel(4, 4), Some(Color::BLUE));
    }

    #[test]
    fn replay_skips_commands_whose_recorded_clip_misses_target() {
        let mut list = DisplayList::new();
        list.push_clip(Rect::new(100, 100, 20, 20));
        let mut path = crate::Path::new();
        path.move_to(crate::Vector::new(100.0, 100.0))
            .line_to(crate::Vector::new(120.0, 100.0))
            .line_to(crate::Vector::new(120.0, 120.0))
            .close();
        list.fill_path(path, Transform2D::IDENTITY, Color::RED, 0.1)
            .unwrap();
        list.pop_clip();

        let mut target = Framebuffer::new(16, 16, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);
        assert_eq!(stats.commands_submitted, 1);
        assert_eq!(stats.commands_executed, 0);
        assert_eq!(stats.commands_skipped, 1);
        assert!(target.pixels().iter().all(|pixel| *pixel == Color::BLACK));
    }

    #[test]
    fn display_list_capacity_is_reused_between_frames() {
        let mut list = DisplayList::with_capacity(8);
        assert!(list.command_capacity() >= 8);
        let initial_capacity = list.command_capacity();

        for index in 0..8 {
            list.fill_rect(Rect::new(index, 0, 1, 1), Color::WHITE);
        }
        assert_eq!(list.len(), 8);
        assert_eq!(list.command_capacity(), initial_capacity);

        list.clear();
        assert_eq!(list.len(), 0);
        assert_eq!(list.command_capacity(), initial_capacity);

        list.reserve_commands(16);
        assert!(list.command_capacity() >= 16);
    }

    #[test]
    fn fallible_stack_reservation_reuses_clip_and_transform_storage() {
        let mut list = DisplayList::new();
        list.try_reserve_stacks(4, 3).unwrap();

        let clip_capacity = list.clip_stack_capacity();
        let transform_capacity = list.transform_stack_capacity();
        assert!(clip_capacity >= 4);
        assert!(transform_capacity >= 3);

        for _ in 0..4 {
            list.push_clip(Rect::new(0, 0, 8, 8));
        }
        for _ in 0..3 {
            list.push_transform(Transform2D::translation(1.0, 1.0));
        }
        assert_eq!(list.clip_stack_capacity(), clip_capacity);
        assert_eq!(list.transform_stack_capacity(), transform_capacity);

        list.clear();
        assert_eq!(list.clip_stack_capacity(), clip_capacity);
        assert_eq!(list.transform_stack_capacity(), transform_capacity);
    }

    #[test]
    fn fallible_stack_pushes_preserve_state_and_reject_invalid_transforms() {
        let mut list = DisplayList::new();
        list.try_reserve_stacks(2, 2).unwrap();

        list.try_push_clip(Rect::new(0, 0, 10, 10)).unwrap();
        list.try_push_clip(Rect::new(5, 5, 10, 10)).unwrap();
        assert!(list.clip_stack_capacity() >= 2);

        list.try_push_transform(Transform2D::translation(2.0, 3.0))
            .unwrap();
        let before = list.transform_stack_capacity();
        assert_eq!(
            list.try_push_transform(Transform2D::new(f32::NAN, 0.0, 0.0, 1.0, 0.0, 0.0)),
            Err(super::DisplayListError::InvalidTransform)
        );
        assert_eq!(list.transform_stack_capacity(), before);
        assert!(list.pop_clip());
        assert!(list.pop_clip());
        assert!(!list.pop_clip());
    }

    #[test]
    fn fallible_path_and_stroke_recording_reuse_reserved_command_storage() {
        let mut list = DisplayList::try_with_capacity(2).unwrap();
        let initial_capacity = list.command_capacity();

        list.fill_triangle(
            Point::new(1, 1),
            Point::new(7, 1),
            Point::new(4, 7),
            Color::RED,
        )
        .unwrap();
        list.stroke_triangle(
            Point::new(1, 1),
            Point::new(7, 1),
            Point::new(4, 7),
            StrokeStyle::new(1.5),
            Color::WHITE,
        )
        .unwrap();

        assert_eq!(list.len(), 2);
        assert_eq!(list.command_capacity(), initial_capacity);

        let mut target = Framebuffer::new(9, 9, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);
        assert_eq!(stats.commands_submitted, 2);
        assert_eq!(stats.commands_executed, 2);
        assert!(target.pixels().contains(&Color::RED));
        assert!(target.pixels().contains(&Color::WHITE));
    }

    #[test]
    fn fallible_path_recording_rejects_invalid_geometry_without_partial_command() {
        let mut list = DisplayList::new();
        let mut invalid = crate::Path::new();
        invalid
            .move_to(crate::Vector::new(f32::NAN, 0.0))
            .line_to(crate::Vector::new(4.0, 4.0));

        assert!(list
            .fill_path(invalid, Transform2D::IDENTITY, Color::RED, 0.25)
            .is_err());
        assert!(list.is_empty());
    }

    #[test]
    fn fallible_stroke_recording_rejects_invalid_style_without_partial_command() {
        let mut list = DisplayList::new();
        let result = list.stroke_triangle(
            Point::new(1, 1),
            Point::new(7, 1),
            Point::new(4, 7),
            StrokeStyle::new(f32::NAN),
            Color::WHITE,
        );

        assert_eq!(result, Err(super::StrokeError::InvalidWidth));
        assert!(list.is_empty());
    }

    #[test]
    fn fallible_clear_and_line_commands_reuse_reserved_storage_and_replay() {
        let mut list = DisplayList::try_with_capacity(3).unwrap();
        let capacity = list.command_capacity();

        list.try_clear_color(Color::BLACK).unwrap();
        list.try_line(Point::new(1, 1), Point::new(6, 1), Color::RED)
            .unwrap();
        list.try_line_aa(Point::new(1, 3), Point::new(6, 3), Color::WHITE)
            .unwrap();

        assert_eq!(list.len(), 3);
        assert_eq!(list.command_capacity(), capacity);

        let mut target = Framebuffer::new(8, 6, Color::GREEN).unwrap();
        let stats = list.replay(&mut target);
        assert_eq!(stats.commands_submitted, 3);
        assert_eq!(stats.commands_executed, 3);
        assert_eq!(target.get_pixel(3, 1), Some(Color::RED));
        assert_eq!(target.get_pixel(3, 3), Some(Color::WHITE));
        assert_eq!(target.get_pixel(0, 0), Some(Color::BLACK));
    }

    #[test]
    fn fallible_gradient_commands_record_all_gradient_kinds_in_order() {
        use crate::{Gradient, GradientStop, Vector};

        let gradient = || {
            Gradient::new(vec![
                GradientStop {
                    position: 0.0,
                    color: Color::RED,
                },
                GradientStop {
                    position: 1.0,
                    color: Color::BLUE,
                },
            ])
            .unwrap()
        };
        let mut list = DisplayList::try_with_capacity(3).unwrap();
        let capacity = list.command_capacity();
        let rect = Rect::new(0, 0, 8, 8);

        list.try_fill_linear_gradient(
            rect,
            Vector::new(0.0, 0.0),
            Vector::new(8.0, 0.0),
            gradient(),
        )
        .unwrap();
        list.try_fill_radial_gradient(rect, Vector::new(4.0, 4.0), 4.0, gradient())
            .unwrap();
        list.try_fill_conic_gradient(rect, Vector::new(4.0, 4.0), 0.0, gradient())
            .unwrap();

        assert_eq!(list.len(), 3);
        assert_eq!(list.command_capacity(), capacity);

        let mut target = Framebuffer::new(8, 8, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);
        assert_eq!(stats.commands_submitted, 3);
        assert_eq!(stats.commands_executed, 3);
        assert_ne!(target.get_pixel(4, 4), Some(Color::BLACK));
    }

    #[test]
    fn fallible_recording_is_a_no_op_without_an_active_clip() {
        let mut list = DisplayList::new();
        list.try_push_clip(Rect::new(0, 0, 0, 0)).unwrap();

        list.try_line(Point::new(0, 0), Point::new(4, 4), Color::RED)
            .unwrap();
        list.try_line_aa(Point::new(0, 0), Point::new(4, 4), Color::RED)
            .unwrap();
        list.try_fill_linear_gradient(
            Rect::new(0, 0, 4, 4),
            crate::Vector::new(0.0, 0.0),
            crate::Vector::new(4.0, 0.0),
            crate::Gradient::new(vec![
                crate::GradientStop {
                    position: 0.0,
                    color: Color::RED,
                },
                crate::GradientStop {
                    position: 1.0,
                    color: Color::BLUE,
                },
            ])
            .unwrap(),
        )
        .unwrap();
        list.try_clear_color(Color::BLACK).unwrap();

        assert_eq!(list.len(), 1, "clear is not affected by clip state");
    }

    #[test]
    fn rectangle_batches_replay_as_one_command_and_merge_overlap() {
        let mut list = DisplayList::new();
        list.fill_rects(&[Rect::new(1, 1, 3, 3), Rect::new(2, 2, 3, 3)], Color::RED);
        assert_eq!(list.len(), 1);

        let mut target = Framebuffer::new(8, 8, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);
        assert_eq!(stats.commands_submitted, 1);
        assert_eq!(stats.commands_executed, 1);
        assert_eq!(target.get_pixel(1, 1), Some(Color::RED));
        assert_eq!(target.get_pixel(4, 4), Some(Color::RED));
        assert_eq!(target.get_pixel(4, 1), Some(Color::BLACK));
        assert_eq!(target.get_pixel(1, 4), Some(Color::BLACK));
        assert_eq!(target.get_pixel(5, 5), Some(Color::BLACK));
    }

    #[test]
    fn commands_replay_in_submission_order() {
        let mut list = DisplayList::new();
        list.clear_color(Color::BLACK);
        list.fill_rect(Rect::new(1, 1, 4, 4), Color::RED);
        list.fill_rect(Rect::new(2, 2, 2, 2), Color::BLUE);

        let mut target = Framebuffer::new(8, 8, Color::WHITE).unwrap();
        let stats = list.replay(&mut target);

        assert_eq!(target.get_pixel(1, 1), Some(Color::RED));
        assert_eq!(target.get_pixel(2, 2), Some(Color::BLUE));
        assert_eq!(target.get_pixel(0, 0), Some(Color::BLACK));
        assert_eq!(stats.commands_submitted, 3);
        assert_eq!(stats.commands_executed, 3);
        assert_eq!(stats.commands_skipped, 0);
    }

    #[test]
    fn nested_clips_intersect_and_are_captured_per_command() {
        let mut list = DisplayList::new();
        list.push_clip(Rect::new(1, 1, 6, 6));
        list.fill_rect(Rect::new(0, 0, 8, 8), Color::RED);
        list.push_clip(Rect::new(3, 3, 2, 2));
        list.fill_rect(Rect::new(0, 0, 8, 8), Color::BLUE);
        assert!(list.pop_clip());
        list.fill_rect(Rect::new(0, 0, 8, 8), Color::GREEN);

        let mut target = Framebuffer::new(8, 8, Color::BLACK).unwrap();
        list.replay(&mut target);

        assert_eq!(target.get_pixel(1, 1), Some(Color::GREEN));
        assert_eq!(target.get_pixel(2, 2), Some(Color::GREEN));
        assert_eq!(target.get_pixel(3, 3), Some(Color::GREEN));
        assert_eq!(target.get_pixel(0, 0), Some(Color::BLACK));
        assert_eq!(target.get_pixel(7, 7), Some(Color::BLACK));
    }

    #[test]
    fn empty_nested_clip_skips_drawing() {
        let mut list = DisplayList::new();
        list.push_clip(Rect::new(1, 1, 2, 2));
        list.push_clip(Rect::new(6, 6, 2, 2));
        list.fill_rect(Rect::new(0, 0, 8, 8), Color::RED);

        let mut target = Framebuffer::new(8, 8, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);

        assert_eq!(stats.commands_submitted, 0);
        assert!(target.pixels().iter().all(|pixel| *pixel == Color::BLACK));
    }

    #[test]
    fn line_is_clipped_to_active_viewport() {
        let mut list = DisplayList::new();
        list.push_clip(Rect::new(2, 2, 3, 3));
        list.line(Point::new(0, 3), Point::new(7, 3), Color::WHITE);

        let mut target = Framebuffer::new(8, 8, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);

        assert_eq!(target.get_pixel(1, 3), Some(Color::BLACK));
        assert_eq!(target.get_pixel(2, 3), Some(Color::WHITE));
        assert_eq!(target.get_pixel(4, 3), Some(Color::WHITE));
        assert_eq!(target.get_pixel(5, 3), Some(Color::BLACK));
        assert_eq!(stats.commands_executed, 1);
    }

    #[test]
    fn rectangle_outline_respects_clip_and_avoids_duplicate_edges() {
        let mut list = DisplayList::new();
        list.push_clip(Rect::new(3, 0, 2, 5));
        list.stroke_rect(Rect::new(1, 1, 6, 3), Color::RED);

        let mut target = Framebuffer::new(8, 5, Color::BLACK).unwrap();
        list.replay(&mut target);

        assert_eq!(target.get_pixel(3, 1), Some(Color::RED));
        assert_eq!(target.get_pixel(4, 1), Some(Color::RED));
        assert_eq!(target.get_pixel(3, 2), Some(Color::BLACK));
        assert_eq!(target.get_pixel(4, 2), Some(Color::BLACK));
        assert_eq!(target.get_pixel(3, 3), Some(Color::RED));
        assert_eq!(target.get_pixel(2, 1), Some(Color::BLACK));
    }

    #[test]
    fn filled_rectangle_uses_active_rotation_transform() {
        let mut list = DisplayList::new();
        assert!(list.push_transform(crate::Transform2D::rotation(std::f32::consts::FRAC_PI_2)));
        assert!(list.push_transform(crate::Transform2D::translation(5.0, 1.0)));
        list.fill_rect(Rect::new(0, 0, 3, 2), Color::GREEN);
        let mut target = Framebuffer::new(10, 10, Color::BLACK).unwrap();
        list.replay(&mut target);
        assert_eq!(target.get_pixel(3, 2), Some(Color::GREEN));
        assert_eq!(target.get_pixel(6, 2), Some(Color::BLACK));
        assert_eq!(target.get_pixel(4, 3), Some(Color::GREEN));
        assert_eq!(target.get_pixel(4, 4), Some(Color::BLACK));
    }

    #[test]
    fn rectangle_outline_uses_active_transform() {
        let mut list = DisplayList::new();
        assert!(list.push_transform(crate::Transform2D::translation(3.0, 2.0)));
        list.stroke_rect(Rect::new(0, 0, 4, 3), Color::RED);
        let mut target = Framebuffer::new(9, 8, Color::BLACK).unwrap();
        list.replay(&mut target);
        assert_eq!(target.get_pixel(3, 2), Some(Color::RED));
        assert_eq!(target.get_pixel(5, 2), Some(Color::RED));
        assert_eq!(target.get_pixel(4, 3), Some(Color::BLACK));
        assert_eq!(target.get_pixel(0, 0), Some(Color::BLACK));
    }

    #[test]
    fn line_uses_active_transform_when_recorded() {
        let mut list = DisplayList::new();
        assert!(list.push_transform(crate::Transform2D::translation(2.0, 1.0)));
        list.line(Point::new(1, 2), Point::new(5, 2), Color::WHITE);
        assert!(list.pop_transform());
        let mut target = Framebuffer::new(9, 6, Color::BLACK).unwrap();
        list.replay(&mut target);
        assert_eq!(target.get_pixel(3, 3), Some(Color::WHITE));
        assert_eq!(target.get_pixel(1, 2), Some(Color::BLACK));
    }

    #[test]
    fn vector_path_is_replayed_with_transform_and_clip() {
        let mut path = crate::Path::new();
        path.move_to(crate::Vector::new(0.0, 0.0))
            .line_to(crate::Vector::new(6.0, 0.0))
            .line_to(crate::Vector::new(6.0, 6.0))
            .line_to(crate::Vector::new(0.0, 6.0))
            .close();
        let mut list = DisplayList::new();
        list.push_clip(Rect::new(4, 3, 2, 2));
        list.fill_path(
            path,
            crate::Transform2D::translation(2.0, 1.0),
            Color::GREEN,
            0.25,
        )
        .unwrap();
        let mut target = Framebuffer::new(10, 10, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);
        assert_eq!(target.get_pixel(4, 3), Some(Color::GREEN));
        assert_eq!(target.get_pixel(3, 3), Some(Color::BLACK));
        assert_eq!(target.get_pixel(6, 3), Some(Color::BLACK));
        assert_eq!(stats.commands_executed, 1);
    }

    #[test]
    fn prepared_path_geometry_memory_is_reported_and_cleared() {
        let mut path = crate::Path::new();
        path.move_to(crate::Vector::new(1.0, 1.0))
            .cubic_to(
                crate::Vector::new(2.0, 9.0),
                crate::Vector::new(8.0, 9.0),
                crate::Vector::new(9.0, 1.0),
            )
            .line_to(crate::Vector::new(1.0, 1.0))
            .close();

        let mut list = DisplayList::new();
        list.fill_path(path.clone(), Transform2D::IDENTITY, Color::WHITE, 0.1)
            .unwrap();
        list.stroke_path(
            path,
            Transform2D::translation(1.0, 0.0),
            StrokeStyle::new(1.5),
            Color::RED,
            0.1,
        )
        .unwrap();
        let geometry_bytes = list.prepared_path_geometry_bytes();
        assert!(geometry_bytes > 0);
        let list_allocated_bytes = list.allocated_bytes();
        assert!(list_allocated_bytes > 0);

        let cloned = list.clone();
        assert_eq!(cloned, list);
        assert!(cloned.prepared_path_geometry_bytes() > 0);
        assert!(cloned.allocated_bytes() > 0);

        list.clear();
        assert_eq!(list.prepared_path_geometry_bytes(), 0);
        assert_eq!(list.allocated_bytes(), list_allocated_bytes);
        assert!(cloned.prepared_path_geometry_bytes() > 0);
    }

    #[test]
    fn prepared_display_list_strokes_match_path_apis_for_regular_and_aa_modes() {
        let mut path = crate::Path::new();
        path.move_to(crate::Vector::new(1.25, 4.0))
            .cubic_to(
                crate::Vector::new(3.0, -1.0),
                crate::Vector::new(9.0, 11.0),
                crate::Vector::new(13.5, 5.0),
            )
            .line_to(crate::Vector::new(16.0, 9.0));
        let transform =
            crate::Transform2D::rotation(0.09).then(crate::Transform2D::translation(3.0, 2.0));
        let clip = Rect::new(2, 1, 15, 13);
        let style = StrokeStyle::new(2.4)
            .with_cap(crate::StrokeCap::Round)
            .with_join(crate::StrokeJoin::Miter)
            .with_miter_limit(3.5);
        let color = Color::rgba(70, 190, 245, 177);

        for antialias in [false, true] {
            let mut list = DisplayList::new();
            list.push_clip(clip);
            list.push_transform(transform);
            if antialias {
                list.stroke_path_aa(path.clone(), Transform2D::IDENTITY, style, color, 0.16)
                    .unwrap();
            } else {
                list.stroke_path(path.clone(), Transform2D::IDENTITY, style, color, 0.16)
                    .unwrap();
            }

            let mut actual = Framebuffer::new(22, 18, Color::BLACK).unwrap();
            let mut expected = Framebuffer::new(22, 18, Color::BLACK).unwrap();
            let result = if antialias {
                crate::stroke_path_aa_clipped(
                    &mut expected,
                    &path,
                    transform,
                    style,
                    color,
                    0.16,
                    clip,
                )
            } else {
                crate::stroke_path_clipped(
                    &mut expected,
                    &path,
                    transform,
                    style,
                    color,
                    0.16,
                    clip,
                )
            };
            result.unwrap();

            let stats = list.replay(&mut actual);
            assert_eq!(stats.commands_executed, 1);
            assert_eq!(actual.pixels(), expected.pixels(), "antialias={antialias}");
        }
    }

    #[test]
    fn prepared_display_list_fills_match_path_apis_for_all_fill_modes() {
        let mut path = crate::Path::new();
        path.move_to(crate::Vector::new(1.0, 1.0))
            .line_to(crate::Vector::new(12.0, 1.0))
            .cubic_to(
                crate::Vector::new(15.0, 3.0),
                crate::Vector::new(14.0, 10.0),
                crate::Vector::new(9.0, 12.0),
            )
            .line_to(crate::Vector::new(1.0, 10.0))
            .close()
            .move_to(crate::Vector::new(4.0, 4.0))
            .line_to(crate::Vector::new(8.0, 4.0))
            .line_to(crate::Vector::new(8.0, 8.0))
            .line_to(crate::Vector::new(4.0, 8.0))
            .close();

        let transform =
            crate::Transform2D::rotation(0.11).then(crate::Transform2D::translation(3.0, 2.0));
        let clip = Rect::new(2, 2, 13, 12);
        let color = Color::rgba(220, 90, 40, 173);
        let tolerance = 0.18;

        for mode in 0..4 {
            let mut list = DisplayList::new();
            list.push_clip(clip);
            list.push_transform(transform);
            match mode {
                0 => list.fill_path(path.clone(), crate::Transform2D::IDENTITY, color, tolerance),
                1 => list.fill_path_non_zero(
                    path.clone(),
                    crate::Transform2D::IDENTITY,
                    color,
                    tolerance,
                ),
                2 => {
                    list.fill_path_aa(path.clone(), crate::Transform2D::IDENTITY, color, tolerance)
                }
                _ => list.fill_path_non_zero_aa(
                    path.clone(),
                    crate::Transform2D::IDENTITY,
                    color,
                    tolerance,
                ),
            }
            .unwrap();

            let mut actual = Framebuffer::new(20, 18, Color::BLACK).unwrap();
            let mut expected = Framebuffer::new(20, 18, Color::BLACK).unwrap();
            match mode {
                0 => crate::fill_transformed_path_even_odd_clipped(
                    &mut expected,
                    &path,
                    transform,
                    color,
                    tolerance,
                    clip,
                ),
                1 => crate::fill_transformed_path_non_zero_clipped(
                    &mut expected,
                    &path,
                    transform,
                    color,
                    tolerance,
                    clip,
                ),
                2 => crate::fill_transformed_path_even_odd_aa_clipped(
                    &mut expected,
                    &path,
                    transform,
                    color,
                    tolerance,
                    clip,
                ),
                _ => crate::fill_transformed_path_non_zero_aa_clipped(
                    &mut expected,
                    &path,
                    transform,
                    color,
                    tolerance,
                    clip,
                ),
            }
            .unwrap();

            let first_stats = list.replay(&mut actual);
            assert_eq!(first_stats.commands_executed, 1);
            assert_eq!(actual.pixels(), expected.pixels(), "fill mode {mode}");

            let mut second = Framebuffer::new(20, 18, Color::BLACK).unwrap();
            let second_stats = list.replay(&mut second);
            assert_eq!(second_stats, first_stats);
            assert_eq!(
                second.pixels(),
                expected.pixels(),
                "second replay mode {mode}"
            );
        }
    }

    #[test]
    fn display_list_supports_non_zero_path_fill_rule() {
        let mut path = crate::Path::new();
        path.move_to(crate::Vector::new(1.0, 1.0))
            .line_to(crate::Vector::new(7.0, 1.0))
            .line_to(crate::Vector::new(7.0, 7.0))
            .line_to(crate::Vector::new(1.0, 7.0))
            .close()
            .move_to(crate::Vector::new(3.0, 3.0))
            .line_to(crate::Vector::new(5.0, 3.0))
            .line_to(crate::Vector::new(5.0, 5.0))
            .line_to(crate::Vector::new(3.0, 5.0))
            .close();

        let mut even_odd = DisplayList::new();
        even_odd
            .fill_path(path.clone(), crate::Transform2D::IDENTITY, Color::RED, 0.25)
            .unwrap();
        let mut non_zero = DisplayList::new();
        non_zero
            .fill_path_non_zero(path, crate::Transform2D::IDENTITY, Color::RED, 0.25)
            .unwrap();

        let mut even_target = Framebuffer::new(9, 9, Color::BLACK).unwrap();
        let mut non_zero_target = Framebuffer::new(9, 9, Color::BLACK).unwrap();
        even_odd.replay(&mut even_target);
        non_zero.replay(&mut non_zero_target);

        assert_eq!(even_target.get_pixel(4, 4), Some(Color::BLACK));
        assert_eq!(non_zero_target.get_pixel(4, 4), Some(Color::RED));
        assert_eq!(non_zero_target.get_pixel(2, 2), Some(Color::RED));
    }

    #[test]
    fn display_list_supports_antialiased_path_strokes() {
        let mut path = crate::Path::new();
        path.move_to(crate::Vector::new(1.25, 3.5))
            .line_to(crate::Vector::new(7.25, 3.5));

        let mut list = DisplayList::new();
        list.stroke_path_aa(
            path,
            crate::Transform2D::IDENTITY,
            StrokeStyle::new(1.0),
            Color::WHITE,
            0.25,
        )
        .unwrap();

        let mut target = Framebuffer::new(9, 7, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);
        let row = (0..9)
            .filter_map(|x| target.get_pixel(x, 3))
            .collect::<Vec<_>>();
        assert!(row.iter().any(|pixel| *pixel != Color::BLACK));
        assert!(row
            .iter()
            .any(|pixel| *pixel != Color::BLACK && *pixel != Color::WHITE));
        assert_eq!(stats.commands_executed, 1);
    }

    #[test]
    fn display_list_fills_ellipse_with_active_transform() {
        let mut list = DisplayList::new();
        list.push_transform(Transform2D::translation(2.0, 1.0));
        list.fill_ellipse(Point::new(4, 4), 2, 2, Color::RED)
            .unwrap();
        list.pop_transform();

        let mut target = Framebuffer::new(10, 9, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);
        assert_eq!(target.get_pixel(6, 5), Some(Color::RED));
        assert_eq!(stats.commands_executed, 1);
    }

    #[test]
    fn display_list_supports_antialiased_ellipse_and_rounded_rect_strokes() {
        let mut list = DisplayList::new();
        let style = StrokeStyle::new(1.5);
        list.stroke_ellipse_aa(Point::new(5, 4), 3, 2, style, Color::WHITE)
            .unwrap();
        list.stroke_rounded_rect_aa(Rect::new(1, 1, 8, 6), 2, style, Color::RED)
            .unwrap();

        let mut target = Framebuffer::new(12, 9, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);
        assert!(target.pixels().iter().any(|pixel| {
            *pixel != Color::BLACK && *pixel != Color::WHITE && *pixel != Color::RED
        }));
        assert_eq!(stats.commands_executed, 2);
    }

    #[test]
    fn display_list_fills_rounded_rect_and_antialiased_edges() {
        let mut list = DisplayList::new();
        list.fill_rounded_rect_aa(Rect::new(1, 1, 8, 6), 2, Color::WHITE)
            .unwrap();

        let mut target = Framebuffer::new(10, 8, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);
        assert_eq!(target.get_pixel(4, 3), Some(Color::WHITE));
        assert!(target
            .pixels()
            .iter()
            .any(|pixel| { *pixel != Color::BLACK && *pixel != Color::WHITE }));
        assert_eq!(stats.commands_executed, 1);
    }

    #[test]
    fn display_list_supports_antialiased_path_fills() {
        let mut path = crate::Path::new();
        path.move_to(crate::Vector::new(1.5, 1.5))
            .line_to(crate::Vector::new(6.5, 1.5))
            .line_to(crate::Vector::new(6.5, 6.5))
            .line_to(crate::Vector::new(1.5, 6.5))
            .close();

        let mut list = DisplayList::new();
        list.fill_path_aa(
            path.clone(),
            crate::Transform2D::IDENTITY,
            Color::WHITE,
            0.25,
        )
        .unwrap();
        list.fill_path_non_zero_aa(
            path,
            crate::Transform2D::translation(1.0, 0.0),
            Color::WHITE,
            0.25,
        )
        .unwrap();

        let mut target = Framebuffer::new(10, 9, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);
        let edge = target.get_pixel(1, 3).unwrap();
        assert_ne!(edge, Color::BLACK);
        assert_ne!(edge, Color::WHITE);
        assert_eq!(target.get_pixel(3, 3), Some(Color::WHITE));
        assert_eq!(stats.commands_executed, 2);
    }

    #[test]
    fn invalid_path_is_rejected_before_recording() {
        let mut path = crate::Path::new();
        path.line_to(crate::Vector::new(1.0, 1.0));
        let mut list = DisplayList::new();
        assert_eq!(
            list.fill_path(path, crate::Transform2D::IDENTITY, Color::RED, 0.25),
            Err(crate::PathError::MissingCurrentPoint),
        );
        assert!(list.is_empty());
    }

    #[test]
    fn stroked_vector_path_uses_active_transform_and_clip() {
        let mut path = crate::Path::new();
        path.move_to(crate::Vector::new(1.0, 2.0))
            .line_to(crate::Vector::new(6.0, 2.0));
        let mut list = DisplayList::new();
        assert!(list.push_transform(crate::Transform2D::translation(2.0, 1.0)));
        list.push_clip(Rect::new(3, 1, 3, 3));
        list.stroke_path(
            path,
            crate::Transform2D::IDENTITY,
            crate::StrokeStyle::new(2.0),
            Color::WHITE,
            0.25,
        )
        .unwrap();
        let mut target = Framebuffer::new(9, 6, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);
        assert_eq!(target.get_pixel(2, 2), Some(Color::BLACK));
        assert_eq!(target.get_pixel(3, 2), Some(Color::WHITE));
        assert_eq!(target.get_pixel(5, 2), Some(Color::WHITE));
        assert_eq!(target.get_pixel(6, 2), Some(Color::BLACK));
        assert_eq!(stats.commands_executed, 1);
    }

    #[test]
    fn invalid_stroke_is_rejected_before_recording() {
        let mut path = crate::Path::new();
        path.move_to(crate::Vector::new(0.0, 0.0))
            .line_to(crate::Vector::new(2.0, 0.0));
        let mut list = DisplayList::new();
        assert_eq!(
            list.stroke_path(
                path,
                crate::Transform2D::IDENTITY,
                crate::StrokeStyle::new(0.0),
                Color::RED,
                0.25,
            ),
            Err(crate::StrokeError::InvalidWidth),
        );
        assert!(list.is_empty());
    }

    #[test]
    fn replay_with_reusable_scratch_matches_standard_replay() {
        let texture = crate::Texture::new(
            3,
            2,
            vec![
                Color::rgba(240, 30, 20, 255),
                Color::rgba(20, 220, 80, 180),
                Color::TRANSPARENT,
                Color::rgba(30, 60, 240, 90),
                Color::WHITE,
                Color::rgba(240, 180, 20, 255),
            ],
        )
        .unwrap();
        let mut list = DisplayList::new();
        list.push_clip(Rect::new(1, 0, 6, 5));
        list.draw_texture(
            texture.clone(),
            Rect::new(0, 0, 7, 5),
            crate::TextureFilter::Bilinear,
        );
        list.draw_texture(
            texture,
            Rect::new(2, 1, 4, 3),
            crate::TextureFilter::Nearest,
        );

        let mut expected = Framebuffer::new(8, 6, Color::rgb(12, 24, 36)).unwrap();
        crate::draw_texture_clipped(
            &mut expected,
            match &list.commands[0] {
                super::Command::DrawTexture { texture, .. } => texture,
                _ => panic!("expected first texture command"),
            },
            Rect::new(0, 0, 7, 5),
            crate::TextureFilter::Bilinear,
            Rect::new(1, 0, 6, 5),
        );
        crate::draw_texture_clipped(
            &mut expected,
            match &list.commands[1] {
                super::Command::DrawTexture { texture, .. } => texture,
                _ => panic!("expected second texture command"),
            },
            Rect::new(2, 1, 4, 3),
            crate::TextureFilter::Nearest,
            Rect::new(1, 0, 6, 5),
        );

        let mut actual = Framebuffer::new(8, 6, Color::rgb(12, 24, 36)).unwrap();
        let mut scratch = crate::TextureDrawScratch::default();

        for _ in 0..3 {
            actual.clear(Color::rgb(12, 24, 36));
            let actual_stats = list.replay_with_scratch(&mut actual, &mut scratch);
            assert_eq!(actual_stats.commands_submitted, 2);
            assert_eq!(actual_stats.commands_executed, 2);
            assert_eq!(actual_stats.commands_skipped, 0);
            assert_eq!(actual.pixels(), expected.pixels());
        }
    }

    #[test]
    fn reusable_renderer_replays_successive_frames_consistently() {
        let texture = crate::Texture::new(
            2,
            2,
            vec![
                Color::RED,
                Color::rgba(0, 255, 0, 128),
                Color::BLUE,
                Color::WHITE,
            ],
        )
        .unwrap();
        let mut list = DisplayList::new();
        list.draw_texture(
            texture,
            Rect::new(0, 0, 8, 8),
            crate::TextureFilter::Bilinear,
        );

        let mut renderer = super::DisplayListRenderer::new();
        let mut first = Framebuffer::new(10, 10, Color::BLACK).unwrap();
        let first_stats = renderer.replay(&list, &mut first);
        let first_pixels = first.pixels().to_vec();

        let mut second = Framebuffer::new(10, 10, Color::BLACK).unwrap();
        let second_stats = renderer.replay(&list, &mut second);

        assert_eq!(first_stats, second_stats);
        assert_eq!(first_pixels, second.pixels());
        assert_eq!(first_stats.commands_submitted, 1);
        assert_eq!(first_stats.commands_executed, 1);
    }

    #[test]
    fn fallible_rectangle_batch_records_owned_geometry_and_replays() {
        let rectangles = [Rect::new(0, 0, 2, 1), Rect::new(2, 0, 2, 1)];
        let mut list = DisplayList::new();
        list.push_clip(Rect::new(1, 0, 2, 1));
        list.try_fill_rects(&rectangles, Color::GREEN).unwrap();

        let mut target = Framebuffer::new(4, 1, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);

        assert_eq!(
            target.pixels(),
            &[Color::BLACK, Color::GREEN, Color::GREEN, Color::BLACK]
        );
        assert_eq!(stats.commands_submitted, 1);
        assert_eq!(stats.commands_executed, 1);
    }

    #[test]
    fn fallible_rectangle_batch_without_explicit_clip_uses_unbounded_default_clip() {
        let mut list = DisplayList::new();
        list.try_fill_rects(&[Rect::new(0, 0, 2, 2)], Color::WHITE)
            .unwrap();

        let mut target = Framebuffer::new(3, 3, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);

        assert_eq!(target.get_pixel(0, 0), Some(Color::WHITE));
        assert_eq!(target.get_pixel(1, 1), Some(Color::WHITE));
        assert_eq!(target.get_pixel(2, 2), Some(Color::BLACK));
        assert_eq!(stats.commands_submitted, 1);
        assert_eq!(stats.commands_executed, 1);
    }

    #[test]
    fn texture_command_keeps_sampling_and_clip_in_order() {
        let texture = crate::Texture::new(2, 1, vec![Color::RED, Color::BLUE]).unwrap();
        let mut list = DisplayList::new();
        list.push_clip(Rect::new(2, 0, 2, 1));
        list.draw_texture(
            texture,
            Rect::new(1, 0, 4, 1),
            crate::TextureFilter::Nearest,
        );
        let mut target = Framebuffer::new(6, 1, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);
        assert_eq!(target.get_pixel(1, 0), Some(Color::BLACK));
        assert_eq!(target.get_pixel(2, 0), Some(Color::RED));
        assert_eq!(target.get_pixel(3, 0), Some(Color::BLUE));
        assert_eq!(target.get_pixel(4, 0), Some(Color::BLACK));
        assert_eq!(stats.commands_executed, 1);
    }

    #[test]
    fn shared_texture_commands_reuse_the_same_pixel_storage() {
        let texture =
            std::sync::Arc::new(crate::Texture::new(2, 1, vec![Color::RED, Color::BLUE]).unwrap());
        let mut list = DisplayList::new();
        list.draw_shared_texture(
            std::sync::Arc::clone(&texture),
            Rect::new(0, 0, 2, 1),
            crate::TextureFilter::Nearest,
        );
        list.draw_shared_texture(
            std::sync::Arc::clone(&texture),
            Rect::new(2, 0, 2, 1),
            crate::TextureFilter::Nearest,
        );

        let first = match &list.commands[0] {
            super::Command::DrawTexture { texture, .. } => texture,
            _ => panic!("expected first texture command"),
        };
        let second = match &list.commands[1] {
            super::Command::DrawTexture { texture, .. } => texture,
            _ => panic!("expected second texture command"),
        };
        assert!(std::sync::Arc::ptr_eq(first, second));
        assert!(std::sync::Arc::ptr_eq(first, &texture));

        let mut target = Framebuffer::new(4, 1, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);
        assert_eq!(
            target.pixels(),
            &[Color::RED, Color::BLUE, Color::RED, Color::BLUE]
        );
        assert_eq!(stats.commands_executed, 2);
    }

    #[test]
    fn texture_uses_active_transform_when_recorded() {
        let texture = crate::Texture::new(2, 1, vec![Color::RED, Color::BLUE]).unwrap();
        let mut list = DisplayList::new();
        assert!(list.push_transform(crate::Transform2D::translation(2.0, 1.0)));
        list.draw_texture(
            texture,
            Rect::new(0, 0, 2, 1),
            crate::TextureFilter::Nearest,
        );
        assert!(list.pop_transform());
        let mut target = Framebuffer::new(6, 4, Color::BLACK).unwrap();
        list.replay(&mut target);
        assert_eq!(target.get_pixel(2, 1), Some(Color::RED));
        assert_eq!(target.get_pixel(3, 1), Some(Color::BLUE));
        assert_eq!(target.get_pixel(0, 0), Some(Color::BLACK));
    }

    #[test]
    fn singular_texture_transform_is_counted_as_skipped() {
        let texture = crate::Texture::new(1, 1, vec![Color::WHITE]).unwrap();
        let mut list = DisplayList::new();
        assert!(list.push_transform(crate::Transform2D::scale(0.0, 1.0)));
        list.draw_texture(
            texture,
            Rect::new(0, 0, 1, 1),
            crate::TextureFilter::Nearest,
        );
        let mut target = Framebuffer::new(3, 3, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);
        assert_eq!(stats.commands_submitted, 1);
        assert_eq!(stats.commands_executed, 0);
        assert_eq!(stats.commands_skipped, 1);
        assert!(target.pixels().iter().all(|pixel| *pixel == Color::BLACK));
    }

    #[test]
    fn nested_transforms_are_composed_and_captured_when_recording() {
        let mut path = crate::Path::new();
        path.move_to(crate::Vector::new(0.0, 0.0))
            .line_to(crate::Vector::new(2.0, 0.0))
            .line_to(crate::Vector::new(2.0, 2.0))
            .line_to(crate::Vector::new(0.0, 2.0))
            .close();

        let mut list = DisplayList::new();
        assert!(list.push_transform(crate::Transform2D::translation(2.0, 1.0)));
        assert!(list.push_transform(crate::Transform2D::translation(1.0, 2.0)));
        list.fill_path(
            path.clone(),
            crate::Transform2D::IDENTITY,
            Color::GREEN,
            0.25,
        )
        .unwrap();
        assert!(list.pop_transform());
        assert!(list.pop_transform());
        list.fill_path(path, crate::Transform2D::IDENTITY, Color::RED, 0.25)
            .unwrap();

        let mut target = Framebuffer::new(8, 8, Color::BLACK).unwrap();
        list.replay(&mut target);
        assert_eq!(target.get_pixel(3, 3), Some(Color::GREEN));
        assert_eq!(target.get_pixel(1, 1), Some(Color::RED));
        assert_eq!(target.get_pixel(2, 1), Some(Color::BLACK));
    }

    #[test]
    fn invalid_transform_is_rejected_without_changing_stack() {
        let mut list = DisplayList::new();
        let invalid = crate::Transform2D::new(f32::NAN, 0.0, 0.0, 1.0, 0.0, 0.0);
        assert!(!list.push_transform(invalid));
        assert!(!list.pop_transform());
        assert!(list.push_transform(crate::Transform2D::translation(2.0, 0.0)));
        assert!(list.pop_transform());
    }

    #[test]
    fn clear_resets_transform_stack() {
        let mut list = DisplayList::new();
        assert!(list.push_transform(crate::Transform2D::translation(4.0, 0.0)));
        list.clear();
        assert!(!list.pop_transform());
    }

    fn black_to_white_gradient() -> crate::Gradient {
        crate::Gradient::new(vec![
            crate::GradientStop {
                position: 0.0,
                color: Color::BLACK,
            },
            crate::GradientStop {
                position: 1.0,
                color: Color::WHITE,
            },
        ])
        .unwrap()
    }

    #[test]
    fn linear_gradient_replays_with_original_coordinates_and_clip() {
        let mut list = DisplayList::new();
        list.push_clip(Rect::new(2, 0, 2, 1));
        list.fill_linear_gradient(
            Rect::new(0, 0, 4, 1),
            crate::Vector::new(0.0, 0.5),
            crate::Vector::new(4.0, 0.5),
            black_to_white_gradient(),
        );
        let mut target = Framebuffer::new(4, 1, Color::RED).unwrap();
        let stats = list.replay(&mut target);

        assert_eq!(target.get_pixel(0, 0), Some(Color::RED));
        assert_eq!(target.get_pixel(1, 0), Some(Color::RED));
        assert_eq!(target.get_pixel(2, 0), Some(Color::rgb(159, 159, 159)));
        assert_eq!(target.get_pixel(3, 0), Some(Color::rgb(223, 223, 223)));
        assert_eq!(stats.commands_executed, 1);
    }

    #[test]
    fn radial_gradient_respects_nested_clip() {
        let mut list = DisplayList::new();
        list.push_clip(Rect::new(0, 0, 4, 4));
        list.push_clip(Rect::new(1, 1, 2, 2));
        list.fill_radial_gradient(
            Rect::new(0, 0, 4, 4),
            crate::Vector::new(1.5, 1.5),
            2.0,
            black_to_white_gradient(),
        );
        let mut target = Framebuffer::new(4, 4, Color::RED).unwrap();
        list.replay(&mut target);

        assert_eq!(target.get_pixel(0, 0), Some(Color::RED));
        assert_eq!(target.get_pixel(1, 1), Some(Color::BLACK));
        assert_eq!(target.get_pixel(2, 2), Some(Color::rgb(180, 180, 180)));
        assert_eq!(target.get_pixel(3, 3), Some(Color::RED));
    }

    #[test]
    fn linear_gradient_uses_active_affine_transform() {
        let mut list = DisplayList::new();
        assert!(list.push_transform(crate::Transform2D::rotation(std::f32::consts::FRAC_PI_2,)));
        assert!(list.push_transform(crate::Transform2D::translation(4.0, 1.0)));
        list.fill_linear_gradient(
            Rect::new(0, 0, 4, 1),
            crate::Vector::new(0.0, 0.5),
            crate::Vector::new(4.0, 0.5),
            black_to_white_gradient(),
        );
        let mut target = Framebuffer::new(6, 6, Color::RED).unwrap();
        let stats = list.replay(&mut target);
        assert_eq!(target.get_pixel(3, 1), Some(Color::rgb(32, 32, 32)));
        assert_eq!(target.get_pixel(3, 4), Some(Color::rgb(223, 223, 223)));
        assert_eq!(target.get_pixel(4, 1), Some(Color::RED));
        assert_eq!(stats.commands_executed, 1);
    }

    #[test]
    fn radial_gradient_uses_active_affine_transform_and_clip() {
        let mut list = DisplayList::new();
        assert!(list.push_transform(crate::Transform2D::translation(2.0, 1.0)));
        list.push_clip(Rect::new(2, 1, 3, 3));
        list.fill_radial_gradient(
            Rect::new(0, 0, 4, 4),
            crate::Vector::new(2.0, 2.0),
            2.0,
            black_to_white_gradient(),
        );
        let mut target = Framebuffer::new(7, 7, Color::RED).unwrap();
        let stats = list.replay(&mut target);
        assert_eq!(target.get_pixel(4, 3), Some(Color::rgb(90, 90, 90)));
        assert_eq!(target.get_pixel(2, 1), Some(Color::WHITE));
        assert_eq!(target.get_pixel(5, 3), Some(Color::RED));
        assert_eq!(stats.commands_executed, 1);
    }

    #[test]
    fn conic_gradient_replays_with_transform_and_nested_clip() {
        let mut list = DisplayList::new();
        assert!(list.push_transform(crate::Transform2D::translation(2.0, 1.0)));
        list.push_clip(Rect::new(2, 1, 3, 3));
        list.fill_conic_gradient(
            Rect::new(0, 0, 4, 4),
            crate::Vector::new(2.0, 2.0),
            0.0,
            black_to_white_gradient(),
        );
        let mut target = Framebuffer::new(7, 7, Color::RED).unwrap();
        let stats = list.replay(&mut target);

        assert_eq!(target.get_pixel(2, 1), Some(Color::rgb(159, 159, 159)));
        assert_eq!(target.get_pixel(4, 3), Some(Color::rgb(32, 32, 32)));
        assert_eq!(target.get_pixel(5, 3), Some(Color::RED));
        assert_eq!(stats.commands_submitted, 1);
        assert_eq!(stats.commands_executed, 1);
    }

    #[test]
    fn singular_gradient_transform_is_skipped() {
        let mut list = DisplayList::new();
        assert!(list.push_transform(crate::Transform2D::scale(0.0, 1.0)));
        list.fill_linear_gradient(
            Rect::new(0, 0, 4, 4),
            crate::Vector::new(0.0, 0.0),
            crate::Vector::new(4.0, 4.0),
            black_to_white_gradient(),
        );
        let mut target = Framebuffer::new(4, 4, Color::RED).unwrap();
        let stats = list.replay(&mut target);
        assert_eq!(stats.commands_executed, 0);
        assert_eq!(stats.commands_skipped, 1);
        assert!(target.pixels().iter().all(|pixel| *pixel == Color::RED));
    }

    #[test]
    fn display_list_triangle_fills_and_strokes_respect_transform_and_clip() {
        let mut list = DisplayList::new();
        assert!(list.push_transform(crate::Transform2D::translation(1.0, 1.0)));
        list.push_clip(Rect::new(2, 2, 5, 5));
        list.fill_triangle_aa(
            Point::new(0, 0),
            Point::new(5, 0),
            Point::new(0, 5),
            Color::WHITE,
        )
        .unwrap();
        list.stroke_triangle_aa(
            Point::new(0, 0),
            Point::new(5, 0),
            Point::new(0, 5),
            crate::StrokeStyle::new(1.0),
            Color::RED,
        )
        .unwrap();

        let mut target = Framebuffer::new(8, 8, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);
        assert_eq!(stats.commands_submitted, 2);
        assert_eq!(stats.commands_executed, 2);
        assert_eq!(target.get_pixel(1, 1), Some(Color::BLACK));
        assert!(target.pixels().contains(&Color::WHITE));
        assert!(target
            .pixels()
            .iter()
            .any(|pixel| pixel.r > pixel.g && pixel.r > pixel.b));
        assert!(target.pixels().iter().any(|pixel| {
            *pixel != Color::BLACK && *pixel != Color::WHITE && *pixel != Color::RED
        }));
    }

    #[test]
    fn display_list_circle_primitives_support_fill_stroke_and_zero_radius() {
        let mut list = DisplayList::new();
        list.fill_circle(Point::new(3, 3), 2, Color::WHITE).unwrap();
        list.stroke_circle_aa(Point::new(3, 3), 2, StrokeStyle::new(1.0), Color::RED)
            .unwrap();
        list.fill_circle_aa(Point::new(6, 6), 0, Color::BLUE)
            .unwrap();
        let mut target = Framebuffer::new(8, 8, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);
        assert_eq!(stats.commands_submitted, 2);
        assert_eq!(stats.commands_executed, 2);
        assert!(target.pixels().contains(&Color::WHITE));
        assert!(target
            .pixels()
            .iter()
            .any(|pixel| pixel.r > pixel.g && pixel.r > pixel.b));
        assert_eq!(target.get_pixel(6, 6), Some(Color::BLACK));
    }

    #[test]
    fn antialiased_line_respects_active_transform_and_clip() {
        let mut list = DisplayList::new();
        assert!(list.push_transform(crate::Transform2D::translation(1.0, 1.0)));
        list.push_clip(Rect::new(2, 2, 4, 4));
        list.line_aa(Point::new(0, 0), Point::new(6, 4), Color::WHITE);

        let mut target = Framebuffer::new(9, 8, Color::BLACK).unwrap();
        let stats = list.replay(&mut target);

        assert_eq!(stats.commands_submitted, 1);
        assert_eq!(stats.commands_executed, 1);
        assert_eq!(target.get_pixel(1, 1), Some(Color::BLACK));
        assert!(target
            .pixels()
            .iter()
            .any(|pixel| { *pixel != Color::BLACK && *pixel != Color::WHITE }));
        assert!(target.pixels().contains(&Color::WHITE));
    }

    #[test]
    fn texture_region_command_replays_atlas_subrectangle_with_clip() {
        let texture = std::sync::Arc::new(
            crate::Texture::new(
                4,
                2,
                vec![
                    Color::RED,
                    Color::GREEN,
                    Color::BLUE,
                    Color::WHITE,
                    Color::YELLOW,
                    Color::CYAN,
                    Color::MAGENTA,
                    Color::BLACK,
                ],
            )
            .unwrap(),
        );
        let source = Rect::new(1, 0, 2, 2);
        let destination = Rect::new(1, 1, 4, 4);
        let clip = Rect::new(2, 0, 2, 5);
        let mut list = DisplayList::new();
        list.push_clip(clip);
        assert!(list.draw_texture_region(
            std::sync::Arc::clone(&texture),
            source,
            destination,
            crate::TextureFilter::Bilinear,
        ));

        let mut expected = Framebuffer::new(7, 6, Color::BLACK).unwrap();
        crate::draw_texture_region_clipped(
            &mut expected,
            &texture,
            source,
            destination,
            crate::TextureFilter::Bilinear,
            clip,
        );
        let mut actual = Framebuffer::new(7, 6, Color::BLACK).unwrap();
        let mut scratch = crate::TextureDrawScratch::default();
        let stats = list.replay_with_scratch(&mut actual, &mut scratch);
        assert_eq!(actual.pixels(), expected.pixels());
        assert_eq!(stats.commands_submitted, 1);
        assert_eq!(stats.commands_executed, 1);
        assert_eq!(stats.commands_skipped, 0);
    }

    #[test]
    fn texture_region_rejects_invalid_source_and_active_transform() {
        let texture =
            std::sync::Arc::new(crate::Texture::new(2, 2, vec![Color::WHITE; 4]).unwrap());
        let mut list = DisplayList::new();
        assert!(!list.draw_texture_region(
            std::sync::Arc::clone(&texture),
            Rect::new(1, 1, 2, 2),
            Rect::new(0, 0, 2, 2),
            crate::TextureFilter::Nearest,
        ));
        assert!(list.push_transform(Transform2D::translation(1.0, 0.0)));
        assert!(!list.draw_texture_region(
            texture,
            Rect::new(0, 0, 1, 1),
            Rect::new(0, 0, 2, 2),
            crate::TextureFilter::Nearest,
        ));
        assert!(list.is_empty());
    }

    #[test]
    fn nine_slice_texture_command_replays_with_clip_and_reusable_scratch() {
        let texture = std::sync::Arc::new(
            crate::Texture::new(
                3,
                3,
                vec![
                    Color::RED,
                    Color::GREEN,
                    Color::BLUE,
                    Color::YELLOW,
                    Color::WHITE,
                    Color::CYAN,
                    Color::MAGENTA,
                    Color::rgb(80, 90, 100),
                    Color::BLACK,
                ],
            )
            .unwrap(),
        );
        let source = Rect::new(0, 0, 3, 3);
        let destination = Rect::new(1, 1, 7, 5);
        let margins = crate::NineSliceMargins::new(1, 1, 1, 1);
        let clip = Rect::new(2, 0, 5, 6);

        let mut list = DisplayList::new();
        list.push_clip(clip);
        assert!(list.draw_nine_slice_texture(
            std::sync::Arc::clone(&texture),
            source,
            destination,
            margins,
            crate::TextureFilter::Bilinear,
        ));
        assert_eq!(list.len(), 1);

        let mut expected = Framebuffer::new(9, 7, Color::BLACK).unwrap();
        crate::draw_texture_nine_slice_clipped(
            &mut expected,
            &texture,
            source,
            destination,
            margins,
            crate::TextureFilter::Bilinear,
            clip,
        );
        let mut actual = Framebuffer::new(9, 7, Color::BLACK).unwrap();
        let mut scratch = crate::TextureDrawScratch::default();
        let stats = list.replay_with_scratch(&mut actual, &mut scratch);

        assert_eq!(actual.pixels(), expected.pixels());
        assert_eq!(stats.commands_submitted, 1);
        assert_eq!(stats.commands_executed, 1);
        assert_eq!(stats.commands_skipped, 0);
    }

    #[test]
    fn nine_slice_texture_rejects_active_affine_transform() {
        let texture = std::sync::Arc::new(crate::Texture::new(1, 1, vec![Color::WHITE]).unwrap());
        let mut list = DisplayList::new();
        assert!(list.push_transform(Transform2D::translation(1.0, 0.0)));
        assert!(!list.draw_nine_slice_texture(
            texture,
            Rect::new(0, 0, 1, 1),
            Rect::new(0, 0, 3, 3),
            crate::NineSliceMargins::new(0, 0, 0, 0),
            crate::TextureFilter::Nearest,
        ));
        assert!(list.is_empty());
    }

    #[test]
    fn clear_resets_clip_independently_and_list_can_be_reused() {
        let mut list = DisplayList::new();
        list.push_clip(Rect::new(1, 1, 2, 2));
        list.clear_color(Color::BLUE);
        list.fill_rect(Rect::new(0, 0, 4, 4), Color::RED);

        let mut target = Framebuffer::new(4, 4, Color::BLACK).unwrap();
        list.replay(&mut target);
        assert_eq!(target.get_pixel(0, 0), Some(Color::BLUE));
        assert_eq!(target.get_pixel(1, 1), Some(Color::RED));

        list.clear();
        assert!(list.is_empty());
        list.clear_color(Color::GREEN);
        list.replay(&mut target);
        assert!(target.pixels().iter().all(|pixel| *pixel == Color::GREEN));
    }

    #[test]
    fn display_list_memory_lifecycle_retains_reuses_and_releases_storage() {
        let mut list = DisplayList::with_capacity(12);
        list.try_reserve_stacks(4, 5).unwrap();
        list.push_clip(Rect::new(0, 0, 8, 8));
        assert!(list.push_transform(Transform2D::translation(1.0, 2.0)));
        list.clear_color(Color::BLUE);
        let allocated = list.allocated_bytes();
        assert!(allocated >= 12 * core::mem::size_of::<super::Command>());
        assert!(list.clip_stack_capacity() >= 4);
        assert!(list.transform_stack_capacity() >= 5);
        list.clear();
        assert!(list.is_empty());
        assert_eq!(list.allocated_bytes(), allocated);
        assert_eq!(list.trim_to_budget(allocated), 0);
        assert!(list.trim_to_budget(0) > 0);
        assert_eq!(list.allocated_bytes(), 0);
        assert_eq!(list.command_capacity(), 0);
        assert_eq!(list.clip_stack_capacity(), 0);
        assert_eq!(list.transform_stack_capacity(), 0);
        list.clear_color(Color::GREEN);
        assert_eq!(list.len(), 1);
    }

    #[test]
    fn renderer_reuses_stroke_workspace_across_display_list_frames() {
        let mut path = crate::Path::new();
        path.move_to(crate::Vector::new(2.0, 2.0));
        path.line_to(crate::Vector::new(22.0, 7.0));
        path.line_to(crate::Vector::new(13.0, 23.0));
        path.close();

        let mut list = DisplayList::new();
        list.stroke_path(
            path.clone(),
            Transform2D::IDENTITY,
            crate::StrokeStyle::new(2.5),
            Color::WHITE,
            0.2,
        )
        .unwrap();
        list.stroke_path_aa(
            path,
            Transform2D::IDENTITY,
            crate::StrokeStyle::new(1.5),
            Color::rgba(255, 80, 20, 190),
            0.2,
        )
        .unwrap();

        let mut renderer = super::DisplayListRenderer::new();
        let mut first = Framebuffer::new(32, 32, Color::BLACK).unwrap();
        let first_stats = renderer.replay(&list, &mut first);
        let retained_bytes = renderer.allocated_bytes();
        assert!(retained_bytes > 0);

        let mut second = Framebuffer::new(32, 32, Color::BLACK).unwrap();
        let second_stats = renderer.replay(&list, &mut second);
        assert_eq!(first_stats, second_stats);
        assert_eq!(first.pixels(), second.pixels());
        assert_eq!(renderer.allocated_bytes(), retained_bytes);

        let released = renderer.trim_to_budget(0);
        assert_eq!(released, retained_bytes);
        assert_eq!(renderer.allocated_bytes(), 0);
    }

    #[test]
    fn display_list_renderer_exposes_reusable_scratch_lifecycle() {
        let mut renderer = crate::DisplayListRenderer::new();
        assert_eq!(renderer.allocated_bytes(), 0);
        renderer.release();
        assert_eq!(renderer.trim_to_budget(0), 0);
    }

    #[cfg(feature = "gpu-wgpu")]
    #[test]
    fn gpu_triangle_translation_tessellates_paths_and_preserves_command_order() {
        let mut path = Path::new();
        path.move_to(crate::Vector::new(1.0, 1.0))
            .line_to(crate::Vector::new(7.0, 1.0))
            .line_to(crate::Vector::new(7.0, 3.0))
            .line_to(crate::Vector::new(3.0, 3.0))
            .line_to(crate::Vector::new(3.0, 7.0))
            .line_to(crate::Vector::new(1.0, 7.0))
            .close();

        let mut list = DisplayList::new();
        list.fill_rect(Rect::new(0, 0, 1, 1), Color::RED);
        list.fill_path(path, Transform2D::IDENTITY, Color::BLUE, 0.25)
            .unwrap();
        list.fill_rect(Rect::new(7, 7, 1, 1), Color::GREEN);

        let (clear, triangles) = list.gpu_triangles(8, 8).unwrap();
        assert_eq!(clear, crate::gpu::GpuColor::from(Color::TRANSPARENT));
        assert!(triangles.len() > 4);
        assert_eq!(triangles[0].color, crate::gpu::GpuColor::from(Color::RED));
        assert_eq!(triangles[1].color, crate::gpu::GpuColor::from(Color::RED));
        assert!(triangles[2..triangles.len() - 2]
            .iter()
            .all(|triangle| triangle.color == crate::gpu::GpuColor::from(Color::BLUE)));
        assert_eq!(
            triangles[triangles.len() - 2].color,
            crate::gpu::GpuColor::from(Color::GREEN)
        );
        assert_eq!(
            triangles[triangles.len() - 1].color,
            crate::gpu::GpuColor::from(Color::GREEN)
        );
    }

    #[cfg(feature = "gpu-wgpu")]
    #[test]
    fn gpu_triangle_translation_honors_clear_and_clips_paths() {
        let mut path = Path::new();
        path.move_to(crate::Vector::new(0.0, 0.0))
            .line_to(crate::Vector::new(8.0, 0.0))
            .line_to(crate::Vector::new(8.0, 8.0))
            .line_to(crate::Vector::new(4.0, 4.0))
            .line_to(crate::Vector::new(0.0, 8.0))
            .close();

        let mut list = DisplayList::new();
        list.fill_rect(Rect::new(0, 0, 8, 8), Color::RED);
        list.clear_color(Color::GREEN);
        list.push_clip(Rect::new(2, 3, 3, 2));
        list.fill_path(path, Transform2D::IDENTITY, Color::BLUE, 0.25)
            .unwrap();

        let (clear, triangles) = list.gpu_triangles(8, 8).unwrap();
        assert_eq!(clear, crate::gpu::GpuColor::from(Color::GREEN));
        assert!(!triangles.is_empty());
        assert!(triangles.iter().all(|triangle| {
            triangle.color == crate::gpu::GpuColor::from(Color::BLUE)
                && triangle
                    .points
                    .iter()
                    .all(|point| (2.0..=5.0).contains(&point.x) && (3.0..=5.0).contains(&point.y))
        }));
    }

    #[cfg(feature = "gpu-wgpu")]
    #[test]
    fn gpu_translation_clips_rectangle_batches_and_honors_late_clear() {
        let mut list = DisplayList::new();
        list.clear_color(Color::BLUE);
        list.fill_rects(&[Rect::new(0, 0, 8, 8)], Color::RED);
        list.clear_color(Color::GREEN);
        list.push_clip(Rect::new(2, 1, 3, 4));
        list.fill_rects(&[Rect::new(0, 0, 8, 8)], Color::rgba(10, 20, 30, 128));

        let (clear, rectangles) = list.gpu_rect_instances(8, 8).unwrap();
        assert_eq!(clear, crate::gpu::GpuColor::from(Color::GREEN));
        assert_eq!(rectangles.len(), 1);
        assert_eq!(
            rectangles[0].rect,
            crate::gpu::GpuRect::new(2.0, 1.0, 3.0, 4.0)
        );
        assert_eq!(
            rectangles[0].color,
            crate::gpu::GpuColor::from(Color::rgba(10, 20, 30, 128))
        );
    }

    #[cfg(feature = "gpu-wgpu")]
    #[test]
    fn gpu_translation_rejects_commands_not_yet_supported() {
        let mut list = DisplayList::new();
        list.line(Point::new(1, 1), Point::new(5, 5), Color::RED);

        assert_eq!(
            list.gpu_rect_instances(8, 8),
            Err(crate::gpu::GpuRenderError::UnsupportedDisplayListCommand)
        );
    }

    #[cfg(feature = "gpu-wgpu")]
    #[test]
    fn gpu_translation_supports_axis_aligned_vector_rectangle_fills() {
        let mut path = Path::new();
        path.move_to(crate::Vector::new(2.0, 3.0))
            .line_to(crate::Vector::new(7.0, 3.0))
            .line_to(crate::Vector::new(7.0, 8.0))
            .line_to(crate::Vector::new(2.0, 8.0))
            .close();
        let mut list = DisplayList::new();
        list.fill_path(
            path,
            Transform2D::IDENTITY,
            Color::rgba(20, 40, 60, 128),
            0.25,
        )
        .unwrap();

        let (_, rectangles) = list.gpu_rect_instances(10, 10).unwrap();
        assert_eq!(rectangles.len(), 1);
        assert_eq!(
            rectangles[0].rect,
            crate::gpu::GpuRect::new(2.0, 3.0, 5.0, 5.0)
        );
    }

    #[cfg(feature = "gpu-wgpu")]
    #[test]
    fn gpu_translation_preserves_antialiased_path_coverage() {
        let mut path = Path::new();
        path.move_to(crate::Vector::new(1.25, 1.25))
            .line_to(crate::Vector::new(6.25, 1.25))
            .line_to(crate::Vector::new(6.25, 6.25))
            .line_to(crate::Vector::new(1.25, 6.25))
            .close();
        let mut list = DisplayList::new();
        list.fill_path_aa(
            path,
            Transform2D::IDENTITY,
            Color::rgba(40, 120, 220, 200),
            0.2,
        )
        .unwrap();

        let (_, rectangles) = list.gpu_rect_instances(8, 8).unwrap();
        assert!(!rectangles.is_empty());
        assert!(rectangles
            .iter()
            .any(|rectangle| rectangle.color.alpha > 0.0 && rectangle.color.alpha < 1.0));
        assert!(rectangles
            .iter()
            .any(|rectangle| rectangle.color.alpha == 200.0 / 255.0));
        assert!(rectangles
            .iter()
            .any(|rectangle| rectangle.rect.height > 1.0));
        assert!(rectangles
            .iter()
            .all(|rectangle| rectangle.color.red == 40.0 / 255.0
                && rectangle.color.green == 120.0 / 255.0
                && rectangle.color.blue == 220.0 / 255.0));
    }

    #[cfg(feature = "gpu-wgpu")]
    #[test]
    fn gpu_rectangle_translation_reuses_batch_and_antialias_workspace_between_frames() {
        let mut path = Path::new();
        path.move_to(crate::Vector::new(1.25, 1.25))
            .line_to(crate::Vector::new(9.25, 1.25))
            .line_to(crate::Vector::new(9.25, 8.25))
            .line_to(crate::Vector::new(1.25, 8.25))
            .close();

        let mut list = DisplayList::new();
        list.fill_rect(Rect::new(0, 0, 2, 2), Color::RED);
        list.fill_path_aa(
            path,
            Transform2D::IDENTITY,
            Color::rgba(40, 120, 220, 200),
            0.2,
        )
        .unwrap();

        let mut concave_path = Path::new();
        concave_path
            .move_to(crate::Vector::new(1.0, 1.0))
            .line_to(crate::Vector::new(8.0, 1.0))
            .line_to(crate::Vector::new(8.0, 4.0))
            .line_to(crate::Vector::new(4.0, 4.0))
            .line_to(crate::Vector::new(4.0, 8.0))
            .line_to(crate::Vector::new(1.0, 8.0))
            .close();
        list.fill_path(concave_path, Transform2D::IDENTITY, Color::GREEN, 0.2)
            .unwrap();

        let mut rectangles = Vec::new();
        let mut scratch = super::GpuAntialiasScratch::default();
        let first_clear = list
            .gpu_rect_instances_into(12, 12, &mut rectangles, &mut scratch)
            .unwrap();
        assert!(rectangles.len() > 1);

        let first_frame = rectangles.clone();
        let rectangle_capacity = rectangles.capacity();
        let coverage_capacity = scratch.coverage.as_ref().unwrap().pixel_capacity();
        let transformed_geometry_capacity = scratch.transformed_geometry.allocated_bytes();
        let active_capacity = scratch.active_runs.capacity();
        let next_capacity = scratch.next_runs.capacity();
        let edge_capacity = scratch.scanline_edges.capacity();
        let intersection_capacity = scratch.scanline_intersections.capacity();
        let span_capacity = scratch.scanline_spans.capacity();
        let active_span_capacity = scratch.active_spans.capacity();
        let next_span_capacity = scratch.next_spans.capacity();
        assert!(edge_capacity > 0);
        assert!(intersection_capacity > 0);
        assert!(span_capacity > 0);
        assert!(active_span_capacity > 0);
        assert!(next_span_capacity > 0);

        let second_clear = list
            .gpu_rect_instances_into(12, 12, &mut rectangles, &mut scratch)
            .unwrap();

        assert_eq!(second_clear, first_clear);
        assert_eq!(rectangles, first_frame);
        assert_eq!(rectangles.capacity(), rectangle_capacity);
        assert_eq!(
            scratch.coverage.as_ref().unwrap().pixel_capacity(),
            coverage_capacity
        );
        assert_eq!(
            scratch.transformed_geometry.allocated_bytes(),
            transformed_geometry_capacity
        );
        assert_eq!(scratch.active_runs.capacity(), active_capacity);
        assert_eq!(scratch.next_runs.capacity(), next_capacity);
        assert_eq!(scratch.scanline_edges.capacity(), edge_capacity);
        assert_eq!(
            scratch.scanline_intersections.capacity(),
            intersection_capacity
        );
        assert_eq!(scratch.scanline_spans.capacity(), span_capacity);
        assert_eq!(scratch.active_spans.capacity(), active_span_capacity);
        assert_eq!(scratch.next_spans.capacity(), next_span_capacity);
    }

    #[cfg(feature = "gpu-wgpu")]
    #[test]
    fn gpu_triangle_translation_reuses_antialias_workspace_between_frames() {
        let mut path = Path::new();
        path.move_to(crate::Vector::new(1.25, 1.25))
            .line_to(crate::Vector::new(9.25, 1.25))
            .line_to(crate::Vector::new(9.25, 8.25))
            .line_to(crate::Vector::new(1.25, 8.25))
            .close();
        let mut list = DisplayList::new();
        list.fill_path_aa(
            path,
            Transform2D::IDENTITY,
            Color::rgba(40, 120, 220, 200),
            0.2,
        )
        .unwrap();

        let mut triangles = Vec::new();
        let mut tessellation_scratch = crate::gpu_tessellation::TessellationScratch::default();
        let mut antialias_scratch = super::GpuAntialiasScratch::default();

        list.gpu_triangles_into_with_scratch(
            12,
            12,
            &mut triangles,
            &mut tessellation_scratch,
            &mut antialias_scratch,
        )
        .unwrap();
        assert!(!triangles.is_empty());

        let coverage_capacity = antialias_scratch
            .coverage
            .as_ref()
            .unwrap()
            .pixel_capacity();
        let rectangle_capacity = antialias_scratch.coverage_rectangles.capacity();
        let active_capacity = antialias_scratch.active_runs.capacity();
        let next_capacity = antialias_scratch.next_runs.capacity();
        let first_frame = triangles.clone();

        list.gpu_triangles_into_with_scratch(
            12,
            12,
            &mut triangles,
            &mut tessellation_scratch,
            &mut antialias_scratch,
        )
        .unwrap();

        assert_eq!(triangles, first_frame);
        assert_eq!(
            antialias_scratch
                .coverage
                .as_ref()
                .unwrap()
                .pixel_capacity(),
            coverage_capacity
        );
        assert_eq!(
            antialias_scratch.coverage_rectangles.capacity(),
            rectangle_capacity
        );
        assert_eq!(antialias_scratch.active_runs.capacity(), active_capacity);
        assert_eq!(antialias_scratch.next_runs.capacity(), next_capacity);
    }

    #[cfg(feature = "gpu-wgpu")]
    #[test]
    fn gpu_translation_supports_non_zero_antialiased_holes() {
        let mut path = Path::new();
        path.move_to(crate::Vector::new(0.25, 0.25))
            .line_to(crate::Vector::new(7.75, 0.25))
            .line_to(crate::Vector::new(7.75, 7.75))
            .line_to(crate::Vector::new(0.25, 7.75))
            .close();
        // Reverse winding creates a hole under the non-zero fill rule.
        path.move_to(crate::Vector::new(2.0, 2.0))
            .line_to(crate::Vector::new(2.0, 6.0))
            .line_to(crate::Vector::new(6.0, 6.0))
            .line_to(crate::Vector::new(6.0, 2.0))
            .close();

        let mut list = DisplayList::new();
        list.fill_path_non_zero_aa(
            path,
            Transform2D::IDENTITY,
            Color::rgba(30, 180, 90, 220),
            0.2,
        )
        .unwrap();

        let (_, rectangles) = list.gpu_rect_instances(8, 8).unwrap();
        assert!(!rectangles.is_empty());
        assert!(rectangles
            .iter()
            .any(|rectangle| rectangle.color.alpha > 0.0 && rectangle.color.alpha < 1.0));
        assert!(!rectangles.iter().any(|rectangle| {
            rectangle.rect.x <= 3.0
                && rectangle.rect.x + rectangle.rect.width > 3.0
                && rectangle.rect.y <= 3.0
                && rectangle.rect.y + rectangle.rect.height > 3.0
        }));
    }

    #[cfg(feature = "gpu-wgpu")]
    #[test]
    fn gpu_translation_clips_antialiased_paths_to_offset_bounds() {
        let mut path = Path::new();
        path.move_to(crate::Vector::new(0.25, 0.25))
            .line_to(crate::Vector::new(7.75, 0.25))
            .line_to(crate::Vector::new(7.75, 7.75))
            .line_to(crate::Vector::new(0.25, 7.75))
            .close();

        let mut list = DisplayList::new();
        list.push_clip(Rect::new(2, 3, 3, 2));
        list.fill_path_aa(
            path,
            Transform2D::IDENTITY,
            Color::rgba(180, 70, 20, 255),
            0.2,
        )
        .unwrap();

        let (_, rectangles) = list.gpu_rect_instances(8, 8).unwrap();
        assert!(!rectangles.is_empty());
        assert!(rectangles.iter().all(|rectangle| {
            rectangle.rect.x >= 2.0
                && rectangle.rect.y >= 3.0
                && rectangle.rect.x + rectangle.rect.width <= 5.0
                && rectangle.rect.y + rectangle.rect.height <= 5.0
        }));
    }

    #[cfg(feature = "gpu-wgpu")]
    #[test]
    fn gpu_translation_scan_converts_concave_vector_paths() {
        let mut path = Path::new();
        path.move_to(crate::Vector::new(1.0, 1.0))
            .line_to(crate::Vector::new(6.0, 1.0))
            .line_to(crate::Vector::new(6.0, 3.0))
            .line_to(crate::Vector::new(3.0, 3.0))
            .line_to(crate::Vector::new(3.0, 6.0))
            .line_to(crate::Vector::new(1.0, 6.0))
            .close();
        let mut list = DisplayList::new();
        list.fill_path(path, Transform2D::IDENTITY, Color::RED, 0.25)
            .unwrap();

        let (_, rectangles) = list.gpu_rect_instances(8, 8).unwrap();
        assert_eq!(rectangles.len(), 2);
        assert_eq!(
            rectangles[0].rect,
            crate::gpu::GpuRect::new(1.0, 1.0, 5.0, 2.0)
        );
        assert_eq!(
            rectangles[1].rect,
            crate::gpu::GpuRect::new(1.0, 3.0, 2.0, 3.0)
        );
    }

    #[cfg(feature = "gpu-wgpu")]
    #[test]
    fn gpu_translation_preserves_even_odd_holes_in_multiple_contours() {
        let mut path = Path::new();
        path.move_to(crate::Vector::new(1.0, 1.0))
            .line_to(crate::Vector::new(7.0, 1.0))
            .line_to(crate::Vector::new(7.0, 7.0))
            .line_to(crate::Vector::new(1.0, 7.0))
            .close()
            .move_to(crate::Vector::new(3.0, 3.0))
            .line_to(crate::Vector::new(5.0, 3.0))
            .line_to(crate::Vector::new(5.0, 5.0))
            .line_to(crate::Vector::new(3.0, 5.0))
            .close();
        let mut list = DisplayList::new();
        list.fill_path(path, Transform2D::IDENTITY, Color::BLUE, 0.25)
            .unwrap();

        let (_, rectangles) = list.gpu_rect_instances(8, 8).unwrap();
        assert_eq!(rectangles.len(), 4);
        let expected = [
            crate::gpu::GpuRect::new(1.0, 1.0, 6.0, 2.0),
            crate::gpu::GpuRect::new(1.0, 3.0, 2.0, 2.0),
            crate::gpu::GpuRect::new(5.0, 3.0, 2.0, 2.0),
            crate::gpu::GpuRect::new(1.0, 5.0, 6.0, 2.0),
        ];
        for (actual, expected) in rectangles.iter().zip(expected) {
            assert_eq!(actual.rect, expected);
        }
    }

    #[cfg(feature = "gpu-wgpu")]
    #[test]
    fn gpu_translation_scan_converts_self_intersecting_even_odd_paths() {
        let mut path = Path::new();
        path.move_to(crate::Vector::new(1.0, 1.0))
            .line_to(crate::Vector::new(7.0, 7.0))
            .line_to(crate::Vector::new(1.0, 7.0))
            .line_to(crate::Vector::new(7.0, 1.0))
            .close();
        let mut list = DisplayList::new();
        list.fill_path(path, Transform2D::IDENTITY, Color::GREEN, 0.25)
            .unwrap();

        let (_, rectangles) = list.gpu_rect_instances(8, 8).unwrap();
        assert_eq!(rectangles.len(), 5);
        let expected = [
            crate::gpu::GpuRect::new(1.0, 1.0, 5.0, 1.0),
            crate::gpu::GpuRect::new(2.0, 2.0, 3.0, 1.0),
            crate::gpu::GpuRect::new(3.0, 3.0, 1.0, 2.0),
            crate::gpu::GpuRect::new(2.0, 5.0, 3.0, 1.0),
            crate::gpu::GpuRect::new(1.0, 6.0, 5.0, 1.0),
        ];
        for (actual, expected) in rectangles.iter().zip(expected) {
            assert_eq!(actual.rect, expected);
        }
    }

    #[cfg(feature = "gpu-wgpu")]
    #[test]
    fn gpu_translation_respects_non_zero_winding_for_nested_contours() {
        let mut path = Path::new();
        path.move_to(crate::Vector::new(1.0, 1.0))
            .line_to(crate::Vector::new(7.0, 1.0))
            .line_to(crate::Vector::new(7.0, 7.0))
            .line_to(crate::Vector::new(1.0, 7.0))
            .close()
            .move_to(crate::Vector::new(3.0, 3.0))
            .line_to(crate::Vector::new(5.0, 3.0))
            .line_to(crate::Vector::new(5.0, 5.0))
            .line_to(crate::Vector::new(3.0, 5.0))
            .close();
        let mut list = DisplayList::new();
        list.fill_path_non_zero(path, Transform2D::IDENTITY, Color::GREEN, 0.25)
            .unwrap();

        let (_, rectangles) = list.gpu_rect_instances(8, 8).unwrap();
        assert_eq!(rectangles.len(), 1);
        assert_eq!(
            rectangles[0].rect,
            crate::gpu::GpuRect::new(1.0, 1.0, 6.0, 6.0)
        );
    }

    #[cfg(feature = "gpu-wgpu")]
    #[test]
    fn gpu_translation_supports_identity_rectangles_and_clipped_axis_lines() {
        let mut list = DisplayList::new();
        list.fill_rect(Rect::new(1, 2, 4, 3), Color::RED);
        list.line(Point::new(-3, 5), Point::new(4, 5), Color::BLUE);
        list.push_clip(Rect::new(2, 0, 3, 8));
        list.line(Point::new(3, 1), Point::new(3, 6), Color::GREEN);

        let (_, rectangles) = list.gpu_rect_instances(8, 8).unwrap();
        assert_eq!(rectangles.len(), 3);
        assert_eq!(
            rectangles[0].rect,
            crate::gpu::GpuRect::new(1.0, 2.0, 4.0, 3.0)
        );
        assert_eq!(
            rectangles[1].rect,
            crate::gpu::GpuRect::new(0.0, 5.0, 5.0, 1.0)
        );
        assert_eq!(
            rectangles[2].rect,
            crate::gpu::GpuRect::new(3.0, 1.0, 1.0, 6.0)
        );
    }

    #[cfg(feature = "gpu-wgpu")]
    #[test]
    fn gpu_mixed_translation_preserves_primitive_order_and_coalesces_runs() {
        let mut list = DisplayList::new();
        list.fill_rect(Rect::new(0, 0, 4, 4), Color::RED);
        list.fill_rect(Rect::new(5, 0, 4, 4), Color::GREEN);
        list.fill_triangle(
            Point::new(1, 6),
            Point::new(7, 6),
            Point::new(4, 11),
            Color::BLUE,
        )
        .unwrap();
        list.fill_rect(Rect::new(8, 8, 2, 2), Color::WHITE);

        let mut rectangles = Vec::new();
        let mut triangles = Vec::new();
        let mut batches = Vec::new();
        let mut tessellation_scratch =
            crate::gpu_tessellation::TessellationScratch::default();
        let mut antialias_scratch = super::GpuAntialiasScratch::default();
        list.gpu_mixed_batches_into(
            16,
            16,
            &mut rectangles,
            &mut triangles,
            &mut batches,
            &mut tessellation_scratch,
            &mut antialias_scratch,
        )
        .unwrap();

        assert_eq!(rectangles.len(), 3);
        assert_eq!(triangles.len(), 1);
        assert_eq!(
            batches,
            [
                crate::gpu::GpuDisplayListBatch::Rectangles { start: 0, count: 2 },
                crate::gpu::GpuDisplayListBatch::Triangles { start: 0, count: 1 },
                crate::gpu::GpuDisplayListBatch::Rectangles { start: 2, count: 1 },
            ]
        );
    }

    #[cfg(feature = "gpu-wgpu")]
    #[test]
    fn gpu_mixed_translation_discards_batches_before_the_last_clear() {
        let mut list = DisplayList::new();
        list.fill_rect(Rect::new(0, 0, 2, 2), Color::RED);
        list.fill_triangle(
            Point::new(1, 1),
            Point::new(6, 1),
            Point::new(3, 6),
            Color::BLUE,
        )
        .unwrap();
        list.clear_color(Color::BLACK);
        list.fill_rect(Rect::new(7, 7, 2, 2), Color::GREEN);

        let mut rectangles = Vec::new();
        let mut triangles = Vec::new();
        let mut batches = Vec::new();
        let mut tessellation_scratch =
            crate::gpu_tessellation::TessellationScratch::default();
        let mut antialias_scratch = super::GpuAntialiasScratch::default();
        let clear = list
            .gpu_mixed_batches_into(
                16,
                16,
                &mut rectangles,
                &mut triangles,
                &mut batches,
                &mut tessellation_scratch,
                &mut antialias_scratch,
            )
            .unwrap();

        assert_eq!(clear, crate::gpu::GpuColor::from(Color::BLACK));
        assert!(triangles.is_empty());
        assert_eq!(rectangles.len(), 1);
        assert_eq!(
            batches,
            [crate::gpu::GpuDisplayListBatch::Rectangles { start: 0, count: 1 }]
        );
    }
}
