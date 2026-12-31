//! Timbers along construction aids: a line, the sides of a rectangle or the axes of a building grid
//! become beams (`docs/specs/assemblies-and-views.md`, section 4).

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
};
use frato_geom::DVec3;
use frato_timber::{Element, Section};
use serde_json::json;

use crate::aids::{Axis, Shape, vector};
use crate::commands::{beam_frame, model_error, section_of, twin_of};
use crate::modules::Module;
use crate::params::{Args, bad, need};
use crate::session::Session;
use crate::specs::{COLOUR, LIKE, choice, p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "aid.timber" => session.aid_timber(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |_, _, _| Ok(()),
};

/// Where in the section the line runs.
static PLACES: [Choice; 3] = [
    choice("middle", "Middle", "Mitte"),
    choice("top", "Top", "Oben"),
    choice("bottom", "Bottom", "Unten"),
];

static SPECS: &[CommandSpec] = &[spec(
    "aid.timber",
    t("axisbeam", "achsholz"),
    t("Beam on an axis", "Holz auf Achse"),
    t(
        "Makes beams along a construction aid: one along a line, four along the sides of a rectangle, one on each named axis of a building grid. A beam on a grid axis reaches from the first axis across it to the last.",
        "Legt Hölzer entlang einer Hilfe an: eines auf einer Linie, vier auf den Seiten eines Rechtecks, eines auf jeder genannten Achse eines Achsrasters. Auf einer Rasterachse reicht das Holz von der ersten querenden Achse bis zur letzten.",
    ),
    CommandGroup::Create,
    None,
    &[
        p("aid", "Aid", "Hilfe", ParamKind::Count, Fallback::Required),
        p(
            "width",
            "Width",
            "Breite",
            ParamKind::Length,
            Fallback::Number(80.0),
        ),
        p(
            "height",
            "Height",
            "Höhe",
            ParamKind::Length,
            Fallback::Number(200.0),
        ),
        p(
            "axes",
            "Axes of a grid (A 2, or A-D)",
            "Achsen eines Rasters (A 2 oder A-D)",
            ParamKind::Text,
            Fallback::Optional,
        ),
        p(
            "line",
            "Line in the section (at which height)",
            "Linie im Querschnitt (auf welcher Höhe)",
            ParamKind::Choice(&PLACES),
            Fallback::Text("middle"),
        ),
        p(
            "up",
            "Up direction",
            "Richtung nach oben",
            ParamKind::Direction,
            Fallback::Optional,
        ),
        p("name", "Name", "Name", ParamKind::Text, Fallback::Optional),
        p(
            "material",
            "Material",
            "Material",
            ParamKind::Text,
            Fallback::Optional,
        ),
        COLOUR,
        LIKE,
        p(
            "delete_aid",
            "Delete the aid afterwards",
            "Hilfe danach löschen",
            ParamKind::Flag,
            Fallback::Flag(false),
        ),
    ],
)];

/// The places in `axes` that a text such as `A C`, `A-D` or `1;3-5` names, each once.
fn named_axes(text: &str, axes: &[Axis]) -> Result<Vec<usize>, CommandError> {
    let find = |name: &str| {
        let place = axes
            .iter()
            .position(|axis| axis.name.eq_ignore_ascii_case(name));
        place.ok_or_else(|| {
            bad(
                "axes",
                format!("the grid has no axis “{name}”"),
                format!("Das Raster hat keine Achse „{name}“"),
            )
        })
    };
    let mut places = Vec::new();
    // `A - C` is one range, not three names.
    let ends: Vec<&str> = text.split('-').map(str::trim).collect();
    let text = ends.join("-");
    let names = text.split(|c: char| matches!(c, ';' | ',') || c.is_whitespace());
    for name in names.filter(|name| !name.is_empty()) {
        let (first, last) = match name.split_once('-') {
            Some((first, last)) => (find(first)?, find(last)?),
            None => (find(name)?, find(name)?),
        };
        for place in first.min(last)..=first.max(last) {
            if !places.contains(&place) {
                places.push(place);
            }
        }
    }
    Ok(places)
}

/// The part of an axis from the first axis that crosses it to the last. How far axes go beyond the outer
/// ones is only drawn so that their names can be read.
fn between_crossings(axis: &Axis, axes: &[Axis]) -> [DVec3; 2] {
    let (from, to) = (vector(axis.from), vector(axis.to));
    let along = (to - from).normalize_or_zero();
    let crosses = |other: &&Axis| {
        let way = (vector(other.to) - vector(other.from)).normalize_or_zero();
        way.dot(along).abs() < 0.5
    };
    let places = axes.iter().filter(crosses);
    let places = places.map(|other| (vector(other.from) - from).dot(along));
    let (low, high) = places.fold((f64::MAX, f64::MIN), |(low, high), place| {
        (low.min(place), high.max(place))
    });
    if low < high {
        [from + along * low, from + along * high]
    } else {
        [from, to]
    }
}

/// The lines of an aid that become timbers.
fn lines_of(shape: &Shape, axes: Option<&str>) -> Result<Vec<[DVec3; 2]>, CommandError> {
    if axes.is_some() && !matches!(shape, Shape::Grid { .. }) {
        return Err(bad(
            "axes",
            "only a building grid has axes",
            "Achsen hat nur ein Achsraster",
        ));
    }
    match shape {
        Shape::Line { from, to, .. } => Ok(vec![[vector(*from), vector(*to)]]),
        Shape::Rectangle { corners } => {
            let [a, b, c, d] = corners.map(vector);
            Ok(vec![[a, b], [b, c], [c, d], [d, a]])
        }
        Shape::Grid { axes: all } => {
            let places = named_axes(axes.unwrap_or_default(), all)?;
            if places.is_empty() {
                return Err(bad(
                    "axes",
                    "say which axes become beams, for example `A-C 2`",
                    "Welche Achsen werden Hölzer? Zum Beispiel „A-C 2“",
                ));
            }
            let chosen = places.iter().filter_map(|place| all.get(*place));
            Ok(chosen.map(|axis| between_crossings(axis, all)).collect())
        }
        _ => Err(bad(
            "aid",
            "has no line; a construction line, a rectangle or a building grid is needed",
            "hat keine Linie; nötig ist eine Hilfslinie, ein Hilfsrechteck oder ein Achsraster",
        )),
    }
}

/// A beam whose section lies around the line as `place` says.
fn beam_on(
    [from, to]: [DVec3; 2],
    section: Section,
    place: Option<&str>,
    up: Option<DVec3>,
) -> Result<Element, CommandError> {
    let length = (to - from).length();
    let x = (to - from).normalize_or_zero();
    let frame = beam_frame(from, x, up)?;
    let below = match place {
        Some("top") => 1.0,
        Some("bottom") => 0.0,
        _ => 0.5,
    };
    let corner =
        from - frame.y() * (section.width() / 2.0) - frame.z() * (section.height() * below);
    let frame = beam_frame(corner, x, up)?;
    Element::beam(frame, section, length).map_err(model_error)
}

impl Session {
    fn aid_timber(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let aid = need(args.count("aid"), "aid")? as u64;
        let lines = lines_of(self.aid(aid)?, args.text("axes"))?;
        let like = self.like(args)?;
        let section = section_of(args, like.as_ref())?;
        let mut beams = Vec::new();
        for line in lines {
            let mut beam = beam_on(line, section, args.choice("line"), args.vector("up"))?;
            self.take_workshop_attributes(&mut beam, args, like.as_ref())?;
            beams.push(beam);
        }
        let delete = args.flag("delete_aid") == Some(true);
        let name = Message::new("Beam on an axis", "Holz auf Achse");
        self.edit(name, None, move |doc, outcome| {
            let twins: Vec<_> = beams
                .iter()
                .filter_map(|beam| twin_of(&doc.model, beam))
                .collect();
            let mut ids = Vec::new();
            for beam in beams {
                ids.push(doc.model.add_element(beam).map_err(model_error)?.0);
            }
            if delete {
                doc.aids.remove(aid);
            }
            outcome.value = json!({ "elements": ids });
            if !twins.is_empty() {
                let twins = twins.join(", ");
                outcome.notes.push(Message::new(
                    format!("The same was already there: {twins}. Now it is there twice."),
                    format!("Dasselbe lag schon da: {twins}. Jetzt liegt es doppelt da."),
                ));
            }
            Ok(())
        })
    }
}
