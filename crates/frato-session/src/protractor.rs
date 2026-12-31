//! `measure.angle`: how steep an edge or a face is and the angle between two of them, or between two legs through three
//! points. Specification: `docs/specs/viewport.md`, "What the view says about itself".

use std::f64::consts::PI;
use std::sync::Arc;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
};
use frato_geom::{DVec3, Shape};
use frato_timber::ElementId;
use serde_json::{Value, json};

use crate::angles::{self, Between, Kind, Side, Vanishes};
use crate::checks::num;
use crate::commands::{busy, refused};
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::scene::AidKind;
use crate::session::Session;
use crate::specs::{choice, p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "measure.angle" => session.measure_angle(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |_, _, _| Ok(()),
};

static PLANES: [Choice; 4] = [
    choice("true", "True, in space", "Wahr, im Raum"),
    choice("x", "Seen along X", "In Richtung X gesehen"),
    choice("y", "Seen along Y", "In Richtung Y gesehen"),
    choice(
        "z",
        "Seen along Z, in plan",
        "In Richtung Z gesehen, im Grundriss",
    ),
];

static SPECS: &[CommandSpec] = &[spec(
    "measure.angle",
    t("protractor", "winkelmessen"),
    t("Measure an angle", "Winkel messen"),
    t(
        "Says how large the angle between two edges or faces is and how steep they are. Each is given by its element and a point on it; without an element a construction line at the point is meant, and one alone gives its length and slope. With a corner, the points lie on the two legs. Changes nothing.",
        "Sagt, wie groß der Winkel zwischen zwei Kanten oder Flächen ist und wie steil sie sind. Jede wird durch ihr Bauteil und einen Punkt darauf angegeben; ohne Bauteil gilt eine Hilfslinie an diesem Punkt, und eine allein ergibt ihre Länge und Neigung. Mit einem Scheitel liegen die Punkte auf den beiden Schenkeln. Ändert nichts.",
    ),
    CommandGroup::Edit,
    Some("Alt+Shift+M"),
    &[
        p(
            "at",
            "Corner",
            "Scheitel",
            ParamKind::Point,
            Fallback::Optional,
        ),
        p(
            "first",
            "Point on the first leg",
            "Punkt auf dem ersten Schenkel",
            ParamKind::Point,
            Fallback::Required,
        ),
        p(
            "second",
            "Point on the second leg",
            "Punkt auf dem zweiten Schenkel",
            ParamKind::Point,
            Fallback::Optional,
        ),
        p(
            "first_element",
            "Element with the first edge or face",
            "Bauteil mit der ersten Kante oder Fläche",
            ParamKind::Element,
            Fallback::Optional,
        ),
        p(
            "second_element",
            "Element with the second edge or face",
            "Bauteil mit der zweiten Kante oder Fläche",
            ParamKind::Element,
            Fallback::Optional,
        ),
        p(
            "plane",
            "Plane",
            "Ebene",
            ParamKind::Choice(&PLANES),
            Fallback::Text("true"),
        ),
        p(
            "direction",
            "Seen along this direction instead",
            "Stattdessen in diese Richtung gesehen",
            ParamKind::Direction,
            Fallback::Optional,
        ),
    ],
)];

/// Points nearer than this are the same one, in millimetres.
const NEAREST: f64 = 1e-3;
/// A distance below it is written as 0.0, in millimetres.
const UNSEEN: f64 = 0.05;

/// The names of both sides, as parameter and in the sentences.
const SIDES: [(&str, &str); 2] = [("first", "first_element"), ("second", "second_element")];

fn degrees(value: f64, german: bool) -> String {
    format!("{}°", num(value.to_degrees(), 2, german))
}

/// The plane to look at, as its normal. None for the true angle.
fn plane_of(args: &Args) -> Option<DVec3> {
    let named = match args.choice("plane") {
        Some("x") => Some(DVec3::X),
        Some("y") => Some(DVec3::Y),
        Some("z") => Some(DVec3::Z),
        _ => None,
    };
    let own = args.vector("direction").and_then(DVec3::try_normalize);
    own.or(named)
}

/// Said of a leg or an edge that is square to the plane.
fn vanishes(Vanishes(which): Vanishes, is_face: bool) -> CommandError {
    let (en, de) = if which == 0 {
        ("first", "erste")
    } else {
        ("second", "zweite")
    };
    if is_face {
        return refused(
            format!(
                "The {en} face lies square to this view and shows no line in it. Choose another plane."
            ),
            format!(
                "Die {de} Fläche liegt quer zu dieser Blickrichtung und zeigt darin keine Linie. Wähle eine andere Ebene."
            ),
        );
    }
    refused(
        format!(
            "The {en} edge is square to this plane and only a point in it. Choose another plane."
        ),
        format!(
            "Die {de} Kante steht senkrecht auf dieser Ebene und ist darin nur ein Punkt. Wähle eine andere Ebene."
        ),
    )
}

/// The angle at a corner with a point on each leg.
fn at_corner(at: DVec3, args: &Args) -> Result<Outcome, CommandError> {
    let leg = |name: &'static str| {
        let way = need(args.vector(name), name)? - at;
        if way.length() < NEAREST {
            return Err(bad(
                name,
                "is the corner itself; give another point",
                "ist der Scheitel selbst; gib einen anderen Punkt an",
            ));
        }
        Ok(way)
    };
    for (_, element) in SIDES {
        if args.element(element).is_some() {
            return Err(bad(
                element,
                "goes with an edge or a face, not with a corner; leave the corner out",
                "gehört zu einer Kante oder Fläche, nicht zu einem Scheitel; lass den Scheitel weg",
            ));
        }
    }
    let legs = [leg("first")?, leg("second")?];
    let slopes = legs.map(angles::slope);
    let mut seen = legs;
    if let Some(plane) = plane_of(args) {
        for (index, way) in seen.iter_mut().enumerate() {
            let flat = *way - plane * way.dot(plane);
            if flat.length() < NEAREST {
                return Err(vanishes(Vanishes(index), false));
            }
            *way = flat;
        }
    }
    let [first, second] = seen;
    let angle = angles::angle(first, second);
    let mut value = said_angle(angle, slopes);
    place(&mut value, at, seen.map(DVec3::normalize_or_zero));
    let line = |german: bool| {
        [angle, PI - angle, slopes[0], slopes[1]].map(|value| degrees(value, german))
    };
    let [angle_en, rest_en, first_en, second_en] = line(false);
    let [angle_de, rest_de, first_de, second_de] = line(true);
    Ok(Outcome {
        value,
        notes: vec![Message::new(
            format!(
                "The angle is {angle_en}, {rest_en} are missing to 180°. The first leg rises or falls by {first_en}, the second by {second_en}."
            ),
            format!(
                "Der Winkel ist {angle_de}, bis 180° fehlen {rest_de}. Der erste Schenkel ist {first_de} geneigt, der zweite {second_de}."
            ),
        )],
        ..Outcome::default()
    })
}

