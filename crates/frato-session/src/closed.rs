//! Walls, floors and roofs as the plans of a building permit show them where they are cut: each as one body with all
//! its layers and what is between them. The bodies come from the recipes, not from the parts. What is drawn is in
//! `docs/specs/permit-plans.md`, "Closed bodies".

use frato_geom::{Areas, DVec2};
use frato_wall::{Opening, Wall, WallSet, covered};

use crate::floor_plan::FloorPlan;
use crate::floor_plan::Surface;
use crate::wall_plan::{direction, inward};

/// Further than any building reaches, in mm.
const FAR: f64 = 1.0e6;
/// Two places along a wall nearer to each other than this are one, in mm.
const ONE_PLACE: f64 = 0.5;

/// A wall as one body.
pub(crate) struct Body<'a> {
    wall: &'a Wall,
    openings: Vec<&'a Opening>,
    /// Each layer from above.
    layers: Vec<[DVec2; 4]>,
}

/// The walls of a set. Those that cannot be worked out are not there.
pub(crate) fn bodies(set: &WallSet) -> Vec<Body<'_>> {
    let all = covered(set).unwrap_or_default().into_iter();
    let all = all.filter_map(|(id, layers)| {
        Some(Body {
            wall: set.walls.iter().find(|wall| wall.id == id)?,
            openings: set.openings.iter().filter(|own| own.wall == id).collect(),
            layers,
        })
    });
    all.collect()
}

/// The stretches of a line that lie in some areas, as lengths from `at` along `way`, which is a unit vector.
pub(crate) fn stretches(areas: &Areas, at: DVec2, way: DVec2) -> Vec<(f64, f64)> {
    let mut places: Vec<f64> = Vec::new();
    for ring in areas.rings() {
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (from, to) = (way.perp_dot(*a - at), way.perp_dot(*b - at));
            if (from > 0.0) != (to > 0.0) {
                places.push((a.lerp(*b, from / (from - to)) - at).dot(way));
            }
        }
    }
    places.sort_by(f64::total_cmp);
    let pairs = places.as_chunks::<2>().0.iter();
    pairs.map(|[from, to]| (*from, *to)).collect()
}

/// A rectangle by two of its corners.
pub(crate) fn block((x0, x1): (f64, f64), (y0, y1): (f64, f64)) -> [DVec2; 4] {
    [
        DVec2::new(x0, y0),
        DVec2::new(x1, y0),
        DVec2::new(x1, y1),
        DVec2::new(x0, y1),
    ]
}

/// The middle of a wall from above.
pub(crate) fn middle_of(wall: &Wall) -> DVec2 {
    wall.start.midpoint(wall.end) + inward(wall) * wall.thickness() / 2.0
}

/// All below a line of points in the order of X, from `from` to `to`. Beyond its ends the line goes on as it comes there.
fn below(line: &[DVec2], (from, to): (f64, f64)) -> Areas {
    let nexts = line.iter().zip(line.iter().skip(1));
    let slopes: Vec<_> = nexts.filter(|(a, b)| b.x - a.x > 1e-6).collect();
    let height = |x: f64| {
        let own = slopes.iter().find(|(_, end)| x <= end.x);
        own.or(slopes.last()).map_or_else(
            || line.first().map_or(0.0, |at| at.y),
            |(a, b)| a.y + (x - a.x) * (b.y - a.y) / (b.x - a.x),
        )
    };
    let mut ring = vec![DVec2::new(from, -FAR), DVec2::new(from, height(from))];
    ring.extend(line.iter().filter(|at| from < at.x && at.x < to));
    ring.extend([DVec2::new(to, height(to)), DVec2::new(to, -FAR)]);
    ring.reverse();
    Areas::of([ring.as_slice()])
}

