//! Whether walls stand at one height where they meet. Whoever has two walls, or a wall and a place for a new one, asks
//! here and says where they meet; nobody else compares [`Wall::base`].

use frato_geom::DVec2;

use crate::model::Wall;

/// Feet that differ by no more than this are at one height, however small the tolerance of the junctions is, and walls that
/// share no more than this only touch, in mm.
pub(crate) const LEAST: f64 = 1.0;

/// A measured floor continues across the whole junction. The foot of a wall on a rafter does not.
pub fn foot_at(wall: &Wall, at: DVec2) -> f64 {
    if let (Some((a, b)), Some(rise)) = (wall.foot, wall.cross.foot)
        && b.x > a.x
    {
        let along = (wall.end - wall.start).normalize_or_zero();
        let into = match wall.side {
            crate::Side::Left => along.perp(),
            crate::Side::Right => -along.perp(),
        };
        let d = at - wall.start;
        return wall.base
            + a.y
            + (d.dot(along) - a.x) * (b.y - a.y) / (b.x - a.x)
            + d.dot(into) * rise;
    }
    wall.base
}

/// Whether two walls stand at one height at the place where they meet.
pub fn is_one_level(a: &Wall, b: &Wall, at: DVec2, tolerance: f64) -> bool {
    (foot_at(a, at) - foot_at(b, at)).abs() <= tolerance
}

/// How far the feet of walls that make a corner or a tee may differ, by the tolerance of their set.
pub fn at_junction(tolerance: f64) -> f64 {
    tolerance.max(LEAST)
}
