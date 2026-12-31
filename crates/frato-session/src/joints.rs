//! Joints as the commands name them: the view of a joint's parameters and the inverse, the edit.
//!
//! `describe` gives a joint's values in the form of the command that makes it (`joint.tenon` and
//! so on). `edit` takes some of the same keys and applies them to the joint. Values the commands
//! do not name (which end and face a joint belongs to, the tenon's offsets, the end cut's inset)
//! stay as they are, unless a change of the elements makes the model suggest them again.
//! Fasteners have their part of this in `fasteners.rs`.

use std::collections::BTreeSet;

use frato_command::{CommandError, Language, Message, Text, plural};
use frato_geom::DVec3;
use frato_timber::suggest::{
    self, BridleOptions, DovetailOptions, Refusal, SpliceOptions, StepOptions, TenonOptions,
};
use frato_timber::{
    Birdsmouth, Bracket, Bridle, Dovetail, Drilling, ElementId, End, EndCut, HalfLap, IssueKind,
    JointId, JointParams, Model, Notch, PlaneCut, RidgeCut, Section, Splice, SpliceKind, Step,
    StepKind, Tenon, TenonShape,
};
use serde_json::{Value, json};

use crate::braces::mm;
use crate::edges;
use crate::fasteners;
use crate::hangers;
use crate::heads;
use crate::onward::Line;
use crate::params::{Args, bad, need, shorten};
use crate::recesses;
use crate::specs::{t, tenon_direction, tenon_key};
use crate::splitting;

/// What stays of the host behind the mortise, square to its face, with its measure there and the length of tenon that
/// takes less than half. None where the host is a panel, or the tenon goes in at its end.
fn behind(model: &Model, tenon: &Tenon) -> Option<(f64, f64, f64)> {
    let place = model.tenon_place(tenon)?;
    let (guest, host) = (model.element(tenon.guest)?, model.element(tenon.host)?);
    let Section::Rect { width, height } = host.section()? else {
        return None;
    };
    let into = guest.frame.vector_to_world(place.shoulder);
    let into = host.frame.vector_to_local(into).abs();
    let size = if into.y > SQUARE {
        width
    } else if into.z > SQUARE {
        height
    } else {
        return None;
    };
    let lean = place.way.dot(place.shoulder);
    let stays = size - (tenon.length + tenon.play) * lean;
    let better = (0.4 * size / lean / 10.0).floor() * 10.0;
    (stays < size / 3.0 - 1e-6 && better > 0.0).then_some((stays.max(0.0), size, better))
}

/// Stored pegs already have their own name. Only a dowel can acquire it by placement.
pub(crate) fn placed_pegs(model: &Model) -> BTreeSet<JointId> {
    use frato_timber::FastenerKind;
    if !model.joints().any(|j| matches!(&j.params, JointParams::Fastener(row) if row.parts.kind == FastenerKind::Dowel)) {
        return BTreeSet::new();
    }
    model
        .fasteners()
        .into_iter()
        .filter(|group| {
            group
                .shafts
                .iter()
                .any(|shaft| shaft.kind == FastenerKind::Peg)
        })
        .map(|group| group.joint)
        .collect()
}

/// The joints that `joint.delete` takes away, and whether they were not told one by one.
pub(crate) fn to_release(
    model: &Model,
    selected: &BTreeSet<ElementId>,
    args: &Args,
) -> Result<(BTreeSet<JointId>, bool), CommandError> {
    let (one, numbers) = (args.joint("joint"), args.text("joints"));
    let (among, kind) = (args.elements("elements"), args.choice("kind"));
    let among: Option<BTreeSet<ElementId>> = among.map(|ids| ids.iter().copied().collect());
    if one.is_some() && numbers.is_some() || (one.is_some() || numbers.is_some()) && among.is_some()
    {
        return Err(bad(
            "joints",
            "give the numbers of the joints or the timbers, not both",
            "Entweder die Nummern der Verbindungen oder die Hölzer angeben, nicht beides",
        ));
    }
    // Older drawings store wooden pegs as dowels. Accept both the shown and stored kind.
    let pegs = if kind == Some("peg") {
        placed_pegs(model)
    } else {
        BTreeSet::new()
    };
    let is_of_kind = |id: &JointId| {
        kind.is_none_or(|kind| {
            matches!(model.joint(*id).map(|joint| &joint.params),
                Some(JointParams::Fastener(own)) if fasteners::kind_key(own.parts.kind) == kind || pegs.contains(id))
        })
    };
    let mut ids = match (one, numbers, among) {
        (Some(one), ..) => BTreeSet::from([one]),
        (_, Some(numbers), _) => numbered(model, numbers)?,
        (None, None, None) if kind.is_none() => BTreeSet::from([need(None, "joint")?]),
        (None, None, None) if selected.is_empty() => {
            return Err(bad(
                "elements",
                "choose the timbers between which they go, or name them",
                "Die Hölzer wählen oder nennen, zwischen denen sie wegfallen",
            ));
        }
        (.., Some(_)) if kind.is_none() => {
            return Err(bad(
                "kind",
                "say which kind goes between these timbers, such as kind=screw",
                "Dazu gehört, welche Art zwischen diesen Hölzern wegfällt, etwa art=holzschraube",
            ));
        }
        (.., among) => {
            let among = among.as_ref().unwrap_or(selected);
            let joints = model.joints().filter(|joint| {
                let own = joint.params.elements();
                own.iter().all(|id| among.contains(id))
            });
            joints.map(|joint| joint.id).collect()
        }
    };
    ids.retain(is_of_kind);
    if ids.is_empty() {
        return Err(none_of_kind());
    }
    Ok((ids, one.is_none()))
}

