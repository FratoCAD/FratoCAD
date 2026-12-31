//! `roof.opening`: windows and chimneys in a roof. What is made around them is in `docs/specs/roof.md`,
//! section 6.

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
    ParamSpec,
};
use frato_geom::{DVec2, DVec3};
use frato_roof::{Gap, Opening, OpeningKind, Roof, Surface};
use serde_json::{Value, json};

use crate::params::{Args, bad};
use crate::recipe::Plans;
use crate::roof_plan::RoofPlan;
use crate::roofs::{ROOF, change_roofs, chosen_side, roofs_of, unknown_roof};
use crate::session::Session;
use crate::specs::{PRESET, choice, p, spec, t};
use crate::wall_outline::inside;
use crate::walls::{count, length, next_number, one_of};

/// Roof surfaces whose heights differ by less than this at a point lie there as one, in mm.
const EVEN: f64 = 0.5;

const KINDS: [Choice; 2] = [
    choice("window", "Window", "Fenster"),
    choice("chimney", "Chimney", "Schornstein"),
];

const fn point(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Point, Fallback::Optional)
}

pub(crate) const OPENING: CommandSpec = spec(
    "roof.opening",
    t("roofopening", "dachwechsel"),
    t("Opening in the roof", "Öffnung im Dach"),
    t(
        "Leaves an opening in a roof for a window or a chimney: from corner to corner, by its middle and its size, or by its distance from the end and the eaves of a side. Rafters in the way end at headers, the next ones beside it run through. With the number of an opening, that one is changed or removed.",
        "Lässt in einem Dach eine Öffnung für Fenster oder Schornstein: von Ecke zu Ecke, mit Mitte und Größe oder mit dem Abstand von Ende und Traufe einer Seite. Sparren im Weg enden an Wechseln, die nächsten daneben laufen durch. Mit der Nummer einer Öffnung wird diese geändert oder entfernt.",
    ),
    CommandGroup::Create,
    None,
    &[
        point("from", "One corner", "Eine Ecke"),
        point("to", "Opposite corner", "Gegenüberliegende Ecke"),
        point("at", "Middle", "Mitte"),
        one_of("kind", "For", "Für", &KINDS),
        length(
            "width",
            "Width (along the eaves)",
            "Breite (entlang der Traufe)",
        ),
        length(
            "length",
            "Length (up the slope, of a chimney level)",
            "Länge (in der Dachneigung, beim Schornstein waagerecht)",
        ),
        count("side", "Number of the side", "Nummer der Seite"),
        length(
            "position",
            "From the left end (of the side, seen from outside)",
            "Abstand vom linken Ende (der Seite, von außen gesehen)",
        ),
        length(
            "up",
            "From the eaves (up the slope)",
            "Abstand von der Traufe (in der Dachneigung)",
        ),
        length(
            "clear",
            "Distance of the timbers to it",
            "Abstand der Hölzer dazu",
        ),
        count("opening", "Number of the opening", "Nummer der Öffnung"),
        ROOF,
        p(
            "remove",
            "Remove the opening",
            "Öffnung entfernen",
            ParamKind::Flag,
            Fallback::Flag(false),
        ),
        crate::roof_rules::TRIMMER,
        PRESET,
    ],
);

impl Session {
    pub(crate) fn roof_opening(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let number = args.count("opening");
        let number = number.map(|number| u32::try_from(number).unwrap_or(u32::MAX));
        let removes = args.flag("remove") == Some(true);
        if removes && number.is_none() {
            return Err(bad(
                "opening",
                "say which opening goes",
                "Es fehlt, welche Öffnung entfernt werden soll",
            ));
        }
        let title = Message::new("Opening in the roof", "Öffnung im Dach");
        let mut cleared = None;
        let mut outcome = self.edit_plans(title, |plans| {
            let home = roof_with(plans, args, (number.map(Gap::Opening), middle(args)))?;
            let named = plans.named.highest("roof opening");
            let mut done = number.unwrap_or_default();
            change_roofs(plans, |plan| {
                if plan.number != home {
                    return Ok(());
                }
                crate::roof_rules::set_trimmer(&mut plan.rules, args);
                if removes {
                    plan.openings.retain(|opening| Some(opening.id) != number);
                    return Ok(());
                }
                let place = plan.openings.iter().position(|o| Some(o.id) == number);
                let known = place.and_then(|place| plan.openings.get(place));
                let mut opening = opening(plan, known, named, args)?;
                done = opening.id;
                if opening.kind == OpeningKind::Chimney && opening.u_value.take().is_some() {
                    cleared = Some(Message::new(
                        format!("Roof {home}, opening {done}: the window U-value was removed because this is now a chimney."),
                        format!("Dach {home}, Öffnung {done}: Der U-Wert des Fensters wurde entfernt, weil hier jetzt ein Schornstein ist."),
                    ));
                }
                match place.and_then(|place| plan.openings.get_mut(place)) {
                    Some(slot) => *slot = opening,
                    None => plan.openings.push(opening),
                }
                // Without timbers nothing else would say that it does not fit.
                has_room(plan, Gap::Opening(done))
            })?;
            Ok(json!({ "opening": done, "roof": home }))
        })?;
        outcome.notes.extend(cleared);
        Ok(outcome)
    }
}

