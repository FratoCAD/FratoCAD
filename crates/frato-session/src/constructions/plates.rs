//! Which plate of a wall is which after its upper edge got more or fewer pieces. The keys count the pieces from the left, so
//! what was named, numbered or changed by hand would else move on to the plate of the next piece.

use std::collections::{BTreeMap, HashMap};

use frato_geom::{DVec2, Frame};
use frato_timber::{ElementId, Joint, JointParams, Kind, Model};

use crate::elements::PieceOf;
use crate::former::beginning;
use crate::recipe::{Built, BuiltPart, Recipe};

/// What stops a plate, apart from the wall end itself. A segment key names the
/// joint at its start, not at its end. A door can split one segment again.
#[derive(PartialEq)]
enum Stop {
    Joint(String),
    Jamb(u32, bool),
}

#[derive(Default)]
pub(super) struct Stops(
    BTreeMap<(u32, bool), Vec<(f64, Stop)>>,
    pub HashMap<String, Vec<(String, DVec2, f64)>>,
);

impl Stops {
    pub fn of<'a>(built: &Built, recipes: impl Iterator<Item = &'a Recipe>) -> Self {
        let mut stops = Self::default();
        for piece in &built.elements {
            if let PieceOf::Wall(id) = piece.of
                && piece.number > 1
            {
                let row = stops.0.entry((id, piece.key.ends_with("/g"))).or_default();
                row.push((piece.from, Stop::Joint(piece.key.clone())));
            }
        }
        for recipe in recipes {
            if let Recipe::Floor(f) = recipe {
                let row = stops.1.entry(format!("f{}", f.number)).or_default();
                for o in &f.openings {
                    let across = o.along.dot(f.along).abs() < 0.5;
                    let width = if across { o.length } else { o.width };
                    row.push((format!("o{}", o.id), o.middle, width * 0.5 + o.clear));
                }
                for g in f.girders.iter().map(|g| &g.beam) {
                    if g.place == frato_floor::GirderPlace::Flush {
                        let reach = g.from.distance(g.to) * 0.5;
                        row.push((format!("g{}", g.id), (g.from + g.to) * 0.5, reach));
                    }
                }
            }
            if let Recipe::Roof(r) = recipe {
                let unit = format!("r{}", r.number);
                stops.1.entry(unit.clone()).or_default();
                if r.openings.is_empty() && r.dormers.is_empty() {
                    continue;
                }
                // Do not look past the ridge for a missing neighbour.
                let Ok(roof) = r.roof() else { continue };
                let mut add = |name: String, at, width| {
                    if let Some(face) = crate::roof_openings::surface_at(&roof, at) {
                        for &side in &face.sides {
                            let key = format!("{unit}/s{}", r.side_id(side));
                            let row = stops.1.entry(key).or_default();
                            row.push((name.clone(), at, width));
                        }
                    }
                };
                for o in &r.openings {
                    add(format!("o{}", o.id), o.middle, o.width * 0.5 + o.clear);
                }
                for d in &r.dormers {
                    add(format!("d{}", d.id), d.place, d.width * 0.5);
                }
            }
            let Recipe::Walls(plan) = recipe else {
                continue;
            };
            for wall in &plan.set.walls {
                stops.1.entry(format!("w{}", wall.id.0)).or_default();
            }
            for opening in &plan.set.openings {
                let row = stops.0.entry((opening.wall.0, false)).or_default();
                let x = opening.position;
                row.push((x, Stop::Jamb(opening.id.0, false)));
                row.push((x + opening.width, Stop::Jamb(opening.id.0, true)));
            }
        }
        stops
    }

    fn owner(&self, piece: &BuiltPart, end: bool) -> Option<String> {
        if let Some((base, name)) = piece.key.rsplit_once('/')
            && ((end && name.starts_with("below")) || (!end && name.starts_with("above")))
        {
            return Some(base.rsplit_once('/')?.1.to_owned());
        }
        let (wall, layer) = piece.key.split_once('/')?;
        let wall = wall.strip_prefix('w')?.parse().ok()?;
        let (_, (a, b)) = along(piece, &piece.anchor)?;
        if b - a < LEAST {
            // An upright timber that happens to stand at a jamb does not end there.
            return None;
        }
        let stops = self.0.get(&(wall, layer.starts_with('g')))?;
        let mut here = stops
            .iter()
            .filter(|(x, _)| (x - if end { b } else { a }).abs() < 0.1);
        let (_, stop) = here.next()?;
        here.next().is_none().then(|| match stop {
            Stop::Jamb(id, _) => format!("o{id}"),
            Stop::Joint(key) => key.clone(),
        })
    }

    pub fn line<'a>(&'a self, parts: &[&'a BuiltPart]) -> Option<frato_timber::line::Line<'a>> {
        use frato_timber::line::{Line, Piece};

        let unit = beginning(&parts.first()?.key, 1);
        let side = beginning(&parts.first()?.key, 2).split('.').next()?;
        let features = self.1.get(side).or_else(|| self.1.get(unit))?;
        // An upper rafter names the opening, even if a dormer projects
        // beyond the lower blank. The same gap bounds its neighbour.
        let gap = |p: &BuiltPart| {
            let (_, row) = p.key.split_once("/rafter/")?;
            Some(row.split_once('/')?.1.to_owned())
        };
        let pieces = parts
            .iter()
            .enumerate()
            .map(|(i, p)| Piece {
                blank: &p.element,
                timber: &p.element,
                start: self.owner(p, false).or_else(|| gap(p)),
                end: self.owner(p, true).or_else(|| gap(parts.get(i + 1)?)),
            })
            .collect();
        Some(Line {
            pieces,
            features,
            rafter: parts.first()?.key.contains("/rafter/"),
        })
    }

    /// Compare all stops at the two stations, never the first nearby opening.
    pub fn same(&self, was: &BuiltPart, now: &Self, is: &BuiltPart) -> Option<[bool; 2]> {
        let (wall, layer) = was.key.split_once('/')?;
        let wall = wall.strip_prefix('w')?.parse().ok()?;
        let at = (wall, layer.starts_with('g'));
        let (_, (a, b)) = along(was, &was.anchor)?;
        let (_, (c, d)) = along(is, &is.anchor)?;
        let same = |from: f64, to: f64| {
            let old = self.0.get(&at).into_iter().flatten();
            let new = now.0.get(&at).into_iter().flatten();
            let old = old.filter(|(x, _)| (x - from).abs() < 0.1);
            let new = new.filter(|(x, _)| (x - to).abs() < 0.1);
            old.map(|(_, stop)| stop).eq(new.map(|(_, stop)| stop))
        };
        Some([same(a, c), same(b, d)])
    }
}