fn none_of_kind() -> CommandError {
    CommandError::Refused(Message::new(
        "There is no fastener of this kind among them.",
        "Darunter ist kein Verbindungsmittel dieser Art.",
    ))
}

/// The joints of `97-104;110`. A number alone has to be there, and a range takes what there is of it.
fn numbered(model: &Model, text: &str) -> Result<BTreeSet<JointId>, CommandError> {
    let unreadable = |word: &str| {
        let word = shorten(word);
        bad(
            "joints",
            format!("{word:?} is no number of a joint; numbers look like 97-104;110"),
            format!("„{word}“ ist keine Nummer einer Verbindung; Nummern sehen aus wie 97-104;110"),
        )
    };
    let missing = |word: &str| {
        bad(
            "joints",
            format!("joint {word} does not exist"),
            format!("Die Verbindung {word} gibt es nicht"),
        )
    };
    let number = |word: &str| -> Result<JointId, CommandError> {
        let digits = word.strip_prefix('#').unwrap_or(word);
        let number = digits.parse().ok().filter(|_| !digits.starts_with('+'));
        number.map(JointId).ok_or_else(|| unreadable(word))
    };
    let mut found = BTreeSet::new();
    let text = text.replace(" - ", "-").replace(" – ", "–");
    let words = text.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';'));
    for word in words.filter(|word| !word.is_empty()) {
        match word.split_once(['-', '–']) {
            None => {
                let id = number(word)?;
                model.joint(id).ok_or_else(|| missing(word))?;
                found.insert(id);
            }
            Some((from, to)) => {
                let (from, to) = (number(from)?, number(to)?);
                let range = from.min(to)..=from.max(to);
                let there = model.joints().map(|joint| joint.id);
                let there: Vec<_> = there.filter(|id| range.contains(id)).collect();
                if there.is_empty() {
                    return Err(missing(word));
                }
                found.extend(there);
            }
        }
    }
    if found.is_empty() {
        return Err(unreadable(&text));
    }
    Ok(found)
}

pub(crate) fn released(ids: &BTreeSet<JointId>) -> Message {
    let n = ids.len();
    Message::new(
        format!("{n} {} released.", plural(n, "joint", "joints")),
        format!("{n} {} gelöst.", plural(n, "Verbindung", "Verbindungen")),
    )
}

/// The cosine from which a direction counts as that of an axis.
const SQUARE: f64 = 0.999;

/// Says where a mortise leaves less than a third of its timber, and how the tenon gets shorter. The tenons stay as
/// they are.
pub(crate) fn say_behind(model: &Model, made: &[JointId], notes: &mut Vec<Message>) {
    let thin = made
        .iter()
        .filter_map(|id| match &model.joint(*id)?.params {
            JointParams::Tenon(tenon) => behind(model, tenon).map(|found| (*id, tenon.host, found)),
            _ => None,
        });
    let mut thin: Vec<_> = thin.collect();
    thin.sort_by(|a, b| a.2.0.total_cmp(&b.2.0));
    let Some((id, host, (stays, size, better))) = thin.first() else {
        return;
    };
    let host = model.called(*host);
    let [en, de] = [Language::English, Language::German].map(|language| {
        (
            mm(*stays, language),
            mm(*size, language),
            mm(*better, language),
        )
    });
    let left = Message::new(
        format!(
            "{} mm of the {} mm of {host} stay behind the mortise.",
            en.0, en.1
        ),
        format!(
            "Hinter dem Zapfenloch bleiben von {host} {} von {} mm.",
            de.0, de.1
        ),
    );
    if thin.len() == 1 {
        let line = Line::new("joint.edit", t("Shorten the tenon", "Zapfen kürzen"))
            .bare("joint", id.0)
            .inside("length", t("tenon_length", "zapfenlänge"), *better);
        let (next_en, next_de) = line.quoted();
        let note = Message::new(
            format!("{} {next_en} makes the tenon shorter.", left.en),
            format!("{} {next_de} macht den Zapfen kürzer.", left.de),
        );
        notes.push(note.going_on(line));
        return;
    }
    let count = thin.len();
    notes.push(Message::new(
        format!(
            "{count} mortises leave less than a third of their timber. The least: {} For shorter tenons take “undo”, then the same command with “tenon_length={}”.",
            left.en, en.2
        ),
        format!(
            "{count} Zapfenlöcher lassen weniger als ein Drittel ihres Holzes stehen. Am wenigsten: {} Für kürzere Zapfen „zurück“, dann denselben Befehl mit „zapfenlänge={}“.",
            left.de, de.2
        ),
    ));
}

/// That a tenon leaves little wood to that of another joint in a timber of both.
pub(crate) fn little_between(
    model: &Model,
    id: JointId,
    (timber, other): (ElementId, JointId),
) -> Option<Message> {
    let guest = |id| match &model.joint(id)?.params {
        JointParams::Tenon(own) => Some(model.called(own.guest)),
        _ => None,
    };
    let (own, other, timber) = (guest(id)?, guest(other)?, model.called(timber));
    Some(Message::new(
        format!(
            "In {timber} less than 10 mm of wood stay between the tenons of {own} and {other}. Make one of them shorter."
        ),
        format!(
            "In {timber} bleiben zwischen den Zapfen von {own} und {other} weniger als 10 mm Holz. Mach einen davon kürzer."
        ),
    ))
}

pub(crate) struct Described {
    pub label: Text,
    /// The command that makes and, with `joint.edit`, changes this kind of joint.
    pub command: &'static str,
    pub params: Value,
}

pub(crate) fn end_key(end: End) -> &'static str {
    match end {
        End::Start => "start",
        End::End => "end",
    }
}

pub(crate) fn end_of(key: &str) -> End {
    if key == "end" { End::End } else { End::Start }
}

