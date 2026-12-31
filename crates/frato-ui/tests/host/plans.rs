//! Kept plans that are made up: one sheet with two studs, a dimension chain and a title block.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use frato_command::{
    CommandError, DrawingState, DrawingView, DrawnLine, DrawnSheet, DrawnText, DrawnThing,
    DrawnView, Message, Outcome, PlanSetView, SheetText, ViewShows,
};
use serde_json::{Value, json};

#[derive(Debug, Clone, Default)]
struct Plan {
    id: u64,
    name: String,
    moved: BTreeMap<String, [f64; 2]>,
    hidden: BTreeSet<String>,
    /// Somebody added a view: one from above, in line under the other.
    has_top: bool,
    /// A place was taken out of the chain, and its number has another key since.
    is_dropped: bool,
    /// What was put there by hand, as it was asked for, with its kind if it is no dimension.
    own: Vec<Value>,
}

/// A point of the model on the paper.
fn on_paper(point: &Value) -> [f64; 2] {
    let of = |axis: usize| point[axis].as_f64().unwrap() / 20.0 + 100.0;
    [of(0), of(2)]
}

/// The points of something of somebody's own, on the paper.
fn points_of(own: &Value) -> Vec<[f64; 2]> {
    let list = own["points"].as_array().cloned().unwrap_or_default();
    let all = list.iter().chain(own.get("at")).chain(own.get("through"));
    if own["on"] == "sheet" {
        let of = |point: &Value, axis: usize| point[axis].as_f64().unwrap();
        all.map(|point| [of(point, 0), of(point, 1)]).collect()
    } else if own["kind"].is_null() {
        list.iter().map(on_paper).collect()
    } else {
        all.map(on_paper).collect()
    }
}

#[derive(Debug, Default)]
pub struct Plans {
    kept: Vec<Plan>,
    /// The plan sets as the session would know them.
    pub sets: Vec<PlanSetView>,
    /// The plans that show nothing any more.
    pub asleep: BTreeSet<u64>,
    before: Vec<(Vec<Plan>, Vec<PlanSetView>)>,
    /// Goes up with every change, as the pictures do.
    revision: u64,
    /// The next picture is still being worked out; the one of before stays.
    pub is_working: bool,
    pub refused: Option<Message>,
    pub notices: Vec<Message>,
    shown: Option<Arc<DrawnSheet>>,
}

/// A view with all dimensions, over which this one has the say to the right and left.
fn flat(leader: Option<&str>) -> ViewShows {
    ViewShows {
        is_flat: true,
        dimensions: "all",
        held_by: [leader.map(str::to_owned), None],
        ..ViewShows::default()
    }
}

impl Plans {
    pub fn add(&mut self, name: &str) -> u64 {
        let sets = self.sets.iter().map(|set| set.id);
        let id = 1
            + (self.kept.iter().map(|plan| plan.id).chain(sets))
                .max()
                .unwrap_or(0);
        self.kept.push(Plan {
            id,
            name: name.to_owned(),
            ..Plan::default()
        });
        id
    }

    pub fn views(&self) -> Vec<DrawingView> {
        let view = |plan: &Plan| DrawingView {
            id: plan.id,
            name: plan.name.clone(),
            number: format!("P{}", plan.id),
            paper: "A3".to_owned(),
            scale: 20.0,
            place: self.place_of(plan.id),
            asleep: (self.asleep.contains(&plan.id))
                .then(|| Message::new("The storey is gone.", "Das Geschoss ist weg.")),
        };
        self.kept.iter().map(view).collect()
    }

    pub fn set_views(&self) -> Vec<PlanSetView> {
        self.sets.clone()
    }

    fn place_of(&self, plan: u64) -> Option<[usize; 2]> {
        let set = self.sets.iter().find(|set| set.plans.contains(&plan))?;
        let shown = set.plans.iter().filter(|own| !self.asleep.contains(own));
        let at = shown.clone().position(|own| *own == plan)?;
        Some([at + 1, shown.count()])
    }

    /// The set of a permit with these plans.
    pub fn add_set(&mut self, name: &str, plans: &[&str]) -> u64 {
        let plans = plans.iter().map(|name| self.add(name)).collect();
        let id = self.add("");
        self.kept.pop();
        let name = name.to_owned();
        self.sets.push(PlanSetView {
            id,
            name,
            plans,
            missing: None,
            of_parts: false,
        });
        id
    }

