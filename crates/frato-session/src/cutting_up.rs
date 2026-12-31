//! Cutting timbers into several parts at once, with plain cuts or with a splice at every division.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_command::coverage::Coverage;
use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind,
};
use frato_geom::DVec3;
use frato_timber::suggest::{self, SpliceOptions};
use frato_timber::{ElementId, IssueKind, JointId, Kind, Model};
use serde_json::json;

use crate::braces::mm;
use crate::commands::{apart, busy, model_error, nothing_selected};
use crate::geometry::Geometry;
use crate::joints::splice_kind;
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::sawing;
use crate::session::Session;
use crate::specs::{ELEMENTS, choice, p, spec, t};
use crate::splitting::{
    TOLERANCE, Through, alone_note, check_rows, cut_through, listed, none_cut, placed_note,
};
use crate::taking;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "modify.cut_up" => session.modify_cut_up(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, selection| {
        if selection && session.selection.is_empty() {
            return Err(nothing_selected());
        }
        session.need_elements()
    },
};

/// The most parts that one stretch is cut into.
const MOST_PARTS: usize = 200;

/// Directions whose cosine is closer to one than this are the same.
const ALIGNED: f64 = 1e-9;

const CUT: &str = "cut";

static KINDS: [Choice; 4] = [
    choice(CUT, "Plain cut", "Einfacher Schnitt"),
    choice("half_lap", "Half lap", "Gerades Blatt"),
    choice("scarf", "Scarf", "Schräges Blatt"),
    choice("hooked", "Hooked scarf", "Hakenblatt"),
];

static SPECS: &[CommandSpec] = &[spec(
    "modify.cut_up",
    t("cutup", "zerteilen"),
    t("Cut into parts", "In Teile schneiden"),
    t(
        "Cuts timbers into several parts at once: into a number of equal ones, or into parts of one length with the rest at the end. Without points each timber is cut along its own axis, else all of them square to the stretch between two points. At every division there is a plain cut or a splice.",
        "Schneidet Hölzer auf einmal in mehrere Teile: in eine Anzahl gleicher oder in Teile einer Länge mit dem Rest am Ende. Ohne Punkte wird jedes Holz entlang seiner eigenen Achse geteilt, sonst alle rechtwinklig zur Strecke zwischen zwei Punkten. An jeder Teilung sitzt ein einfacher Schnitt oder ein Stoß.",
    ),
    CommandGroup::Modify,
    None,
    &[
        ELEMENTS,
        p(
            "parts",
            "Number of parts",
            "Anzahl Teile",
            ParamKind::Count,
            Fallback::Optional,
        ),
        p(
            "spacing",
            "Length of a part",
            "Länge eines Teils",
            ParamKind::Length,
            Fallback::Optional,
        ),
        p(
            "kind",
            "At every division",
            "An jeder Teilung",
            ParamKind::Choice(&KINDS),
            Fallback::Text(CUT),
        ),
        p(
            "length",
            "Length of the splice (twice the height if left out)",
            "Länge des Stoßes (ohne Angabe die doppelte Höhe)",
            ParamKind::Length,
            Fallback::Optional,
        ),
        p(
            "clearance",
            "Clearance in front of the ends of a splice",
            "Luft vor den Enden eines Stoßes",
            ParamKind::Length,
            Fallback::Number(0.0),
        ),
        p(
            "gap",
            "Gap of a plain cut",
            "Lücke eines einfachen Schnitts",
            ParamKind::Length,
            Fallback::Number(0.0),
        ),
        p(
            "from",
            "Start of the stretch",
            "Anfang der Strecke",
            ParamKind::Point,
            Fallback::Optional,
        ),
        p(
            "to",
            "End of the stretch",
            "Ende der Strecke",
            ParamKind::Point,
            Fallback::Optional,
        ),
        p(
            "ends",
            "Cut at both ends of the stretch too?",
            "Auch an beiden Enden der Strecke schneiden?",
            ParamKind::Flag,
            Fallback::Flag(false),
        ),
    ],
)];

#[derive(Clone, Copy)]
enum Parts {
    Equal(usize),
    /// Of one length; what is left over is at the end.
    Long(f64),
}

impl Parts {
    fn of(args: &Args) -> Result<Self, CommandError> {
        match (args.count("parts"), args.number("spacing")) {
            (Some(parts @ 0..=1), None) => Err(bad(
                "parts",
                format!("{parts} parts need no cut, give at least 2"),
                format!("Für {parts} Teile braucht es keinen Schnitt, mindestens 2 angeben"),
            )),
            (Some(parts), None) if parts > MOST_PARTS => Err(too_many("parts")),
            (Some(parts), None) => Ok(Self::Equal(parts)),
            (None, Some(spacing)) => Ok(Self::Long(spacing)),
            _ => Err(bad(
                "parts",
                "give either `parts` or `spacing`",
                "Entweder „parts“ oder „spacing“",
            )),
        }
    }