fn step_key(kind: StepKind) -> &'static str {
    match kind {
        StepKind::Toe => "toe",
        StepKind::Heel => "heel",
        StepKind::Double => "double",
    }
}

/// What the edges of a tenon look like. A radius alone means round ones.
pub(crate) fn tenon_shape(args: &Args, old: TenonShape) -> Result<TenonShape, CommandError> {
    let own = match old {
        TenonShape::Radius(radius) => Some(radius),
        TenonShape::Square | TenonShape::Round => None,
    };
    let is_round = match args.choice("shape").filter(|_| args.given("shape")) {
        Some(shape) => shape == "round",
        None => old != TenonShape::Square || args.number("radius").is_some(),
    };
    if !is_round && args.number("radius").is_some() {
        return Err(bad(
            "radius",
            "belongs to a tenon with round edges, shape=round",
            "Der Radius gehört zu einem Zapfen mit runden Kanten, shape=round",
        ));
    }
    Ok(match (is_round, changed_number(args, "radius", own)) {
        (false, _) => TenonShape::Square,
        (true, Some(radius)) => TenonShape::Radius(radius),
        (true, None) => TenonShape::Round,
    })
}

/// For whoever chose another direction for a tenon with round edges.
pub(crate) fn round_is_square() -> Message {
    Message::new(
        "With round edges the tenon stands square on the other beam.",
        "Mit runden Kanten steht der Zapfen rechtwinklig auf dem anderen Holz.",
    )
}

pub(crate) fn step_kind(key: &str) -> StepKind {
    match key {
        "heel" => StepKind::Heel,
        "double" => StepKind::Double,
        _ => StepKind::Toe,
    }
}

fn splice_key(kind: SpliceKind) -> &'static str {
    match kind {
        SpliceKind::HalfLap => "half_lap",
        SpliceKind::Scarf => "scarf",
        SpliceKind::HookedScarf => "hooked_scarf",
        SpliceKind::Hooked => "hooked",
    }
}

pub(crate) fn splice_kind(key: &str) -> SpliceKind {
    match key {
        "scarf" => SpliceKind::Scarf,
        "hooked_scarf" => SpliceKind::HookedScarf,
        "hooked" => SpliceKind::Hooked,
        _ => SpliceKind::HalfLap,
    }
}

pub(crate) fn describe(model: &Model, params: &JointParams) -> Described {
    match params {
        JointParams::EndCut(p) => Described {
            label: Text::new("End cut", "Stirnschnitt"),
            command: "joint.end_cut",
            params: json!({
                "element": p.element.0,
                "end": end_key(p.end),
                "tilt": p.plumb,
                "turn": p.mitre,
            }),
        },
        JointParams::Trim(p) => Described {
            label: Text::new("Trim", "Anpassung"),
            command: "joint.trim",
            params: json!({ "guest": p.guest.0, "host": p.host.0 }),
        },
        JointParams::Tenon(p) => {
            let mut params = json!({
                "guest": p.guest.0,
                "host": p.host.0,
                "thickness": p.thickness,
                "width": p.width,
                "length": p.length,
                "play": p.play,
                "tenon_direction": tenon_key(p.direction),
                "shape": if p.shape == TenonShape::Square { "square" } else { "round" },
                "offset_y": p.offset_y,
                "offset_z": p.offset_z,
            });
            if let (TenonShape::Radius(radius), Some(map)) = (p.shape, params.as_object_mut()) {
                map.insert("radius".to_owned(), json!(radius));
            }
            Described {
                label: Text::new("Mortise and tenon", "Zapfenverbindung"),
                command: "joint.tenon",
                params,
            }
        }
        JointParams::Step(p) => {
            let mut params = json!({
                "guest": p.guest.0,
                "host": p.host.0,
                "kind": step_key(p.kind),
                "depth": p.depth,
                "gap": p.gap,
                "full_width": p.full_width,
            });
            if let (Some(depth), Some(map)) = (p.heel_depth, params.as_object_mut()) {
                map.insert("heel_depth".to_owned(), json!(depth));
            }
            Described {
                label: Text::new("Step joint", "Versatz"),
                command: "joint.step",
                params,
            }
        }
        JointParams::Dovetail(p) => Described {
            label: Text::new("Dovetail", "Schwalbenschwanz"),
            command: "joint.dovetail",
            params: json!({
                "guest": p.guest.0,
                "host": p.host.0,
                "length": p.length,
                "width": p.width,
                "height": p.height,
                "flank": p.flank,
                "clearance": p.clearance,
                "entry": suggest::dovetail_entry(model, p).map(recesses::side_key),
            }),
        },
        JointParams::Bridle(p) => Described {
            label: Text::new("Bridle joint", "Scherzapfen"),
            command: "joint.bridle",
            params: json!({
                "first": p.first.0,
                "second": p.second.0,
                "thickness": p.thickness,
                "clearance": p.clearance,
            }),
        },
        JointParams::Splice(p) => {
            let mut params = json!({
                "first": p.first.0,
                "second": p.second.0,
                "kind": splice_key(p.kind),
                "length": p.length,
                "clearance": p.clearance,
                "face_clearance": p.face_clearance,
                "wedge": p.wedge,            });
            if let (Some(map), Some(step)) = (params.as_object_mut(), p.step) {
                map.insert("step".to_owned(), json!(step));
            }
            Described {
                label: Text::new("Splice", "Längsstoß"),
                command: "joint.splice",
                params,
            }
        }
        JointParams::HalfLap(p) => {
            let mut params = json!({
                "first": p.first.0,
                "second": p.second.0,
                "ratio": p.ratio,
                "clearance": p.clearance,
            });
            let given = [
                ("side_clearance", p.side_clearance),
                ("back_cut", p.back_cut),
            ];
            for (name, value) in given {
                if let (Some(map), Some(value)) = (params.as_object_mut(), value) {
                    map.insert(name.to_owned(), json!(value));
                }
            }
            Described {
                label: Text::new("Half lap", "Überblattung"),
                command: "joint.half_lap",
                params,
            }
        }
        JointParams::Birdsmouth(p) => {
            let mut params = json!({ "rafter": p.rafter.0, "purlin": p.purlin.0 });
            if let (Some(depth), Some(map)) = (p.max_depth, params.as_object_mut()) {
                map.insert("depth".to_owned(), json!(depth));
            }
            Described {
                label: Text::new("Birdsmouth", "Kerve"),
                command: "joint.birdsmouth",
                params,
            }
        }
        JointParams::RidgeCut(RidgeCut::Pair {
            first, second, gap, ..
        }) => Described {
            label: Text::new("Ridge", "First"),
            command: "joint.ridge",
            params: json!({ "first": first.0, "second": second.0, "gap": gap }),
        },
        JointParams::RidgeCut(RidgeCut::Plumb { element, .. }) => Described {
            label: Text::new("Ridge", "First"),
            command: "joint.ridge",
            params: json!({ "first": element.0 }),
        },
        JointParams::PlaneCut(p) => {
            let (point, normal, keep) = world_plane(model, p);
            Described {
                label: Text::new("Plane cut", "Kappschnitt"),
                command: "joint.plane_cut",
                params: json!({
                    "elements": [p.element.0],
                    "point": [point.x, point.y, point.z],
                    "normal": [normal.x, normal.y, normal.z],
                    "keep": [keep.x, keep.y, keep.z],
                }),
            }
        }
        JointParams::Notch(p) => Described {
            label: Text::new("Notch", "Ausklinkung"),
            command: "joint.notch",
            params: json!({
                "hosts": p.hosts.iter().map(|e| e.0).collect::<Vec<_>>(),
                "guests": p.guests.iter().map(|e| e.0).collect::<Vec<_>>(),
                "clearance": p.clearance,
            }),
        },
        JointParams::Drilling(p) => {
            let mut params = json!({
                "elements": p.elements.iter().map(|e| e.0).collect::<Vec<_>>(),
                "start": [p.origin.x, p.origin.y, p.origin.z],
                "direction": [p.direction.x, p.direction.y, p.direction.z],
                "diameter": p.diameter,
            });
            if let (Some(depth), Some(map)) = (p.depth, params.as_object_mut()) {
                map.insert("depth".to_owned(), json!(depth));
            }
            Described {
                label: Text::new("Bore", "Bohrung"),
                command: "joint.drill",
                params,
            }
        }
        JointParams::Recess(p) => recesses::describe(model, p),
        JointParams::Head(p) => heads::describe(p),
        JointParams::EdgeProfile(p) => edges::describe(p),
        JointParams::Fastener(p) => fasteners::describe(model, p),
        JointParams::Hanger(p) => hangers::describe_hanger(p),
        JointParams::Bracket(p) => hangers::describe_bracket(p),
    }
}