impl Body<'_> {
    pub fn wall(&self) -> &Wall {
        self.wall
    }

    /// Its corners from above.
    pub fn corners(&self) -> impl Iterator<Item = DVec2> + '_ {
        self.layers.iter().flatten().copied()
    }

    fn along(&self, at: DVec2) -> f64 {
        (at - self.wall.start).dot(direction(self.wall))
    }

    /// From end to end of a layer.
    fn ends(&self, layer: &[DVec2; 4]) -> (f64, f64) {
        layer.iter().fold((f64::MAX, f64::MIN), |(low, high), at| {
            let at = self.along(*at);
            (low.min(at), high.max(at))
        })
    }

    /// What lies under the upper edge of a layer and what under its lower one, with the length along the wall to the
    /// right and the height in the world up.
    fn edges(&self, index: usize, ends: (f64, f64)) -> (Areas, Areas) {
        let wall = self.wall;
        let (bottom, top) = wall.offsets(index);
        let raised = |by: f64| move |at: &DVec2| DVec2::new(at.x, at.y + wall.base + by);
        let level = [DVec2::Y * wall.height];
        let upper = wall.line_of(index).unwrap_or(&level).iter();
        let upper: Vec<DVec2> = upper.map(raised(-top)).collect();
        let lower = wall.foot.map_or([DVec2::ZERO; 2], |(a, b)| [a, b]);
        let lower = lower.each_ref().map(raised(bottom));
        (below(&upper, ends), below(&lower, ends))
    }

    fn holes(&self) -> Areas {
        let holes = self.openings.iter().map(|own| {
            let low = self.wall.base + own.sill;
            block(
                (own.position, own.position + own.width),
                (low, low + own.height),
            )
        });
        let holes: Vec<[DVec2; 4]> = holes.collect();
        Areas::of(holes.iter().map(|ring| ring.as_slice()))
    }

    /// Its layers from above, each only so far along the wall as `of` has something at this height.
    fn seen_from_top(&self, height: f64, of: impl Fn(&Areas, &Areas) -> Areas) -> Areas {
        let way = direction(self.wall);
        let out = way.perp();
        let mut rings: Vec<Vec<DVec2>> = Vec::new();
        for (index, layer) in self.layers.iter().enumerate() {
            let ends = self.ends(layer);
            let (upper, lower) = self.edges(index, ends);
            let own = Areas::of([layer.as_slice()]);
            let pieces = stretches(&of(&upper, &lower), DVec2::Y * height, DVec2::X);
            for (from, to) in pieces.into_iter().filter(|(a, b)| b - a > ONE_PLACE) {
                // The slanting end of a layer in a corner stays as it is.
                let from = if from < ends.0 + ONE_PLACE {
                    -FAR
                } else {
                    from
                };
                let to = if to > ends.1 - ONE_PLACE { FAR } else { to };
                let strip = block((from, to), (-FAR, FAR));
                let strip = strip.map(|at| self.wall.start + way * at.x + out * at.y);
                rings.extend(own.within(&Areas::of([strip.as_slice()])).rings());
            }
        }
        Areas::of(rings.iter().map(Vec::as_slice))
    }

    /// What a level cut at this height goes through.
    pub fn cut_at(&self, height: f64) -> Areas {
        let holes = self.holes();
        self.seen_from_top(height, |upper, lower| upper.without(lower).without(&holes))
    }

    /// What ends below this height.
    pub fn below(&self, height: f64) -> Areas {
        let whole = self.seen_from_top(-FAR / 2.0, |upper, _| upper.clone());
        whole.without(&self.seen_from_top(height, |upper, _| upper.clone()))
    }

    /// What begins over this height.
    pub fn over(&self, height: f64) -> Areas {
        self.seen_from_top(height, |_, lower| lower.clone())
    }

    /// What a plumb cut goes through, with the length along it to the right and the height up.
    fn cut_plumb(&self, cut: &Cut) -> Areas {
        let holes = self.holes();
        let (mut rings, mut gaps): (Vec<Vec<DVec2>>, Vec<Vec<DVec2>>) = Default::default();
        for (index, layer) in self.layers.iter().enumerate() {
            let own = Areas::of([layer.as_slice()]);
            for (from, to) in stretches(&own, cut.at, cut.way) {
                let [a, b] = [from, to].map(|along| self.along(cut.at + cut.way * along));
                let (low, high) = (a.min(b), a.max(b));
                if high - low < ONE_PLACE {
                    let (upper, lower) = self.edges(index, (low - 1.0, high + 1.0));
                    let solid = upper.without(&lower).without(&holes);
                    let up = stretches(&solid, DVec2::X * low.midpoint(high), DVec2::Y);
                    rings.extend(up.into_iter().map(|up| block((from, to), up).to_vec()));
                    continue;
                }
                let (upper, lower) = self.edges(index, (low, high));
                let solid = upper.without(&lower).without(&holes);
                let place = |at: &DVec2| {
                    let share = (at.x - a) / (b - a);
                    DVec2::new(from + (to - from) * share, at.y)
                };
                // A ring around a hole runs the other way round.
                let (own, open): (Vec<_>, Vec<_>) = solid.rings().into_iter().partition(|ring| {
                    let first = ring.first().copied().unwrap_or_default();
                    let sides = ring.iter().zip(ring.iter().skip(1));
                    sides
                        .map(|(a, b)| (*a - first).perp_dot(*b - first))
                        .sum::<f64>()
                        > 0.0
                });
                rings.extend(own.iter().map(|ring| ring.iter().map(place).collect()));
                gaps.extend(open.iter().map(|ring| ring.iter().map(place).collect()));
            }
        }
        // The layers have the same openings.
        let areas = |rings: &[Vec<DVec2>]| Areas::of(rings.iter().map(Vec::as_slice));
        areas(&rings).without(&areas(&gaps))
    }

    /// The faces of the wall at its openings with a sill, which one sees under a window from above.
    pub fn sills(&self, height: f64) -> Vec<[DVec2; 2]> {
        let (way, out) = (direction(self.wall), inward(self.wall));
        let is_cut = |own: &&&Opening| {
            let low = self.wall.base + own.sill;
            own.sill > ONE_PLACE && low < height && height < low + own.height
        };
        let cut = self.openings.iter().filter(is_cut);
        let faces = cut.flat_map(|own| {
            [0.0, self.wall.thickness()].map(|deep| {
                [own.position, own.position + own.width]
                    .map(|along| self.wall.start + way * along + out * deep)
            })
        });
        faces.collect()
    }
}

