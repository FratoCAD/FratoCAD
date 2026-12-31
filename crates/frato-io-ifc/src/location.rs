//! Where the building lies: near the origin or far off in the grid of a country, on the map, and
//! where north is.

use frato_geom::DVec3;

use crate::geometry::{Ctx, items, num};
use crate::model::{ImportedElement, Location, MapPlace};
use crate::p21::Value;

/// Buildings farther from the origin than this (mm) are moved to it.
const FAR: f64 = 1e6;
/// Heights above the sea and the like that are greater than this (mm) are taken away with that.
const HIGH: f64 = 1e5;
/// Without a building or site that says where it is, a corner in whole metres becomes the origin.
const METRE: f64 = 1000.0;

/// Takes the building, or else the site, for the origin if it lies far away.
pub(crate) fn come_near(ctx: &mut Ctx<'_>) {
    for class in ["IFCBUILDING", "IFCSITE"] {
        let p = ctx.p;
        let things = p.entities.values().filter(|e| e.name == class);
        for placement in things.map(|e| e.arg(5)) {
            let there = ctx.placement(placement);
            let is_far = there.is_ok_and(|at| at.origin().abs().max_element() > FAR);
            if is_far && ctx.come_near(placement).is_ok() {
                return;
            }
        }
    }
}

/// Moves the elements near the origin if most of them lie far away: to where the point `known` of
/// another file of the same house already is, if this one lies there too.
pub(crate) fn settle(
    ctx: &Ctx<'_>,
    known: Option<DVec3>,
    elements: &mut [ImportedElement],
) -> Location {
    let before = ctx.near.as_ref().map_or(DVec3::ZERO, |near| near.origin);
    let own = before + corner(elements);
    let known = known.filter(|known| known.distance(own) <= FAR);
    let origin = known.unwrap_or(own);
    let by = origin - before;
    if by != DVec3::ZERO {
        for element in elements {
            if let Ok(frame) = element.frame.moved(-by) {
                element.frame = frame;
            }
        }
    }
    let (north, map) = (ctx.north(), ctx.map(origin));
    Location { origin, north, map }
}

/// The lowest corner of the elements in whole metres, if they lie far away.
fn corner(elements: &[ImportedElement]) -> DVec3 {
    let places: Vec<DVec3> = elements.iter().map(|e| e.frame.origin()).collect();
    let middle = |axis: DVec3| {
        let mut all: Vec<f64> = places.iter().map(|place| place.dot(axis)).collect();
        let half = all.len() / 2;
        if all.is_empty() {
            return 0.0;
        }
        *all.select_nth_unstable_by(half, f64::total_cmp).1
    };
    // One part that lies astray does not count.
    let middle = DVec3::new(middle(DVec3::X), middle(DVec3::Y), middle(DVec3::Z));
    if middle.abs().max_element() <= FAR {
        return DVec3::ZERO;
    }
    let near = places.iter().filter(|p| p.distance(middle) <= FAR);
    let low = near.fold(middle, |low, place| low.min(*place));
    let whole = |low: f64, middle: f64| {
        if middle.abs() > HIGH {
            (low / METRE).floor() * METRE
        } else {
            0.0
        }
    };
    DVec3::new(
        whole(low.x, middle.x),
        whole(low.y, middle.y),
        whole(low.z, middle.z),
    )
}

impl Ctx<'_> {
    /// By which angle north is turned from Y, clockwise seen from above.
    fn north(&self) -> Option<f64> {
        let mut contexts = self.p.entities.values().filter(|e| {
            e.name == "IFCGEOMETRICREPRESENTATIONCONTEXT"
                && !matches!(e.arg(1), Value::Text(kind) if kind == "Plan")
        });
        let direction = contexts.find_map(|e| self.ent_named(e.arg(5), "IFCDIRECTION").ok())?;
        let mut parts = items(direction.arg(0)).iter().map(num);
        let (x, y) = (parts.next()?.ok()?, parts.next()?.ok()?);
        let angle = x.atan2(y);
        (x.hypot(y) > 1e-9 && angle.abs() > 1e-5).then_some(angle)
    }

    /// Where the point `at` of the file lies on the map.
    fn map(&self, at: DVec3) -> Option<MapPlace> {
        let mut entities = self.p.entities.values();
        let e = entities.find(|e| e.name == "IFCMAPCONVERSION")?;
        let system = self.ent_named(e.arg(1), "IFCPROJECTEDCRS").ok();
        let unit = system.and_then(|system| self.ent(system.arg(6)).ok());
        let unit = unit.and_then(|unit| self.millimetres(unit));
        let unit = unit.unwrap_or(self.unit);
        let or = |value: &Value, other: f64| num(value).unwrap_or(other);
        let (x, y) = (or(e.arg(5), 1.0), or(e.arg(6), 0.0));
        let long = x.hypot(y);
        let (x, y) = if long > 1e-9 {
            (x / long, y / long)
        } else {
            (1.0, 0.0)
        };
        // The scale turns the unit of the project into that of the map. Many programs forget that, and
        // no house grows by a tenth on a map.
        let scale = num(e.arg(7)).ok().map(|scale| scale * unit / self.unit);
        let scale = scale.filter(|scale| (0.9..1.1).contains(scale));
        let scale = scale.unwrap_or(1.0);
        Some(MapPlace {
            system: system.map(|s| self.words(s.arg(0))).unwrap_or_default(),
            east: num(e.arg(2)).ok()? * unit + (at.x * x - at.y * y) * scale,
            north: num(e.arg(3)).ok()? * unit + (at.x * y + at.y * x) * scale,
            height: or(e.arg(4), 0.0) * unit + at.z * scale,
        })
    }
}