/// Refuses values that the kind of splice does not have.
pub(crate) fn check_splice(options: SpliceOptions) -> Result<(), CommandError> {
    if options.step.is_some() && options.kind == SpliceKind::HalfLap {
        return Err(bad(
            "step",
            "a straight lap without a hook has no blunt ends to choose; leave it out or take another `kind`",
            "Ein gerades Blatt ohne Haken hat keine wählbaren stumpfen Enden; weglassen oder eine andere Art nehmen",
        ));
    }
    if options.wedge > 0.0 && !options.kind.has_hook() {
        return Err(bad(
            "wedge",
            "wedges sit at a hook; take `hooked` or `hooked_scarf`",
            "Keile sitzen an einem Haken; `hooked` oder `hooked_scarf` nehmen",
        ));
    }
    Ok(())
}

/// The number the patch gives, none if it takes the value away, else the old one.
pub(crate) fn changed_number(patch: &Args, name: &str, old: Option<f64>) -> Option<f64> {
    if patch.is_clear(name) {
        None
    } else {
        patch.number(name).or(old)
    }
}

/// What is wrong with a joint of these elements. Of two that do not meet it says how far they are apart.
pub(crate) fn told(model: &Model, elements: &[ElementId], issue: &IssueKind) -> Message {
    if let (IssueKind::DoNotMeet | IssueKind::NoContact | IssueKind::OnlyTouch, [a, b]) =
        (issue, elements)
        && let Some(gap) = model.distance(*a, *b).filter(|gap| *gap > 0.05)
    {
        return Message::new(
            format!(
                "the elements do not meet, {} mm are between them",
                mm(gap, Language::English)
            ),
            format!(
                "Die Hölzer treffen sich nicht, dazwischen sind {} mm.",
                mm(gap, Language::German)
            ),
        );
    }
    if let IssueKind::Beside {
        guest,
        host,
        of,
        gap,
        by,
    } = issue
    {
        return beside(model, (*guest, *host), (*of, *gap), *by);
    }
    said(model, issue)
}

