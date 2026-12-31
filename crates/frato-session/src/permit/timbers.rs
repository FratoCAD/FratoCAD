//! A building of single timbers, without walls and roofs of the document.

use frato_command::{CommandError, Message};
use frato_drawing::{Dimensions, Drawn, DrawnKind, Marks, PlanInput, PlanView};
use frato_geom::brep::{Curve, Edge, Surface};
use frato_geom::{Aabb, Cut, DVec2, DVec3, Frame, Shape};
use frato_timber::{Element, ElementId, Part, Section};

use super::house::House;
use super::{BEAM, BESIDE, CUT, FLAT, Shared};
use crate::commands::refused;
use crate::doc::Doc;
use crate::engine::Plan;
use crate::ground_plan::{Lie, figures, language_of, treads};
use crate::plan_sheets::Request;
use crate::session::Session;
use crate::sheets::drawing_message;
use crate::stairs::stairs_of;

/// A timber that stands steeper than this is no rafter: the least share of its axis that points up.
const UPRIGHT: f64 = 0.9;
/// A post stands plumb within 1 degree: the least share of its axis that points up.
const PLUMB: f64 = 0.999_847;
/// Places of posts nearer to each other than this are one, in mm.
const ONE_PLACE: f64 = 0.5;

/// The box around an element that lies in these level directions, with places along them.
pub(super) fn box_along(element: &Element, right: DVec2, up: DVec2) -> Option<Aabb> {
    let own = element.own_bounds()?;
    let ends = [own.min, own.max];
    let corners = ends.into_iter().flat_map(|x| {
        let along = ends.map(|y| DVec3::new(x.x, y.y, 0.0));
        along
            .into_iter()
            .flat_map(move |at| ends.map(|z| at.with_z(z.z)))
    });
    Aabb::around(corners.map(|corner| {
        let at = element.frame.point_to_world(corner);
        DVec3::new(at.truncate().dot(right), at.truncate().dot(up), at.z)
    }))
}

/// The axis and the actual points at the sides, in plan coordinates. Combining
/// the width of one corner with the depth of another can put a witness in air.
pub(crate) struct PostSection {
    pub axis: DVec2,
    pub left: DVec2,
    pub right: DVec2,
    pub bottom: f64,
    pub top: f64,
}

impl PostSection {
    fn of(axis: DVec2, points: impl IntoIterator<Item = DVec2>) -> Option<Self> {
        let mut points = points.into_iter();
        let first = points.next()?;
        let mut own = Self {
            axis,
            left: first,
            right: first,
            bottom: first.y,
            top: first.y,
        };
        // At equal width keep the first corner in the timber's own order.
        for point in points {
            if point.x < own.left.x {
                own.left = point;
            }
            if point.x > own.right.x {
                own.right = point;
            }
            own.bottom = own.bottom.min(point.y);
            own.top = own.top.max(point.y);
        }
        Some(own)
    }
}

/// Where the finished edges meet the level plane. The drawing's cut is made
/// on triangles; here we need the edges of the solid, in its own frame.
fn crossings(edge: &Edge, frame: &Frame, level: f64, points: &mut Vec<DVec3>) -> Option<()> {
    let [start, end] = edge.range;
    let height = |p| frame.point_to_world(p).z - level;
    let (arc, x, y) = match &edge.curve {
        Curve::Line { .. } => {
            let a = edge.curve.point(start)?;
            let b = edge.curve.point(end)?;
            let (h, k) = (height(a), height(b));
            if (h < 0.0) != (k < 0.0) {
                points.push(a.lerp(b, h / (h - k)));
            }
            return Some(());
        }
        Curve::Circle { frame, radius } => (frame, *radius, *radius),
        Curve::Ellipse {
            frame,
            radii: [x, y],
        } => (frame, *x, *y),
        Curve::Spline(curve) => {
            // With positive weights the control hull encloses the whole curve.
            let mut heights = curve.points.iter().copied().map(height);
            let away = heights.clone().all(|z| z < -1e-8) || heights.all(|z| z > 1e-8);
            return away.then_some(());
        }
    };
    // h + a cos(t) + b sin(t) = 0. A level edge has its ends on adjoining sides.
    let a = frame.vector_to_world(arc.x()).z * x;
    let b = frame.vector_to_world(arc.y()).z * y;
    let h = height(arc.origin());
    let rise = a.hypot(b);
    if rise > 1e-9 && h.abs() <= rise {
        let middle = b.atan2(a);
        let turn = (-h / rise).acos();
        for t in [middle - turn, middle + turn] {
            let t = start + (t - start).rem_euclid(std::f64::consts::TAU);
            if t <= end {
                points.push(edge.curve.point(t)?);
            }
        }
    }
    Some(())
}

