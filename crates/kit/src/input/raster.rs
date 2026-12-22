//! A tiny signed-distance rasteriser for the glyphs: shapes are distance
//! functions in pixel units, coverage is `0.5 - d` clamped (anti-aliased) or
//! `d < 0` at the pixel centre (pixel art, no anti-aliasing).

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rgba(pub [u8; 4]);

impl Rgba {
    pub const fn hex(v: u32) -> Rgba {
        Rgba([(v >> 16) as u8, (v >> 8) as u8, v as u8, 255])
    }
    pub fn scale(self, f: f32) -> Rgba {
        let c = |x: u8| ((x as f32 * f).round().clamp(0.0, 255.0)) as u8;
        Rgba([c(self.0[0]), c(self.0[1]), c(self.0[2]), self.0[3]])
    }
    /// Mix towards white by `f`.
    pub fn lighten(self, f: f32) -> Rgba {
        let c = |x: u8| ((x as f32 + (255.0 - x as f32) * f).round().clamp(0.0, 255.0)) as u8;
        Rgba([c(self.0[0]), c(self.0[1]), c(self.0[2]), self.0[3]])
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Shape {
    Circle {
        cx: f32,
        cy: f32,
        r: f32,
    },
    /// Axis-aligned box with per-corner radii: top-left, top-right, bottom-right, bottom-left.
    RoundRect {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        r: [f32; 4],
    },
    /// A thick line with round caps (radius `r`).
    Segment {
        ax: f32,
        ay: f32,
        bx: f32,
        by: f32,
        r: f32,
    },
    /// A closed polygon (any winding, may be concave).
    Polygon(Vec<(f32, f32)>),
    Union(Vec<Shape>),
    Inter(Box<Shape>, Box<Shape>),
    /// The outline of a shape, `w` wide, centred on its edge.
    Outline(Box<Shape>, f32),
    /// Grow (positive) or shrink (negative) a shape.
    Offset(Box<Shape>, f32),
}

impl Shape {
    pub fn rect(x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> Shape {
        Shape::RoundRect { x0, y0, x1, y1, r: [r; 4] }
    }
    pub fn seg(a: (f32, f32), b: (f32, f32), r: f32) -> Shape {
        Shape::Segment { ax: a.0, ay: a.1, bx: b.0, by: b.1, r }
    }
    pub fn and(self, b: Shape) -> Shape {
        Shape::Inter(Box::new(self), Box::new(b))
    }
    pub fn outline(self, w: f32) -> Shape {
        Shape::Outline(Box::new(self), w)
    }
    pub fn grow(self, d: f32) -> Shape {
        Shape::Offset(Box::new(self), d)
    }

    pub fn sd(&self, x: f32, y: f32) -> f32 {
        match self {
            Shape::Circle { cx, cy, r } => ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() - r,
            Shape::RoundRect { x0, y0, x1, y1, r } => {
                let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
                let (hx, hy) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
                let (px, py) = (x - cx, y - cy);
                // Corner radius by quadrant (y grows downwards).
                let rr = match (px >= 0.0, py >= 0.0) {
                    (false, false) => r[0],
                    (true, false) => r[1],
                    (true, true) => r[2],
                    (false, true) => r[3],
                };
                let rr = rr.min(hx).min(hy).max(0.0);
                let qx = px.abs() - hx + rr;
                let qy = py.abs() - hy + rr;
                (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - rr
            }
            Shape::Segment { ax, ay, bx, by, r } => {
                let (pax, pay) = (x - ax, y - ay);
                let (bax, bay) = (bx - ax, by - ay);
                let len2 = bax * bax + bay * bay;
                let h = if len2 > 0.0 { ((pax * bax + pay * bay) / len2).clamp(0.0, 1.0) } else { 0.0 };
                ((pax - bax * h).powi(2) + (pay - bay * h).powi(2)).sqrt() - r
            }
            Shape::Polygon(v) => {
                if v.is_empty() {
                    return f32::MAX;
                }
                let mut d = f32::MAX;
                let mut inside = false;
                let n = v.len();
                let mut j = n - 1;
                for i in 0..n {
                    let (xi, yi) = v[i];
                    let (xj, yj) = v[j];
                    let (ex, ey) = (xj - xi, yj - yi);
                    let (wx, wy) = (x - xi, y - yi);
                    let len2 = ex * ex + ey * ey;
                    let h = if len2 > 0.0 { ((wx * ex + wy * ey) / len2).clamp(0.0, 1.0) } else { 0.0 };
                    d = d.min((wx - ex * h).powi(2) + (wy - ey * h).powi(2));
                    if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                        inside = !inside;
                    }
                    j = i;
                }
                let d = d.sqrt();
                if inside { -d } else { d }
            }
            Shape::Union(list) => list.iter().map(|s| s.sd(x, y)).fold(f32::MAX, f32::min),
            Shape::Inter(a, b) => a.sd(x, y).max(b.sd(x, y)),
            Shape::Outline(s, w) => s.sd(x, y).abs() - w / 2.0,
            Shape::Offset(s, d) => s.sd(x, y) - d,
        }
    }

    /// A conservative bounding box (x0, y0, x1, y1), for skipping pixels.
    pub fn bounds(&self) -> (f32, f32, f32, f32) {
        match self {
            Shape::Circle { cx, cy, r } => (cx - r, cy - r, cx + r, cy + r),
            Shape::RoundRect { x0, y0, x1, y1, .. } => (*x0, *y0, *x1, *y1),
            Shape::Segment { ax, ay, bx, by, r } => (ax.min(*bx) - r, ay.min(*by) - r, ax.max(*bx) + r, ay.max(*by) + r),
            Shape::Polygon(v) => v.iter().fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, p| (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1))),
            Shape::Union(list) => {
                list.iter().map(|s| s.bounds()).fold((f32::MAX, f32::MAX, f32::MIN, f32::MIN), |b, c| (b.0.min(c.0), b.1.min(c.1), b.2.max(c.2), b.3.max(c.3)))
            }
            Shape::Inter(a, b) => {
                let (p, q) = (a.bounds(), b.bounds());
                (p.0.max(q.0), p.1.max(q.1), p.2.min(q.2), p.3.min(q.3))
            }
            Shape::Outline(s, w) => {
                let b = s.bounds();
                (b.0 - w, b.1 - w, b.2 + w, b.3 + w)
            }
            Shape::Offset(s, d) => {
                let b = s.bounds();
                let d = d.max(0.0);
                (b.0 - d, b.1 - d, b.2 + d, b.3 + d)
            }
        }
    }
}

/// Premultiplied float canvas.
pub(crate) struct Canvas {
    pub w: u32,
    pub h: u32,
    pub pixel_art: bool,
    px: Vec<[f32; 4]>,
}

impl Canvas {
    pub fn new(w: u32, h: u32, pixel_art: bool) -> Canvas {
        Canvas { w, h, pixel_art, px: vec![[0.0; 4]; (w * h) as usize] }
    }

