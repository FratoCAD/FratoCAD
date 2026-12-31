//! Small exact helpers on points, lines and rays shared by snapping, locks and measuring.

use frato_geom::DVec3;

use crate::camera::Ray;

/// The point of segment `a..b` nearest to a ray, and its parameter on the segment (0..1).
pub fn closest_on_segment_to_ray(ray: &Ray, a: DVec3, b: DVec3) -> (DVec3, f64) {
    let e = b - a;
    let ee = e.dot(e);
    if ee < 1e-18 {
        return (a, 0.0);
    }
    match line_ray_parameter(ray, a, e) {
        Some(t) => {
            let t = t.clamp(0.0, 1.0);
            (a + e * t, t)
        }
        // Parallel to the ray: any point is as near as any other.
        None => (a + e * 0.5, 0.5),
    }
}

/// The point of the infinite line through `origin` with direction `dir` nearest to a ray.
/// `None` when the line is parallel to the ray.
pub fn closest_on_line_to_ray(ray: &Ray, origin: DVec3, dir: DVec3) -> Option<DVec3> {
    let t = line_ray_parameter(ray, origin, dir)?;
    Some(origin + dir * t)
}

/// Parameter t of the point `a + t e` on the line that is nearest to the ray.
fn line_ray_parameter(ray: &Ray, a: DVec3, e: DVec3) -> Option<f64> {
    // Minimise |a + t e - (o + s d)|^2 over t and s, d a unit vector.
    let w = a - ray.origin;
    let ee = e.dot(e);
    let ed = e.dot(ray.dir);
    let denominator = ee - ed * ed;
    if denominator.abs() < 1e-12 * ee {
        return None;
    }
    Some((ed * w.dot(ray.dir) - w.dot(e)) / denominator)
}

/// The nearest points of two segments (the first on `p1..q1`, the second on `p2..q2`).
pub fn closest_between_segments(p1: DVec3, q1: DVec3, p2: DVec3, q2: DVec3) -> (DVec3, DVec3) {
    let (d1, d2, r) = (q1 - p1, q2 - p2, p1 - p2);
    let (a, e, f) = (d1.dot(d1), d2.dot(d2), d2.dot(r));
    let eps = 1e-18;
    let (s, t);
    if a <= eps && e <= eps {
        return (p1, p2);
    }
    if a <= eps {
        s = 0.0;
        t = (f / e).clamp(0.0, 1.0);
    } else {
        let c = d1.dot(r);
        if e <= eps {
            t = 0.0;
            s = (-c / a).clamp(0.0, 1.0);
        } else {
            let b = d1.dot(d2);
            let denominator = a * e - b * b;
            let mut s0 = if denominator > 1e-12 * a * e {
                ((b * f - c * e) / denominator).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut t0 = (b * s0 + f) / e;
            if t0 < 0.0 {
                t0 = 0.0;
                s0 = (-c / a).clamp(0.0, 1.0);
            } else if t0 > 1.0 {
                t0 = 1.0;
                s0 = ((b - c) / a).clamp(0.0, 1.0);
            }
            s = s0;
            t = t0;
        }
    }
    (p1 + d1 * s, p2 + d2 * t)
}

/// The foot of the perpendicular from `point` on the line through `origin` along `dir` (unit).
pub fn project_on_line(point: DVec3, origin: DVec3, dir: DVec3) -> DVec3 {
    origin + dir * (point - origin).dot(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn down(x: f64, y: f64) -> Ray {
        Ray {
            origin: DVec3::new(x, y, 10.0),
            dir: -DVec3::Z,
        }
    }

    #[test]
    fn nearest_point_of_a_segment_to_a_ray() {
        let (a, b) = (DVec3::new(-5.0, 0.0, 0.0), DVec3::new(5.0, 0.0, 0.0));
        // Straight onto the middle, beyond the far end (clamped), a quarter of the way.
        for (x, expected, t) in [(0.0, 0.0, 0.5), (20.0, 5.0, 1.0), (-2.5, -2.5, 0.25)] {
            let (p, got) = closest_on_segment_to_ray(&down(x, 3.0), a, b);
            assert!(
                (p - DVec3::new(expected, 0.0, 0.0)).length() < 1e-9,
                "x {x}"
            );
            assert!((got - t).abs() < 1e-9);
        }
        // A ray along the segment has no single nearest point but must not give NaN.
        let along = Ray {
            origin: DVec3::new(-10.0, 3.0, 0.0),
            dir: DVec3::X,
        };
        assert!(closest_on_segment_to_ray(&along, a, b).0.is_finite());
    }

    #[test]
    fn nearest_points_of_two_segments() {
        let x = (DVec3::new(-5.0, 0.0, 0.0), DVec3::new(5.0, 0.0, 0.0));
        // (second segment, expected point on the first, expected point on the second)
        let cases = [
            // Crossing above the first: the vertical segment x = 2 from z = 1 to z = 4.
            (
                (DVec3::new(2.0, 0.0, 1.0), DVec3::new(2.0, 0.0, 4.0)),
                2.0,
                DVec3::new(2.0, 0.0, 1.0),
            ),
            // T junction at the end of the vertical one.
            (
                (DVec3::new(-1.0, 0.0, 0.0), DVec3::new(-1.0, 0.0, 3.0)),
                -1.0,
                DVec3::new(-1.0, 0.0, 0.0),
            ),
            // Beyond the end of the first segment: clamped to its end point (5, 0, 0).
            (
                (DVec3::new(9.0, 1.0, -1.0), DVec3::new(9.0, 1.0, 1.0)),
                5.0,
                DVec3::new(9.0, 1.0, 0.0),
            ),
        ];
        for ((p2, q2), x_on_first, on_second) in cases {
            let (c1, c2) = closest_between_segments(x.0, x.1, p2, q2);
            assert!(
                (c1 - DVec3::new(x_on_first, 0.0, 0.0)).length() < 1e-9,
                "{c1:?}"
            );
            assert!((c2 - on_second).length() < 1e-9, "{c2:?}");
        }
    }
}
