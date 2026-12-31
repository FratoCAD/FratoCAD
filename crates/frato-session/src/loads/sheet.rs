//! `load.sheets`: a sheet for every load, with the elements as boxes where they stand or lie.

use std::path::PathBuf;
use std::sync::Arc;

use frato_command::{CommandError, Language, Message, Outcome, number, plural};
use frato_drawing::{
    Blank, Dimensions, Direction, Marks, PlanInput, PlanPart, PlanSpot, PlanView, SpotKind,
};
use frato_geom::{DVec2, DVec3, Frame, Region};
use frato_materials::Filling;
use serde::{Deserialize, Serialize};

use super::look::{LoadNow, basis, no_proof, weight_lines};
use super::no_load;
use crate::commands::{geometry_error, refused};
use crate::hardware::prism_mesh;
use crate::params::{Args, need};
use crate::permit::Shared;
use crate::plan_sheets::Request;
use crate::session::Session;
use crate::sheets::{Format, Print};

/// So thick the platform is drawn, in mm.
const PLATFORM: f64 = 150.0;

/// Which load the sheet shows, kept with the printed plan.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct LoadAsk {
    /// From 1.
    load: usize,
}

impl LoadAsk {
    pub(crate) fn missing_from(self, plan: &super::LoadPlan) -> bool {
        !(1..=plan.loads.len()).contains(&self.load)
    }
}

/// A body over this outline, which lies in the plane of `frame`.
fn body(corners: Vec<DVec2>, thickness: f64, frame: Frame) -> Result<PlanPart, CommandError> {
    let mesh = Arc::new(prism_mesh(&corners, thickness));
    let outline = Region::new(corners, Vec::new()).map_err(geometry_error)?;
    Ok(PlanPart {
        id: 0,
        part_number: String::new(),
        name: String::new(),
        size: String::new(),
        length: None,
        material: String::new(),
        filling: Filling::Sheet,
        group: String::new(),
        remark: String::new(),
        frame,
        blank: Blank::Panel { outline, thickness },
        mesh,
        features: Vec::new(),
        made_by: Vec::new(),
        around: false,
        state: frato_drawing::PartState::New,
    })
}

fn rectangle(long: f64, high: f64) -> Vec<DVec2> {
    let corners = [(0.0, 0.0), (long, 0.0), (long, high), (0.0, high)];
    corners.map(DVec2::from).to_vec()
}

