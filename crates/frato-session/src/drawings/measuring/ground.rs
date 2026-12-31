//! The automatic rows omit walls that do not run along the sheet. Measure those in the wall's
//! own direction. Keep the two points giving that direction on the wall even if a corner belongs
//! to the wall across its end.

use std::collections::BTreeSet;
use std::sync::Arc;

use frato_command::{CommandError, Message};
use frato_drawing::{Beside, LineFrom, OwnWay, Sheet, SheetView, ThingKind};
use frato_geom::DVec2;

use super::super::anchor::{Anchor, On};
use super::super::on_wall::{Across, Along, Face, Lost, MEANT, Standing, Walls};
use super::super::own::Kind;
use super::super::picture::Page;
use super::super::stored::{Drawing, source_of};
use super::{
    Change, LINES, OVER, STEP, Stop, UNDER, Wanted, add_places, compared, dimension, full, id_in,
    is_on, limits, small,
};
use crate::ground_plan::Lie;
use crate::rooms::{Rooms, WallKey};
use crate::session::Session;
use crate::wall_lines::Run;

mod known;
use known::existing;

pub(super) fn is_ground(view: &SheetView) -> bool {
    source_of(&view.key).1 == "ground"
}

fn on(own: &Standing, face: &Face, along: Along) -> Anchor {
    On::Wall {
        wall: own.on(along, face.across.clone()),
    }
    .into()
}

fn face_of(own: &Standing, outer: bool) -> Option<&Face> {
    own.faces.iter().find(|face| match face.across {
        Across::Outer { .. } => outer,
        Across::Inner { .. } => !outer,
        _ => false,
    })
}

/// The side looking away from the room. Between rooms try the larger one first.
/// Where another wall meets this one right in its middle, the rooms on either side of it count.
fn sides(own: &Standing, rooms: &Rooms) -> Option<(bool, bool)> {
    let area = |depth| {
        let at = |part| {
            let place = own.world(own.wall.length() * part, depth);
            rooms
                .rooms
                .iter()
                .filter(|room| {
                    room.walls.contains(&WallKey::Wall(own.wall.id.0))
                        && room.outline.contains(place)
                })
                .map(|room| room.outline.area())
                .sum::<f64>()
        };
        let middle = at(0.5);
        let (before, after) = (at(0.4), at(0.6));
        if middle > 0.0 {
            middle
        } else if before > 0.0 && after > 0.0 {
            before.max(after)
        } else {
            0.0
        }
    };
    let inner = area(-10.0);
    let outer = area(own.wall.thickness() + 10.0);
    let between = inner > 0.0 && outer > 0.0;
    (inner > 0.0 || outer > 0.0).then_some((
        if between {
            outer >= inner
        } else {
            outer == 0.0
        },
        between,
    ))
}

/// A free end allows a shorter chain. When two neighbours could give the corner,
/// or it is not clear which face looks out, leave the wall out instead.
fn neighbour<'a>(
    own: &Standing,
    walls: &'a Walls,
    rooms: &Rooms,
    first: bool,
) -> Result<Option<(&'a Standing, &'a Face)>, ()> {
    let end = if first { own.wall.start } else { own.wall.end };
    let mut found = None;
    for other in &walls.own {
        if other.wall.id == own.wall.id
            || own.way.perp_dot(other.way).abs() <= 1e-6
            || ![other.wall.start, other.wall.end]
                .iter()
                .any(|at| at.distance(end) <= MEANT)
        {
            continue;
        }
        let (outer, between) = sides(other, rooms).ok_or(())?;
        if between {
            continue;
        }
        if found.is_some() {
            return Err(());
        }
        found = Some((other, face_of(other, outer).ok_or(())?));
    }
    Ok(found)
}

/// At a butt joint the corner can be the far end of the *other* wall. A distance
/// can fit exactly today and stay behind when a layer is added tomorrow.
fn corner(
    own: &Standing,
    face: &Face,
    walls: &Walls,
    (other, across): (&Standing, &Face),
) -> Option<Stop> {
    let start = own.world(0.0, face.depth);
    let past = other.world(0.0, across.depth);
    let at = (past - start).perp_dot(other.way) / own.way.perp_dot(other.way);
    let point = start + own.way * at;
    let along = (point - past).dot(other.way);
    let mut distance = None;
    for (wall, side, station) in [(other, across, along), (own, face, at)] {
        let fit = |stop| {
            let wall = wall.on(stop, side.across.clone());
            let now = wall.now(walls).ok()?.truncate();
            (now.distance(point) <= MEANT).then(|| Stop {
                at: (now - start).dot(own.way),
                place: On::Wall { wall }.into(),
            })
        };
        if let Some(end) = fit(Along::First).or_else(|| fit(Along::Last)) {
            return Some(end);
        }
        distance = distance.or_else(|| fit(wall.end_at(station)));
    }
    distance
}