/// That a rafter lies beside its purlin, and the line that moves it over that.
fn beside(
    model: &Model,
    (guest, host): (ElementId, ElementId),
    (of, gap): (f64, f64),
    by: DVec3,
) -> Message {
    let [en, de] = [Language::English, Language::German].map(|language| mm(of, language));
    let (rafter, purlin) = (model.called(guest), model.called(host));
    let (there, dort) = Some(gap).filter(|gap| *gap > 0.05).map_or_else(
        || {
            (
                "the timbers only touch".to_owned(),
                "Die Hölzer berühren sich nur".to_owned(),
            )
        },
        |gap| {
            let [en, de] = [Language::English, Language::German].map(|language| mm(gap, language));
            (
                format!("{en} mm are between the timbers"),
                format!("Zwischen den Hölzern sind {de} mm"),
            )
        },
    );
    let mut told = Message::new(
        format!("{there}, 0 of the {en} mm of {rafter} lie on {purlin}."),
        format!("{dort}, von {rafter} liegen 0 von {de} mm auf {purlin}."),
    );
    if let Some([move_it, schieben]) = move_line(guest, by) {
        told.en += &format!(" `{move_it}` moves it over that.");
        told.de += &format!(" „{schieben}“ schiebt es darüber.");
    }
    told
}

/// The same refusal without the line that moves the rafter, for one that does not move alone.
pub(crate) fn not_to_move(why: IssueKind) -> IssueKind {
    match why {
        IssueKind::Beside {
            guest,
            host,
            of,
            gap,
            ..
        } => IssueKind::Beside {
            guest,
            host,
            of,
            gap,
            by: DVec3::ZERO,
        },
        why => why,
    }
}

/// The line that moves an element, as it is typed in English and in German.
fn move_line(id: ElementId, by: DVec3) -> Option<[String; 2]> {
    let round = |value: f64| (value * 100.0).round() / 100.0 + 0.0;
    let by = [("x", by.x), ("y", by.y), ("z", by.z)].map(|(axis, by)| (axis, round(by)));
    let mut ways = by.iter().filter(|(_, by)| *by != 0.0);
    let (first, second) = (ways.next()?, ways.next());
    let way = match second {
        None => format!("{} {}", first.0, first.1),
        Some(_) => format!("@{};{};{}", by[0].1, by[1].1, by[2].1),
    };
    Some([
        format!("move {id} {way}"),
        format!("schieben {id} {}", way.replace('.', ",")),
    ])
}

/// What is wrong, with the name of the timber it is about.
pub(crate) fn said(model: &Model, issue: &IssueKind) -> Message {
    let text = Message::from(issue);
    let (IssueKind::PlateLeavesSlot { id, .. }
    | IssueKind::FastenersPassPlate { id, .. }
    | IssueKind::SteelStandsOut { id, .. }
    | IssueKind::BracketGone { id, .. }
    | IssueKind::BoreMisses(id)
    | IssueKind::SlotSaws(id)
    | IssueKind::SlotOpen(id)) = issue
    else {
        return text;
    };
    // The text has no other number of an element in it.
    let named = |text: &str| text.replacen(&id.to_string(), &model.called(*id), 1);
    Message::new(named(&text.en), named(&text.de))
}

fn refused(refusal: &Refusal) -> CommandError {
    CommandError::Refused(Message::from(refusal))
}