/// Prove that the tool misses even the box around the section. A bore
/// in a foot or a cut at the head must not require interpreting the curved
/// edges it makes there. The four corners are in the post's own frame.
fn misses(cut: &Cut, corners: &[DVec3; 4]) -> bool {
    match cut {
        Cut::Trim(plane) => corners.iter().all(|p| plane.signed_distance(*p) < -1e-8),
        Cut::Remove(Shape::Cylinder {
            frame,
            radius,
            height,
        }) => {
            // Use the enclosing square, not the inscribed polygon of a round tool.
            let local = corners.map(|p| frame.point_to_local(p));
            let low = DVec3::new(-radius, -radius, 0.0);
            let high = DVec3::new(*radius, *radius, *height);
            Aabb::around(local).is_some_and(|bounds| {
                (bounds.max - low).min_element() < -1e-8
                    || (high - bounds.min).min_element() < -1e-8
            })
        }
        Cut::Remove(Shape::Body { .. }) => false,
        Cut::Remove(tool) => frato_timber::wood::sides(tool).0.iter().any(|side| {
            corners
                .iter()
                .all(|p| (*p - side.point).dot(side.away) < -1e-8)
        }),
    }
}

/// A cylindrical post can reach its greatest width between edges. Test each
/// such point against the solved cuts, not the box around what used to be there.
fn remains(part: &Part, at: DVec3) -> Option<bool> {
    let (along, length) = match &part.blank {
        Shape::Cylinder { frame, height, .. } => (frame.point_to_local(at).z, *height),
        Shape::Body { .. } => (at.x, part.gross_length()),
        _ => return None,
    };
    if along < 0.0 || along > length {
        return Some(false);
    }
    for cut in &part.cuts {
        let removed = match &cut.cut {
            Cut::Trim(plane) => plane.signed_distance(at) > 1e-8,
            Cut::Remove(Shape::Cylinder {
                frame,
                radius,
                height,
            }) => {
                let p = frame.point_to_local(at);
                (0.0..*height).contains(&p.z) && p.truncate().length() < *radius
            }
            Cut::Remove(tool) => {
                let (planes, exact) = frato_timber::wood::sides(tool);
                if !exact {
                    return None;
                }
                planes
                    .iter()
                    .all(|side| (at - side.point).dot(side.away) > 1e-8)
            }
        };
        if removed {
            return Some(false);
        }
    }
    Some(true)
}