struct Row {
    wanted: Wanted,
    edge: [Anchor; 2],
    outside: DVec2,
    ends: [DVec2; 2],
    outer: bool,
    between: bool,
    short: bool,
}

impl Row {
    fn along(
        own: &Standing,
        walls: &Walls,
        view: &SheetView,
        rooms: &Rooms,
        outer: bool,
        between: bool,
    ) -> Option<Self> {
        let face = face_of(own, outer)?;
        let edge = [Along::First, Along::Last].map(|at| on(own, face, at));
        let corners = if between {
            None
        } else {
            let first = neighbour(own, walls, rooms, true).ok()?;
            let last = neighbour(own, walls, rooms, false).ok()?;
            let end = |other| corner(own, face, walls, other);
            first
                .and_then(end)
                .zip(last.and_then(end))
                .map(|(a, b)| [a, b])
        };
        let short = !between && corners.is_none();
        let ends = corners.unwrap_or_else(|| {
            let [first, last] = edge.clone();
            [
                Stop {
                    at: face.from,
                    place: first,
                },
                Stop {
                    at: face.to,
                    place: last,
                },
            ]
        });
        let [first, last] = &ends;
        if last.at <= first.at
            || own
                .stops()
                .any(|(_, at)| at < first.at - MEANT || at > last.at + MEANT)
        {
            return None;
        }
        let mut stops = Vec::from(ends);
        for (along, at) in own.stops() {
            if !matches!(along, Along::Middle { .. }) {
                stops.push(Stop {
                    at,
                    place: on(own, face, along),
                });
            }
        }
        let (en, de) = Lost::called(own.wall.id.0, Some(walls));
        let wanted = Wanted::new(false, 0, Message::new(en, de), stops)?;
        let paper = |at| view.see(own.world(at, face.depth).extend(walls.level()));
        let ends = [
            paper(wanted.stops.first()?.at),
            paper(wanted.stops.last()?.at),
        ];
        let normal = if outer { own.into } else { -own.into };
        let outside = DVec2::new(
            view.right.truncate().dot(normal),
            view.up.truncate().dot(normal),
        );
        Some(Self {
            wanted,
            edge,
            ends,
            outside,
            outer,
            between,
            short,
        })
    }

    /// The line and its numbers, on the paper. Keep the title strip and the other views clear.
    fn offset(&self, page: &Page, view: &SheetView, rooms: &Rooms, wall: u32) -> Option<f64> {
        let [a, b] = self.ends;
        let along = (b - a).try_normalize()?;
        let out = self.outside;
        let (low, high) = limits(page);
        let sheet = &page.sheet;
        let others = sheet
            .views
            .iter()
            .filter(|other| other.key != view.key)
            .map(|other| [other.low, other.high]);
        let things = sheet
            .things
            .iter()
            .filter(|thing| {
                use ThingKind::{Frame, Ground, Lines, Part, View};
                !thing.is_hidden && !matches!(thing.kind, Frame | Ground | Lines | Part | View)
            })
            .map(|thing| [thing.low, thing.high]);
        let taken: Vec<_> = others.chain(things).collect();
        let sign = along.perp().dot(out).signum();
        // Begin beyond the view on this side, not in a gap between the automatic rows.
        let axis = if out.x.abs() > out.y.abs() {
            DVec2::X
        } else {
            DVec2::Y
        };
        let axis = axis * axis.dot(out).signum();
        let side = if axis == DVec2::X {
            Beside::Right
        } else if axis == -DVec2::X {
            Beside::Left
        } else if axis == DVec2::Y {
            Beside::Above
        } else {
            Beside::Below
        };
        let prefix = format!("{}/", view.key);
        let rows = sheet.things.iter().filter(|thing| {
            !thing.is_hidden
                && thing.key.starts_with(&prefix)
                && thing.kind == ThingKind::Chain(side)
        });
        let edge = rows
            .flat_map(|row| &row.points)
            .map(|p| p.dot(axis))
            .fold(view.low.dot(axis).max(view.high.dot(axis)), f64::max);
        let beyond = if self.between {
            0.0
        } else {
            (edge - a.dot(axis).min(b.dot(axis))).max(0.0) / out.dot(axis)
        };
        for (first, _) in LINES {
            let mut off = beyond + first;
            while off < sheet.size.length() {
                let from = a + off * out;
                let to = b + off * out;
                let reach = out.abs() * OVER + along.abs() * UNDER;
                let bounds = [from.min(to) - reach, from.max(to) + reach];
                if !bounds[0].cmpge(low).all() || !bounds[1].cmple(high).all() {
                    break;
                }
                // Stay in a room of this wall, not just anywhere inside the box of the view.
                if self.between {
                    let inside = |fraction| view.point(from.lerp(to, fraction)).truncate();
                    if !rooms.rooms.iter().any(|room| {
                        room.walls.contains(&WallKey::Wall(wall))
                            && [0.1, 0.5, 0.9]
                                .into_iter()
                                .all(|t| room.outline.contains(inside(t)))
                    }) {
                        break;
                    }
                }
                if !taken.iter().any(|other| is_on(bounds, *other)) {
                    return Some(small(off * sign));
                }
                off += STEP;
            }
        }
        None
    }
}