impl LoadNow<'_> {
    /// The elements, the platform, and the frame between what stands.
    fn parts(&self, frame: f64, language: Language) -> Result<Vec<PlanPart>, CommandError> {
        let german = language == Language::German;
        let mut parts = Vec::new();
        for (spot, place) in self.stowed.spots.iter().zip(self.places()) {
            let Some(own) = self.cargo.get(spot.item) else {
                continue;
            };
            let [x, y, z] = spot.at;
            let [long, across, up] = spot.size;
            let made = if self.own.lies {
                let lie = Frame::new(DVec3::new(x, y, z), DVec3::X, DVec3::Y);
                body(rectangle(long, across), up, lie.map_err(geometry_error)?)?
            } else {
                // The thickness grows to the left.
                let stand = Frame::new(DVec3::new(x, y + across, z), DVec3::X, DVec3::Z);
                body(rectangle(long, up), across, stand.map_err(geometry_error)?)?
            };
            let side = match (self.own.lies, spot.side, german) {
                (true, _, true) => "Stelle",
                (true, _, false) => "place",
                (_, 0, true) => "links",
                (_, 0, false) => "left",
                (.., true) => "rechts",
                (.., false) => "right",
            };
            let weight = own
                .kg()
                .map_or("?".to_owned(), |own| number(own, 0, language));
            parts.push(PlanPart {
                part_number: own.number.to_string(),
                name: own.name.clone(),
                remark: format!("{side} {place}, {weight} kg"),
                ..made
            });
        }
        let vehicle = self.vehicle();
        let corner = DVec3::new(0.0, -vehicle.width / 2.0, vehicle.height - PLATFORM);
        let lie = Frame::new(corner, DVec3::X, DVec3::Y).map_err(geometry_error)?;
        parts.push(PlanPart {
            around: true,
            state: frato_drawing::PartState::New,
            ..body(rectangle(vehicle.length, vehicle.width), PLATFORM, lie)?
        });
        if !self.own.lies && frame > 1.0 {
            // An A as wide at its foot as the frame, as high as what leans against it.
            let high = (self.stowed.height - vehicle.height).max(1000.0);
            let corners = [(-frame / 2.0, 0.0), (frame / 2.0, 0.0), (0.0, high)];
            let foot = DVec3::new(0.0, 0.0, vehicle.height);
            let across = Frame::new(foot, DVec3::Y, DVec3::Z).map_err(geometry_error)?;
            parts.push(PlanPart {
                around: true,
                state: frato_drawing::PartState::New,
                ..body(corners.map(DVec2::from).to_vec(), vehicle.length, across)?
            });
        }
        Ok(parts)
    }

    fn words(
        &self,
        language: Language,
        omitted: Option<&Message>,
        missing: Option<Message>,
    ) -> Vec<String> {
        let shown = |value: f64| number(value, 0, language);
        let vehicle = self.vehicle();
        let [long, wide, high, most] = [
            vehicle.length,
            vehicle.width,
            vehicle.height,
            vehicle.payload,
        ]
        .map(shown);
        let count = self.stowed.spots.len();
        let (weight, height) = (self.said_weight(None, language), shown(self.stowed.height));
        let centre = self.centre().map_or("?".to_owned(), shown);
        let [left, right] = [0, 1].map(|side| self.said_weight(Some(side), language));
        let mut words = Vec::new();
        match language {
            Language::English => {
                words.push(format!(
                    "{}: platform {long} × {wide}, {high} high, payload {most} kg",
                    vehicle.title(language)
                ));
                words.push(format!(
                    "{count} {}, {weight}; height with platform {height}; centre of gravity {centre} from the headboard",
                    plural(count, "element", "elements")
                ));
                if !self.own.lies {
                    words.push(format!(
                        "Left {left}, right {right}, in the direction of travel"
                    ));
                }
                words.push(if self.own.lies {
                    "“place 1” comes off first".to_owned()
                } else {
                    "“left 1” and “right 1” come off first, each on its side".to_owned()
                });
            }
            Language::German => {
                words.push(format!(
                    "{}: Ladefläche {long} × {wide}, {high} hoch, Nutzlast {most} kg",
                    vehicle.title(language)
                ));
                words.push(format!(
                    "{count} {}, {weight}; Höhe mit Ladefläche {height}; Schwerpunkt {centre} ab Stirnwand",
                    plural(count, "Element", "Elemente")
                ));
                if !self.own.lies {
                    words.push(format!("Links {left}, rechts {right}, in Fahrtrichtung"));
                }
                words.push(if self.own.lies {
                    "„Stelle 1“ kommt zuerst herunter".to_owned()
                } else {
                    "„links 1“ und „rechts 1“ kommen zuerst herunter, jedes auf seiner Seite"
                        .to_owned()
                });
            }
        }
        // Reserve the basis and exclusions first. Even with all five, one warning fits.
        let (weights, loose) = weight_lines([self]);
        let mut tail = vec![weights, no_proof()];
        tail.extend(loose);
        tail.extend(omitted.cloned());
        tail.extend(missing);
        let room = frato_drawing::plan::MAX_REMARKS.saturating_sub(words.len() + tail.len());
        let remarks = self.remarks.iter().take(room);
        words.extend(remarks.map(|own| own.get(language).to_owned()));
        let more = self.remarks.len().saturating_sub(room);
        if more > 0
            && let Some(last) = words.last_mut()
        {
            let more = Message::new(
                format!("More remarks in the load plan list: {more}."),
                format!("Weitere Hinweise in der Verladeliste: {more}."),
            );
            last.push(' ');
            last.push_str(more.get(language));
        }
        words.extend(tail.iter().map(|note| note.get(language).to_owned()));
        words
    }

    /// How long and wide the platform is with what sticks out, and how high the load is on it.
    fn reach(&self) -> [[f64; 2]; 3] {
        let vehicle = self.vehicle();
        let platform = [
            [0.0, vehicle.length],
            [-vehicle.width / 2.0, vehicle.width / 2.0],
            [vehicle.height; 2],
        ];
        self.stowed.spots.iter().fold(platform, |mut reach, spot| {
            for ((own, at), size) in reach.iter_mut().zip(spot.at).zip(spot.size) {
                *own = [own[0].min(at), own[1].max(at + size)];
            }
            reach
        })
    }

    fn views(&self, language: Language) -> Vec<PlanView> {
        let [along, across, up] = self.reach();
        // To the right and up the sheet. The platform is drawn below the load, but is no part of its height.
        let marks = |direction| {
            let (right, up) = match direction {
                Direction::Back => (along.map(|own| -own), up),
                Direction::Right => (across, up),
                Direction::Top => (along, across),
                _ => (along, up),
            };
            let row = |[from, to]: [f64; 2]| vec![vec![from.min(to), from.max(to)]];
            Marks {
                rows: [row(right), Vec::new(), Vec::new(), row(up)],
                ..Marks::default()
            }
        };
        let named = |(direction, en, de): (Direction, &str, &str)| PlanView {
            name: Message::new(en, de).get(language).to_owned(),
            // Those of the marks, without the platform.
            dimensions: Dimensions::None,
            // What stands behind has its number in another view.
            numbers_if_room: true,
            marks: Some(marks(direction)),
            ..PlanView::new(direction)
        };
        let left = (Direction::Front, "From the left", "Von links");
        let right = (Direction::Back, "From the right", "Von rechts");
        let rear = (Direction::Right, "From the rear", "Von hinten");
        let top = (
            Direction::Top,
            "From above, headboard on the left",
            "Von oben, Stirnwand links",
        );
        if self.own.lies {
            vec![named(left), named(rear), named(top)]
        } else {
            vec![named(left), named(rear), named(right), named(top)]
        }
    }
}

