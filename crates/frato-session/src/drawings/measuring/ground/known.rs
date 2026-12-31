//! Which wall a straight chain on a ground plan measures, and whether it still
//! reaches the corners. The command and the notices on the sheet ask the same question.

use std::cell::OnceCell;
use std::collections::BTreeMap;

use frato_command::{Language, Message, number};
use frato_drawing::{OwnWay, Sheet, SheetView};
use frato_geom::DVec2;

use super::super::There;
use super::{Row, face_of, is_ground, lie_of, on, sides};
use crate::drawings::anchor::{Anchor, Scene};
use crate::drawings::on_wall::{Along, MEANT, Standing, Walls};
use crate::drawings::own::{Dimension, Kind};
use crate::drawings::seen::Seen;
use crate::drawings::stored::Drawing;
use crate::ground_plan::askew_note;
use crate::rooms::Rooms;
use crate::session::Session;
use crate::wall_lines::Run;

/// Only warn on the sheet when the direction comes from this wall and its
/// measured ends are built corners. A click on a layer is not such a corner.
fn at_corner(place: &Anchor, base: DVec2, walls: &Walls) -> bool {
    let Some((id, None)) = place.on_wall() else {
        return false;
    };
    let Ok(other) = walls.get(id) else {
        return false;
    };
    let ends = [
        (other.wall.start, Along::First),
        (other.wall.end, Along::Last),
    ];
    ends.into_iter().any(|(end, at)| {
        end.distance(base) <= MEANT
            && [false, true]
                .into_iter()
                .filter_map(|outer| face_of(other, outer))
                .any(|face| on(other, face, at) == *place)
    })
}

/// Only a full chain may be extended. A dimension of just a door, or of the
/// clear length on the inside, is complete in its own right.
#[derive(Default)]
pub(super) struct Known {
    pub(super) chains: Vec<There>,
    /// How far an end has moved from its corner, and whether both ends can
    /// be identified well enough to put a notice on the sheet itself.
    pub(super) moved: Option<(f64, bool)>,
}

impl Known {
    pub(super) fn found(&self) -> bool {
        !self.chains.is_empty() || self.moved.is_some()
    }

    fn on_face(
        drawing: &Drawing,
        view: &SheetView,
        scene: Scene<'_>,
        own: &Standing,
        row: &Row,
    ) -> Self {
        let mut known = Self::default();
        for item in drawing.own.iter().filter(|item| item.view == view.key) {
            if let Kind::Dimension(chain) = &item.kind
                && chain.way == OwnWay::Straight
            {
                known.check(item.id, chain, scene, own, row);
            }
        }
        known.chains.sort_by_key(|chain| chain.has_gap);
        known
    }

    fn check(&mut self, id: u64, chain: &Dimension, scene: Scene<'_>, own: &Standing, row: &Row) {
        let Some([a, b]) = chain.edge_now(scene).ok().flatten() else {
            return;
        };
        let Some(along) = (b - a).truncate().try_normalize() else {
            return;
        };
        if along.perp_dot(own.way).abs() * own.wall.length() > MEANT {
            return;
        }
        let Ok(mut points) = chain.points_now(scene) else {
            return;
        };
        let station = |p: DVec2| (p - own.wall.start).dot(own.way);
        points.sort_by(|(_, a), (_, b)| station(a.truncate()).total_cmp(&station(b.truncate())));
        let [(first, start), middle @ .., (last, end)] = points.as_slice() else {
            return;
        };
        let [Some(from), Some(to)] = [row.wanted.stops.first(), row.wanted.stops.last()] else {
            return;
        };
        let (Ok(from), Ok(to)) = (from.place.now(scene), to.place.now(scene)) else {
            return;
        };
        let off = start
            .truncate()
            .distance(from.truncate())
            .max(end.truncate().distance(to.truncate()));
        let by_wall = chain.edge.as_ref() == Some(&row.edge);
        let has_gap = chain
            .points
            .iter()
            .any(|point| point.number > chain.points.len());
        if off > MEANT {
            // A dropped end leaves a jamb at the end of the chain. Never restore it.
            if !by_wall {
                return;
            }
            let jamb = |place: &Anchor| {
                place
                    .on_wall()
                    .is_some_and(|(wall, opening)| wall == own.wall.id.0 && opening.is_some())
            };
            if !jamb(&first.place) && !jamb(&last.place) {
                let certain = !has_gap
                    && !row.short
                    && !chain.overall
                    && points.len() == chain.points.len()
                    && scene.origins.walls.as_ref().is_some_and(|walls| {
                        at_corner(&first.place, own.wall.start, walls)
                            && at_corner(&last.place, own.wall.end, walls)
                    })
                    && middle.iter().all(|(point, _)| jamb(&point.place));
                if self
                    .moved
                    .is_none_or(|(by, sure)| (certain && !sure) || (certain == sure && off > by))
                {
                    self.moved = Some((off, certain));
                }
                return;
            }
        }
        let points = points
            .into_iter()
            .map(|(point, at)| (point.number, station(at.truncate())))
            .collect();
        self.chains.push(There {
            id,
            is_up: false,
            points,
            stored: chain.points.len(),
            has_gap,
            can_split: false,
            is_overall: chain.overall,
        });
    }
}