/// A post's own axis and its outermost places at the cut. No intersection
/// and a body that could not be measured must not give the same answer.
pub(crate) fn section_at(
    session: &Session,
    id: ElementId,
    post: &Element,
    level: f64,
    right: DVec2,
    up: DVec2,
) -> Result<Option<PostSection>, Message> {
    let missing = || {
        let name = session.history.state().model.called(id);
        Message::new(
            format!(
                "The finished section of {name} is not known here. The post dimensions are left out."
            ),
            format!(
                "Der fertige Querschnitt von {name} ist hier nicht bekannt. Die Pfostenmaße entfallen."
            ),
        )
    };
    let along = post.frame.x();
    let flat = |p: DVec3| DVec2::new(p.truncate().dot(right), p.truncate().dot(up));
    let place = |y: f64, z: f64| {
        let at = post.frame.point_to_world(DVec3::new(0.0, y, z));
        flat(at + along * ((level - at.z) / along.z))
    };
    let own = post.own_bounds().ok_or_else(missing)?;
    let middle = own.min.midpoint(own.max);
    let axis = place(middle.y, middle.z);
    let round = if let Some(Section::Round { diameter }) = post.section() {
        // The level section of a slightly leaning cylinder is an ellipse.
        let y = place(middle.y + diameter / 2.0, middle.z) - axis;
        let z = place(middle.y, middle.z + diameter / 2.0) - axis;
        let side = |along: DVec2| {
            let at = DVec2::new(y.dot(along), z.dot(along)).normalize_or_zero();
            y * at.x + z * at.y
        };
        let (x, y) = (side(DVec2::X), side(DVec2::Y));
        Some([axis - x, axis + x, axis - y, axis + y])
    } else {
        None
    };
    let plan = session
        .with_engine(|engine| engine.plan().filter(|_| engine.plan_is_current()).cloned())
        .flatten()
        .ok_or_else(missing)?;
    let planned = plan.part(id).ok_or_else(missing)?;
    let part = &planned.part;
    let [a, b] = [own.min, own.max];
    let corners = [
        place(a.y, a.z),
        place(a.y, b.z),
        place(b.y, a.z),
        place(b.y, b.z),
    ];
    let local = |point: DVec2| {
        let world = (right * point.x + up * point.y).extend(level);
        post.frame.point_to_local(world)
    };
    let local_corners = corners.map(local);
    let (start, end) = (-part.extension.0, post.length() + part.extension.1);
    let between_ends = local_corners
        .iter()
        .all(|p| p.x >= start - 1e-8 && p.x <= end + 1e-8);
    if between_ends && part.cuts.iter().all(|cut| misses(&cut.cut, &local_corners)) {
        return Ok(PostSection::of(axis, round.unwrap_or(corners)));
    }

    let body = session
        .with_engine(|engine| engine.boundary(&planned.key))
        .flatten()
        .and_then(Result::ok)
        .ok_or_else(missing)?;
    // A bore is hollow: its face cannot bulge out beyond the edges of the
    // remaining wood. A curved imported body need not have that property.
    for face in &body.faces {
        match &face.surface {
            Surface::Plane(_) => {}
            Surface::Cylinder { .. }
                if !matches!(part.blank, Shape::Body { .. }) || post.profile().is_some() => {}
            _ => return Err(missing()),
        }
    }
    let mut points = Vec::new();
    // At a butt joint both end faces count, even if no edge crosses the plane.
    points.extend(
        body.vertices
            .iter()
            .copied()
            .filter(|p| (post.frame.point_to_world(*p).z - level).abs() < 1e-8),
    );
    for edge in &body.edges {
        crossings(edge, &post.frame, level, &mut points).ok_or_else(missing)?;
    }
    for point in round.into_iter().flatten() {
        let at = local(point);
        if remains(part, at).ok_or_else(missing)? {
            points.push(at);
        }
    }
    let points = points
        .into_iter()
        .map(|p| flat(post.frame.point_to_world(p)));
    Ok(PostSection::of(axis, points)
        .filter(|own| own.right.x > own.left.x + 1e-8 && own.top > own.bottom + 1e-8))
}

/// What a level cut does to the standing timbers of a building.
#[derive(Default)]
pub(super) struct Standing {
    /// The posts it goes through, each from its lowest to its highest place in the cut.
    pub(super) posts: Vec<Result<PostSection, Message>>,
    /// The timbers it goes through that stand neither plumb nor lie level.
    pub(super) leaning: usize,
    /// The posts that start above it.
    higher: usize,
}

/// What is drawn without walls and roofs, such as a hall of single timbers.
pub(super) struct Loose {
    /// The lowest and the highest place of the finished parts.
    pub(super) reach: (f64, f64),
    /// Around each part, in the directions of the plan.
    boxes: Vec<Aabb>,
    /// The upper edges of the timbers that rise, the lower end first.
    pub(super) rising: Vec<(ElementId, [DVec3; 2])>,
}