    /// Coverage of a pixel whose centre is `d` pixels from the edge.
    fn coverage(&self, d: f32) -> f32 {
        if self.pixel_art { if d < 0.0 { 1.0 } else { 0.0 } } else { (0.5 - d).clamp(0.0, 1.0) }
    }

    pub fn fill(&mut self, shape: &Shape, color: Rgba) {
        self.fill_alpha(shape, color, 1.0)
    }

    pub fn fill_alpha(&mut self, shape: &Shape, color: Rgba, alpha: f32) {
        let (bx0, by0, bx1, by1) = shape.bounds();
        let x0 = (bx0 - 1.0).floor().max(0.0) as u32;
        let y0 = (by0 - 1.0).floor().max(0.0) as u32;
        let x1 = ((bx1 + 1.0).ceil().max(0.0) as u32).min(self.w);
        let y1 = ((by1 + 1.0).ceil().max(0.0) as u32).min(self.h);
        let a = color.0[3] as f32 / 255.0 * alpha;
        let c = [color.0[0] as f32 / 255.0 * a, color.0[1] as f32 / 255.0 * a, color.0[2] as f32 / 255.0 * a, a];
        for y in y0..y1 {
            for x in x0..x1 {
                let cov = self.coverage(shape.sd(x as f32 + 0.5, y as f32 + 0.5));
                if cov <= 0.0 {
                    continue;
                }
                let p = &mut self.px[(y * self.w + x) as usize];
                let k = 1.0 - c[3] * cov;
                for i in 0..4 {
                    p[i] = c[i] * cov + p[i] * k;
                }
            }
        }
    }

    /// Fill single pixels (bitmap font in pixel-art mode).
    pub fn set_pixel(&mut self, x: i32, y: i32, color: Rgba) {
        if x < 0 || y < 0 || x as u32 >= self.w || y as u32 >= self.h {
            return;
        }
        let a = color.0[3] as f32 / 255.0;
        let p = &mut self.px[(y as u32 * self.w + x as u32) as usize];
        let c = [color.0[0] as f32 / 255.0 * a, color.0[1] as f32 / 255.0 * a, color.0[2] as f32 / 255.0 * a, a];
        for i in 0..4 {
            p[i] = c[i] + p[i] * (1.0 - a);
        }
    }

    /// Straight-alpha RGBA8.
    pub fn into_rgba8(self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.px.len() * 4);
        for p in self.px {
            let a = p[3].clamp(0.0, 1.0);
            if a <= 0.0 {
                out.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            for c in &p[..3] {
                out.push(((c / a).clamp(0.0, 1.0) * 255.0).round() as u8);
            }
            out.push((a * 255.0).round() as u8);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances() {
        let c = Shape::Circle { cx: 0.0, cy: 0.0, r: 2.0 };
        assert!((c.sd(3.0, 0.0) - 1.0).abs() < 1e-6);
        let r = Shape::rect(0.0, 0.0, 4.0, 2.0, 0.0);
        assert!((r.sd(2.0, 1.0) + 1.0).abs() < 1e-6);
        assert!((r.sd(5.0, 1.0) - 1.0).abs() < 1e-6);
        let p = Shape::Polygon(vec![(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)]);
        assert!((p.sd(2.0, 2.0) + 2.0).abs() < 1e-6);
        assert!((p.sd(6.0, 2.0) - 2.0).abs() < 1e-6);
        let s = Shape::seg((0.0, 0.0), (4.0, 0.0), 1.0);
        assert!((s.sd(2.0, 3.0) - 2.0).abs() < 1e-6);
    }

    #[test]
    fn pixel_art_has_no_partial_alpha() {
        let mut c = Canvas::new(9, 9, true);
        c.fill(&Shape::Circle { cx: 4.5, cy: 4.5, r: 3.7 }, Rgba::hex(0x40a040));
        let px = c.into_rgba8();
        assert!(px.chunks(4).all(|p| p[3] == 0 || p[3] == 255));
        // Symmetric around the centre.
        for y in 0..9 {
            for x in 0..9 {
                assert_eq!(px[(y * 9 + x) * 4 + 3], px[(y * 9 + (8 - x)) * 4 + 3]);
            }
        }
    }
}