    /// What `drawing.plan_set` does with a set that there is.
    fn change_set(&mut self, params: &Value) {
        let numbers = |name: &str| {
            let list = params[name].as_array()?.iter();
            let list = list.map(|id| id.as_str().unwrap().parse().unwrap());
            Some(list.collect::<Vec<u64>>())
        };
        let id: u64 = params["set"].as_str().unwrap().parse().unwrap();
        let at = self.sets.iter().position(|set| set.id == id).unwrap();
        if params["delete"] == true {
            let set = self.sets.remove(at);
            let goes = |plan: &Plan| params["plans"] == true && set.plans.contains(&plan.id);
            self.kept.retain(|plan| !goes(plan));
            return;
        }
        let set = &mut self.sets[at];
        if let Some(name) = params["name"].as_str() {
            name.clone_into(&mut set.name);
        }
        if let Some(take) = numbers("take") {
            set.plans.retain(|plan| !take.contains(plan));
        }
        if let Some(add) = numbers("add") {
            set.plans.extend(add);
        }
        if let Some(order) = numbers("drawings") {
            set.plans = order;
        }
    }

    /// None if this is no command about plans, and nothing of theirs is to be undone.
    pub fn execute(&mut self, id: &str, params: &Value) -> Option<Result<Outcome, CommandError>> {
        if id == "edit.undo" {
            (self.kept, self.sets) = self.before.pop()?;
            self.revision += 1;
            return Some(Ok(Outcome::default()));
        }
        let what = id.strip_prefix("drawing.")?;
        if self.kept.is_empty() {
            // Then the plans are those of the session.
            return None;
        }
        let before = (self.kept.clone(), self.sets.clone());
        let name = params["name"].as_str().unwrap_or("Plan");
        let made = |id: u64| Outcome {
            value: json!({"drawing": id}),
            ..Outcome::default()
        };
        let done = match what {
            "new" | "copy" => made(self.add(name)),
            "permit" if params["set"].is_null() => {
                let sheets = ["Ansichten", "Schnitte", "Grundriss EG", "Grundriss OG"];
                let set = self.add_set("Bauantrag", &sheets);
                let own = self.sets.iter().find(|own| own.id == set).unwrap();
                Outcome {
                    value: json!({"set": set, "drawings": own.plans}),
                    ..Outcome::default()
                }
            }
            "permit" => {
                self.sets.iter_mut().for_each(|set| set.missing = None);
                Outcome::default()
            }
            "plan_set" => {
                self.change_set(params);
                Outcome::default()
            }
            "print" => return Some(Ok(Outcome::default())),
            _ => {
                let of = params["drawing"].as_u64();
                let Some(at) = self.kept.iter().position(|plan| Some(plan.id) == of) else {
                    let message = Message::new("Which plan?", "Welcher Plan?");
                    return Some(Err(CommandError::Refused(message)));
                };
                let things = params["things"].as_array().cloned().unwrap_or_default();
                let things = things.iter().filter_map(|key| key.as_str());
                let plan = &mut self.kept[at];
                let mut outcome = Outcome::default();
                match what {
                    "delete" => drop(self.kept.remove(at)),
                    "edit" if params["name"].is_null() => (),
                    "edit" => name.clone_into(&mut plan.name),
                    "move" => {
                        for key in things {
                            let moved = plan.moved.entry(key.to_owned()).or_default();
                            if key != CHAIN {
                                moved[0] += params["right"].as_f64().unwrap_or(0.0);
                            }
                            moved[1] += params["up"].as_f64().unwrap_or(0.0);
                        }
                    }
                    "hide" => plan.hidden.extend(things.map(str::to_owned)),
                    "show" if params["things"].is_null() => plan.hidden.clear(),
                    "show" => things.for_each(|key| plan.hidden.retain(|own| own != key)),
                    "dimension" => plan.own.push(params.clone()),
                    "line" | "shape" | "area" | "text" | "note" => {
                        let mut own = params.clone();
                        own["kind"] = json!(what);
                        plan.own.push(own);
                        let key = format!("own/{}", plan.own.len());
                        outcome.value = json!({ "things": [key] });
                    }
                    "group" => {
                        let group = (params["apart"] != true).then_some(1);
                        plan.own
                            .iter_mut()
                            .for_each(|own| own["group"] = json!(group));
                    }
                    "copy_things" => {
                        let to = params["to"].as_u64().unwrap_or(plan.id);
                        let first = plan.own.len() + 1;
                        let keys = first..first + things.count();
                        let keys: Vec<String> = keys.map(|own| format!("own/{own}")).collect();
                        plan.own.extend_from_within(..keys.len());
                        outcome.value = json!({ "drawing": to, "things": keys });
                    }
                    "remove" => plan.own.clear(),
                    "set" => {
                        for own in &mut plan.own {
                            if let Some(index) = params["point"].as_u64() {
                                own["points"][index as usize - 1] = params["to"].clone();
                            }
                            for name in ["before", "text", "like", "height"] {
                                if !params[name].is_null() {
                                    own[name] = params[name].clone();
                                }
                            }
                        }
                    }
                    "chain" => plan.is_dropped |= params["drop"].is_array(),
                    "sign" | "symbol_put" => {}
                    "reset" => things.for_each(|key| plan.moved.retain(|own, _| own != key)),
                    "view_add" => plan.has_top = true,
                    "view_edit" | "view_delete" | "arrange" => {}
                    _ => return None,
                }
                outcome
            }
        };
        self.before.push(before);
        self.revision += 1;
        Some(Ok(done))
    }

