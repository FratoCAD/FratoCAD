//! What stands under a point on the plan today. A plain point at a cut does not name its maker;
//! after a recut the old station may have no edge there any more.

use frato_command::Message;
use frato_drawing::{PlanInput, SeenEdge};
use frato_geom::{DVec2, DVec3};
use frato_timber::{ElementId, Model};

use super::anchor::{On, Scene};
use super::own::{Dimension, Kind};
use super::shortened::Ways;
use crate::tied::Place;

/// A point stands on what is no farther from it along the dimension, in mm.
const THERE: f64 = 0.5;
/// A way of the timber counts if so much of it is measured.
const SHARE: f64 = 1e-6;

/// Where a point of a dimension stands along that.
pub(super) enum Stand {
    /// On an end or a side of the timber, or in the middle between two.
    End,
    /// On a corner or an edge between them, which some cut has made.
    Cut(Counted),
    /// On nothing.
    Nowhere,
}

/// From which end of a timber a point counts.
pub(super) struct Counted {
    pub part: ElementId,
    pub is_end: bool,
    pub by: f64,
}

/// Which end it counts from, if it is measured along the timber. `Err` if it does not count at all: it lies at an end, a
/// side or the middle in every direction that is measured.
fn counted(place: &Place, way: DVec3, model: &Model) -> Option<Result<Option<Counted>, ()>> {
    let (part, from_top, off) = place.off_corner()?;
    let element = model.element(part)?;
    let bounds = element.own_bounds()?;
    let (size, way) = (bounds.max - bounds.min, element.frame.vector_to_local(way));
    let is_free = |off: f64, size: f64, way: f64| {
        way.abs() > SHARE && off.abs() > THERE && (size / 2.0 - off.abs()).abs() > THERE
    };
    let is_along = is_free(off.x, size.x, way.x);
    if !(is_along || is_free(off.y, size.y, way.y) || is_free(off.z, size.z, way.z)) {
        return Some(Err(()));
    }
    // Beyond the end of the timber there is none of its cuts, but the outline of a wall or something else.
    let beyond = if from_top[0] { off.x } else { -off.x };
    Some(Ok((is_along && beyond <= THERE).then(|| Counted {
        part,
        is_end: from_top[0],
        by: off.x.abs(),
    })))
}

/// Whether an edge says where a point is along a way: one of its ends or its middle is there, or it runs square to that.
fn is_mark([a, b]: [DVec2; 2], at: DVec2, along: DVec2) -> bool {
    let marks = [a, b, a.midpoint(b)];
    if marks.iter().any(|mark| mark.distance(at) <= THERE) {
        return true;
    }
    let places = [a, b].map(|end| (end - at).dot(along).abs());
    let [a, b] = [a, b].map(|end| (end - at).dot(along.perp()));
    places.into_iter().all(|off| off <= THERE) && a.min(b) <= THERE && a.max(b) >= -THERE
}

/// What a point stands on. None if it hangs on something else than a place of a timber, or if that is not on the plan.
fn stand(on: &On, ways: Ways, along: DVec2, scene: Scene<'_>) -> Option<Stand> {
    let On::Part(place) = on else { return None };
    let way = ways.right * along.x + ways.up * along.y;
    let Ok(counted) = counted(place, way, scene.model)? else {
        return Some(Stand::End);
    };
    let point = place.now(scene.model)?;
    let id = place.part()?;
    let input = scene.plan.input();
    let part = input.parts.iter().find(|part| part.id == id.0)?;
    let at = ways.flat(point);
    let mut own = part.mesh.edges.iter().flat_map(|line| line.windows(2));
    let is_on_own = own.any(|piece| {
        let mut ends = piece
            .iter()
            .map(|end| ways.flat(part.frame.point_to_world(*end)));
        let ends = ends.next().zip(ends.next());
        ends.is_some_and(|(a, b)| is_mark([a, b], at, along))
    });
    // What is cut open in the view, another timber that ends there, or the outline of a closed wall.
    let lines = if is_on_own {
        Vec::new()
    } else {
        scene.plan.lines_at(scene.view, point)
    };
    let is_on_line = |of_part: bool| {
        let mut lines = lines.iter().filter(|line| line.0 == of_part);
        lines.any(|line| is_mark(line.1, DVec2::ZERO, along))
    };
    let is_at_timber = is_on_own || is_on_line(true) || {
        let drawn = scene.plan.edges_at(scene.view, point).into_iter();
        let mut drawn = drawn.map(|edge| edge.ends.map(|end| ways.flat(end)));
        drawn.any(|edge| is_mark(edge, at, along))
    };
    match counted {
        Some(counted) if is_at_timber => Some(Stand::Cut(counted)),
        // A wall drawn as one body has no cut that could move.
        _ if is_at_timber || is_on_line(false) => Some(Stand::End),
        _ => Some(Stand::Nowhere),
    }
}

/// What each of the measured points of a dimension stands on.
fn stands<'a>(
    own: &'a Dimension,
    ways: Ways,
    scene: Scene<'a>,
) -> impl Iterator<Item = (&'a On, Stand)> {
    let edge = own.edge_now(scene).ok().flatten();
    let edge = edge.map(|edge| edge.map(|at| ways.flat(at)));
    let along = own.way.ways(edge).map(|[along, _]| along);
    let points = own.points.iter().map(|point| &*point.place);
    points.filter_map(move |on| Some((on, stand(on, ways, along?, scene)?)))
}