/// `old` with the keys of `patch` applied. The model without the joint itself is the place where
/// new ends and faces are looked for; fasteners can be limited to the selection.
pub(crate) fn edit(
    model: &Model,
    id: JointId,
    old: &JointParams,
    patch: &Args,
    selection: &BTreeSet<ElementId>,
) -> Result<JointParams, CommandError> {
    let mut without = model.clone();
    let _ = without.remove_joint(id);
    let m = &without;
    let element = |name: &str, old: ElementId| patch.element(name).unwrap_or(old);
    Ok(match old {
        JointParams::EndCut(p) => JointParams::EndCut(EndCut {
            element: element("element", p.element),
            end: patch.choice("end").map_or(p.end, end_of),
            plumb: patch.number("tilt").unwrap_or(p.plumb),
            mitre: patch.number("turn").unwrap_or(p.mitre),
            inset: p.inset,
        }),
        JointParams::Trim(p) => {
            let (guest, host) = (element("guest", p.guest), element("host", p.host));
            if (guest, host) == (p.guest, p.host) {
                old.clone()
            } else {
                suggest::trim(m, guest, host).map_err(|r| refused(&r))?
            }
        }
        JointParams::Tenon(p) => {
            let (guest, host) = (element("guest", p.guest), element("host", p.host));
            let thickness = patch.number("thickness").unwrap_or(p.thickness);
            // Emptied, it is the usual one again.
            let length = changed_number(patch, "length", Some(p.length));
            let play = patch.number("play").unwrap_or(p.play);
            let direction = patch
                .choice("tenon_direction")
                .map_or(p.direction, tenon_direction);
            let shape = tenon_shape(patch, p.shape)?;
            let offset_y = patch.number("offset_y").unwrap_or(p.offset_y);
            let offset_z = patch.number("offset_z").unwrap_or(p.offset_z);
            let width = changed_number(patch, "width", Some(p.width));
            let changed = (guest, host) != (p.guest, p.host);
            if changed || width.is_none() || length.is_none() {
                let options = TenonOptions {
                    thickness,
                    width,
                    length,
                    play,
                    direction: Some(direction),
                    shape,
                    offset: [offset_y, offset_z],
                };
                let found = suggest::tenon(m, guest, host, options).map_err(|r| refused(&r))?;
                match (changed, found) {
                    (true, found) => found,
                    (false, JointParams::Tenon(found)) => JointParams::Tenon(Tenon {
                        thickness,
                        width: found.width,
                        length: found.length,
                        play,
                        direction,
                        shape,
                        offset_y,
                        offset_z,
                        ..*p
                    }),
                    (false, _) => old.clone(),
                }
            } else {
                JointParams::Tenon(Tenon {
                    thickness,
                    width: width.unwrap_or(p.width),
                    length: length.unwrap_or(p.length),
                    play,
                    direction,
                    shape,
                    offset_y,
                    offset_z,
                    ..*p
                })
            }
        }
        JointParams::Step(p) => {
            let (guest, host) = (element("guest", p.guest), element("host", p.host));
            let options = StepOptions {
                kind: patch.choice("kind").map_or(p.kind, step_kind),
                depth: changed_number(patch, "depth", Some(p.depth)),
                heel_depth: changed_number(patch, "heel_depth", p.heel_depth),
                gap: patch.number("gap").unwrap_or(p.gap),
                full_width: patch.flag("full_width").unwrap_or(p.full_width),
            };
            let same_pair = (guest, host) == (p.guest, p.host);
            match options.depth {
                Some(depth) if same_pair => JointParams::Step(Step {
                    kind: options.kind,
                    depth,
                    heel_depth: options.heel_depth,
                    gap: options.gap,
                    full_width: options.full_width,
                    ..*p
                }),
                _ => suggest::step(m, guest, host, options).map_err(|r| refused(&r))?,
            }
        }
        JointParams::Dovetail(p) => {
            let (guest, host) = (element("guest", p.guest), element("host", p.host));
            let same_pair = (guest, host) == (p.guest, p.host);
            let present = suggest::dovetail_entry(m, p);
            let entry = patch.choice("entry").map(recesses::face_of);
            let options = DovetailOptions {
                length: patch.number("length").unwrap_or(p.length),
                width: changed_number(patch, "width", Some(p.width)),
                height: changed_number(patch, "height", Some(p.height)),
                flank: patch.number("flank").unwrap_or(p.flank),
                clearance: patch.number("clearance").unwrap_or(p.clearance),
                entry: entry.or(present.filter(|_| same_pair)),
            };
            let stays = same_pair && (entry.is_none() || entry == present);
            match (options.width, options.height) {
                (Some(width), Some(height)) if stays => JointParams::Dovetail(Dovetail {
                    length: options.length,
                    width,
                    height,
                    flank: options.flank,
                    clearance: options.clearance,
                    ..*p
                }),
                _ => suggest::dovetail(m, guest, host, options).map_err(|r| refused(&r))?,
            }
        }
        JointParams::Bridle(p) => {
            let (first, second) = (element("first", p.first), element("second", p.second));
            let options = BridleOptions {
                thickness: changed_number(patch, "thickness", Some(p.thickness)),
                clearance: patch.number("clearance").unwrap_or(p.clearance),
            };
            match options.thickness {
                Some(thickness) if (first, second) == (p.first, p.second) => {
                    JointParams::Bridle(Bridle {
                        thickness,
                        clearance: options.clearance,
                        ..*p
                    })
                }
                _ => suggest::bridle(m, first, second, options).map_err(|r| refused(&r))?,
            }
        }
        JointParams::Splice(p) => {
            let (first, second) = (element("first", p.first), element("second", p.second));
            let kind = patch.choice("kind").map_or(p.kind, splice_kind);
            // What the new kind does not have goes with the old one.
            let step = p.step.filter(|_| kind != SpliceKind::HalfLap);
            let wedge = if kind.has_hook() { p.wedge } else { 0.0 };
            let options = SpliceOptions {
                kind,
                length: changed_number(patch, "length", Some(p.length)),
                clearance: patch.number("clearance").unwrap_or(p.clearance),
                step: changed_number(patch, "step", step),
                face_clearance: patch.number("face_clearance").unwrap_or(p.face_clearance),
                wedge: patch.number("wedge").unwrap_or(wedge),
            };
            check_splice(options)?;
            let same_pair = (first, second) == (p.first, p.second);
            match options.length {
                Some(length) if same_pair => JointParams::Splice(Splice {
                    kind: options.kind,
                    length,
                    clearance: options.clearance,
                    step: options.step,
                    face_clearance: options.face_clearance,
                    wedge: options.wedge,
                    ..*p
                }),
                _ => suggest::splice(m, first, second, options).map_err(|r| refused(&r))?,
            }
        }
        JointParams::HalfLap(p) => JointParams::HalfLap(HalfLap {
            first: element("first", p.first),
            second: element("second", p.second),
            ratio: patch.number("ratio").unwrap_or(p.ratio),
            clearance: patch.number("clearance").unwrap_or(p.clearance),
            side_clearance: changed_number(patch, "side_clearance", p.side_clearance),
            back_cut: changed_number(patch, "back_cut", p.back_cut),
            ..*p
        }),
        JointParams::Birdsmouth(p) => {
            let (rafter, purlin) = (element("rafter", p.rafter), element("purlin", p.purlin));
            let depth = changed_number(patch, "depth", p.max_depth);
            if (rafter, purlin) == (p.rafter, p.purlin) {
                JointParams::Birdsmouth(Birdsmouth {
                    max_depth: depth,
                    ..*p
                })
            } else {
                suggest::birdsmouth(m, rafter, purlin, depth)
                    .map_err(not_to_move)
                    .map_err(|why| CommandError::Refused(told(m, &[rafter, purlin], &why)))?
            }
        }
        JointParams::RidgeCut(RidgeCut::Pair {
            first,
            first_end,
            second,
            second_end,
            gap,
        }) => {
            let (f, s) = (element("first", *first), element("second", *second));
            let gap = patch.number("gap").unwrap_or(*gap);
            if (f, s) == (*first, *second) {
                JointParams::RidgeCut(RidgeCut::Pair {
                    first: *first,
                    first_end: *first_end,
                    second: *second,
                    second_end: *second_end,
                    gap,
                })
            } else {
                suggest::ridge(m, f, s, gap).map_err(|r| refused(&r))?
            }
        }
        JointParams::RidgeCut(RidgeCut::Plumb { element: e, end }) => match patch.element("second")
        {
            Some(second) => {
                let gap = patch.number("gap").unwrap_or(0.0);
                suggest::ridge(m, element("first", *e), second, gap).map_err(|r| refused(&r))?
            }
            None if patch.number("gap").is_some() => {
                return Err(crate::params::bad(
                    "gap",
                    "a gap lies between two timbers; name the second one as well",
                    "Eine Luft liegt zwischen zwei Hölzern; auch das zweite nennen",
                ));
            }
            None => JointParams::RidgeCut(RidgeCut::Plumb {
                element: element("first", *e),
                end: *end,
            }),
        },
        JointParams::PlaneCut(p) => {
            let element = match patch.elements("elements") {
                Some([one]) => *one,
                Some(_) => {
                    return Err(bad(
                        "elements",
                        "a plane cut belongs to one element; make one joint for each",
                        "Ein Kappschnitt gehört zu einem Holz; für jedes Holz einen anlegen",
                    ));
                }
                None => p.element,
            };
            let (point, normal, keep) = world_plane(model, p);
            let frame = model
                .element(element)
                .map(|e| e.frame)
                .ok_or_else(|| crate::params::missing("elements"))?;
            // A value that is given back as the view showed it stays as it was.
            let pick = |name: &str, old_world: DVec3, old_local: DVec3, vector: bool| match patch
                .point_at(name, old_world.z)
            {
                Some(new) if new != old_world || element != p.element => {
                    if vector {
                        frame.vector_to_local(new)
                    } else {
                        frame.point_to_local(new)
                    }
                }
                _ if element != p.element => {
                    if vector {
                        frame.vector_to_local(old_world)
                    } else {
                        frame.point_to_local(old_world)
                    }
                }
                _ => old_local,
            };
            JointParams::PlaneCut(PlaneCut {
                element,
                point: pick("point", point, p.point, false),
                normal: pick("normal", normal, p.normal, true),
                keep: pick("keep", keep, p.keep, false),
            })
        }
        JointParams::Notch(p) => JointParams::Notch(Notch {
            hosts: patch
                .elements("hosts")
                .map_or_else(|| p.hosts.clone(), <[ElementId]>::to_vec),
            guests: patch
                .elements("guests")
                .map_or_else(|| p.guests.clone(), <[ElementId]>::to_vec),
            clearance: patch.number("clearance").unwrap_or(p.clearance),
        }),
        JointParams::Drilling(p) => {
            let mut bore = Drilling {
                elements: patch
                    .elements("elements")
                    .map_or_else(|| p.elements.clone(), <[ElementId]>::to_vec),
                origin: patch.point_at("start", p.origin.z).unwrap_or(p.origin),
                direction: patch.vector("direction").unwrap_or(p.direction),
                diameter: patch.number("diameter").unwrap_or(p.diameter),
                depth: changed_number(patch, "depth", p.depth),
                anchor: None,
            };
            let place = |bore: &Drilling| (bore.elements.clone(), bore.origin, bore.direction);
            if place(&bore) == place(p) {
                bore.anchor.clone_from(&p.anchor);
            }
            JointParams::Drilling(bore)
        }
        JointParams::Recess(p) => JointParams::Recess(recesses::edit(model, p, patch)?),
        JointParams::Head(p) => JointParams::Head(heads::edit(m, p, patch)?),
        JointParams::EdgeProfile(p) => JointParams::EdgeProfile(edges::edit(p, patch)?),
        JointParams::Fastener(p) => {
            JointParams::Fastener(Box::new(fasteners::edit(m, p, patch, selection)?))
        }
        JointParams::Hanger(p) => hangers::edit_hanger(m, p, patch)?,
        JointParams::Bracket(p) => hangers::edit_bracket(m, p, patch)?,
    })
}