fn said_angle(angle: f64, slopes: [f64; 2]) -> Value {
    json!({
        "angle": angle.to_degrees(),
        "supplement": (PI - angle).to_degrees(),
        "slopes": slopes.map(f64::to_degrees),
    })
}

/// Where the angle can be drawn: its corner and the direction of both legs.
fn place(value: &mut Value, at: DVec3, legs: [DVec3; 2]) {
    if let Some(value) = value.as_object_mut() {
        value.insert("at".to_owned(), json!(at.to_array()));
        value.insert("legs".to_owned(), json!(legs.map(|leg| leg.to_array())));
    }
}

/// In English and in German.
fn said_parallel(is_in_plane: bool, distance: Option<f64>) -> [String; 2] {
    let [en, de] = if is_in_plane {
        [
            "Both are parallel in this plane",
            "Beide sind in dieser Ebene parallel",
        ]
    } else {
        ["Both are parallel", "Beide sind parallel"]
    };
    let Some(distance) = distance else {
        return [format!("{en}."), format!("{de}.")];
    };
    let [distance_en, distance_de] = [false, true].map(|german| num(distance, 1, german));
    [
        format!("{en}, {distance_en} mm apart."),
        format!("{de}, ihr Abstand ist {distance_de} mm."),
    ]
}