/// A plumb cut through the house: a place on it and the way it runs in the picture, to the right.
pub(crate) struct Cut {
    pub at: DVec2,
    pub way: DVec2,
}

/// A part of a roof with one slope, as a body.
pub(crate) struct Sloping {
    /// From above, without what stands in it.
    pub area: Areas,
    /// A place on the surface, over which `up` lies and under which `deep`, both plumb.
    pub place: DVec2,
    pub height: f64,
    /// How much the surface rises for each millimetre in plan.
    pub rise: DVec2,
    pub up: f64,
    pub deep: f64,
    /// Under that the layers inside, which end at the walls.
    pub lining: f64,
    pub ceiling: Option<(f64, f64)>,
}

impl Cut {
    /// Everything the cut goes through, put together to one area, with the length along it from `at` to the right and the
    /// height up. `buildings` are the areas in which the walls that belong together stand.
    pub fn through<'a>(
        &self,
        walls: impl IntoIterator<Item = &'a Body<'a>>,
        floors: &[&FloorPlan],
        roofs: &[Sloping],
        buildings: &[Areas],
    ) -> Areas {
        let mut all = Areas::default();
        // From the first to the last wall of each building.
        let mut insides = vec![(f64::MAX, f64::MIN); buildings.len()];
        for body in walls {
            let own = body.cut_plumb(self);
            let Some((low, high)) = own.bounds() else {
                continue;
            };
            let middle = middle_of(body.wall);
            let mut of = insides.iter_mut().zip(buildings);
            if let Some((inside, _)) = of.find(|(_, area)| area.contains(middle)) {
                *inside = (inside.0.min(low.x), inside.1.max(high.x));
            }
            all = all.with(&own);
        }
        let mut rings: Vec<Vec<DVec2>> = Vec::new();
        for floor in floors {
            let openings: Vec<[DVec2; 4]> = floor
                .openings
                .iter()
                .map(|own| {
                    let along = own.along.normalize_or(DVec2::X);
                    let (length, width) = (own.length / 2.0, own.width / 2.0);
                    block((-length, length), (-width, width))
                        .map(|at| own.middle + along * at.x + along.perp() * at.y)
                })
                .collect();
            let openings = Areas::of(openings.iter().map(|ring| ring.as_slice()));
            let area = Areas::of([floor.corners.as_slice()]).without(&openings);
            let point = |x: f64, face| DVec2::new(x, floor.height_at(face, self.at + self.way * x));
            for (from, to) in stretches(&area, self.at, self.way) {
                rings.push(vec![
                    point(from, Surface::Ceiling),
                    point(to, Surface::Ceiling),
                    point(to, Surface::Top),
                    point(from, Surface::Top),
                ]);
            }
        }
        for own in roofs {
            let height =
                |along: f64| own.height + (self.at + self.way * along - own.place).dot(own.rise);
            let band = |(from, to): (f64, f64), over: f64, under: f64| {
                let (a, b) = (height(from), height(to));
                vec![
                    DVec2::new(from, a - under),
                    DVec2::new(to, b - under),
                    DVec2::new(to, b + over),
                    DVec2::new(from, a + over),
                ]
            };
            // It belongs to the building that most of it lies over.
            let shares = insides.iter().zip(buildings);
            let shares = shares.map(|(inside, area)| (*inside, own.area.within(area).area()));
            let most = shares.max_by(|a, b| a.1.total_cmp(&b.1));
            let most = most.filter(|(_, share)| *share > 0.0);
            let inside = most.map_or((f64::MAX, f64::MIN), |(inside, _)| inside);
            for (from, to) in stretches(&own.area, self.at, self.way) {
                rings.push(band((from, to), own.up, own.deep));
                let within = (from.max(inside.0), to.min(inside.1));
                if within.0 >= within.1 {
                    continue;
                }
                let clear = |x| height(x) - own.deep - own.lining;
                if let Some((c, top)) = own.ceiling {
                    // Split at both intersections, so the two faces need not bend at the same station.
                    let (a, b) = within;
                    let mut points = vec![a, b];
                    let rise = own.rise.dot(self.way);
                    let depth = (top - c) * own.rise.length().hypot(1.0);
                    if rise.abs() > 1e-10 {
                        for z in [c, top - depth] {
                            let x = a + (z - clear(a)) / rise;
                            if x > a && x < b {
                                points.push(x);
                            }
                        }
                    }
                    points.sort_by(f64::total_cmp);
                    let low = |x| DVec2::new(x, clear(x).min(c));
                    let high = |x| DVec2::new(x, (clear(x) + depth).min(top));
                    let mut ring: Vec<_> = points.iter().copied().map(low).collect();
                    ring.extend(points.iter().copied().rev().map(high));
                    rings.push(ring);
                } else if own.lining > 0.0 {
                    rings.push(band(within, 0.0, own.deep + own.lining));
                }
            }
        }
        all.with(&Areas::of(rings.iter().map(Vec::as_slice)))
    }
}

