//! Construction aids ("Hilfen"): lines, points, rectangles and building grids that help drawing.
//! They are part of the document (undone, saved), appear in the scene for display and snapping,
//! and are never in a part list or an export. Dimensions (`dimensions.rs`) are kept with them.

use std::collections::BTreeSet;

use frato_command::{
    AidView, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
};
use frato_geom::DVec3;
use frato_timber::{ElementId, MAX_COORDINATE, MAX_DIMENSION, Model};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::commands::refused;
use crate::dimensions::{self, Dimension};
use crate::doc::{lenient, listed};
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::scene::{AidKind, SceneAid, SceneDimension};
use crate::session::Session;
use crate::specs::{p, spec, t};

/// Most aids in a drawing; a grid counts as one.
pub(crate) const MAX_AIDS: usize = 2000;
/// Most distances in one direction of a grid.
const MAX_DISTANCES: usize = 100;
/// Longest name of a grid axis.
const MAX_AXIS_NAME: usize = 40;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "aid.line" => session.aid_line(args),
        "aid.point" => session.aid_point(args),
        "aid.rectangle" => session.aid_rectangle(args),
        "aid.grid" => session.aid_grid(args),
        "aid.dimension" => session.aid_dimension(args),
        "aid.delete" => session.aid_delete(args),
        "aid.clear" => session.aid_clear(),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |_, _, _| Ok(()),
};