/// A partition can have its chain on either face. Keep that face, even if the
/// larger room is now on the other side.
pub(super) fn existing(
    drawing: &Drawing,
    view: &SheetView,
    scene: Scene<'_>,
    own: &Standing,
    rooms: &Rooms,
) -> Option<(Row, Known)> {
    let walls = scene.origins.walls.as_ref()?;
    let sides = sides(own, rooms);
    let (outer, between) = sides.unwrap_or((true, false));
    let check = |outer| {
        let row = Row::along(own, walls, view, rooms, outer, between)?;
        if sides.is_none() && !row.short {
            return None;
        }
        let known = Known::on_face(drawing, view, scene, own, &row);
        Some((row, known))
    };
    let preferred = check(outer);
    if between
        && preferred
            .as_ref()
            .is_none_or(|(_, known)| known.chains.is_empty())
        && let Some(other) = check(!outer)
        && (preferred.is_none() || other.1.found())
    {
        return Some(other);
    }
    preferred
}

impl Session {
    /// Ground input is cached before dimensions by hand are added. Update only its
    /// askew notice, from the live chains of the views that reached this sheet.
    pub(in crate::drawings) fn ground_notices(
        &self,
        drawing: &Drawing,
        sheet: &Sheet,
        seen: &Seen,
        notes: &mut Vec<Message>,
    ) {
        let mut moved = BTreeMap::new();
        let rooms = OnceCell::new();
        for view in sheet.views.iter().filter(|view| is_ground(view)) {
            if !drawing.own.iter().any(|item| {
                item.view == view.key
                    && matches!(&item.kind, Kind::Dimension(chain) if chain.way == OwnWay::Straight)
            }) {
                continue;
            }
            let scene = seen.scene(&view.key, self.seen_model());
            let Some(walls) = scene.origins.walls.as_ref() else {
                continue;
            };
            let lie = lie_of(view);
            let mut all = Vec::new();
            let mut missing = Vec::new();
            for own in walls
                .own
                .iter()
                .filter(|own| lie.run(&own.wall) == Run::Askew)
            {
                let id = own.wall.id.0;
                all.push(id);
                let rooms = rooms.get_or_init(|| self.rooms());
                let Some((_, known)) = existing(drawing, view, scene, own, rooms) else {
                    missing.push(id);
                    continue;
                };
                if !known.found() {
                    missing.push(id);
                }
                if let Some((off, true)) = known.moved {
                    moved.insert(id, off);
                }
            }
            if all.len() != missing.len() {
                let original = askew_note(&all);
                if let Some(index) = notes.iter().position(|note| *note == original) {
                    notes.remove(index);
                    if !missing.is_empty() {
                        notes.insert(index, askew_note(&missing));
                    }
                }
            }
        }
        if !moved.is_empty() {
            let list = |word: &str, language| {
                moved
                    .iter()
                    .map(|(id, off)| format!("{word} {id}: {} mm", number(*off, 1, language)))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            notes.push(Message::new(
                format!("Distance from the end of the dimension chain to the corner: {}. Check the corners.", list("wall", Language::English)),
                format!("Abstand vom Ende der Maßkette zur Ecke: {}. Prüfe die Ecken.", list("Wand", Language::German)),
            ));
        }
    }
}