/// Refuses what does not fit into the roof. If only its neighbours are in the way, it also says where beside them
/// there is room at the same height.
pub(crate) fn has_room(plan: &RoofPlan, own: Gap) -> Result<(), CommandError> {
    let Err(mut why) = plan.check_openings() else {
        return Ok(());
    };
    let mut alone = plan.clone();
    alone.openings.retain(|one| own == Gap::Opening(one.id));
    alone.dormers.retain(|one| own == Gap::Dormer(one.id));
    let is_neighbour = alone.openings.len() + alone.dormers.len()
        < plan.openings.len() + plan.dormers.len()
        && alone.check_openings().is_ok();
    if let Some((present, places)) = is_neighbour.then(|| places_beside(plan, own)).flatten() {
        let list = |or: &str| {
            let places = places.iter().map(|place| format!("`position={place:.0}`"));
            places.collect::<Vec<_>>().join(or)
        };
        if places.is_empty() {
            why.en += &format!(
                ". Up to {SEARCHED:.0} mm to either side there is no room at this height; it may fit further up or down, or narrower"
            );
            why.de += &format!(
                " Bis {SEARCHED:.0} mm links und rechts ist auf dieser Höhe kein Platz; weiter oben oder unten oder schmaler kann es gehen."
            );
        } else {
            why.en += &format!(
                ". At this height it fits with {} instead of {present:.0}",
                list(" or ")
            );
            why.de += &format!(
                " Auf dieser Höhe passt es mit {} statt {present:.0}.",
                list(" oder ")
                    .replace("`position", "„position")
                    .replace('`', "“")
            );
        }
    }
    Err(CommandError::Refused(why))
}

/// How far along the eaves another place is looked for, and in which steps, in mm.
const SEARCHED: f64 = 3_000.0;
const SEARCH_STEP: f64 = 50.0;

/// Where an opening or a dormer lies along its side, and the nearest places to the left and to the right of there
/// that have room for it.
fn places_beside(plan: &RoofPlan, own: Gap) -> Option<(f64, Vec<f64>)> {
    let roof = plan.roof().ok()?;
    let there = match own {
        Gap::Opening(id) => *plan.openings.iter().find(|one| one.id == id)?,
        Gap::Dormer(id) => plan.dormers.iter().find(|one| one.id == id)?.front(),
    };
    let place = plan.place_of(&roof, &there)?;
    let along = Rise::over(plan, &roof, place.side)?.along;
    let is_free = |position: f64| {
        let by = along * (position - place.position);
        let mut moved = plan.clone();
        match own {
            Gap::Opening(id) => {
                let mut openings = moved.openings.iter_mut();
                openings.find(|one| one.id == id)?.middle += by;
            }
            Gap::Dormer(id) => {
                let mut dormers = moved.dormers.iter_mut();
                dormers.find(|one| one.id == id)?.place += by;
            }
        }
        moved.check_openings().is_ok().then_some(position)
    };
    // Whole numbers, so that what is typed again is what was looked at.
    let steps = || std::iter::successors(Some(1.0), |step| Some(step + 1.0));
    let steps = || steps().map(|step| step * SEARCH_STEP);
    let steps = || steps().take_while(|by| *by <= SEARCHED);
    let middle = (place.position / SEARCH_STEP).round() * SEARCH_STEP;
    let left = steps().map(|by| middle - by).find_map(is_free);
    let right = steps().map(|by| middle + by).find_map(is_free);
    Some((place.position, left.into_iter().chain(right).collect()))
}