pub(super) fn plate(key: &str) -> bool {
    key.starts_with('w')
        && key
            .rsplit('/')
            .next()
            .is_some_and(|name| name.starts_with("bottom-plate") || name.starts_with("top-plate"))
}

/// Only one other piece of the same layer and row may carry the entire cut.
/// A split can leave the old piece in the model; a merger removes it altogether.
pub(super) fn other_piece(
    joint: &Joint,
    was: (&Model, &str),
    now: (&Model, &BTreeMap<String, ElementId>),
) -> Option<JointParams> {
    let (before, key) = was;
    let (model, parts) = now;
    if !plate(key) || joint.bound.is_some() || !joint.pieces.is_empty() {
        return None;
    }
    let id = match &joint.params {
        JointParams::PlaneCut(p) => p.element,
        JointParams::Recess(p) => p.element,
        _ => return None,
    };
    let old = before.element(id)?;
    let layer = format!("{}/", beginning(key, 2));
    let pieces = parts
        .range(layer.clone()..)
        .take_while(|(k, _)| k.starts_with(&layer));
    let mut fits = pieces.filter_map(|(k, &target)| {
        if target == id || !plate(k) {
            return None;
        }
        joint.params.on_plate(old, target, model.element(target)?)
    });
    let one = fits.next()?;
    fits.next().is_none().then_some(one)
}