impl Loose {
    /// Surveyed rafters need not be exactly parallel. Count both sides of
    /// the gable together, but let neither a hip nor a stair set the direction.
    pub(super) fn ridge(&self, lie: Lie, size: DVec2) -> Option<DVec2> {
        let near_top = self.reach.1 - (self.reach.1 - self.reach.0) / 10.0;
        let aligned = 20_f64.to_radians().cos();
        let along = |ridge: DVec2| {
            let (mut length, mut low, mut high) = (0.0, f64::MAX, f64::MIN);
            for (_, [from, to]) in &self.rising {
                let run = (*to - *from).truncate();
                let span = run.length();
                if to.z < near_top || run.perp_dot(ridge).abs() < span * aligned {
                    continue;
                }
                let at = to.truncate().dot(ridge);
                low = low.min(at);
                high = high.max(at);
                length += span;
            }
            (length, if high > low { high - low } else { 0.0 })
        };
        let (x, along_x) = along(lie.right);
        let (y, along_y) = along(lie.up);
        if x > y + 1e-6 && along_x >= size.x / 2.0 {
            Some(lie.right)
        } else if y > x + 1e-6 && along_y >= size.y / 2.0 {
            Some(lie.up)
        } else {
            None
        }
    }

    /// The upper edge of a timber that rises like a rafter.
    fn edge(element: &Element) -> Option<[DVec3; 2]> {
        let along = element.frame.x();
        let is_rising = along.z.abs() > FLAT && along.z.abs() < UPRIGHT;
        element.section().filter(|_| is_rising)?;
        let own = element.own_bounds()?;
        let sides = [own.min.y, own.max.y].into_iter();
        let edges = sides.flat_map(|y| {
            [own.min.z, own.max.z].map(|z| {
                let ends = [own.min.x, own.max.x].map(|x| DVec3::new(x, y, z));
                ends.map(|end| element.frame.point_to_world(end))
            })
        });
        let [from, to] = edges.max_by(|a, b| a[0].z.total_cmp(&b[0].z))?;
        Some(if from.z < to.z {
            [from, to]
        } else {
            [to, from]
        })
    }

    /// The place nearest to the middle where a section runs along none of the timbers, but cuts across them.
    pub(super) fn free(
        &self,
        lie: Lie,
        toward: DVec2,
        middle: DVec2,
        (low, high): (DVec2, DVec2),
    ) -> f64 {
        let place = |at: DVec2| lie.world(at).dot(toward);
        let ends = |a: DVec2, b: DVec2| {
            let (a, b) = (place(a), place(b));
            (a.min(b), a.max(b))
        };
        let taken = self.boxes.iter().filter_map(|own| {
            let (from, to) = ends(own.min.truncate(), own.max.truncate());
            let size = own.size();
            let across = lie.world(size.truncate()).dot(toward.perp()).abs();
            let thick = to - from;
            (thick < BEAM && thick < across.max(size.z)).then_some((from - BESIDE, to + BESIDE))
        });
        let mut taken: Vec<(f64, f64)> = taken.collect();
        taken.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut from, end) = ends(low, high);
        let mut gaps = Vec::new();
        for (enters, leaves) in taken.into_iter().chain([(end, end)]) {
            if enters.min(end) > from {
                gaps.push((from, enters.min(end)));
            }
            from = from.max(leaves);
        }
        let middle = middle.dot(toward);
        let places = gaps.into_iter().map(|(from, to)| middle.clamp(from, to));
        let near = places.min_by(|a, b| (a - middle).abs().total_cmp(&(b - middle).abs()));
        near.unwrap_or(middle)
    }
}

pub(super) fn built_in(doc: &Doc) -> impl Iterator<Item = (ElementId, &Element)> {
    let bought = doc.bought();
    let all = doc.model.elements();
    all.filter(move |(id, _)| doc.is_built(*id, &bought))
}

/// How a building of single timbers lies: as most of them do.
pub(super) fn loose_lie(doc: &Doc) -> Lie {
    let ways = built_in(doc).flat_map(|(_, element)| {
        let size = element.own_bounds().map_or(DVec3::ZERO, |own| own.size());
        let ways = [(element.frame.x(), size.x), (element.frame.y(), size.y)];
        ways.map(|(way, long)| {
            let level = way.truncate();
            (level.normalize_or_zero(), level.length() * long)
        })
    });
    Lie::by(ways.filter(|(way, _)| *way != DVec2::ZERO))
}