/// The middle that is given, by itself or by two corners.
fn middle(args: &Args) -> Option<DVec3> {
    match (args.vector("from"), args.vector("to")) {
        (Some(from), Some(to)) => Some(from.midpoint(to)),
        _ => args.vector("at"),
    }
}

/// The surface over a point of the plan.
pub(crate) fn surface_at(roof: &Roof, point: DVec2) -> Option<&Surface> {
    roof.surfaces.iter().find(|surface| {
        let ring: Vec<DVec2> = surface.polygon.iter().map(|p| p.truncate()).collect();
        inside(&ring, point)
    })
}

/// The roof an opening or a dormer is in or goes into: the one that is named, that has it, that lies over
/// the point, or the only one. Of roofs above each other the one nearest to the point is meant.
pub(crate) fn roof_with(
    plans: &Plans,
    args: &Args,
    (known, middle): (Option<Gap>, Option<DVec3>),
) -> Result<u32, CommandError> {
    let mut roofs: Vec<&RoofPlan> = roofs_of(plans).collect();
    if let Some(number) = args.count("roof") {
        let number = u32::try_from(number).unwrap_or(u32::MAX);
        roofs.retain(|roof| roof.number == number);
        if roofs.is_empty() {
            return Err(unknown_roof(number));
        }
    }
    if let Some(known) = known {
        roofs.retain(|roof| roof.has(known));
        if roofs.is_empty() {
            let name = match known {
                Gap::Opening(_) => "opening",
                Gap::Dormer(_) => "dormer",
            };
            return Err(bad(
                name,
                format!("there is no {known}"),
                format!("Es gibt keine {}", known.german()),
            ));
        }
    } else if let Some(middle) = middle {
        let mut over = Vec::new();
        for plan in roofs {
            let roof = plan.roof().map_err(CommandError::Refused)?;
            if let Some(surface) = surface_at(&roof, middle.truncate()) {
                let away = (surface.height_at(middle.truncate()) - middle.z).abs();
                over.push((away, plan));
            }
        }
        let nearest = over
            .iter()
            .fold(f64::MAX, |least, (away, _)| least.min(*away));
        over.retain(|(away, _)| *away <= nearest + EVEN);
        roofs = over.into_iter().map(|(_, plan)| plan).collect();
        if roofs.is_empty() {
            return Err(nowhere());
        }
    }
    match roofs.as_slice() {
        [roof] => Ok(roof.number),
        _ => Err(bad(
            "roof",
            "there are several such roofs; give the number of one",
            "Es gibt mehrere solche Dächer; nötig ist die Nummer eines davon",
        )),
    }
}

pub(crate) fn nowhere() -> CommandError {
    bad(
        "at",
        "there is no roof surface over this point",
        "Über diesem Punkt ist keine Dachfläche",
    )
}