/// What one side is by itself.
fn told(side: &Side) -> (Value, Message) {
    let slope = side.slope();
    match side {
        Side::Line { kind, ends, near } => {
            let length = ends[0].distance(ends[1]);
            let turned = angles::in_plan(*ends);
            let (kind, en, de) = match kind {
                Kind::Edge => ("edge", "edge", "Kante"),
                Kind::Axis => ("axis", "axis", "Achse"),
                Kind::Line => ("line", "line", "Linie"),
            };
            let line = |german: bool| {
                let run = turned.map(|turned| degrees(turned, german));
                let (length, slope) = (num(length, 1, german), degrees(slope, german));
                if german {
                    let run = run.map_or(String::new(), |run| {
                        format!(" und verläuft im Grundriss {run} gegen X")
                    });
                    format!(
                        "Die {de} ist {length} mm lang, {slope} gegen die Waagerechte geneigt{run}."
                    )
                } else {
                    let run = run.map_or(String::new(), |run| {
                        format!(" and runs {run} against X in plan")
                    });
                    format!("The {en} is {length} mm long, slopes {slope} against level{run}.")
                }
            };
            let value = json!({
                "kind": kind,
                "point": near.to_array(),
                "ends": ends.map(|end| end.to_array()),
                "length": length,
                "slope": slope.to_degrees(),
                "in_plan": turned.map(f64::to_degrees),
            });
            (value, Message::new(line(false), line(true)))
        }
        Side::Face { normal, near, .. } => {
            let value = json!({
                "kind": "face",
                "point": near.to_array(),
                "normal": normal.to_array(),
                "slope": slope.to_degrees(),
            });
            let note = Message::new(
                format!("The face slopes {} against level.", degrees(slope, false)),
                format!(
                    "Die Fläche ist {} gegen die Waagerechte geneigt.",
                    degrees(slope, true)
                ),
            );
            (value, note)
        }
    }
}

impl Session {
    /// Whether the solid of an element is finished as it lies now. What is not worked out yet has no edges to measure.
    pub fn is_built(&self, element: u64) -> bool {
        let built = self.with_engine(|engine| {
            let plan = engine.plan().filter(|_| engine.plan_is_current());
            let part = plan.and_then(|plan| plan.part(ElementId(element)));
            part.is_some_and(|part| engine.evaluated(&part.key).is_some())
        });
        built.unwrap_or(false)
    }

    fn measure_angle(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        if let Some(at) = args.vector("at") {
            return at_corner(at, args);
        }
        let first = self.side(args, SIDES[0])?;
        let (first_value, first_note) = told(&first);
        if args.vector("second").is_none() {
            if args.element("second_element").is_some() {
                need(None::<DVec3>, "second")?;
            }
            return Ok(Outcome {
                value: json!({ "first": first_value }),
                notes: vec![first_note],
                ..Outcome::default()
            });
        }
        let second = self.side(args, SIDES[1])?;
        let (second_value, _) = told(&second);
        let slopes = [first.slope(), second.slope()];
        let plane = plane_of(args);
        let found = angles::between(&first, &second, plane).map_err(|gone| {
            let side = if gone.0 == 0 { &first } else { &second };
            vanishes(gone, matches!(side, Side::Face { .. }))
        })?;
        let (mut value, [en, de]) = match found {
            Between::Angle { angle, at, legs } => {
                let mut value = said_angle(angle, slopes);
                place(&mut value, at, legs);
                let line = |german| [angle, PI - angle].map(|value| degrees(value, german));
                let [angle_en, rest_en] = line(false);
                let [angle_de, rest_de] = line(true);
                let notes = [
                    format!("The angle is {angle_en}, {rest_en} are missing to 180°."),
                    format!("Der Winkel ist {angle_de}, bis 180° fehlen {rest_de}."),
                ];
                (value, notes)
            }
            Between::Parallel { gap } => {
                let distance = gap[0].distance(gap[1]);
                let is_in_plane = plane.is_some();
                // Two that only cover each other in this view do not touch.
                let is_told = !is_in_plane || distance >= UNSEEN;
                let mut value = said_angle(0.0, slopes);
                if let Some(value) = value.as_object_mut() {
                    value.insert("parallel".to_owned(), json!(true));
                    if is_told {
                        value.insert("distance".to_owned(), json!(distance));
                        value.insert("gap".to_owned(), json!(gap.map(|end| end.to_array())));
                    }
                }
                (
                    value,
                    said_parallel(is_in_plane, is_told.then_some(distance)),
                )
            }
        };
        if let Some(value) = value.as_object_mut() {
            value.insert("first".to_owned(), first_value);
            value.insert("second".to_owned(), second_value);
        }
        let [first_en, second_en] = slopes.map(|slope| degrees(slope, false));
        let [first_de, second_de] = slopes.map(|slope| degrees(slope, true));
        Ok(Outcome {
            value,
            notes: vec![Message::new(
                format!("{en} The first slopes {first_en} against level, the second {second_en}."),
                format!(
                    "{de} Gegen die Waagerechte ist die erste {first_de} geneigt, die zweite {second_de}."
                ),
            )],
            ..Outcome::default()
        })
    }