    /// How far from the start of a stretch the middles of its divisions are. Every part is as long as was asked, and
    /// the gaps lie between them. A cut at the start of the stretch takes the first half of a gap from it, `sawn`.
    fn divisions(self, stretch: f64, gap: f64, sawn: f64) -> Result<Vec<f64>, CommandError> {
        let middle = |part: f64, at: usize| {
            let at = at as f64;
            sawn + at * part + (at - 0.5) * gap
        };
        match self {
            Self::Equal(parts) => {
                let gaps = (parts as f64 - 1.0) * gap + 2.0 * sawn;
                let part = (stretch - gaps) / parts as f64;
                if part < TOLERANCE {
                    return Err(bad(
                        "gap",
                        "the gaps leave nothing of the parts",
                        "Die Lücken lassen von den Teilen nichts übrig",
                    ));
                }
                Ok((1..parts).map(|at| middle(part, at)).collect())
            }
            Self::Long(spacing) => {
                if stretch / (spacing + gap) > MOST_PARTS as f64 {
                    return Err(too_many("spacing"));
                }
                let middles = (1..=MOST_PARTS).map(|at| middle(spacing, at));
                // Where the last part ends at the latest.
                let ends = stretch - sawn - TOLERANCE + gap / 2.0;
                Ok(middles.take_while(|at| *at < ends).collect())
            }
        }
    }

    /// Why there is no division in a stretch.
    fn too_long(self, stretch: f64, is_timber: bool) -> Option<Message> {
        let Self::Long(spacing) = self else {
            return None;
        };
        if spacing < stretch - TOLERANCE {
            return None;
        }
        let (en, de) = if is_timber {
            ("it", "das Holz")
        } else {
            ("the stretch", "die Strecke")
        };
        Some(Message::new(
            format!(
                "a part is to be {} mm long, and {en} is only {} mm long",
                mm(spacing, Language::English),
                mm(stretch, Language::English),
            ),
            format!(
                "ein Teil soll {} mm lang werden, und {de} ist nur {} mm lang",
                mm(spacing, Language::German),
                mm(stretch, Language::German),
            ),
        ))
    }

    /// Why there is one part between the cuts at both ends of a stretch, and shorter than asked.
    fn too_short(self, room: f64) -> Option<Message> {
        let Self::Long(spacing) = self else {
            return None;
        };
        let say = |language| (mm(spacing, language), mm(room, language));
        let (en, de) = (say(Language::English), say(Language::German));
        (spacing > room + TOLERANCE).then(|| {
            Message::new(
                format!(
                    "a part is to be {} mm long, and between the cuts at both ends there are only {} mm",
                    en.0, en.1
                ),
                format!(
                    "ein Teil soll {} mm lang werden, und zwischen den Schnitten an beiden Enden sind nur {} mm",
                    de.0, de.1
                ),
            )
        })
    }
}

fn too_many(name: &str) -> CommandError {
    bad(
        name,
        format!("would make more than {MOST_PARTS} parts"),
        format!("würde mehr als {MOST_PARTS} Teile ergeben"),
    )
}

/// Where timbers are cut: from a point in a direction of length one.
struct Stretch {
    from: DVec3,
    along: DVec3,
    length: f64,
}

impl Stretch {
    /// Along the axis of a timber, from where it really begins to where it ends.
    fn of_timber(geometry: &dyn Geometry, model: &Model, id: ElementId) -> Option<Self> {
        let frame = model.element(id)?.frame;
        let (from, to) = taking::finished_span(geometry, model, id)?;
        Some(Self {
            from: frame.point_to_world(DVec3::X * from),
            along: frame.x(),
            length: to - from,
        })
    }

    fn at(&self, way: f64) -> DVec3 {
        self.from + self.along * way
    }
}

/// How far along a stretch the axis of a timber goes that lies along it.
fn reach(geometry: &dyn Geometry, model: &Model, id: ElementId, along: &Stretch) -> Option<f64> {
    let own = Stretch::of_timber(geometry, model, id)?;
    let far = [0.0, own.length].map(|at| (own.at(at) - along.from).dot(along.along));
    let is_along = own.along.dot(along.along).abs() > 1.0 - 1e-9;
    is_along.then_some(far[0].max(far[1]))
}