    /// What the chain and the dimensions by hand measure.
    pub fn things(&self, params: &Value) -> Outcome {
        let of = params["drawing"].as_u64();
        let plan = self.kept.iter().find(|plan| Some(plan.id) == of).unwrap();
        let find = params["find"].as_str().unwrap_or_default();
        let chain = json!({"key": "front/chain/below", "kind": "chain", "values": null,
            "points": [[100.0, 90.0], [200.0, 90.0]]});
        let own = plan.own.iter().enumerate().map(|(index, own)| {
            let values = match own["kind"].as_str() {
                None => json!({"kind": "dimension", "text": {"before": own["before"]}}),
                Some("line" | "shape") => {
                    let like = own["like"].as_str().unwrap_or("visible");
                    json!({"kind": "shape", "form": "line", "pen": {"like": like}})
                }
                Some(kind) => {
                    let height = own["height"].as_f64().unwrap_or(2.0);
                    json!({"kind": kind, "text": own["text"], "letters": {"height": height}})
                }
            };
            json!({"key": format!("own/{}", index + 1), "kind": "own",
                "points": points_of(own), "values": values})
        });
        let rows = std::iter::once(chain).chain(own);
        let rows = rows.filter(|row| row["key"].as_str().unwrap().contains(find));
        Outcome {
            value: json!({"things": rows.collect::<Vec<_>>(), "fasteners": "symbol", "fasteners_measured": "no", "sheathing": "none"}),
            ..Outcome::default()
        }
    }

    pub fn state(&mut self, drawing: u64) -> Option<DrawingState> {
        let plan = self.kept.iter().find(|plan| plan.id == drawing)?;
        if !self.is_working {
            self.shown = Some(Arc::new(self.sheet(plan)));
        }
        Some(DrawingState {
            sheet: self.shown.clone(),
            is_working: self.is_working,
            refused: self.refused.clone(),
        })
    }

    /// The studs: 80 mm wide at 1:20 are 4 mm on the paper.
    pub fn part_at(&self, _: u64, [x, y]: [f64; 2]) -> Option<u64> {
        let is_high = (100.0..=150.0).contains(&y);
        let part = STUDS
            .iter()
            .find(|(_, from)| (*from..=from + 4.0).contains(&x));
        part.filter(|_| is_high).map(|(part, _)| *part)
    }