/// From where to where a plate runs along its wall.
type Along<'a> = (&'a str, (f64, f64));

/// Two plates with so little in common, in millimetres, are not one plate.
const LEAST: f64 = 1.0;

/// The new keys of the top plates that lie where another key is now, and none for those that are gone. Only of the rows
/// that got more or fewer plates.
pub(super) fn plates_by_place(
    old: &[BuiltPart],
    new: &[BuiltPart],
) -> HashMap<String, Option<String>> {
    let (old, new) = (rows(old), rows(new));
    let mut moved = HashMap::new();
    for (row, was) in old {
        let Some(now) = new.get(row) else { continue };
        let keys = |own: &[&BuiltPart]| own.iter().map(|part| part.key.clone()).collect::<Vec<_>>();
        if keys(&was) == keys(now) {
            continue;
        }
        let Some(wall) = now.first().map(|part| &part.anchor) else {
            continue;
        };
        let after: Vec<Along> = now.iter().filter_map(|part| along(part, wall)).collect();
        // Where they were in the building, or in the wall if all of it was put elsewhere.
        let before = was.iter().filter_map(|part| along(part, wall)).collect();
        let mut pairs = matched(before, &after);
        if pairs.is_empty() {
            let before = was.iter().filter_map(|part| along(part, &part.anchor));
            pairs = matched(before.collect(), &after);
        }
        for part in was {
            let now = pairs.get(part.key.as_str()).copied();
            if now != Some(part.key.as_str()) {
                moved.insert(part.key.clone(), now.map(str::to_owned));
            }
        }
    }
    moved
}

/// The top plates of each row in each element of a wall, by what their keys have in common: `w1/l0/top-plate2` of
/// `w1/l0/top-plate2.1-3`.
fn rows(parts: &[BuiltPart]) -> BTreeMap<&str, Vec<&BuiltPart>> {
    const NAME: &str = "/top-plate";
    let mut rows: BTreeMap<&str, Vec<&BuiltPart>> = BTreeMap::new();
    for part in parts {
        let key = part.key.as_str();
        let Some(number) = key.rfind(NAME).map(|at| at + NAME.len()) else {
            continue;
        };
        let rest = key.get(number..).unwrap_or_default();
        let end = rest.find(['.', '-']).map_or(key.len(), |at| number + at);
        rows.entry(key.get(..end).unwrap_or(key))
            .or_default()
            .push(part);
    }
    rows
}

fn along<'a>(part: &'a BuiltPart, wall: &Frame) -> Option<Along<'a>> {
    let Kind::Beam { length, .. } = part.element.kind else {
        return None;
    };
    let frame = &part.element.frame;
    let from = wall.point_to_local(frame.origin()).x;
    let to = wall.point_to_local(frame.origin() + frame.x() * length).x;
    Some((&part.key, (from.min(to), from.max(to))))
}

/// The pairs with the most in common, by the old keys. Each plate is in one of them at most, and half of the shorter one
/// lies along the other.
fn matched<'a>(before: Vec<Along<'a>>, after: &[Along<'a>]) -> BTreeMap<&'a str, &'a str> {
    let mut all = Vec::new();
    for (was, (from, to)) in before {
        for (now, (start, end)) in after {
            let both = to.min(*end) - from.max(*start);
            if both > LEAST && 2.0 * both >= (to - from).min(end - start) {
                all.push((both, was, *now));
            }
        }
    }
    // Of two that are equally good the one that keeps its key.
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then((a.1 != a.2).cmp(&(b.1 != b.2))));
    let mut pairs: BTreeMap<&str, &str> = BTreeMap::new();
    for (_, was, now) in all {
        if !pairs.contains_key(was) && !pairs.values().any(|taken| *taken == now) {
            pairs.insert(was, now);
        }
    }
    pairs
}