impl Session {
    pub(super) fn load_sheets(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let path = PathBuf::from(need(args.text("path"), "path")?);
        let format = Format::of(&path)?;
        let (language, german) = self.plan_language(args);
        let count = self.history.state().loads.loads.len();
        let loads = match args.count("load") {
            Some(load) if (1..=count).contains(&load) => load..=load,
            Some(load) => return Err(no_load(load, count)),
            None => 1..=count,
        };
        let requests = loads.clone().map(|load| {
            let word = if german { "Ladung" } else { "Load" };
            let letter = if german { "L" } else { "T" };
            let (name, number) = (format!("{word} {load}"), format!("{letter}{load}"));
            let request = Request::load(name, number, german, LoadAsk { load });
            (format!("load {load}"), request)
        });
        let requests = requests.collect();
        let cargo = self.cargo_of_plan()?;
        // Changes concern the plan (even an element on no load). The weights concern only the sheets asked for.
        let now = self
            .history
            .state()
            .loads
            .now(&cargo, !self.history.state().building.is_empty());
        let basis = basis(loads.filter_map(|number| now.loads.get(number - 1)));
        let mut notes = now.changes;
        notes.extend(self.history.state().purchases().1);
        notes.extend(basis);
        let mut outcome = self.print_plans(requests, &path, format, Print::of(args, language))?;
        outcome.notes.extend(notes);
        Ok(outcome)
    }

    /// What the sheet of a load shows.
    pub(crate) fn load_input(
        &self,
        request: &Request,
        ask: LoadAsk,
        shared: &Shared,
    ) -> Result<(PlanInput, Vec<Message>), CommandError> {
        let (cargo, omitted) = match shared.cargo.get() {
            Some(cargo) => cargo,
            None => {
                let made = self.cargo_of_plan()?;
                shared
                    .cargo
                    .get_or_init(|| (made, self.history.state().purchases().1))
            }
        };
        let plan = &self.history.state().loads;
        let now = plan.now(cargo, !self.history.state().building.is_empty());
        let language = request.language();
        let load = ask.load.checked_sub(1).and_then(|at| now.loads.get(at));
        let load = load.filter(|load| !load.stowed.spots.is_empty());
        let load = load.ok_or_else(|| {
            refused(
                format!("Load {} has no elements any more.", ask.load),
                format!("Ladung {} hat keine Elemente mehr.", ask.load),
            )
        })?;
        let centre = load.centre().map(|centre| PlanSpot {
            at: DVec3::new(centre, 0.0, load.vehicle().height),
            text: format!("{} kg", number(load.stowed.weight, 0, language)),
            kind: SpotKind::Centre,
        });
        let remarks = load.words(language, omitted.as_ref(), plan.missing(cargo));
        let input = PlanInput {
            number: request.number.clone(),
            name: request.name.clone(),
            parts: load.parts(plan.rules.frame, language)?,
            views: load.views(language),
            // Rather none than one that leaves something out. The remarks say how much it is at least.
            weight: load.kg().filter(|_| load.unweighed.is_empty()),
            spots: centre.into_iter().collect(),
            remarks,
            ..PlanInput::default()
        };
        Ok((input, load.remarks.clone()))
    }
}
