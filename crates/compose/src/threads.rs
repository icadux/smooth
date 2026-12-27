//! Threads of light that cross each other and flow. The compositor bends them; once started they
//! cost the program nothing.
use crate::gfx::Gfx;
use crate::glass::{span, ui_color};
use smooth_shapes::color::Color;
use smooth_shapes::Rect;
use std::f32::consts::{PI, TAU};
use std::time::Duration;
use windows::core::*;
use windows::Graphics::{IGeometrySource2D, IGeometrySource2D_Impl};
use windows::Win32::Foundation::E_NOTIMPL;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::{ID2D1Factory, ID2D1Geometry};
use windows::Win32::System::WinRT::Graphics::Direct2D::*;
use windows::UI::Composition::*;
use windows_numerics::{Vector2, Vector3};

/// How many there are.
pub const COUNT: usize = 9;
/// Pieces of a thread, and shapes it goes through until it starts over.
const PIECES: usize = 28;
const SHAPES: usize = 20;
const TIME: Duration = Duration::from_secs(9);

/// Where a thread is at `x`, all 0..=1. `t`: how far the loop has got.
pub fn height(thread: usize, x: f32, t: f32) -> f32 {
    let k = thread as f32 / (COUNT - 1) as f32;
    let swell = (x * PI).sin().max(0.0).powf(1.6);
    // One long wave runs to the right, a shorter one comes towards it.
    let long = (x * TAU * 1.25 + k * 0.9 + 0.4 - t * TAU).sin();
    let short = (x * TAU * 2.1 - k * 1.7 + t * TAU).sin();
    0.5 + 0.46 * (k * 2.0 - 1.0) * swell * (0.78 * long + 0.22 * short)
}
/// From the first colour to the second one.
pub fn color(thread: usize, (from, to): (Color, Color)) -> Color {
    from.mix(to, thread as f32 / (COUNT - 1) as f32).alpha(0.75)
}

#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct Source(ID2D1Geometry);
impl IGeometrySource2D_Impl for Source_Impl {}
impl IGeometrySource2DInterop_Impl for Source_Impl {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> {
        Ok(self.0.clone())
    }
    fn TryGetGeometryUsingFactory(&self, _: Ref<ID2D1Factory>) -> Result<ID2D1Geometry> {
        Err(E_NOTIMPL.into())
    }
}

fn path(gfx: &Gfx, thread: usize, t: f32, (w, h): (f32, f32)) -> Result<CompositionPath> {
    let at = |x: f32| Vector2 { X: x * w, Y: (1.0 - height(thread, x, t)) * h };
    let piece = 1.0 / PIECES as f32;
    // Which way it goes there, over a third of a piece.
    let lean = |x: f32| (at(x + 0.004).Y - at(x - 0.004).Y) / 0.008 * piece / 3.0;
    let third = w * piece / 3.0;
    unsafe {
        let g = gfx.factory.CreatePathGeometry()?;
        let s = g.Open()?;
        s.BeginFigure(at(0.0), D2D1_FIGURE_BEGIN_HOLLOW);
        for i in 0..PIECES {
            let (x0, x1) = (i as f32 * piece, (i + 1) as f32 * piece);
            let (a, b) = (at(x0), at(x1));
            s.AddBezier(&D2D1_BEZIER_SEGMENT { point1: Vector2 { X: a.X + third, Y: a.Y + lean(x0) }, point2: Vector2 { X: b.X - third, Y: b.Y - lean(x1) }, point3: b });
        }
        s.EndFigure(D2D1_FIGURE_END_OPEN);
        s.Close()?;
        CompositionPath::Create(&IGeometrySource2D::from(Source(g.cast()?)))
    }
}

pub struct Threads {
    pub visual: ShapeVisual,
}
impl Threads {
    /// `r` in physical pixels, `width` of a thread too. Without `flow` they stand still.
    pub fn new(gfx: &Gfx, r: Rect, width: f32, colors: (Color, Color), flow: bool) -> Result<Threads> {
        let c = &gfx.compositor;
        let visual = c.CreateShapeVisual()?;
        visual.SetSize(Vector2 { X: r.w, Y: r.h })?;
        visual.SetOffset(Vector3 { X: r.x, Y: r.y, Z: 0.0 })?;
        let linear = c.CreateLinearEasingFunction()?;
        for i in 0..COUNT {
            let first = path(gfx, i, 0.0, (r.w, r.h))?;
            let geo = c.CreatePathGeometryWithPath(&first)?;
            if flow {
                let a = c.CreatePathKeyFrameAnimation()?;
                a.InsertKeyFrame(0.0, &first)?;
                for n in 1..SHAPES {
                    let t = n as f32 / SHAPES as f32;
                    a.InsertKeyFrameWithEasingFunction(t, &path(gfx, i, t, (r.w, r.h))?, &linear)?;
                }
                a.InsertKeyFrameWithEasingFunction(1.0, &first, &linear)?;
                a.SetDuration(span(TIME))?;
                a.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
                geo.StartAnimation(h!("Path"), &a)?;
            }
            let s = c.CreateSpriteShapeWithGeometry(&geo)?;
            s.SetStrokeBrush(&c.CreateColorBrushWithColor(ui_color(color(i, colors)))?)?;
            s.SetStrokeThickness(width)?;
            visual.Shapes()?.Append(&s)?;
        }
        Ok(Threads { visual })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn threads_stay_inside_and_start_over_where_they_ended() {
        for i in 0..COUNT {
            for n in 0..=100 {
                let x = n as f32 / 100.0;
                assert!((height(i, x, 0.0) - height(i, x, 1.0)).abs() < 1e-3);
                for t in 0..20 {
                    assert!((0.02..=0.98).contains(&height(i, x, t as f32 / 20.0)));
                }
            }
            // They meet at both ends.
            assert!((height(i, 0.0, 0.3) - 0.5).abs() < 1e-3 && (height(i, 1.0, 0.3) - 0.5).abs() < 1e-3);
        }
    }
}