    /// The edge, the face or the line that is meant by a point.
    fn side(
        &mut self,
        args: &Args,
        (name, element): (&'static str, &'static str),
    ) -> Result<Side, CommandError> {
        let near = need(args.vector(name), name)?;
        let Some(id) = args.element(element) else {
            return self.line_near(near).ok_or_else(|| {
                bad(
                    name,
                    "lies on no construction line; name the element with the edge or the face, or give a corner",
                    "liegt auf keiner Hilfslinie; nenne das Bauteil mit der Kante oder Fläche, oder gib einen Scheitel an",
                )
            });
        };
        self.wait_for_solids()?;
        let model = &self.history.state().model;
        let (called, frame) = match model.element(id) {
            Some(own) => (model.called(id), own.frame),
            None => return Err(bad(element, "does not exist", "gibt es nicht")),
        };
        let unknown = || {
            refused(
                format!("The solid of {called} cannot be built, so its edges are not known."),
                format!(
                    "Der Körper von {called} lässt sich nicht berechnen, also sind seine Kanten nicht bekannt."
                ),
            )
        };
        let found = self.with_engine(|engine| {
            let plan = engine.plan().cloned().filter(|_| engine.plan_is_current());
            let plan = plan.ok_or_else(busy)?;
            let planned = plan.part(id).ok_or_else(unknown)?;
            if engine.failure(&planned.key).is_some() {
                return Err(unknown());
            }
            let done = engine.evaluated(&planned.key).cloned().ok_or_else(busy)?;
            let near = frame.point_to_local(near);
            if !done.is_solid() {
                // A surface from another program has its edges and faces all the same.
                let Shape::Body { frame: own, brep } = &planned.part.blank else {
                    return Err(unknown());
                };
                let side = angles::side_at(brep, own.point_to_local(near));
                return Ok(side.map(|side| side.placed(own)));
            }
            let boundary = engine.boundary(&planned.key).ok_or_else(busy)?;
            let boundary = boundary.map_err(CommandError::Refused)?;
            Ok(angles::side_at(&boundary, near))
        });
        let side = found.ok_or_else(busy)??;
        let side = side.map(|side| side.placed(&frame));
        side.ok_or_else(|| {
            bad(
                name,
                format!("meets no straight edge and no flat face of {called}"),
                format!("trifft keine gerade Kante und keine ebene Fläche von {called}"),
            )
        })
    }

    /// The construction line, the edge of a roof or the line of a plan at this place.
    fn line_near(&mut self, near: DVec3) -> Option<Side> {
        let scene = self.scene();
        let mut lines: Vec<([DVec3; 2], bool)> = Vec::new();
        let mut chain = |points: &[DVec3], is_closed: bool| {
            let ends = points.last().zip(points.first()).filter(|_| is_closed);
            lines.extend(ends.map(|(a, b)| ([*a, *b], false)));
            for pair in points.windows(2) {
                if let [a, b] = pair {
                    lines.push(([*a, *b], false));
                }
            }
        };
        for aid in &scene.aids {
            chain(&aid.points, aid.kind == AidKind::Rectangle);
        }
        for outline in &scene.outlines {
            chain(&outline.corners, true);
        }
        for group in scene.plans.iter().flat_map(|plan| plan.groups.iter()) {
            for line in Arc::clone(&group.lines).iter() {
                chain(line, false);
            }
        }
        for aid in scene.aids.iter().filter(|aid| aid.endless) {
            if let [a, b] = aid.points.as_slice() {
                lines.push(([*a, *b], true));
            }
        }
        angles::line_at(lines.into_iter(), near)
    }
}