/// The opening with everything that is given, and the rest as it was or as is usual. If only its size
/// changes, its middle stays. A new one has a higher number than `named`, the highest one on kept plans.
fn opening(
    plan: &RoofPlan,
    known: Option<&Opening>,
    named: u32,
    args: &Args,
) -> Result<Opening, CommandError> {
    let roof = plan.roof().map_err(CommandError::Refused)?;
    let kind = args.choice("kind").map(|kind| match kind {
        "chimney" => OpeningKind::Chimney,
        _ => OpeningKind::Window,
    });
    let present = known.and_then(|known| plan.place_of(&roof, known));
    let mut next = match known {
        Some(known) => *known,
        None => {
            let kind = kind.unwrap_or(OpeningKind::Window);
            let (length, width) = match kind {
                OpeningKind::Window => (1200.0, 800.0),
                OpeningKind::Chimney => (400.0, 400.0),
            };
            let present = plan.openings.iter().map(|opening| opening.id);
            Opening {
                id: next_number(present.chain([named])),
                kind,
                middle: DVec2::ZERO,
                width,
                length,
                clear: usual_clear(kind),
                u_value: None,
            }
        }
    };
    if let Some(kind) = kind.filter(|kind| *kind != next.kind) {
        next.kind = kind;
        next.clear = usual_clear(kind);
    }
    let middle = middle(args).map(DVec3::truncate);
    match (args.vector("from"), args.vector("to"), middle) {
        (Some(from), Some(to), Some(middle)) => {
            let surface = surface_at(&roof, middle).ok_or_else(nowhere)?;
            let across = (to - from).truncate();
            next.width = across.perp_dot(surface.uphill).abs();
            next.length = across.dot(surface.uphill).abs();
            if next.kind == OpeningKind::Window {
                next.length /= surface.pitch.cos();
            }
        }
        (None, None, _) => {}
        (from, ..) => {
            return Err(bad(
                if from.is_some() { "to" } else { "from" },
                "give both corners",
                "Es fehlt die zweite Ecke",
            ));
        }
    }
    next.length = args.number("length").unwrap_or(next.length);
    next.width = args.number("width").unwrap_or(next.width);
    next.clear = args.number("clear").unwrap_or(next.clear);
    let is_on_side = ["side", "position", "up"]
        .iter()
        .any(|name| args.given(name));
    if let Some(middle) = middle {
        if is_on_side {
            return Err(bad(
                "side",
                "give the middle (at) or two corners, or measure from a side (side, position, up), not both",
                "Gib die Mitte (at) oder zwei Ecken an oder miss von einer Seite aus (side, position, up), nicht beides",
            ));
        }
        next.middle = middle;
    } else if is_on_side {
        let side = chosen_side(plan, args)?;
        let side = side.or(present.map(|place| place.side)).ok_or_else(|| {
            bad(
                "side",
                "say on which side of the roof",
                "Es fehlt, auf welcher Seite des Daches",
            )
        })?;
        let rise = Rise::over(plan, &roof, side).ok_or_else(|| {
            bad(
                "side",
                "no roof surface rises from this side",
                "Von dieser Seite steigt keine Dachfläche auf",
            )
        })?;
        let present = present.filter(|place| place.side == side);
        let position = args.number("position").or(present.map(|p| p.position));
        let position = position.unwrap_or((rise.length - next.width) / 2.0);
        let up = args.number("up").or(present.map(|p| p.up));
        let up = up.unwrap_or_else(|| rise.halfway(&next));
        next.middle = rise
            .checked_middle(&roof, &next, position, up)
            .ok_or_else(|| {
                let id = next.id;
                let side = plan.side_id(side);
                CommandError::Refused(Message::new(
                    format!("At these distances, opening {id} does not lie on roof side {side}."),
                    format!("Bei diesen Abständen liegt Öffnung {id} nicht auf Dachseite {side}."),
                ))
            })?;
    } else if known.is_none() {
        return Err(bad(
            "from",
            "say where the opening goes: two opposite corners, its middle, or a side",
            "Es fehlt der Ort der Öffnung: zwei gegenüberliegende Ecken, die Mitte oder eine Seite",
        ));
    }
    Ok(next)
}

/// What timber keeps away from a chimney, where neither its maker nor the rules of the place ask for
/// more.
fn usual_clear(kind: OpeningKind) -> f64 {
    match kind {
        OpeningKind::Chimney => 50.0,
        OpeningKind::Window => 0.0,
    }
}

/// Where an opening is, as one measures it on a roof.
#[derive(Clone, Copy)]
pub(crate) struct OnSide {
    /// The place of the side in the outline.
    pub side: usize,
    /// From the left end of the side, seen from outside, to the opening.
    pub position: f64,
    /// From the eaves to the opening, up the slope.
    pub up: f64,
}

/// What rises from a side of the outline.
pub(crate) struct Rise {
    side: usize,
    /// The left end of the side, seen from outside, and the way along it.
    corner: DVec2,
    along: DVec2,
    pub length: f64,
    /// The stretches between eaves, breaks and top: from where to where, level and square to the side, and
    /// the cosine of the pitch.
    bands: Vec<(f64, f64, f64)>,
}

impl Rise {
    pub fn over(plan: &RoofPlan, roof: &Roof, side: usize) -> Option<Self> {
        let corner = *plan.corners.get(side)?;
        let next = *plan.corners.get((side + 1) % plan.corners.len().max(1))?;
        let along = (next - corner).normalize_or_zero();
        let mut bands: Vec<(usize, (f64, f64, f64))> = Vec::new();
        for surface in roof.surfaces.iter().filter(|s| s.sides.contains(&side)) {
            let places = surface.polygon.iter();
            let places = places.map(|p| along.perp().dot(p.truncate() - corner));
            let (low, high) = places.fold((f64::MAX, f64::MIN), |(l, h), p| (l.min(p), h.max(p)));
            match bands.iter_mut().find(|(band, _)| *band == surface.band) {
                Some((_, own)) => *own = (own.0.min(low), own.1.max(high), own.2),
                None => bands.push((surface.band, (low, high, surface.pitch.cos()))),
            }
        }
        bands.sort_by_key(|(band, _)| *band);
        let bands: Vec<(f64, f64, f64)> = bands.into_iter().map(|(_, band)| band).collect();
        (!bands.is_empty()).then(|| Self {
            side,
            corner,
            along,
            length: next.distance(corner),
            bands,
        })
    }