/// Text added by hand is drawn after dimensions and may have erased a stroke. Check
/// both ends of each witness and the unbroken spans on the finished sheet.
fn intact(sheet: &Sheet, id: u64, out: DVec2, count: usize) -> bool {
    let own =
        sheet.things.iter().enumerate().find(|(_, thing)| {
            thing.kind == ThingKind::OwnDimension && id_in(&thing.key) == Some(id)
        });
    let Some((index, chain)) = own else {
        return false;
    };
    // Two extra points can give the direction without themselves being measured.
    let Some(points) = chain.points.get(..count) else {
        return false;
    };
    let mut witnesses = Vec::new();
    let mut spans = Vec::new();
    for line in &sheet.lines {
        if line.thing.and_then(|n| usize::try_from(n).ok()) != Some(index) {
            continue;
        }
        let [a, b] = line.points.as_slice() else {
            continue;
        };
        let direction = *b - *a;
        if direction.dot(out).abs() < 1e-5 {
            spans.push((*a, *b));
        } else if direction.perp_dot(out).abs() < 1e-5 && direction.length() >= 1.0 {
            witnesses.push((*a, *b));
        }
    }
    if spans.len() + 1 != count {
        return false;
    }
    points.iter().all(|point| {
        let same = |at: DVec2| (at - *point).perp_dot(out).abs() < 1e-5;
        let mut ticks = spans
            .iter()
            .flat_map(|&(a, b)| [a, b])
            .filter(|at| same(*at));
        let Some(tick) = ticks.next() else {
            return false;
        };
        witnesses
            .iter()
            .any(|&(a, _)| same(a) && a.distance(*point) < 1.5)
            && witnesses
                .iter()
                .any(|&(a, b)| same(b) && (b - tick).dot(a - tick) <= 0.0)
    })
}

/// A clear row is not enough: a witness line can run through a number on an automatic row.
/// Test the actual strokes against the printed letters. The separating axes are the two
/// sides of the text box and the normal to the stroke.
fn crosses_text(sheet: &Sheet, id: u64) -> bool {
    let mine = |index: Option<u32>| {
        let thing = index
            .and_then(|n| usize::try_from(n).ok())
            .and_then(|n| sheet.things.get(n));
        thing.and_then(|thing| id_in(&thing.key)) == Some(id)
    };
    let boxes: Vec<_> = sheet
        .texts
        .iter()
        .filter(|text| !mine(text.thing))
        .map(|text| text.bounds())
        .collect();
    sheet
        .lines
        .iter()
        .filter(|line| mine(line.thing))
        .any(|line| {
            let pen = DVec2::splat(line.width() / 2.0);
            line.points.windows(2).any(|pair| {
                let [a, b] = pair else {
                    return false;
                };
                let bounds = [a.min(*b) - pen, a.max(*b) + pen];
                let normal = (*b - *a).perp();
                boxes.iter().any(|&(low, high)| {
                    is_on(bounds, [low, high])
                        && (low.midpoint(high) - *a).dot(normal).abs()
                            <= ((high - low) / 2.0 + pen).dot(normal.abs())
                })
            })
        })
}

fn lie_of(view: &SheetView) -> Lie {
    // The plan also took timber walls into account when choosing its axes.
    Lie::to(view.right.truncate())
}