/// The timbers that are cut at the same places.
struct Batch {
    ids: Vec<ElementId>,
    stretch: Stretch,
}

/// Why the last cut is not made: behind it there would be no more than a gap, so the last part stays longer.
fn no_rest(rest: f64, gap: f64) -> Message {
    let say = |language| (mm(rest, language), mm(gap, language));
    let (en, de) = (say(Language::English), say(Language::German));
    Message::new(
        format!(
            "behind the last part only {} mm would be left, no more than the gap of {} mm",
            en.0, en.1
        ),
        format!(
            "hinter dem letzten Teil blieben nur {} mm, nicht mehr als die Lücke von {} mm",
            de.0, de.1
        ),
    )
}

/// Splices the parts of a timber where they meet at a division. The plain cuts at the ends of a stretch are none.
fn splice_parts(
    model: &mut Model,
    parts: &[ElementId],
    (stretch, divisions): (&Stretch, &[f64]),
    options: SpliceOptions,
) -> Result<Vec<u64>, CommandError> {
    let mut placed = Vec::new();
    for id in parts {
        let Some(element) = model.element(*id) else {
            continue;
        };
        if let Kind::Beam { length, .. } = element.kind {
            let ends = [0.0, length].map(|x| {
                let end = element.frame.point_to_world(DVec3::X * x);
                stretch.along.dot(end - stretch.from)
            });
            placed.push((ends[0].min(ends[1]), ends[0].max(ends[1]), *id));
        }
    }
    let mut made = Vec::new();
    for division in divisions {
        let is_there = |at: f64| (at - division).abs() < TOLERANCE;
        let before = placed.iter().find(|(_, to, _)| is_there(*to));
        let behind = placed.iter().find(|(from, _, _)| is_there(*from));
        let (Some((start, _, before)), Some((_, end, behind))) = (before, behind) else {
            continue;
        };
        let shorter = (division - start).min(end - division);
        let splice =
            suggest::splice(model, *before, *behind, options).map_err(|why| match why {
                IssueKind::CutsAwayPart => too_short(shorter),
                _ => apart(model, *before, *behind, &why),
            })?;
        made.push(model.add_joint(splice).map_err(model_error)?.0);
    }
    Ok(made)
}

/// The splices at the ends of a part need all of its length. The last one can be much shorter than the others.
fn too_short(part: f64) -> CommandError {
    CommandError::Refused(Message::new(
        format!(
            "a part is only {} mm long, too short for its splices. Make fewer or shorter parts, or give a smaller `length` of the splice",
            mm(part, Language::English)
        ),
        format!(
            "ein Teil ist nur {} mm lang, zu kurz für seine Stöße. Mach weniger oder kürzere Teile, oder gib mit „length“ einen kürzeren Stoß an",
            mm(part, Language::German)
        ),
    ))
}

fn askew() -> Message {
    Message::new(
        "a splice needs a beam that lies along the stretch",
        "ein Stoß braucht einen Balken, der entlang der Strecke liegt",
    )
}

/// Takes the timbers out that can have no splice, and says why.
fn only_along(model: &Model, batch: &mut Batch, skipped: &mut Vec<(ElementId, Message)>) {
    let along = batch.stretch.along;
    batch.ids.retain(|id| {
        let element = model.element(*id);
        let fits = element.is_some_and(|element| {
            matches!(element.kind, Kind::Beam { .. })
                && element.frame.x().dot(along).abs() > 1.0 - ALIGNED
        });
        if !fits {
            skipped.push((*id, askew()));
        }
        fits
    });
}