#[cfg(test)]
mod tests {
    use frato_wall::{Layer, OpeningId, Side, WallId};

    use super::*;

    /// A wall 6 m long, 200 thick, 1000 high at its start, 3000 at 4 m and 2000 at its end, with a window from 1000 to
    /// 2000 along it, its sill at 500 and 600 high, so up to 1100.
    fn gable() -> WallSet {
        let layers = vec![Layer::framing(200.0)];
        let (start, end) = (DVec2::ZERO, DVec2::new(6000.0, 0.0));
        let mut wall = Wall::new(WallId(1), start, end, 1000.0, Side::Left, layers);
        wall.line = [(0.0, 1000.0), (4000.0, 3000.0), (6000.0, 2000.0)]
            .map(|(along, height)| DVec2::new(along, height))
            .to_vec();
        let window = Opening::window(OpeningId(1), WallId(1), 1000.0, 1000.0, 600.0, 500.0);
        WallSet {
            walls: vec![wall],
            openings: vec![window],
            ..WallSet::default()
        }
    }

    #[test]
    fn a_wall_is_one_body_with_its_openings_and_its_slanting_edge() {
        let set = gable();
        let bodies = bodies(&set);
        let body = bodies.first().unwrap();
        // At 1050 the wall begins 100 from its start, where it is that high, and the window takes 1000 of it: 4900 are
        // cut, 100 lie below.
        let is = |area: &Areas, length: f64| (area.area() - length * 200.0).abs() < 200.0;
        assert!(
            is(&body.cut_at(1050.0), 4900.0),
            "{:?}",
            body.cut_at(1050.0)
        );
        assert!(is(&body.below(1050.0), 100.0), "{:?}", body.below(1050.0));
        // Over the window nothing is taken out: the wall is 1500 high from 1000 along it.
        assert!(is(&body.cut_at(1500.0), 5000.0));

        // Plumb across at 1500 along the wall it is 1750 high, less the 600 of the window, and at 5000, behind the highest
        // place, 2500. Lengthwise it has the area of two trapezia, 4000 · (1000 + 3000) / 2 and 2000 · (3000 + 2000) / 2,
        // less the window.
        for (way, at, area) in [
            (DVec2::Y, DVec2::new(1500.0, 0.0), 200.0 * (1750.0 - 600.0)),
            (DVec2::Y, DVec2::new(5000.0, 0.0), 200.0 * 2500.0),
            (DVec2::NEG_X, DVec2::new(0.0, 100.0), 13.0e6 - 6.0e5),
        ] {
            let cut = Cut { at, way };
            let found = cut.through(&bodies, &[], &[], &[]).area();
            assert!((found - area).abs() < 500.0, "{way}: {found} {area}");
        }
    }
}
