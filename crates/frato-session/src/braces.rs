//! Braces ("Kopfbänder"): one command for all corners between the chosen posts and purlins. What a
//! brace is and why it stays a loose timber is in `docs/specs/frames.md`.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, number, plural,
};
use frato_geom::DVec3;
use frato_timber::brace::{BraceError, BraceOptions, BraceTenon, Corner, Shortened, corners};
use frato_timber::suggest::workshop_tenon_length;
use frato_timber::{ElementId, IssueKind, JointId, JointParams, Model, TenonDirection};
use serde_json::json;

use crate::commands::{model_error, refused};
use crate::doc::Doc;
use crate::joints::say_behind;
use crate::modelling::world_box;
use crate::modules::Module;
use crate::pairing::{CONTACT, LEVEL, touch};
use crate::params::{Args, bad, need};
use crate::session::Session;
use crate::specs::{PRESET, TENON_DIRECTION, choice, p, spec, t, tenon_direction};
use crate::stayed::say_left_behind;
use crate::usual_workshop::UsualBraces;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "joint.brace" => session.joint_brace(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

/// Most braces one command makes.
const MOST: usize = 1_000;
/// A timber that rises more than this (the sine of the angle) is no rail for a post: 45 degrees.
const STEEP: f64 = 0.708;
/// A direction names a side that lies this near to it (cosine): 45 degrees.
const THAT_WAY: f64 = 0.7;

static SIDES: [Choice; 2] = [
    choice("both", "Both", "Beide"),
    choice(
        "inner",
        "Inner (between the posts)",
        "Innen (zwischen den Pfosten)",
    ),
];

static MEASURES: [Choice; 2] = [
    choice("edge", "Outer edge", "Außenkante"),
    choice("axis", "Axis", "Achse"),
];

static LANGUAGES: [Choice; 2] = [
    choice("de", "German", "Deutsch"),
    choice("en", "English", "Englisch"),
];

static SPECS: &[CommandSpec] = &[spec(
    "joint.brace",
    t("brace", "kopfband"),
    t("Braces", "Kopfbänder"),
    t(
        "Puts a brace with tenons into every corner where a chosen post ends at a chosen purlin, on both sides of the post as far as there is room. The leg is measured along the post from the inner corner to the outer edge of the brace. Section and leg come from the workshop settings if left out. Name just two timbers to brace any other corner.",
        "Setzt Kopfbänder mit Zapfen in alle Ecken, wo ein gewählter Pfosten an einer gewählten Pfette endet, auf beiden Seiten des Pfostens, soweit Platz ist. Der Schenkel wird am Pfosten vom inneren Eck bis zur Außenkante des Kopfbands gemessen. Ohne Angabe gelten Querschnitt und Schenkel aus den Einstellungen. Für eine andere Ecke nur die beiden Hölzer nennen.",
    ),
    CommandGroup::Joint,
    None,
    &[
        p(
            "elements",
            "Elements (posts and purlins)",
            "Hölzer (Pfosten und Pfetten)",
            ParamKind::Elements,
            Fallback::Optional,
        ),
        p(
            "leg",
            "Leg (along the post, from the inner corner)",
            "Schenkel (am Pfosten, vom inneren Eck aus)",
            ParamKind::Length,
            Fallback::Number(UsualBraces::LEG),
        ),
        p(
            "angle",
            "Angle (to the purlin)",
            "Winkel (zur Pfette)",
            ParamKind::Angle,
            Fallback::Number(std::f64::consts::FRAC_PI_4),
        ),
        p(
            "width",
            "Width",
            "Breite",
            ParamKind::Length,
            Fallback::Number(UsualBraces::WIDTH),
        ),
        p(
            "height",
            "Height",
            "Höhe",
            ParamKind::Length,
            Fallback::Number(UsualBraces::HEIGHT),
        ),
        p(
            "sides",
            "Sides (of the post)",
            "Seiten (des Pfostens)",
            ParamKind::Choice(&SIDES),
            Fallback::Text("both"),
        ),
        p(
            "towards",
            "Direction (from the post, such as x or -x; without it every one)",
            "Richtung (vom Pfosten weg, etwa x oder -x; ohne Angabe jede)",
            ParamKind::Direction,
            Fallback::Optional,
        ),
        p(
            "measure",
            "Leg to (outer edge or axis of the brace)",
            "Schenkel bis (Außenkante oder Achse des Kopfbands)",
            ParamKind::Choice(&MEASURES),
            Fallback::Text("edge"),
        ),
        p(
            "tenon",
            "Tenon length (flat and square: depth in the other beam, 55 if left out; along: workshop setting; 0: the ends are only cut to fit)",
            "Zapfenlänge (abgestirnt und rechtwinklig: Tiefe im anderen Holz, ohne Angabe 55; längs: Einstellung; 0: die Enden werden nur angeschnitten)",
            ParamKind::Length,
            Fallback::Optional,
        ),
        p(
            "thickness",
            "Tenon thickness",
            "Zapfendicke",
            ParamKind::Length,
            Fallback::Number(40.0),
        ),
        p(
            "play",
            "Play (in the mortises)",
            "Spiel (im Zapfenloch)",
            ParamKind::Length,
            Fallback::Number(0.0),
        ),
        TENON_DIRECTION,
        p("name", "Name", "Name", ParamKind::Text, Fallback::Optional),
        p(
            "material",
            "Material (otherwise from the purlin, post or workshop setting)",
            "Material (sonst von der Pfette, vom Pfosten oder aus der Einstellung)",
            ParamKind::Text,
            Fallback::Optional,
        ),
        p(
            "language",
            "Language of the name",
            "Sprache des Namens",
            ParamKind::Choice(&LANGUAGES),
            Fallback::Optional,
        ),
        PRESET,
    ],
)];

/// Millimetres for a message: whole ones, or with one decimal if there is one.
pub(crate) fn mm(value: f64, language: Language) -> String {
    let decimals = usize::from((value - value.round()).abs() >= 0.05);
    number(value, decimals, language)
}

/// The corners between the timbers, and why those that touch have none. The finished timbers count, so that a post
/// that was fitted to its purlin stands there. What meets only as it is drawn counts as well, such as a post with a
/// tenon through the purlin.
fn all_corners(model: &Model, ids: &[ElementId]) -> (Vec<Corner>, BTreeMap<ElementId, Message>) {
    let finished = model.as_finished(ids);
    let boxes: Vec<_> = ids
        .iter()
        .filter_map(|id| {
            let boxes = [&finished, model].map(|of| of.element(*id).map(world_box));
            let [Some(finished), Some(drawn)] = boxes else {
                return None;
            };
            Some((*id, (finished.0.min(drawn.0), finished.1.max(drawn.1))))
        })
        .collect();
    let (mut found, mut refusals) = (Vec::new(), BTreeMap::new());
    for (i, (a, box_a)) in boxes.iter().enumerate() {
        for (b, box_b) in boxes.iter().skip(i + 1) {
            if !touch(box_a, box_b, CONTACT) {
                continue;
            }
            // A drawn end can still give a corner. If neither does, keep the
            // finished refusal unless only the drawn timbers meet.
            let (source, result) = match corners(&finished, *a, *b) {
                Ok(pair) => (&finished, Ok(pair)),
                Err(first) => match corners(model, *a, *b) {
                    Err(_) if first != IssueKind::DoNotMeet => (&finished, Err(first)),
                    drawn => (model, drawn),
                },
            };
            let issue = match result {
                Ok(pair) if !pair.is_empty() => {
                    found.extend(pair);
                    continue;
                }
                Ok(_) => None,
                Err(IssueKind::DoNotMeet) if ids.len() > 2 => continue,
                Err(issue) => Some(issue),
            };
            if let Some((post, why)) = missed_head(source, *a, *b, issue.as_ref()) {
                refusals.entry(post).or_insert(why);
            } else if ids.len() == 2
                && let Some(issue) = issue
            {
                refusals.insert(*a, Message::from(&issue));
            }
        }
    }
    (found, refusals)
}

/// A refusal at a sill or between two crossing rails says nothing about a post head.
/// Check the upper end in the rail's own frame: its world box may span the whole drawing.
fn missed_head(
    model: &Model,
    a: ElementId,
    b: ElementId,
    issue: Option<&IssueKind>,
) -> Option<(ElementId, Message)> {
    let (one, two) = (model.element(a)?, model.element(b)?);
    let (id, post, rail) = if one.frame.x().z.abs() > two.frame.x().z.abs() {
        (a, one, two)
    } else {
        (b, two, one)
    };
    let up = post.frame.x();
    if up.z * up.z < 1.0 - LEVEL * LEVEL || rail.frame.x().z.abs() > STEEP {
        return None;
    }
    let section = post.section()?;
    let x = if up.z > 0.0 { post.length() } else { 0.0 };
    let head = DVec3::new(x, section.width() / 2.0, section.height() / 2.0);
    let at = rail.frame.point_to_local(post.frame.point_to_world(head));
    rail.section()?;
    let bounds = rail.own_bounds()?;
    if at.distance(at.clamp(bounds.min, bounds.max)) > CONTACT {
        return None;
    }
    let name = model.called(id);
    let mut why = issue.map(Message::from).unwrap_or_else(|| {
        Message::new(
            "neither side has room for a brace",
            "auf keiner Seite ist Platz für ein Kopfband.",
        )
    });
    if matches!(issue, Some(IssueKind::Askew)) {
        // The nearest side of the post must be parallel to the plane of the frame.
        let across = up.cross(rail.frame.x()).normalize_or_zero();
        let angle = |frame: &frato_geom::Frame| {
            let y = frame.y().dot(across).abs();
            let z = frame.z().dot(across).abs();
            y.min(z).atan2(y.max(z)).to_degrees()
        };
        let degrees = angle(&post.frame).max(angle(&rail.frame));
        why.en += &format!(
            ". The sides are {degrees:.2}° out of line. Turn the post parallel to the purlin with “modify.rotate”."
        );
        why.de += &format!(
            " Die Seiten weichen um {}° ab. Den Pfosten mit „drehen“ parallel zur Pfette stellen.",
            number(degrees, 2, Language::German)
        );
    }
    Some((
        id,
        Message::new(
            format!("No brace at {name}: {}.", why.en.trim_end_matches('.')),
            format!("Kein Kopfband an {name}: {}", why.de),
        ),
    ))
}

/// Among many timbers only the corners under a purlin on a post are meant.
fn is_head(model: &Model, corner: &Corner) -> bool {
    let rises = |id: ElementId| model.element(id).map(|e| e.frame.x().z.abs());
    let is_upright = rises(corner.post).is_some_and(|z| z * z >= 1.0 - LEVEL * LEVEL);
    is_upright && rises(corner.rail).is_some_and(|z| z <= STEEP) && corner.down.z < 0.0
}

/// Whether another post stands at the same purlin on the side that the corner opens to.
fn is_between(corner: &Corner, all: &[Corner]) -> bool {
    let others = all.iter().filter(|other| other.rail == corner.rail);
    let mut others = others.filter(|other| other.post != corner.post);
    others.any(|other| (other.at - corner.at).dot(corner.along) > 0.0)
}

/// The names, at most five of them.
pub(crate) fn listed(names: &[String], more: &str) -> String {
    const SHOWN: usize = 5;
    let mut list = names.iter().take(SHOWN).cloned().collect::<Vec<_>>();
    if names.len() > SHOWN {
        list.push(format!("{} {more}", names.len() - SHOWN));
    }
    list.join(", ")
}

/// What kept corners free.
#[derive(Default)]
struct LeftOut {
    count: usize,
    no_room: Vec<Message>,
    /// A brace that is there already, and how many corners have one.
    taken: Vec<ElementId>,
}

fn why(model: &Model, corner: &Corner, error: &BraceError) -> Message {
    let post = model.called(corner.post);
    match error {
        BraceError::TooFlat => Message::new(
            format!("at {post} the angle leaves a brace that is too flat at one of its ends"),
            format!("an {post} läge das Kopfband mit diesem Winkel an einem Ende zu flach an"),
        ),
        BraceError::LegTooShort { least } => {
            let say = |language| number(least.ceil(), 0, language);
            Message::new(
                format!(
                    "the leg is too short for this section, it takes at least {} mm",
                    say(Language::English)
                ),
                format!(
                    "der Schenkel ist zu kurz für diesen Querschnitt, nötig sind mindestens {} mm",
                    say(Language::German)
                ),
            )
        }
        BraceError::NoRoom {
            timber,
            there,
            needed,
            by_tenon,
        } => {
            let name = model.called(*timber);
            let say = |language| (mm(*there, language), mm(*needed, language));
            let ((en, needs), (de, braucht)) = (say(Language::English), say(Language::German));
            let (why, warum) = if *by_tenon {
                (
                    ", or the tenon comes out at the end",
                    ", sonst kommt der Zapfen am Ende heraus",
                )
            } else {
                ("", "")
            };
            if *timber == corner.post {
                Message::new(
                    format!(
                        "{name} goes on for only {en} mm from the corner, it takes {needs} mm{why}"
                    ),
                    format!(
                        "{name} geht vom Eck nur {de} mm weiter, nötig sind {braucht} mm{warum}"
                    ),
                )
            } else {
                Message::new(
                    format!("beside {post}, {name} ends after {en} mm, it takes {needs} mm{why}"),
                    format!(
                        "neben {post} endet {name} nach {de} mm, nötig sind {braucht} mm{warum}"
                    ),
                )
            }
        }
        BraceError::InAir { timber } => {
            let name = model.called(*timber);
            Message::new(
                format!(
                    "at {post} the brace would not lie on {name} with its whole end, as wood is cut away there"
                ),
                format!(
                    "an {post} läge das Kopfband nicht mit dem ganzen Ende an {name} an, weil dort Holz weggeschnitten ist"
                ),
            )
        }
        BraceError::Other(issue) => {
            let issue = with_way_out(issue);
            Message::new(
                format!("at {post}: {}", issue.en),
                format!("an {post}: {}", issue.de),
            )
        }
    }
}

/// Why a timber gets no tenon. One that is too thin for a level mortise may take another one, and that is said too.
pub(crate) fn with_way_out(issue: &IssueKind) -> Message {
    let mut why = Message::from(issue);
    if matches!(issue, IssueKind::TenonTooDeep { .. }) {
        why.en +=
            ". Timbers as thin as this take “tenon_direction=axis” or “tenon_direction=square”.";
        why.de += " Für so dünne Hölzer gibt es „zapfenrichtung=längs“ oder „zapfenrichtung=rechtwinklig“.";
    }
    why
}

impl LeftOut {
    fn notes(&self, model: &Model) -> Vec<Message> {
        let mut notes = Vec::new();
        if let Some(first) = self.no_room.first() {
            let n = self.no_room.len();
            let example = |en: bool| match (n, en) {
                (1, _) => "",
                (_, true) => "for example ",
                (_, false) => "zum Beispiel ",
            };
            notes.push(Message::new(
                format!(
                    "{n} {} got none: {}{}.",
                    plural(n, "corner", "corners"),
                    example(true),
                    first.en
                ),
                format!(
                    "{n} {} frei: {}{}.",
                    plural(n, "Ecke bleibt", "Ecken bleiben"),
                    example(false),
                    first.de
                ),
            ));
        }
        if let Some(first) = self.taken.first() {
            let (n, name) = (self.taken.len(), model.called(*first));
            notes.push(Message::new(
                format!(
                    "{n} {} a brace already, for example {name}.",
                    plural(n, "corner has", "corners have")
                ),
                format!(
                    "{n} {} schon ein Kopfband, zum Beispiel {name}.",
                    plural(n, "Ecke hat", "Ecken haben")
                ),
            ));
        }
        notes
    }
}

/// Says so if some of the new tenons are shorter than wanted because of the lean of their braces.
pub(crate) fn less_deep(model: &Model, new: &BTreeSet<JointId>, was: f64) -> Option<Message> {
    let depths = new.iter().filter_map(|id| match &model.joint(*id)?.params {
        JointParams::Tenon(tenon) if tenon.length < was => Some(tenon.length),
        _ => None,
    });
    let least = depths.reduce(f64::min)?;
    let say = |language| (mm(least, language), mm(was, language));
    let ((en, was_en), (de, was_de)) = (say(Language::English), say(Language::German));
    Some(Message::new(
        format!(
            "Because of the slope, tenons of these braces are only {en} mm deep and not {was_en}, so that 10 mm of their ends stay."
        ),
        format!(
            "Wegen der Schräge sind Zapfen dieser Kopfbänder nur {de} mm tief statt {was_de}, damit an ihrem Ende 10 mm stehen bleiben."
        ),
    ))
}

/// Says which tenons became shorter, and where that was not enough.
fn say_shortened(
    model: &Model,
    done: &[Shortened],
    new: &BTreeSet<JointId>,
    was: f64,
    notes: &mut Vec<Message>,
) {
    let name = |done: &&Shortened| model.called(done.host);
    let shorter: Vec<&Shortened> = done.iter().filter(|d| !d.joints.is_empty()).collect();
    if let Some(least) = shorter.iter().map(|d| d.length).reduce(f64::min) {
        let hosts: Vec<String> = shorter.iter().map(name).collect();
        let older = shorter
            .iter()
            .flat_map(|d| &d.joints)
            .filter(|id| !new.contains(id));
        let older = older.filter_map(|id| match &model.joint(*id)?.params {
            JointParams::Tenon(tenon) => Some(model.called(tenon.guest)),
            _ => None,
        });
        let older: Vec<String> = older.collect();
        let say = |language| (mm(least, language), mm(was, language));
        let ((en, was_en), (de, was_de)) = (say(Language::English), say(Language::German));
        let mut note = Message::new(
            format!(
                "The tenons in {} are {en} mm long and not {was_en}, so that they do not run into each other",
                listed(&hosts, "more")
            ),
            format!(
                "Die Zapfen in {} sind {de} mm lang statt {was_de}, damit sie sich nicht treffen",
                listed(&hosts, "weitere")
            ),
        );
        if !older.is_empty() {
            note.en
                .push_str(&format!("; so are those of {}", listed(&older, "more")));
            note.de
                .push_str(&format!("; auch die von {}", listed(&older, "weitere")));
        }
        note.en.push('.');
        note.de.push('.');
        notes.push(note);
    }
    let meeting: Vec<&Shortened> = done.iter().filter(|d| !d.is_apart).collect();
    if !meeting.is_empty() {
        let hosts: Vec<String> = meeting.iter().map(name).collect();
        notes.push(Message::new(
            format!(
                "In {} the tenons still run into each other, however short. Put one pair lower with a longer leg, or leave the tenons out with tenon=0.",
                listed(&hosts, "more")
            ),
            format!(
                "In {} treffen sich die Zapfen auch gekürzt noch. Setz ein Paar mit längerem Schenkel tiefer, oder lass die Zapfen mit zapfenlänge=0 weg.",
                listed(&hosts, "weitere")
            ),
        ));
    }
}

/// How many there are, their section and how long they are to be sawn.
fn summary(model: &Model, made: &[ElementId], (width, height): (f64, f64)) -> Message {
    let n = made.len();
    let lengths = made.iter().filter_map(|id| model.part(*id).ok());
    let lengths = lengths.map(|part| frato_lists::written(part.gross_length(), 1.0, 1));
    let (low, high) = lengths.fold((f64::MAX, 0.0_f64), |(low, high), length| {
        (low.min(length), high.max(length))
    });
    let say = |language, to: &str| {
        let (width, height) = (mm(width, language), mm(height, language));
        let long = if high - low < 0.05 {
            number(high, 1, language)
        } else {
            format!(
                "{} {to} {}",
                number(low, 1, language),
                number(high, 1, language)
            )
        };
        format!("{width} × {height} mm, {long} mm")
    };
    Message::new(
        format!(
            "{n} {} made, {} long to saw.",
            plural(n, "brace was", "braces were"),
            say(Language::English, "to")
        ),
        format!(
            "{n} {} angelegt, {} lang zu sägen.",
            plural(n, "Kopfband wurde", "Kopfbänder wurden"),
            say(Language::German, "bis")
        ),
    )
}

/// Lets what is fastened to walls, roofs and floors go along after these changed: braces with the corner
/// under their purlin, and bolts with the place where their timbers meet. `before` is the model as
/// it was.
pub(crate) fn go_along(
    doc: &mut Doc,
    before: &Model,
    notes: &mut Vec<Message>,
) -> Result<(), CommandError> {
    let gone = settle_free(doc, before, &BTreeMap::new())?;
    say_gone_along(&doc.model, &gone, notes);
    say_left_behind(before, doc, &BTreeSet::new(), notes);
    Ok(())
}

/// The first part of [`go_along`]: the braces that went along. The free timbers in `apart` are lifted by themselves.
pub(crate) fn settle_free(
    doc: &mut Doc,
    before: &Model,
    apart: &BTreeMap<ElementId, f64>,
) -> Result<Vec<ElementId>, CommandError> {
    let owned = doc.constructions.owners();
    let is_loose = |id| !owned.contains_key(&id) && !apart.contains_key(&id);
    let gone = doc.model.keep_legs(before, is_loose);
    let gone = gone.map_err(model_error)?;
    // Those of a construction are where its values want them already, and those that a rule sets are worked out later on.
    let made = doc.constructions.iter().flat_map(|own| own.joints());
    let mut made: BTreeSet<JointId> = made.collect();
    made.extend(doc.element_screws.by_rule());
    // What is in timbers of constructions alone got its place when these were worked out anew (`passed_by::keep_rows`).
    let rows = doc.model.joints().filter(|joint| {
        let mut elements = joint.params.elements().into_iter();
        !made.contains(&joint.id) && elements.all(|id| owned.contains_key(&id))
    });
    // One that holds another timber than before was put there with it.
    let put = doc.model.joints().filter(|joint| {
        let was = before.joint(joint.id).map(|was| was.params.elements());
        let mut elements = joint.params.elements().into_iter();
        was.is_some_and(|was| elements.any(|id| !was.contains(&id)))
    });
    let with_apart = doc.model.joints().filter(|joint| {
        let mut elements = joint.params.elements().into_iter();
        elements.any(|id| apart.contains_key(&id))
    });
    let rows = rows.chain(put).chain(with_apart);
    let rows: BTreeSet<JointId> = rows.map(|joint| joint.id).collect();
    let settled =
        (doc.model).settle_fasteners(before, |id| !made.contains(&id) && !rows.contains(&id));
    settled.map_err(model_error)?;
    Ok(gone)
}

/// Names the braces that went along, when everything is where it belongs. One whose purlin went out of the plane of the
/// corner does not meet its timbers any more.
pub(crate) fn say_gone_along(model: &Model, gone: &[ElementId], notes: &mut Vec<Message>) {
    let is_apart = |id: &&ElementId| {
        let mut joints = model.joints().filter(|joint| joint.enabled);
        joints.any(|joint| {
            let elements = joint.params.elements();
            let mut parts = elements.iter().filter_map(|id| model.part(*id).ok());
            elements.contains(id)
                && parts.any(|part| {
                    let mut issues = part.issues.iter();
                    issues.any(|own| own.joint == joint.id && own.kind == IssueKind::DoNotMeet)
                })
        })
    };
    let (apart, along): (Vec<&ElementId>, Vec<&ElementId>) = gone.iter().partition(is_apart);
    let names =
        |ids: &[&ElementId]| -> Vec<String> { ids.iter().map(|id| model.called(**id)).collect() };
    let (apart, along) = (names(&apart), names(&along));
    if !along.is_empty() {
        notes.push(Message::new(
            format!(
                "Went along with the purlin, the leg stays the same: {}.",
                listed(&along, "more")
            ),
            format!(
                "Mit der Pfette mitgegangen, der Schenkel bleibt gleich: {}.",
                listed(&along, "weitere")
            ),
        ));
    }
    if !apart.is_empty() {
        notes.push(Message::new(
            format!(
                "Do not meet their timbers any more: {}.",
                listed(&apart, "more")
            ),
            format!(
                "Treffen ihre Hölzer nicht mehr: {}.",
                listed(&apart, "weitere")
            ),
        ));
    }
}

/// Nothing could be made.
fn nothing(mut why: Vec<Message>) -> CommandError {
    if why.is_empty() {
        why.push(Message::new(
            "none of the chosen posts ends under one of the chosen purlins. For any other corner, name just its two timbers",
            "keiner der gewählten Pfosten endet unter einer der gewählten Pfetten. Für eine andere Ecke nur die beiden Hölzer nennen",
        ));
    }
    let list = |pick: fn(&Message) -> &String| {
        let list = why.iter().map(|m| pick(m).trim_end_matches('.').to_owned());
        list.collect::<Vec<_>>().join(". ")
    };
    refused(
        format!("No brace could be made: {}.", list(|m| &m.en)),
        format!(
            "Es konnte kein Kopfband angelegt werden: {}.",
            list(|m| &m.de)
        ),
    )
}

impl Session {
    fn joint_brace(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let mut ids = need(args.elements("elements"), "elements")?.to_vec();
        ids.sort();
        ids.dedup();
        if ids.len() < 2 {
            return Err(bad(
                "elements",
                "a corner needs two timbers, a post and a purlin",
                "Zu einer Ecke gehören zwei Hölzer, ein Pfosten und eine Pfette",
            ));
        }
        let brace = self.usual::<UsualBraces>();
        let section = (
            args.given_number("width").unwrap_or(brace.width),
            args.given_number("height").unwrap_or(brace.height),
        );
        let direction = need(args.choice("tenon_direction"), "tenon_direction")?;
        let direction = tenon_direction(direction);
        let usual = self.usual::<crate::UsualTenons>();
        let tenon = args.number("tenon");
        let not_taken = usual.not_on_a_slope(t("tenon", "zapfenlänge"));
        let not_taken = not_taken.filter(|_| tenon.is_none() && direction != TenonDirection::Axis);
        let tenon = tenon.unwrap_or_else(|| workshop_tenon_length(true, direction, usual.length));
        let options = BraceOptions {
            leg: args.given_number("leg").unwrap_or(brace.leg),
            angle: need(args.number("angle"), "angle")?,
            to_axis: args.choice("measure") == Some("axis"),
            section,
            tenon: (tenon > 0.0).then_some(BraceTenon {
                length: tenon,
                thickness: args.given_number("thickness").unwrap_or(usual.thickness),
                play: args.given_number("play").unwrap_or(usual.play),
                direction,
            }),
        };
        let only_inner = args.choice("sides") == Some("inner");
        let towards = args.vector("towards").map(DVec3::normalize_or_zero);
        let usual = t("Brace", "Kopfband").get(self.present_language());
        let name = args.text("name").unwrap_or(usual).to_owned();
        let material = args.given("material").then(|| {
            crate::usual_workshop::material_name(args.text("material").unwrap_or_default())
                .to_owned()
        });
        let workshop =
            crate::usual_workshop::material_name(&self.usual::<crate::UsualMaterials>().timber)
                .to_owned();
        self.edit(
            Message::new("Braces", "Kopfbänder setzen"),
            None,
            move |doc, outcome| {
                let is_pair = ids.len() == 2;
                let model = &mut doc.model;
                let (mut all, mut refusals) = all_corners(model, &ids);
                if !is_pair {
                    all.retain(|corner| is_head(model, corner));
                }
                let had_heads = !all.is_empty();
                let that_way = |corner: &Corner| {
                    towards.is_none_or(|way| {
                        corner.along.dot(way).max(corner.down.dot(way)) > THAT_WAY
                    })
                };
                let meant = all.iter().filter(|corner| that_way(corner));
                let meant = meant.filter(|corner| !only_inner || is_between(corner, &all));
                let meant: Vec<Corner> = meant.copied().collect();
                if meant.len() > MOST {
                    return Err(bad(
                        "elements",
                        format!("these have more than {MOST} corners; choose fewer"),
                        format!("Das sind mehr als {MOST} Ecken; weniger Hölzer wählen"),
                    ));
                }
                let mut left_out = LeftOut::default();
                let (mut made, mut joints) = (Vec::new(), BTreeSet::new());
                for corner in &meant {
                    if let Some(there) = model.brace_in(corner) {
                        left_out.taken.push(there);
                        continue;
                    }
                    let fitting = model.fit_brace(corner, &options);
                    let done = fitting.and_then(|mut brace| {
                        let attributes = &mut brace.element.attributes;
                        attributes.name.clone_from(&name);
                        attributes.material = material.clone().unwrap_or_else(|| {
                            let of = |id| model.element(id).map(|e| &e.attributes.material);
                            let mut both = [corner.rail, corner.post].into_iter().filter_map(of);
                            let named = both.find(|material| !material.is_empty());
                            named.cloned().unwrap_or_else(|| workshop.clone())
                        });
                        model.add_brace(brace).map_err(BraceError::Other)
                    });
                    match done {
                        Ok((id, own)) => {
                            refusals.remove(&corner.post);
                            made.push(id);
                            joints.extend(own);
                        }
                        Err(error) => {
                            let mut why = why(model, corner, &error);
                            // Only the first one is told.
                            if left_out.no_room.is_empty()
                                && let Some(leg) = model.longest_leg(corner, &options)
                            {
                                why.en += &format!("; a leg of up to {leg:.0} mm fits");
                                why.de += &format!("; bis {leg:.0} mm Schenkel passt es");
                            }
                            left_out.no_room.push(why);
                        }
                    }
                }
                left_out.count = left_out.no_room.len() + left_out.taken.len();
                if made.is_empty() {
                    let mut why: Vec<_> = refusals.into_values().collect();
                    why.extend(left_out.notes(model));
                    if why.is_empty() && had_heads {
                        why.push(Message::new(
                            "no corner faces the chosen direction or side",
                            "keine Ecke liegt in der gewählten Richtung oder auf der gewählten Seite",
                        ));
                    }
                    return Err(nothing(why));
                }
                let hosts: BTreeSet<ElementId> =
                    meant.iter().flat_map(|c| [c.post, c.rail]).collect();
                let less_deep = less_deep(model, &joints, tenon);
                let mut shortened = Vec::new();
                for host in hosts {
                    let done = model.part_tenons(host, &joints).map_err(model_error)?;
                    shortened.extend(done);
                }
                outcome.notes.push(summary(model, &made, section));
                outcome.notes.extend(refusals.into_values());
                outcome.notes.extend(not_taken);
                outcome.notes.extend(less_deep);
                say_shortened(model, &shortened, &joints, tenon, &mut outcome.notes);
                let own: Vec<JointId> = joints.iter().copied().collect();
                say_behind(model, &own, &mut outcome.notes);
                outcome.notes.extend(left_out.notes(model));
                outcome.value = json!({
                    "elements": made.iter().map(|id| id.0).collect::<Vec<_>>(),
                    "joints": joints.iter().map(|id| id.0).collect::<Vec<_>>(),
                    "left_out": left_out.count,
                });
                Ok(())
            },
        )
    }
}