/// A joint with an `EndCut` from the parameters of `joint.end_cut`.
pub(crate) fn end_cut(args: &Args) -> Result<JointParams, CommandError> {
    Ok(JointParams::EndCut(EndCut {
        element: need(args.element("element"), "element")?,
        end: end_of(need(args.choice("end"), "end")?),
        plumb: need(args.number("tilt"), "tilt")?,
        mitre: need(args.number("turn"), "turn")?,
        inset: 0.0,
    }))
}

/// What becomes of the dovetail at the other end of a timber when that at one end is opened to another side: nobody can
/// put the timber in from two sides at once. Two that were open to different sides already are what somebody wanted,
/// and each stays as it is. Gives the joint, how it is then, and what to say.
pub(crate) fn other_end(
    model: &Model,
    old: &JointParams,
    new: &JointParams,
) -> Option<(JointId, Option<JointParams>, Message)> {
    let (JointParams::Dovetail(old), JointParams::Dovetail(new)) = (old, new) else {
        return None;
    };
    let was = suggest::dovetail_entry(model, old)?;
    let is = suggest::dovetail_entry(model, new)?;
    let is_same = (old.guest, old.guest_end, old.host) == (new.guest, new.guest_end, new.host);
    if was == is || !is_same {
        return None;
    }
    let (other, p) = model.joints().find_map(|joint| match &joint.params {
        JointParams::Dovetail(p) if p.guest == old.guest && p.guest_end != old.guest_end => {
            Some((joint, *p))
        }
        _ => None,
    })?;
    let united = model.united(other);
    if suggest::dovetail_entry(&united, &p) != Some(was) {
        return None;
    }
    let (other, name) = (other.id, model.called(old.guest));
    let options = DovetailOptions {
        length: p.length,
        width: Some(p.width),
        height: Some(p.height),
        flank: p.flank,
        clearance: p.clearance,
        entry: Some(is),
    };
    let mut without = united.into_owned();
    let _ = without.remove_joint(other);
    Some(
        match suggest::dovetail(&without, p.guest, p.host, options) {
            Ok(turned) => (
                other,
                Some(turned),
                Message::new(
                    format!(
                        "Joint {other} at the other end of {name} was turned as well, as it is put in from one side at both ends."
                    ),
                    format!(
                        "Verbindung {other} am anderen Ende von {name} ist mit umgedreht, weil es an beiden Enden von derselben Seite eingelegt wird."
                    ),
                ),
            ),
            Err(why) => {
                let why = Message::from(&why);
                (
                    other,
                    None,
                    Message::new(
                        format!(
                            "Joint {other} at the other end of {name} stayed as it is, so {name} cannot be put in: {}",
                            why.en
                        ),
                        format!(
                            "Verbindung {other} am anderen Ende von {name} blieb, wie sie ist, so lässt sich {name} nicht einlegen: {}",
                            why.de
                        ),
                    ),
                )
            }
        },
    )
}