static SPECS: &[CommandSpec] = &[
    spec(
        "aid.line",
        t("aidline", "hilfslinie"),
        t("Construction line", "Hilfslinie"),
        t(
            "Draws a construction line through two points, endless or only between them. It is for orientation and snapping and never in a list.",
            "Zeichnet eine Hilfslinie durch zwei Punkte, endlos oder nur dazwischen. Sie dient der Orientierung und zum Fangen und steht nie in einer Liste.",
        ),
        CommandGroup::Create,
        None,
        &[
            p("from", "From", "Von", ParamKind::Point, Fallback::Required),
            p("to", "To", "Nach", ParamKind::Point, Fallback::Required),
            p(
                "endless",
                "Endless",
                "Endlos",
                ParamKind::Flag,
                Fallback::Flag(false),
            ),
        ],
    ),
    spec(
        "aid.point",
        t("aidpoint", "hilfspunkt"),
        t("Construction point", "Hilfspunkt"),
        t(
            "Sets a construction point to snap to.",
            "Setzt einen Hilfspunkt, an dem sich fangen lässt.",
        ),
        CommandGroup::Create,
        None,
        &[p("at", "At", "Bei", ParamKind::Point, Fallback::Required)],
    ),
    spec(
        "aid.rectangle",
        t("aidrect", "hilfsrechteck"),
        t("Construction rectangle", "Hilfsrechteck"),
        t(
            "Draws a rectangle of construction lines: one corner, the next corner along the first side, and the width across it.",
            "Zeichnet ein Rechteck aus Hilfslinien: eine Ecke, die nächste Ecke entlang der ersten Seite und die Breite quer dazu.",
        ),
        CommandGroup::Create,
        None,
        &[
            p(
                "origin",
                "Corner",
                "Ecke",
                ParamKind::Point,
                Fallback::Required,
            ),
            p(
                "along",
                "Next corner",
                "Nächste Ecke",
                ParamKind::Point,
                Fallback::Required,
            ),
            p(
                "width",
                "Width",
                "Breite",
                ParamKind::Length,
                Fallback::Required,
            ),
            p(
                "up",
                "Normal of the plane (default: up)",
                "Senkrechte der Ebene (Vorgabe: nach oben)",
                ParamKind::Direction,
                Fallback::Optional,
            ),
        ],
    ),
    spec(
        "aid.grid",
        t("buildinggrid", "achsraster"),
        t("Building grid", "Achsraster"),
        t(
            "Draws a grid of axes: A, B, C... at the distances along X, 1, 2, 3... at the distances along Y. Distances are separated by semicolons; `3*4500` stands for three of 4500 millimetres.",
            "Zeichnet ein Achsraster: A, B, C... in den Abständen entlang X, 1, 2, 3... in den Abständen entlang Y. Abstände trennt man mit Semikolon; „3*4500“ steht für dreimal 4500 Millimeter.",
        ),
        CommandGroup::Create,
        None,
        &[
            p(
                "x_distances",
                "Distances along X (axes A, B, C)",
                "Abstände entlang X (Achsen A, B, C)",
                ParamKind::Text,
                Fallback::Required,
            ),
            p(
                "y_distances",
                "Distances along Y (axes 1, 2, 3)",
                "Abstände entlang Y (Achsen 1, 2, 3)",
                ParamKind::Text,
                Fallback::Required,
            ),
            p(
                "origin",
                "Where axis A1 crosses",
                "Wo sich A1 kreuzt",
                ParamKind::Point,
                Fallback::Optional,
            ),
            p(
                "overhang",
                "Axes extend beyond the outer ones by",
                "Achsen ragen über die äußeren hinaus um",
                ParamKind::Length,
                Fallback::Number(1000.0),
            ),
        ],
    ),
    dimensions::SPEC,
    spec(
        "aid.delete",
        t("aidremove", "hilfeweg"),
        t("Delete construction aid", "Hilfe löschen"),
        t(
            "Deletes one construction aid by its number.",
            "Löscht eine Hilfe anhand ihrer Nummer.",
        ),
        CommandGroup::Edit,
        None,
        &[p(
            "aid",
            "Aid",
            "Hilfe",
            ParamKind::Count,
            Fallback::Required,
        )],
    ),
    spec(
        "aid.clear",
        t("clearaids", "hilfenräumen"),
        t("Clear construction aids", "Hilfen räumen"),
        t(
            "Deletes all construction aids. Dimensions stay.",
            "Löscht alle Hilfen. Bemaßungen bleiben.",
        ),
        CommandGroup::Edit,
        None,
        &[],
    ),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Axis {
    pub name: String,
    pub from: [f64; 3],
    pub to: [f64; 3],
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub(crate) enum Shape {
    Line {
        from: [f64; 3],
        to: [f64; 3],
        #[serde(default)]
        endless: bool,
    },
    Point {
        at: [f64; 3],
    },
    Rectangle {
        corners: [[f64; 3]; 4],
    },
    Grid {
        axes: Vec<Axis>,
    },
    Dimension(Dimension),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Aid {
    pub id: u64,
    #[serde(flatten)]
    pub shape: Shape,
}

fn sound(point: &[f64; 3]) -> bool {
    point
        .iter()
        .all(|c| c.is_finite() && c.abs() <= MAX_COORDINATE)
}

impl Shape {
    /// Its points in the world.
    fn points(&self, model: &Model) -> Vec<[f64; 3]> {
        match self {
            Self::Line { from, to, .. } => vec![*from, *to],
            Self::Point { at } => vec![*at],
            Self::Rectangle { corners } => corners.to_vec(),
            Self::Grid { axes } => axes.iter().flat_map(|a| [a.from, a.to]).collect(),
            Self::Dimension(dimension) => {
                let feet = dimension.feet(model).into_iter();
                feet.map(|(_, foot)| point(foot)).collect()
            }
        }
    }

    fn is_sound(&self) -> bool {
        let fine = self.points(&Model::default()).iter().all(sound);
        match self {
            Self::Dimension(dimension) => dimension.is_sound(),
            Self::Grid { axes } => {
                fine && !axes.is_empty()
                    && axes.len() <= 2 * (MAX_DISTANCES + 1)
                    && axes.iter().all(|a| a.name.chars().count() <= MAX_AXIS_NAME)
            }
            _ => fine,
        }
    }
}

/// The construction aids of the drawing.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Aids {
    items: Vec<Aid>,
    /// From rework to the end of this edit only. Not part of a file or undo step.
    pub(crate) replaced: BTreeSet<ElementId>,
}

fn point(v: DVec3) -> [f64; 3] {
    v.to_array()
}

pub(crate) fn vector([x, y, z]: [f64; 3]) -> DVec3 {
    DVec3::new(x, y, z)
}

impl Aids {
    pub fn on_grid(&self, point: DVec3) -> bool {
        self.on_grid_in(point, DVec3::ZERO)
    }

    /// The depth of a picked plan point is that of the visible face, not that of the grid.
    pub fn on_grid_in(&self, point: DVec3, toward: DVec3) -> bool {
        let flat = |p: DVec3| p - toward * toward.dot(p);
        let point = flat(point);
        self.items.iter().any(|aid| {
            let Shape::Grid { axes } = &aid.shape else {
                return false;
            };
            axes.iter().any(|axis| {
                let from = flat(vector(axis.from));
                let line = flat(vector(axis.to)) - from;
                if line.length_squared() < 1e-12 {
                    return point.distance(from) <= 1.0;
                }
                let share = (point - from).dot(line) / line.length_squared();
                point.distance(from + line * share.clamp(0.0, 1.0)) <= 1.0
            })
        })
    }

    pub fn get(&self, id: u64) -> Option<&Shape> {
        let aid = self.items.iter().find(|aid| aid.id == id)?;
        Some(&aid.shape)
    }

    pub fn remove(&mut self, id: u64) {
        self.items.retain(|aid| aid.id != id);
    }

    fn free_id(&self) -> Result<u64, CommandError> {
        if self.items.len() >= MAX_AIDS {
            return Err(refused(
                format!("A drawing may hold {MAX_AIDS} construction aids at most."),
                format!("Eine Zeichnung kann höchstens {MAX_AIDS} Hilfen enthalten."),
            ));
        }
        (1..)
            .find(|id| self.items.iter().all(|aid| aid.id != *id))
            .ok_or_else(|| refused("No number is free.", "Keine Nummer ist frei."))
    }

    fn add(&mut self, shape: Shape) -> Result<u64, CommandError> {
        if !shape.is_sound() {
            return Err(bad("origin", "lies too far out", "liegt zu weit draußen"));
        }
        let id = self.free_id()?;
        self.items.push(Aid { id, shape });
        Ok(id)
    }

    /// A line between two points.
    pub fn add_line(&mut self, from: DVec3, to: DVec3) -> Result<u64, CommandError> {
        self.add(Shape::Line {
            from: point(from),
            to: point(to),
            endless: false,
        })
    }

    pub fn from_file(value: &Value) -> Self {
        let mut aids = Self::default();
        for aid in lenient::<Aid>(value) {
            let new = aid.id > 0 && aids.items.iter().all(|other| other.id != aid.id);
            if new && aid.shape.is_sound() && aids.items.len() < MAX_AIDS {
                aids.items.push(aid);
            }
        }
        aids
    }

    pub fn to_file(&self) -> Value {
        listed(self.items.iter())
    }

    pub fn settle(
        &mut self,
        before: &crate::doc::Doc,
        after: &crate::doc::Doc,
        mirror: Option<crate::tied::Mirrored<'_>>,
        visibility: &crate::visibility::Visibility,
        notes: &mut Vec<Message>,
        engine: &crate::engine::Engine,
    ) -> crate::drawings::PlanChanges {
        let replaced = std::mem::take(&mut self.replaced);
        if self.count_dimensions() == 0 && !before.drawings.measures_parts()
            || mirror.is_none() && before.model == after.model
        {
            return Default::default();
        }
        let mut edit = dimensions::Edit::new(before, after, mirror, replaced, visibility);
        self.items.retain_mut(|aid| match &mut aid.shape {
            Shape::Dimension(dimension) => dimension.settle(&mut edit, aid.id, notes),
            _ => true,
        });
        crate::drawings::PlanChanges::of(before, after, &mut edit, engine)
    }

    /// Lets go of parts that are gone, and of dimensions with nothing left to measure.
    pub fn prune(&mut self, model: &Model) {
        self.items.retain_mut(|aid| match &mut aid.shape {
            Shape::Dimension(dimension) => dimension.prune(model),
            _ => true,
        });
    }

    pub fn count_dimensions(&self) -> usize {
        let is_dimension = |aid: &&Aid| matches!(aid.shape, Shape::Dimension(_));
        self.items.iter().filter(is_dimension).count()
    }

    /// The dimensions of which every part is seen.
    pub fn dimensions(
        &self,
        model: &Model,
        is_hidden: impl Fn(ElementId) -> bool,
    ) -> Vec<SceneDimension> {
        let own = self.items.iter().filter_map(|aid| match &aid.shape {
            Shape::Dimension(own) if !own.parts().any(&is_hidden) => Some(own.scene(aid.id, model)),
            _ => None,
        });
        own.collect()
    }

    /// For the viewport: a grid gives one entry per axis.
    pub fn scene(&self) -> Vec<SceneAid> {
        let mut out = Vec::new();
        for aid in &self.items {
            let at = |points: Vec<[f64; 3]>| points.into_iter().map(vector).collect();
            match &aid.shape {
                Shape::Line { from, to, endless } => out.push(SceneAid {
                    id: aid.id,
                    kind: AidKind::Line,
                    points: at(vec![*from, *to]),
                    endless: *endless,
                    label: String::new(),
                }),
                Shape::Point { at: place } => out.push(SceneAid {
                    id: aid.id,
                    kind: AidKind::Point,
                    points: at(vec![*place]),
                    endless: false,
                    label: String::new(),
                }),
                Shape::Rectangle { corners } => out.push(SceneAid {
                    id: aid.id,
                    kind: AidKind::Rectangle,
                    points: at(corners.to_vec()),
                    endless: false,
                    label: String::new(),
                }),
                Shape::Grid { axes } => {
                    for axis in axes {
                        out.push(SceneAid {
                            id: aid.id,
                            kind: AidKind::GridAxis,
                            points: at(vec![axis.from, axis.to]),
                            endless: false,
                            label: axis.name.clone(),
                        });
                    }
                }
                Shape::Dimension(_) => {}
            }
        }
        out
    }

    pub fn views(&self, model: &Model) -> Vec<AidView> {
        self.items
            .iter()
            .map(|aid| {
                let (kind, endless, labels) = match &aid.shape {
                    Shape::Dimension(_) => ("dimension", false, Vec::new()),
                    Shape::Line { endless, .. } => ("line", *endless, Vec::new()),
                    Shape::Point { .. } => ("point", false, Vec::new()),
                    Shape::Rectangle { .. } => ("rectangle", false, Vec::new()),
                    Shape::Grid { axes } => {
                        ("grid", false, axes.iter().map(|a| a.name.clone()).collect())
                    }
                };
                AidView {
                    id: aid.id,
                    kind,
                    points: aid.shape.points(model),
                    endless,
                    labels,
                }
            })
            .collect()
    }
}

/// `A`, `B`... `Z`, `AA`, `AB`...
fn letters(mut index: usize) -> String {
    let mut name = Vec::new();
    loop {
        name.push(char::from(b'A' + (index % 26) as u8));
        if index < 26 {
            break;
        }
        index = index / 26 - 1;
    }
    name.iter().rev().collect()
}

/// The positions of the axes: the first at 0, then one after each distance.
fn distances(text: &str) -> Result<Vec<f64>, CommandError> {
    let wrong = || {
        refused(
            "must be distances in millimetres separated by semicolons, for example `6000; 2*4500`",
            "muss aus Abständen in Millimetern mit Semikolon dazwischen bestehen, zum Beispiel „6000; 2*4500“",
        )
    };
    let mut steps = Vec::new();
    for token in text.split(|c: char| c == ';' || c.is_whitespace()) {
        if token.is_empty() {
            continue;
        }
        let (times, value) = match token.split_once('*') {
            Some((times, value)) => (times.parse::<usize>().map_err(|_| wrong())?, value),
            None => (1, token),
        };
        let value: f64 = value.replace(',', ".").parse().map_err(|_| wrong())?;
        if !(1..=MAX_DISTANCES).contains(&times) || !value.is_finite() {
            return Err(wrong());
        }
        if value <= 0.0 || value > MAX_DIMENSION {
            return Err(wrong());
        }
        steps.extend(std::iter::repeat_n(value, times));
        if steps.len() > MAX_DISTANCES {
            return Err(refused(
                format!("at most {MAX_DISTANCES} distances"),
                format!("höchstens {MAX_DISTANCES} Abstände"),
            ));
        }
    }
    if steps.is_empty() {
        return Err(wrong());
    }
    let mut at = 0.0;
    let mut places = vec![0.0];
    for step in steps {
        at += step;
        places.push(at);
    }
    Ok(places)
}

impl Session {
    fn aid_line(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let from = need(args.vector("from"), "from")?;
        let to = need(args.vector("to"), "to")?;
        let endless = args.flag("endless") == Some(true);
        if (to - from).length() < frato_geom::POINT_TOLERANCE {
            return Err(refused(
                "Both points are the same.",
                "Beide Punkte sind derselbe.",
            ));
        }
        self.add_aid(
            Message::new("Construction line", "Hilfslinie"),
            Shape::Line {
                from: point(from),
                to: point(to),
                endless,
            },
        )
    }

    fn aid_point(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let at = need(args.vector("at"), "at")?;
        self.add_aid(
            Message::new("Construction point", "Hilfspunkt"),
            Shape::Point { at: point(at) },
        )
    }

    fn aid_rectangle(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let origin = need(args.vector("origin"), "origin")?;
        let along = need(args.vector("along"), "along")?;
        let width = need(args.number("width"), "width")?;
        let up = args.vector("up").unwrap_or(DVec3::Z).normalize_or_zero();
        let side = along - origin;
        if side.length() < frato_geom::POINT_TOLERANCE {
            return Err(refused(
                "The next corner is the same point as the first.",
                "Die nächste Ecke ist derselbe Punkt wie die erste.",
            ));
        }
        let across = up.cross(side.normalize());
        if across.length() < 1e-9 {
            return Err(bad(
                "up",
                "must not be along the first side",
                "darf nicht entlang der ersten Seite liegen",
            ));
        }
        let across = across.normalize() * width;
        self.add_aid(
            Message::new("Construction rectangle", "Hilfsrechteck"),
            Shape::Rectangle {
                corners: [origin, along, along + across, origin + across].map(point),
            },
        )
    }

    fn aid_grid(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let xs = distances(need(args.text("x_distances"), "x_distances")?)?;
        let ys = distances(need(args.text("y_distances"), "y_distances")?)?;
        let origin = args.vector("origin").unwrap_or(DVec3::ZERO);
        let overhang = need(args.number("overhang"), "overhang")?;
        let (Some(x_end), Some(y_end)) = (xs.last().copied(), ys.last().copied()) else {
            return Err(bad(
                "x_distances",
                "needs a distance",
                "braucht einen Abstand",
            ));
        };
        let mut axes = Vec::new();
        for (index, x) in xs.iter().enumerate() {
            axes.push(Axis {
                name: letters(index),
                from: point(origin + DVec3::new(*x, -overhang, 0.0)),
                to: point(origin + DVec3::new(*x, y_end + overhang, 0.0)),
            });
        }
        for (index, y) in ys.iter().enumerate() {
            axes.push(Axis {
                name: (index + 1).to_string(),
                from: point(origin + DVec3::new(-overhang, *y, 0.0)),
                to: point(origin + DVec3::new(x_end + overhang, *y, 0.0)),
            });
        }
        self.add_aid(
            Message::new("Building grid", "Achsraster"),
            Shape::Grid { axes },
        )
    }

    fn aid_delete(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let id = need(args.count("aid"), "aid")? as u64;
        self.aid(id)?;
        self.edit(
            Message::new("Delete construction aid", "Hilfe löschen"),
            None,
            move |doc, _| {
                doc.aids.remove(id);
                Ok(())
            },
        )
    }

    pub(crate) fn aid(&self, id: u64) -> Result<&Shape, CommandError> {
        let found = self.history.state().aids.get(id);
        found.ok_or_else(|| {
            refused(
                format!("There is no construction aid {id}."),
                format!("Es gibt keine Hilfe {id}."),
            )
        })
    }

    fn aid_clear(&mut self) -> Result<Outcome, CommandError> {
        self.edit(
            Message::new("Clear construction aids", "Hilfen räumen"),
            None,
            move |doc, _| {
                let items = &mut doc.aids.items;
                items.retain(|aid| matches!(aid.shape, Shape::Dimension(_)));
                Ok(())
            },
        )
    }

    pub(crate) fn add_dimension(&mut self, own: Dimension) -> Result<Outcome, CommandError> {
        self.add_aid(Message::new("Dimension", "Bemaßung"), Shape::Dimension(own))
    }

    fn add_aid(&mut self, name: Message, shape: Shape) -> Result<Outcome, CommandError> {
        self.edit(name, None, move |doc, outcome| {
            let id = doc.aids.add(shape)?;
            outcome.value = json!({ "aid": id });
            Ok(())
        })
    }
}