    /// Of the stretch above the eaves.
    pub fn lowest_pitch(&self) -> f64 {
        let cos = self.bands.first().map_or(1.0, |(_, _, cos)| *cos);
        cos.clamp(-1.0, 1.0).acos()
    }

    /// From the lower edge of an opening to its middle, level.
    fn half(opening: &Opening, cos: f64) -> f64 {
        match opening.kind {
            OpeningKind::Window => opening.length / 2.0 * cos,
            OpeningKind::Chimney => opening.length / 2.0,
        }
    }

    /// The way up the slope that puts an opening in the middle of the lowest stretch.
    pub fn halfway(&self, opening: &Opening) -> f64 {
        let first = self.bands.first();
        first.map_or(0.0, |(low, high, cos)| {
            ((high - low) / 2.0 - Self::half(opening, *cos)) / cos
        })
    }

    /// Upper bound along the slope. A hip can shorten it at a particular station.
    pub fn length_up(&self) -> f64 {
        self.bands
            .iter()
            .map(|(low, high, cos)| (high - low) / cos)
            .sum()
    }

    /// Only the middle survives in the plan. Beyond a ridge or hip it can fit another slope.
    pub fn checked_middle(
        &self,
        roof: &Roof,
        opening: &Opening,
        position: f64,
        up: f64,
    ) -> Option<DVec2> {
        let mut rest = up;
        let mut place = 0.0;
        for (index, (low, high, cos)) in self.bands.iter().enumerate() {
            let whole = (high - low) / cos;
            place = low + rest * cos + Self::half(opening, *cos);
            if rest < whole || index + 1 == self.bands.len() {
                break;
            }
            rest -= whole;
        }
        let along = self.along * (position + opening.width / 2.0);
        let middle = self.corner + along + self.along.perp() * place;
        surface_at(roof, middle)?
            .sides
            .contains(&self.side)
            .then_some(middle)
    }

    /// The same the other way round.
    fn place(&self, side: usize, opening: &Opening) -> OnSide {
        let middle = opening.middle - self.corner;
        let place = self.along.perp().dot(middle);
        let mut up = 0.0;
        for (index, (low, high, cos)) in self.bands.iter().enumerate() {
            if place < *high || index + 1 == self.bands.len() {
                up += (place - Self::half(opening, *cos) - low) / cos;
                break;
            }
            up += (high - low) / cos;
        }
        OnSide {
            side,
            position: self.along.dot(middle) - opening.width / 2.0,
            up,
        }
    }
}

impl RoofPlan {
    /// Where an opening is on the side that its surface rises from.
    pub(crate) fn place_of(&self, roof: &Roof, opening: &Opening) -> Option<OnSide> {
        let surface = surface_at(roof, opening.middle)?;
        let sides = surface.sides.iter();
        let places = sides.filter_map(|side| {
            let rise = Rise::over(self, roof, *side)?;
            let place = rise.place(*side, opening);
            let is_over = (0.0..=rise.length).contains(&(place.position + opening.width / 2.0));
            Some((is_over, place))
        });
        let places: Vec<(bool, OnSide)> = places.collect();
        let own = places.iter().find(|(is_over, _)| *is_over);
        own.or(places.first()).map(|(_, place)| *place)
    }

    /// The openings as they are stored, with the measures one takes on a roof and the height of the middle.
    pub(crate) fn opening_views(&self, roof: &Roof) -> Vec<Value> {
        let views = self.openings.iter().map(|opening| {
            let mut view = json!(opening);
            let place = self.place_of(roof, opening);
            if let (Some(view), Some(place)) = (view.as_object_mut(), place) {
                view.insert("side".into(), json!(self.side_id(place.side)));
                view.insert("position".into(), json!(place.position));
                view.insert("up".into(), json!(place.up));
                let surface = surface_at(roof, opening.middle);
                let height = surface.map(|surface| surface.height_at(opening.middle));
                view.insert("height".into(), json!(height));
            }
            view
        });
        views.collect()
    }
}