    fn sheet(&self, plan: &Plan) -> DrawnSheet {
        let mut sheet = DrawnSheet {
            revision: self.revision,
            size: [420.0, 297.0],
            notices: self.notices.clone(),
            views: vec![DrawnView {
                key: "front".to_owned(),
                name: "Vorderansicht".to_owned(),
                scale: 20.0,
                low: [100.0, 100.0],
                high: [200.0, 150.0],
                origin: [0.0; 3],
                right: [1.0, 0.0, 0.0],
                up: [0.0, 0.0, 1.0],
                pieces: Vec::new(),
                shows: flat(None),
                circles: Vec::new(),
                guides: Vec::new(),
                openings: Vec::new(),
            }],
            ..DrawnSheet::default()
        };
        if plan.has_top {
            sheet.views.push(DrawnView {
                key: "top".to_owned(),
                name: "Draufsicht".to_owned(),
                scale: 20.0,
                low: [100.0, 30.0],
                high: [200.0, 40.0],
                right: [1.0, 0.0, 0.0],
                up: [0.0, 1.0, 0.0],
                shows: flat(Some("front")),
                ..DrawnView::default()
            });
        }
        let mut add = |key: &str, name: &str, within, elements: &[u64], low: [f64; 2], high| {
            let own = plan.moved.get(key).copied().unwrap_or_default();
            // A value goes along with its chain.
            let chain = plan.moved.get(CHAIN).copied();
            let chain = chain.filter(|_| within == Some(3)).unwrap_or_default();
            let shift = [own[0] + chain[0], own[1] + chain[1]];
            let at = |[x, y]: [f64; 2]| [x + shift[0], y + shift[1]];
            let is_own = key.starts_with("front/chain")
                || key.starts_with("own/")
                || ["front", "front/name", "top"].contains(&key);
            let is_view = key == "front";
            let is_hidden = plan.hidden.contains(key);
            sheet.things.push(DrawnThing {
                key: key.to_owned(),
                name: Message::new(name, name),
                within,
                elements: elements.to_vec(),
                low: at(low),
                high: at(high),
                moved: if is_view { [0.0; 2] } else { own },
                is_moved: own != [0.0; 2],
                can_move: is_own,
                direction: (key == CHAIN).then_some([0.0, 1.0]),
                can_hide: is_own,
                group: None,
                is_written: ["text", "note"].contains(&name),
                is_hidden: is_hidden || within.is_some() && plan.hidden.contains("front"),
            });
        };
        add(
            "front",
            "Vorderansicht",
            None,
            &[],
            [90.0, 80.0],
            [210.0, 160.0],
        );
        for (part, from) in STUDS {
            let (low, high) = ([from, 100.0], [from + 4.0, 150.0]);
            let key = format!("front/part/e{part}");
            add(&key, &format!("Stiel {part}"), Some(0), &[part], low, high);
        }
        add(
            CHAIN,
            "Maßkette unten",
            Some(0),
            &[],
            [100.0, 90.0],
            [200.0, 90.0],
        );
        let key = if plan.is_dropped {
            "front/chain/below/e1-e3"
        } else {
            "front/chain/below/e1-e2"
        };
        add(
            key,
            "Maß 2.000",
            Some(3),
            &[1, 2],
            [147.0, 91.0],
            [153.0, 94.0],
        );
        add(
            "sheet/title",
            "Schriftfeld",
            None,
            &[],
            [300.0, 10.0],
            [410.0, 40.0],
        );
        add(
            "front/name",
            "Name der Ansicht",
            Some(0),
            &[],
            [140.0, 165.0],
            [160.0, 170.0],
        );
        if plan.has_top {
            add("top", "Draufsicht", None, &[], [100.0, 30.0], [200.0, 40.0]);
        }
        for (index, own) in plan.own.iter().enumerate() {
            let points = points_of(own);
            let mut ends = [points[0], points[points.len() - 1]];
            let mut name = "Maß".to_owned();
            if let Some(kind) = own["kind"].as_str() {
                kind.clone_into(&mut name);
                if kind == "text" {
                    ends[1] = [ends[0][0] + 20.0, ends[0][1] + 5.0];
                }
            } else {
                let level = on_paper(&own["through"])[1];
                ends = ends.map(|[x, _]| [x, level]);
            }
            let within = (own["on"] != "sheet").then_some(0);
            let key = format!("own/{}", index + 1);
            // A note in the view hangs on a part.
            let parts = [1].repeat(usize::from(name == "note" && within.is_some()));
            add(&key, &name, within, &parts, ends[0], ends[1]);
        }
        for (index, own) in plan.own.iter().enumerate() {
            let key = format!("own/{}", index + 1);
            let thing = sheet.things.iter_mut().find(|thing| thing.key == key);
            thing.unwrap().group = own["group"].as_u64();
        }
        for (index, thing) in sheet.things.iter().enumerate() {
            let ([left, below], [right, above]) = (thing.low, thing.high);
            let own = u32::try_from(index).ok();
            let line = |points: &[[f64; 2]], is_edge| DrawnLine {
                width: 0.25,
                points: points.to_vec(),
                thing: own,
                is_edge,
                ..DrawnLine::default()
            };
            let around = [
                [left, below],
                [right, below],
                [right, above],
                [left, above],
                [left, below],
            ];
            if thing.is_hidden || index == 0 {
                continue;
            }
            match index {
                1 | 2 => {
                    let sides = around.windows(2).map(|side| line(side, true));
                    sheet.lines.extend(sides);
                }
                _ if index == 4 || thing.is_written => {
                    sheet.texts.push(DrawnText {
                        text: SheetText {
                            at: thing.low,
                            height: 2.5,
                            width: thing.high[0] - thing.low[0],
                            is_bold: false,
                            text: "2.000".to_owned(),
                        },
                        is_upright: false,
                        thing: own,
                    });
                }
                3 => sheet.lines.push(line(&around[..2], false)),
                _ => sheet.lines.push(line(&around, false)),
            }
        }
        sheet
    }
}

/// It moves only up and down.
const CHAIN: &str = "front/chain/below";

/// The parts and where they begin on the paper.
const STUDS: [(u64, f64); 2] = [(1, 100.0), (2, 196.0)];