impl Session {
    pub(super) fn measure_ground(
        &mut self,
        page: &mut Page,
        view: &SheetView,
        next: &mut Drawing,
        ids: &mut Vec<u64>,
    ) -> Result<Change, CommandError> {
        let mut change = Change {
            name: view.name.clone(),
            ..Change::default()
        };
        let seen = page.seen.clone();
        let doc = self.history.snapshot();
        let scene = seen.scene(&view.key, &doc.model);
        let Some(walls) = scene.origins.walls.as_ref() else {
            change.is_empty = true;
            return Ok(change);
        };
        let lie = lie_of(view);
        let rooms = self.rooms();
        let by_hand = page.drawing.own.iter().any(|item| {
            item.view == view.key
                && matches!(&item.kind, Kind::Dimension(chain) if chain.way == OwnWay::Straight)
        });
        change.square_ground = true;
        for own in &walls.own {
            let id = own.wall.id.0;
            let automatic = lie.run(&own.wall) != Run::Askew;
            if automatic && !by_hand {
                continue;
            }
            change.square_ground &= automatic;
            let Some((mut row, known)) = existing(&page.drawing, view, scene, own, &rooms) else {
                if !automatic {
                    change.notes.push(Message::new(
                        format!(
                            "Check the corners and openings of wall {id}. It has no new chain."
                        ),
                        format!(
                            "Prüfe Ecken und Öffnungen von Wand {id}. Sie hat keine neue Maßkette."
                        ),
                    ));
                }
                continue;
            };
            if automatic {
                if known.found() {
                    change.notes.push(Message::new(
                        format!("Wall {id} has an automatic chain and one by hand. You can delete the one by hand."),
                        format!("Wand {id} hat eine automatische Maßkette und eine von Hand. Du kannst die von Hand löschen."),
                    ));
                }
                continue;
            }
            if known.moved.is_some() {
                change.notes.push(Message::new(
                    format!("A corner of wall {id} has moved. The chain is unchanged. Delete it and measure again to use the new corner."),
                    format!("Eine Ecke von Wand {id} hat sich verschoben. Die Maßkette bleibt unverändert. Lösche sie und bemaße noch einmal für die neue Ecke."),
                ));
                continue;
            }
            let there = known.chains;
            if there.iter().any(|chain| chain.covers(&row.wanted)) {
                continue;
            }
            let before = change.more.len();
            let new = compared(
                row.wanted.clone(),
                &there,
                &mut BTreeSet::new(),
                &mut change,
            );
            let mut trial = next.clone();
            let (id, off) = if change.more.len() > before {
                let Some((id, more)) = change.more.last() else {
                    continue;
                };
                let chain = there.iter().find(|item| item.id == *id);
                let end = chain
                    .into_iter()
                    .flat_map(|item| &item.points)
                    .max_by(|a, b| a.1.total_cmp(&b.1));
                let Some(end) = end else { continue };
                add_places(&mut trial, *id, more.clone(), *end);
                (*id, None)
            } else if new.is_some() {
                let mut off = row.offset(page, view, &rooms, own.wall.id.0);
                if off.is_none()
                    && row.between
                    && let Some(other) = Row::along(own, walls, view, &rooms, !row.outer, true)
                {
                    row = other;
                    off = row.offset(page, view, &rooms, own.wall.id.0);
                }
                let Some(off) = off else {
                    change.no_room.push(row.wanted);
                    continue;
                };
                let mut chain = dimension(row.wanted.clone(), -off);
                chain.edge = Some(row.edge);
                chain.way = OwnWay::Straight;
                chain.from = LineFrom::First;
                let id = trial
                    .put_own(&view.key, Kind::Dimension(chain))
                    .ok_or_else(full)?;
                (id, Some(off))
            } else {
                continue;
            };
            let placed = self.page_now(&Arc::new(trial.clone()))?;
            let (low, high) = limits(&placed);
            let sheet = &placed.sheet;
            let mut texts = sheet.texts.iter().filter(|text| {
                let thing = text
                    .thing
                    .and_then(|n| usize::try_from(n).ok().and_then(|n| sheet.things.get(n)));
                thing.and_then(|thing| id_in(&thing.key)) == Some(id)
            });
            let count = trial.own.iter().find_map(|item| match &item.kind {
                Kind::Dimension(chain) if item.id == id => Some(chain.points.len()),
                _ => None,
            });
            if !count.is_some_and(|count| intact(sheet, id, row.outside, count))
                || crosses_text(sheet, id)
                || sheet.omitted > page.sheet.omitted
                || texts.clone().next().is_none()
                || texts.any(|text| {
                    let (a, b) = text.bounds();
                    !a.cmpge(low).all() || !b.cmple(high).all()
                })
            {
                change.more.truncate(before);
                change.no_room.push(row.wanted);
                continue;
            }
            if let Some(off) = off {
                if row.short {
                    let id = own.wall.id.0;
                    change.notes.push(Message::new(
                        format!("Wall {id}: measured from wall end to wall end, not between outer corners."),
                        format!("Wand {id}: von Wandende zu Wandende gemessen, nicht zwischen den Außenecken."),
                    ));
                }
                change.new.push((row.wanted, off));
            }
            *next = trial;
            *page = placed;
            ids.push(id);
        }
        if !change.no_room.is_empty() {
            change.notes.push(Message::new(
                "Move any text in the way, or try a larger sheet and a larger drawing scale.",
                "Verschiebe störende Texte oder wähle ein größeres Blatt und einen größeren Maßstab.",
            ));
        }
        Ok(change)
    }
}