/// Whether the joint says where this end of the timber is: the end goes to the other timber, however long it is
/// drawn.
pub(crate) fn ends_at(params: &JointParams, id: ElementId, end: End) -> bool {
    // A hanger holds the end where it is and does not bring it anywhere.
    let is_hanger = matches!(params, JointParams::Hanger(_));
    let at_host = splitting::meeting(params).filter(|_| !is_hanger);
    let at_host = at_host.is_some_and(|(guest, at, _)| (guest, at) == (id, end));
    at_host || splitting::paired_end(params, id) == Some(end)
}

/// The plane of a plane cut as the view shows it: point, unit normal and kept point in the world.
fn world_plane(model: &Model, p: &PlaneCut) -> (DVec3, DVec3, DVec3) {
    match model.element(p.element) {
        Some(element) => (
            element.frame.point_to_world(p.point),
            element.frame.vector_to_world(p.normal).normalize_or_zero(),
            element.frame.point_to_world(p.keep),
        ),
        None => (p.point, p.normal.normalize_or_zero(), p.keep),
    }
}

/// Whether two joints are of one kind and lie at the same place: the same elements at the same
/// ends and faces. A second one there changes nothing; joints of other kinds, or at another end or
/// face, are not the same.
pub(crate) fn same_place(a: &JointParams, b: &JointParams) -> bool {
    use JointParams as J;
    let either = |x: (ElementId, ElementId), y: (ElementId, ElementId)| x == y || x == (y.1, y.0);
    match (a, b) {
        (J::EndCut(x), J::EndCut(y)) => (x.element, x.end) == (y.element, y.end),
        (J::Trim(x), J::Trim(y)) => {
            (x.guest, x.guest_end, x.host, x.host_face)
                == (y.guest, y.guest_end, y.host, y.host_face)
        }
        (J::Tenon(x), J::Tenon(y)) => {
            (x.guest, x.guest_end, x.host, x.host_face)
                == (y.guest, y.guest_end, y.host, y.host_face)
        }
        (J::Step(x), J::Step(y)) => {
            (x.guest, x.guest_end, x.host, x.host_face)
                == (y.guest, y.guest_end, y.host, y.host_face)
        }
        (J::Dovetail(x), J::Dovetail(y)) => {
            (x.guest, x.guest_end, x.host, x.host_face)
                == (y.guest, y.guest_end, y.host, y.host_face)
        }
        (J::Hanger(x), J::Hanger(y)) => {
            (x.guest, x.guest_end, x.host, x.host_face)
                == (y.guest, y.guest_end, y.host, y.host_face)
        }
        (J::Bracket(x), J::Bracket(y)) => {
            let sides = |p: &Bracket| [Some(p.guest_face), p.both.then(|| p.guest_face.opposite())];
            let shares = sides(x)
                .into_iter()
                .flatten()
                .any(|face| sides(y).contains(&Some(face)));
            (x.guest, x.host, x.host_face) == (y.guest, y.host, y.host_face)
                && shares
                && (x.offset - y.offset).abs() < x.width.max(y.width)
        }
        (J::Splice(x), J::Splice(y)) => {
            (x.first, x.first_end, x.second, x.second_end)
                == (y.first, y.first_end, y.second, y.second_end)
        }
        // The other way round it is another joint, but the wood there is worked already.
        (J::Bridle(x), J::Bridle(y)) => {
            let ends = |p: &Bridle| [(p.first, p.first_end), (p.second, p.second_end)];
            let ([a, b], own) = (ends(x), ends(y));
            [a, b] == own || [b, a] == own
        }
        (J::HalfLap(x), J::HalfLap(y)) => either((x.first, x.second), (y.first, y.second)),
        (J::Birdsmouth(x), J::Birdsmouth(y)) => {
            (x.rafter, x.purlin, x.seat) == (y.rafter, y.purlin, y.seat)
        }
        (
            J::RidgeCut(RidgeCut::Pair {
                first: f,
                first_end: fe,
                second: s,
                second_end: se,
                ..
            }),
            J::RidgeCut(RidgeCut::Pair {
                first: g,
                first_end: ge,
                second: t,
                second_end: te,
                ..
            }),
        ) => (f, fe, s, se) == (g, ge, t, te) || (f, fe, s, se) == (t, te, g, ge),
        (
            J::RidgeCut(RidgeCut::Plumb {
                element: f,
                end: fe,
            }),
            J::RidgeCut(RidgeCut::Plumb {
                element: g,
                end: ge,
            }),
        ) => (f, fe) == (g, ge),
        (J::Notch(x), J::Notch(y)) => {
            let sorted = |list: &[ElementId]| {
                let mut list = list.to_vec();
                list.sort();
                list
            };
            sorted(&x.hosts) == sorted(&y.hosts) && sorted(&x.guests) == sorted(&y.guests)
        }
        _ => false,
    }
}