/// What a dimension comes to by the edges alone, before anybody knows which of them are seen.
pub(super) enum Guess {
    /// Every point stands on an edge of the timber that it hangs on.
    Fast,
    /// A point stands on no edge at all.
    Loose,
    /// It takes the picture to tell, with these parts besides its own.
    Unsure(Vec<u64>),
}

/// The same for several dimensions in one view of a plan. None if there is no such view.
pub(super) fn guesses(
    all: &[&Dimension],
    view: &str,
    input: &PlanInput,
    model: &Model,
) -> Option<Vec<Guess>> {
    let points = |own: &Dimension| {
        let points = own.points.iter().filter_map(|point| match &*point.place {
            On::Part(place) => Some((place.clone(), place.now(model)?)),
            _ => None,
        });
        points.collect::<Vec<_>>()
    };
    let points: Vec<Vec<(Place, DVec3)>> = all.iter().map(|own| points(own)).collect();
    let places: Vec<DVec3> = points.iter().flatten().map(|own| own.1).collect();
    let near = input.near(view, &places)?;
    let ways = Ways {
        right: near.right,
        up: near.up,
    };
    let is_cut = near.is_cut;
    let mut at_places = near.places.into_iter();
    let guess = |(own, points): (&&Dimension, Vec<(Place, DVec3)>)| {
        let own_places = at_places.by_ref().take(points.len());
        let points: Vec<_> = points.into_iter().zip(own_places).collect();
        // One that goes by an edge of its own needs what is seen of that.
        let Some([along, _]) = own.way.ways(None) else {
            let parts = points.into_iter().flat_map(|own| own.1.parts);
            return Guess::Unsure(parts.collect());
        };
        let way = ways.right * along.x + ways.up * along.y;
        let (mut beside, mut is_sure) = (Vec::new(), true);
        for ((place, at), near) in points {
            if !matches!(counted(&place, way, model), Some(Ok(_))) {
                continue;
            }
            let at = ways.flat(at);
            let is_mark =
                |edge: &&SeenEdge| is_mark(edge.ends.map(|end| ways.flat(end)), at, along);
            let mut marks = near.edges.iter().filter(is_mark).peekable();
            if marks.peek().is_none() && !is_cut {
                return Guess::Loose;
            }
            let part = place.part().map(|part| part.0);
            if !marks.any(|edge| Some(edge.part) == part) {
                // Even if no part is there: the outline of a closed wall may be.
                is_sure = false;
                beside.extend(near.parts);
            }
        }
        if is_sure {
            Guess::Fast
        } else {
            Guess::Unsure(beside)
        }
    };
    Some(all.iter().zip(points).map(guess).collect())
}

/// Whether a dimension has a point that stands on nothing.
pub(super) fn is_loose(own: &Kind, ways: Ways, scene: Scene<'_>) -> bool {
    let Kind::Dimension(own) = own else {
        return false;
    };
    stands(own, ways, scene).any(|(_, stand)| matches!(stand, Stand::Nowhere))
}

/// Only advise replacing an old point if we can show the new corner there.
pub(super) fn can_repick(own: &Kind, ways: Ways, scene: Scene<'_>) -> bool {
    let Kind::Dimension(own) = own else {
        return false;
    };
    let toward = ways.right.cross(ways.up);
    stands(own, ways, scene).any(|(on, stand)| {
        let Stand::Cut(counted) = stand else {
            return false;
        };
        let Ok(at) = on.now(scene) else { return false };
        scene
            .cut_at(at, toward)
            .is_some_and(|cut| cut.element == counted.part.0)
    })
}

/// From which ends the points at cuts count, but for those that were there before.
pub(super) fn said_of_cuts(
    own: &Kind,
    before: Option<&Kind>,
    ways: Ways,
    scene: Scene<'_>,
) -> Option<Message> {
    let Kind::Dimension(own) = own else {
        return None;
    };
    let old = before.map(Kind::places).unwrap_or_default();
    let is_new = |on: &On| old.iter().all(|old| ***old != *on);
    let all = stands(own, ways, scene).filter(|(on, _)| is_new(on));
    let mut said: Vec<(String, String)> = Vec::new();
    for (_, stand) in all {
        let Stand::Cut(Counted { part, is_end, by }) = stand else {
            continue;
        };
        let (part, by) = (scene.model.called(part), by.round());
        let (en, de) = if is_end {
            ("end", "Ende")
        } else {
            ("start", "Anfang")
        };
        let one = (
            format!("{by} from the {en} of {part}"),
            format!("{by} vom {de} von {part}"),
        );
        if !said.contains(&one) {
            said.push(one);
        }
    }
    /// So many of them are named.
    const MOST: usize = 4;
    let more = said.len() > MOST;
    said.truncate(MOST);
    let (mut en, mut de): (Vec<String>, Vec<String>) = said.into_iter().unzip();
    if en.is_empty() {
        return None;
    }
    if more {
        en.push("…".to_owned());
        de.push("…".to_owned());
    }
    Some(Message::new(
        format!(
            "A point at a cut is on the timber: {}. If the cut moves, check the point.",
            en.join(", ")
        ),
        format!(
            "Ein Punkt an einer Bearbeitung sitzt am Holz: {}. Verschiebt sich die Bearbeitung, den Punkt prüfen.",
            de.join(", ")
        ),
    ))
}