impl Session {
    pub(crate) fn modify_cut_up(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let parts = Parts::of(args)?;
        let gap = need(args.number("gap"), "gap")?;
        let clearance = need(args.number("clearance"), "clearance")?;
        let kind = need(args.choice("kind"), "kind")?;
        let splice = (kind != CUT).then(|| SpliceOptions {
            kind: splice_kind(kind),
            length: args.number("length"),
            clearance,
            step: None,
            face_clearance: 0.0,
            wedge: 0.0,
        });
        let has_ends = args.flag("ends") == Some(true);
        if splice.is_some() && gap > 0.0 {
            return Err(bad(
                "gap",
                "a splice has no gap, give its `clearance`",
                "Ein Stoß hat keine Lücke, dafür gibt es „clearance“",
            ));
        }
        for name in ["length", "clearance"] {
            if splice.is_none() && args.number(name).is_some_and(|value| value > 0.0) {
                return Err(bad(
                    name,
                    "belongs to a splice, name its `kind`",
                    "Das gehört zu einem Stoß, dessen Art „kind“ nennt",
                ));
            }
        }
        let common = match (args.vector("from"), args.vector("to")) {
            (Some(from), Some(to)) => {
                let length = (to - from).length();
                if length < frato_geom::POINT_TOLERANCE {
                    return Err(bad(
                        "to",
                        "the stretch has no length",
                        "Die Strecke hat keine Länge",
                    ));
                }
                let along = (to - from) / length;
                Some(Stretch {
                    from,
                    along,
                    length,
                })
            }
            (None, None) if has_ends => {
                return Err(bad(
                    "ends",
                    "goes with a stretch from one point to another",
                    "Das gehört zu einer Strecke von einem Punkt zum anderen",
                ));
            }
            (None, None) => None,
            (from, _) => {
                return Err(bad(
                    if from.is_some() { "to" } else { "from" },
                    "a stretch needs both points",
                    "Eine Strecke braucht beide Punkte",
                ));
            }
        };
        let geometry = self
            .with_engine(|engine| Arc::clone(engine.geometry()))
            .ok_or_else(busy)?;
        self.edit(
            Message::new("Cut into parts", "In Teile schneiden"),
            None,
            move |doc, out| {
                let geometry = geometry.as_ref();
                let before = doc.model.clone();
                let asked = Coverage::new(ids.iter().copied(), []);
                let is_alone = common.is_none();
                let mut skipped = Vec::new();
                let mut batches = Vec::new();
                if let Some(stretch) = common {
                    batches.push(Batch {
                        ids: ids.clone(),
                        stretch,
                    });
                } else {
                    for &id in &ids {
                        match Stretch::of_timber(geometry, &before, id) {
                            Some(stretch) => batches.push(Batch {
                                ids: vec![id],
                                stretch,
                            }),
                            None => skipped.push((id, no_axis())),
                        }
                    }
                }
                let mut done: BTreeMap<ElementId, Vec<ElementId>> = BTreeMap::new();
                let mut joints = Vec::new();
                let mut placed = BTreeSet::new();
                for mut batch in batches {
                    if splice.is_some() {
                        only_along(&before, &mut batch, &mut skipped);
                    }
                    let Batch { ids, stretch } = batch;
                    let sawn = if has_ends { gap / 2.0 } else { 0.0 };
                    let mut divisions = parts.divisions(stretch.length, gap, sawn)?;
                    let end = stretch.length - sawn;
                    let mut no_room = None;
                    if (is_alone || has_ends)
                        && let Some(last) = divisions.pop_if(|at| *at + gap / 2.0 > end - TOLERANCE)
                    {
                        no_room = Some(at_site(last, no_rest(end - last + gap / 2.0, gap)));
                    } else if !is_alone {
                        // A timber may go on behind the stretch, or end in the gap of a cut.
                        for id in &ids {
                            let end = reach(geometry, &before, *id, &stretch);
                            if let Some(end) = end {
                                for &at in &divisions {
                                    let rest = end - at + gap / 2.0;
                                    if rest > TOLERANCE && rest <= gap + TOLERANCE {
                                        skipped.push((*id, at_site(at, no_rest(rest, gap))));
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    let too_long = parts.too_long(stretch.length, is_alone);
                    let too_short = has_ends.then(|| parts.too_short(end - sawn)).flatten();
                    let ends = has_ends.then_some([0.0, stretch.length]);
                    let mut own: BTreeMap<ElementId, Vec<ElementId>> =
                        ids.iter().map(|id| (*id, vec![*id])).collect();
                    let mut refused = Vec::new();
                    // Also those that only lost an end.
                    let mut cut = BTreeSet::new();
                    for at in divisions.iter().copied().chain(ends.into_iter().flatten()) {
                        let all: Vec<ElementId> = own.values().flatten().copied().collect();
                        let plane = (stretch.at(at), stretch.along, gap);
                        let mut notes = Vec::new();
                        let through = cut_through(geometry, doc, &mut notes, &all, plane)?;
                        let Through {
                            pieces,
                            skipped: left,
                        } = through;
                        // The next cut may move a joint on, so where it is gets told once all are made.
                        let told = without_places(&doc.model, &pieces, &mut notes);
                        placed.extend(told);
                        out.notes.extend(notes);
                        // A part that lies beside the plane is none that was refused.
                        let left: BTreeMap<_, _> = left.into_iter().collect();
                        let miss = sawing::misses();
                        for (&whole, made) in &mut own {
                            let why = made.iter().filter_map(|id| left.get(id));
                            let why = why.filter(|why| **why != miss).cloned();
                            refused.extend(why.map(|why| (whole, at, why)));
                            if made.iter().any(|id| pieces.contains_key(id)) {
                                cut.insert(whole);
                            }
                            let new = made.iter().filter_map(|id| pieces.get(id));
                            let new: Vec<ElementId> =
                                new.flat_map(|new| new.iter().skip(1)).copied().collect();
                            made.extend(new);
                        }
                    }
                    // Where is of use only to somebody who finds the other cuts made.
                    skipped.extend(refused.into_iter().map(|(id, at, why)| {
                        let is_cut = cut.contains(&id);
                        (id, if is_cut { at_site(at, why) } else { why })
                    }));
                    for (id, made) in own {
                        // Beside the stretch lies what has another reason.
                        if made.len() > 1 || is_alone {
                            let why = no_room.clone().or_else(|| too_short.clone());
                            skipped.extend(why.map(|why| (id, why)));
                        }
                        if !cut.contains(&id) {
                            if !skipped.iter().any(|(known, _)| *known == id) {
                                skipped.push((id, too_long.clone().unwrap_or_else(sawing::misses)));
                            }
                            continue;
                        }
                        if let Some(options) = splice {
                            let at = (&stretch, divisions.as_slice());
                            joints.extend(splice_parts(&mut doc.model, &made, at, options)?);
                        }
                        done.insert(id, made);
                    }
                }
                let left: BTreeSet<_> = skipped
                    .iter()
                    .map(|(id, _)| *id)
                    .filter(|id| !done.contains_key(id))
                    .collect();
                check_rows(asked, &done, left.into_iter())?;
                if done.is_empty() {
                    return Err(none_cut(&before, &ids, skipped));
                }
                for joint in placed {
                    for (whole, made) in &done {
                        out.notes.extend(place_of(&doc.model, joint, *whole, made));
                    }
                }
                let told = skipped.iter().map(|(id, why)| {
                    let name = before.called(*id);
                    if done.contains_key(id) {
                        not_everywhere(&name, why)
                    } else {
                        alone_note(&name, why)
                    }
                });
                out.notes.extend(told);
                doc.plans_follow_split(&done, &mut out.notes)?;
                let mut seen = Vec::new();
                out.notes.retain(|note| {
                    let is_new = !seen.contains(note);
                    seen.push(note.clone());
                    is_new
                });
                out.value = json!({ "pieces": listed(done.into_values()), "joints": joints });
                Ok(())
            },
        )
    }
}

/// Says at which of the pieces of a timber a joint is.
fn place_of(
    model: &Model,
    joint: JointId,
    whole: ElementId,
    pieces: &[ElementId],
) -> Option<Message> {
    let named = model.joint(joint)?.elements();
    let own = pieces.iter().filter(|id| named.contains(id)).copied();
    let own: Vec<ElementId> = own.collect();
    (!own.is_empty()).then(|| placed_note(model, joint, whole, &own))
}

/// Takes out the notes that say at which piece a joint is after one cut, and names those joints.
fn without_places(
    model: &Model,
    pieces: &BTreeMap<ElementId, Vec<ElementId>>,
    notes: &mut Vec<Message>,
) -> Vec<JointId> {
    let mut told = Vec::new();
    if notes.is_empty() {
        return told;
    }
    for joint in model.joints() {
        for (whole, pieces) in pieces {
            if let Some(note) = place_of(model, joint.id, *whole, pieces)
                && notes.contains(&note)
            {
                notes.retain(|known| *known != note);
                told.push(joint.id);
            }
        }
    }
    told
}

fn no_axis() -> Message {
    Message::new(
        "only a beam has an axis to be cut along. Give a stretch with `from` and `to`",
        "nur ein Balken hat eine Achse, an der geteilt wird. Gib mit „from“ und „to“ eine Strecke an",
    )
}

/// Tells of a timber that is not cut at every division.
fn not_everywhere(name: &str, why: &Message) -> Message {
    Message {
        en: format!("{name} was not cut at every division: {}", why.en),
        de: format!(
            "{name} wurde nicht an jeder Teilung geschnitten: {}",
            why.de
        ),
        ..why.clone()
    }
}

fn at_site(at: f64, mut why: Message) -> Message {
    let en = mm(at, Language::English);
    let de = mm(at, Language::German);
    why.en = format!("at {en} mm along the stretch: {}", why.en);
    why.de = format!("bei {de} mm auf der Strecke: {}", why.de);
    why
}