impl Session {
    /// What a level cut at this height does to the standing timbers.
    pub(super) fn standing_in(&self, doc: &Doc, level: f64, lie: &Lie) -> Standing {
        let mut all = Standing::default();
        for (id, element) in built_in(doc) {
            let Some(around) = element.section().and_then(|_| element.bounds()) else {
                continue;
            };
            let rise = element.frame.x().z.abs();
            let is_cut = around.min.z < level && level < around.max.z;
            if rise >= PLUMB {
                if is_cut {
                    all.posts.extend(
                        section_at(self, id, element, level, lie.right, lie.up).transpose(),
                    );
                } else if around.min.z >= level {
                    all.higher += 1;
                }
            } else if is_cut && rise > FLAT {
                all.leaning += 1;
            }
        }
        all
    }

    /// A building without any walls or roofs of the program. It lies as most of its timbers do.
    pub(super) fn loose_house<'a>(&self, doc: &'a Doc) -> Option<House<'a>> {
        let lie = loose_lie(doc);
        let placed: Vec<(ElementId, &Element, Aabb)> = built_in(doc)
            .filter_map(|(id, own)| Some((id, own, box_along(own, lie.right, lie.up)?)))
            .collect();
        let boxes: Vec<Aabb> = placed.iter().map(|(_, _, own)| *own).collect();
        let around = boxes.iter().copied().reduce(|a, b| Aabb {
            min: a.min.min(b.min),
            max: a.max.max(b.max),
        })?;
        let is_structural = |element: &Element| {
            element.section().is_some_and(|section| {
                let (a, b) = (section.width(), section.height());
                a.min(b) >= 60.0 && a.max(b) >= 80.0
            })
        };
        // The box of a timber that lies slanting in plan, such as a hip, would cover half a roof.
        let is_along = |own: &Aabb| own.size().truncate().min_element() < BEAM;
        let overhead: Vec<(ElementId, Aabb)> = placed
            .iter()
            .filter(|(_, own, _)| own.frame.x().z.abs() < PLUMB && is_structural(own))
            .filter(|(.., around)| is_along(around))
            .map(|(id, _, own)| (*id, *own))
            .collect();
        let covers = |other: &Aabb, at: DVec3| {
            let flat = lie.flat(at.truncate());
            flat.x >= other.min.x - 30.0
                && flat.x <= other.max.x + 30.0
                && flat.y >= other.min.y - 30.0
                && flat.y <= other.max.y + 30.0
                && other.max.z > at.z + 20.0
        };
        // A brace runs along under one timber. A rafter only crosses the purlins, also those that lie on it.
        let is_brace = |id: ElementId, [from, to]: [DVec3; 2]| {
            let mid = from.midpoint(to);
            overhead
                .iter()
                .any(|(other, own)| *other != id && covers(own, to) && covers(own, mid))
        };
        let rising: Vec<(ElementId, [DVec3; 2])> = placed
            .iter()
            .filter_map(|(id, own, _)| {
                let edge = Loose::edge(own)?;
                (!is_brace(*id, edge)).then_some((*id, edge))
            })
            .collect();
        // A rafter cut plumb or level at its end is not as high as its blank.
        let finished = self.with_engine(|engine| {
            let plan = engine.plan().cloned()?;
            let own = built_in(doc).filter_map(|(id, element)| {
                let done = engine.evaluated(&plan.part(id)?.key)?;
                let points = done.mesh.positions.iter();
                let heights = points.map(|at| element.frame.point_to_world(*at).z);
                heights.fold(None, |reach: Option<(f64, f64)>, at| {
                    let (low, high) = reach.unwrap_or((at, at));
                    Some((low.min(at), high.max(at)))
                })
            });
            own.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        });
        let reach = finished.flatten().unwrap_or((around.min.z, around.max.z));
        Some(House {
            doc,
            lie,
            walls: Vec::new(),
            windows: Vec::new(),
            roofs: Vec::new(),
            slopes: Vec::new(),
            floors: Vec::new(),
            buildings: Vec::new(),
            storeys: Vec::new(),
            flight: None,
            zero: 0.0,
            lowest: reach.0,
            bounds: (around.min.truncate(), around.max.truncate()),
            loose: Some(Loose {
                reach,
                boxes,
                rising,
            }),
        })
    }

    /// The posts of a building of single timbers cut open, with what lies below, and where their axes and their outer
    /// faces are.
    pub(super) fn loose_ground(
        &self,
        plan: &Plan,
        request: &Request,
        shared: &Shared,
        house: &House<'_>,
    ) -> Result<(PlanInput, Vec<Message>), CommandError> {
        let level = house.cut();
        let lie = house.lie;
        let original = self.history.state();
        let stage = request.ground.map(|g| g.stage).unwrap_or_default();
        let projected = original.at_stage(stage);
        let doc = projected.as_ref();
        let Standing {
            posts,
            leaning,
            higher,
        } = self.standing_in(doc, level, &lie);
        let mut ink = crate::building::ink::Ink::default();
        if !original.building.is_empty() && stage == crate::building::Stage::Change {
            ink.posts(
                self,
                &self.plan_scope(&crate::plan_sheets::Scope::All),
                level,
            );
        }
        if posts.is_empty() && leaning == 0 && ink.lines.is_empty() {
            return Err(refused(
                format!(
                    "{}: no post is cut at this height. `overview views=top` draws the building from above.",
                    request.name
                ),
                format!(
                    "{}: In dieser Höhe wird kein Pfosten geschnitten. „übersicht ansichten=oben“ zeichnet den Bau von oben.",
                    request.name
                ),
            ));
        }
        let (parts, mut unbuilt) = self.whole_house(doc, plan, shared, false, stage)?;
        // A shorter overall dimension over just the other posts would be wrong.
        let posts = match posts.into_iter().collect::<Result<Vec<_>, _>>() {
            Ok(posts) => posts,
            Err(note) => {
                unbuilt.push(note);
                Vec::new()
            }
        };
        unbuilt.append(&mut ink.notes);
        let (low, high) = posts.iter().fold((DVec2::MAX, DVec2::MIN), |all, own| {
            (
                all.0.min(DVec2::new(own.left.x, own.bottom)),
                all.1.max(DVec2::new(own.right.x, own.top)),
            )
        });
        let middle = low.midpoint(high);
        // Each side gives the posts of its half. From the inside outwards: the axes, then the outer faces.
        let row = |upright: bool, is_first: bool| {
            let pick = |at: DVec2| if upright { (at.y, at.x) } else { (at.x, at.y) };
            let half = pick(middle).1;
            let axes = posts.iter().map(|own| pick(own.axis));
            let own = axes.filter(|(_, off)| (*off <= half + ONE_PLACE) == is_first);
            let mut own: Vec<f64> = own.map(|(along, _)| along).collect();
            own.sort_by(f64::total_cmp);
            own.dedup_by(|a, b| (*a - *b).abs() < ONE_PLACE);
            own
        };
        let sides = |upright: bool| {
            let (first, other) = (row(upright, true), row(upright, false));
            let is_same = first.len() == other.len()
                && first
                    .iter()
                    .zip(&other)
                    .all(|(a, b)| (a - b).abs() < ONE_PLACE);
            let other = if is_same { Vec::new() } else { other };
            [first, other].map(|own| if own.len() > 1 { vec![own] } else { Vec::new() })
        };
        let [mut below, above] = sides(false);
        let [mut left, right] = sides(true);
        if !posts.is_empty() {
            below.push(vec![low.x, high.x]);
            left.push(vec![low.y, high.y]);
        }
        let mut view = PlanView::section(lie.direction(), DVec3::Z * level, None)
            .map_err(|error| CommandError::Refused(drawing_message(&error)))?;
        view.id = "timbers".to_owned();
        view.name = request.name.clone();
        view.numbers = false;
        view.dimensions = Dimensions::None;
        view.solid_timber = true;
        view.marks = Some(Marks {
            rows: [below, right, above, left],
            ..Marks::default()
        });
        let roof_box = built_in(doc)
            .filter(|(_, element)| element.frame.x().z.abs() < PLUMB)
            .filter_map(|(_, element)| box_along(element, lie.right, lie.up))
            .filter(|own| own.min.z >= level)
            .reduce(|a, b| Aabb {
                min: a.min.min(b.min),
                max: a.max.max(b.max),
            })
            .filter(|own| own.max.x - own.min.x > 1.0 && own.max.y - own.min.y > 1.0);
        if let Some(roof) = roof_box {
            let (r_low, r_high) = (roof.min.truncate(), roof.max.truncate());
            let corners = [
                r_low,
                DVec2::new(r_high.x, r_low.y),
                r_high,
                DVec2::new(r_low.x, r_high.y),
                r_low,
            ];
            let points = corners
                .into_iter()
                .map(|at| lie.world(at).extend(level))
                .collect();
            view.drawn.push(Drawn {
                kind: DrawnKind::Dashed { width: 0.0 },
                points,
            });
        }
        let german = request.german;
        let is_metres = request.permit.is_some_and(|ask| ask.metres);
        let cut = figures(is_metres).length(CUT, language_of(german));
        let mut remark = if german {
            format!("Schnitt {cut} über dem tiefsten Punkt.")
        } else {
            format!("Cut {cut} above the lowest point.")
        };
        if !posts.is_empty() {
            remark += if german {
                " Maße: innen über die Achsen der Pfosten, außen über ihre Außenflächen."
            } else {
                " Dimensions: inside over the axes of the posts, outside over their outer faces."
            };
        }
        remark += &match (leaning, german) {
            (0, _) => String::new(),
            (1, true) => " 1 schräges Holz ist nicht bemaßt.".to_owned(),
            (1, false) => " 1 leaning timber is not measured.".to_owned(),
            (count, true) => format!(" {count} schräge Hölzer sind nicht bemaßt."),
            (count, false) => format!(" {count} leaning timbers are not measured."),
        };
        remark += &match (higher, german) {
            (0, _) => String::new(),
            (1, true) => " 1 Pfosten beginnt über dem Schnitt und fehlt hier.".to_owned(),
            (1, false) => " 1 post starts above the cut and is missing here.".to_owned(),
            (count, true) => format!(" {count} Pfosten beginnen über dem Schnitt und fehlen hier."),
            (count, false) => format!(" {count} posts start above the cut and are missing here."),
        };
        if roof_box.is_some() {
            remark += if german {
                " Gestrichelt: So weit reichen die Hölzer, die ganz über dem Schnitt liegen."
            } else {
                " Dashes: how far the timbers reach that lie wholly above the cut."
            };
        }
        let mut remarks = vec![remark];
        if parts.is_empty() && !ink.lines.is_empty() {
            view.closed = Some(Vec::new());
        }
        remarks.extend(ink.legend(german));
        view.no_hatching = !ink.lines.is_empty();
        view.drawn.extend(ink.lines);
        let input = PlanInput {
            parts,
            views: vec![view],
            remarks,
            ..PlanInput::default()
        };
        Ok((input, unbuilt))
    }

    /// The middle of the flight with the most steps, of the first stair that has one.
    pub(super) fn longest_flight(doc: &Doc) -> Option<DVec2> {
        let plans = doc.constructions.plans();
        let mut stairs = stairs_of(&plans).filter_map(|stair| stair.output().ok());
        stairs.find_map(|output| {
            let steps = treads(&output);
            // Each step belongs to the last flight before it.
            let mut flights: Vec<Vec<DVec2>> = vec![Vec::new(); output.flights.len()];
            for step in &steps {
                let own = output.flights.iter().rposition(|flight| {
                    let away = step.middle - flight.origin().truncate();
                    let way = flight.x().truncate();
                    // The middle of a straight step lies on the axis of its flight.
                    let aside = output.measures.going.max(1.0);
                    away.dot(way) > 0.0 && away.perp_dot(way).abs() < aside
                });
                if let Some(own) = own.and_then(|own| flights.get_mut(own)) {
                    own.push(step.middle);
                }
            }
            let longest = flights.into_iter().max_by_key(Vec::len)?;
            let ends = (longest.first()?, longest.last()?);
            Some(ends.0.midpoint(*ends.1))
        })
    }
}
