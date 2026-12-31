//! What belongs together in an IFC file: a roof or a carport with its timbers and layers, a solid or timber-framed wall, a stair with its flights, its landing and
//! its railings, and a window with what is bought with it. The parts of ordinary stud walls and floors stand in their storey by
//! themselves, and so do the boards and sills around a window.

use std::collections::BTreeMap;

use frato_io_ifc::{
    Attribute, AttributeValue, ExportElement, ExportKind, ExportWhole, Sliding, StairKind,
};
use frato_stair::{Form, Hand, Measures, Unit};

use crate::doc::Doc;
use crate::recipe::Recipe;
use crate::specs::t;
use crate::stair_plan::StairPlan;
use crate::window_order::{key_of, typed};
use crate::window_plan::WindowPlan;

/// The wholes of a drawing. Tells each of the rows in which one it is; without a row there is none.
pub(crate) fn gather(doc: &Doc, rows: &mut [ExportElement]) -> Vec<ExportWhole> {
    let mut wholes = Vec::new();
    let mut places: BTreeMap<u64, usize> = BTreeMap::new();
    for (place, row) in rows.iter().enumerate() {
        places.insert(row.id, place);
    }
    for construction in doc.constructions.iter() {
        let parts = construction.part_keys();
        let parts = parts.filter_map(|(key, id)| Some((key, *places.get(&id.0)?)));
        match &construction.recipe {
            Recipe::Walls(plan) => {
                let mut by_wall: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
                for (key, place) in parts {
                    if let Some(number) = plan.wall_of(key) {
                        by_wall.entry(number).or_default().push(place);
                    }
                }
                for wall in plan.set.walls.iter().filter(|w| w.has_solid()) {
                    let number = wall.id.0;
                    let Some(places) = by_wall.remove(&number) else {
                        continue;
                    };
                    let courses: Vec<_> = places
                        .iter()
                        .filter_map(|&place| {
                            let id = rows.get(place)?.id;
                            doc.model
                                .element(frato_timber::ElementId(id))?
                                .is_solid
                                .then_some(id)
                        })
                        .collect();
                    if courses.is_empty() {
                        continue;
                    }
                    let along = crate::wall_plan::direction(wall);
                    let middle =
                        wall.start + crate::wall_plan::inward(wall) * wall.thickness() / 2.0;
                    let openings = plan
                        .set
                        .openings
                        .iter()
                        .filter(|o| o.wall == wall.id)
                        .map(|o| frato_io_ifc::WallOpening {
                            number: o.id.0,
                            centre: (middle + along * (o.position + o.width / 2.0))
                                .extend(wall.base + o.sill),
                            along,
                            width: o.width,
                            height: o.height,
                        })
                        .collect();
                    let layers = wall
                        .layers
                        .iter()
                        .map(|l| (l.material.clone(), l.thickness))
                        .collect();
                    let own = (format!("w{number}"), plan.wall_name(number, plan.language));
                    let index = wholes.len();
                    of_one(
                        own,
                        if wall.solid_core() {
                            ExportKind::SolidWall
                        } else {
                            ExportKind::FramedWall
                        },
                        places.into_iter(),
                        rows,
                        &mut wholes,
                    );
                    if let Some(whole) = wholes.get_mut(index) {
                        whole.wall = Some(frato_io_ifc::WallCourses {
                            courses,
                            layers,
                            openings,
                        });
                    }
                }
            }
            Recipe::Roof(roof) => {
                let own = (format!("r{}", roof.number), roof.title(roof.language));
                let parts = parts.map(|(_, place)| place);
                of_one(own, ExportKind::Roof, parts, rows, &mut wholes);
            }
            Recipe::Canopy(canopy) => {
                let own = (format!("c{}", canopy.number), canopy.title(canopy.language));
                let parts = parts.map(|(_, place)| place);
                of_one(own, ExportKind::Roof, parts, rows, &mut wholes);
            }
            Recipe::Railing(railing) => {
                let own = (railing.key(""), railing.title(railing.language));
                let parts = parts.map(|(_, place)| place);
                of_one(own, ExportKind::Railing, parts, rows, &mut wholes);
            }
            Recipe::Timberwall(wall) => {
                let mut whole = ExportWhole {
                    wall: None,
                    key: format!("tw{}", wall.number),
                    name: wall.title(wall.language),
                    kind: ExportKind::FramedWall,
                    whole: None,
                    storey: None,
                    attributes: Vec::new(),
                    comment: String::new(),
                    number: None,
                    prefix: String::new(),
                };
                let mut is_there = false;
                for (_, place) in parts {
                    if let Some(row) = rows.get_mut(place) {
                        row.whole = Some(wholes.len());
                        whole.storey = row.storey;
                        is_there = true;
                    }
                }
                wholes.extend(is_there.then_some(whole));
            }
            Recipe::Stair(stair) => of_stair(stair, &parts.collect(), rows, &mut wholes),
            Recipe::Window(window) => {
                let bought = parts.filter(|(key, _)| window.is_bought(key));
                of_window(window, bought, rows, &mut wholes);
            }
            _ => {}
        }
    }
    wholes
}

/// `bought`: the keys and the places of its rows. What is no timber among them does not become one by its shape,
/// unless the table of names wants it.
fn of_window<'a>(
    window: &WindowPlan,
    bought: impl Iterator<Item = (&'a str, usize)>,
    rows: &mut [ExportElement],
    wholes: &mut Vec<ExportWhole>,
) {
    let whole = wholes.len();
    let mut storey = None;
    let mut is_there = false;
    for (key, place) in bought {
        if let Some(row) = rows.get_mut(place) {
            row.whole = Some(whole);
            row.entity = row.entity.or(window.class_of(key));
            storey = row.storey;
            is_there = true;
        }
    }
    if !is_there {
        return;
    }
    let (width, height) = (window.host.width, window.host.height);
    // The storeys lie as the world does, and the leaf is named for somebody who looks out.
    let is_left = window.unit.hinge == frato_window::Hand::Left;
    let slides = window.unit.slides().then_some(match window.spot.out.y {
        out if out.abs() < 0.5 => Sliding::Beside,
        out if is_left == (out > 0.0) => Sliding::Left,
        _ => Sliding::Right,
    });
    let kind = if window.is_door() {
        ExportKind::Door {
            width,
            height,
            slides,
        }
    } else {
        ExportKind::Window {
            width,
            height,
            leaves: window.unit.leaves_across(),
            slides,
        }
    };
    let text = |name: &str, value: &str| Attribute {
        name: name.to_owned(),
        value: AttributeValue::Text(value.to_owned()),
    };
    let length = |name: &str, value: f64| Attribute {
        name: name.to_owned(),
        value: AttributeValue::Real(value),
    };
    let (opens, hinge) = window.opens();
    let mut attributes = vec![
        length("FrameWidth", window.unit.width),
        length("FrameHeight", window.unit.height),
        length("FrameThickness", window.unit.depth),
        length("SillHeight", window.spot.sill),
        text("Opens", opens),
    ];
    // Seen from inside.
    attributes.extend(hinge.map(|side| text("Hinges", side)));
    let (bars, order) = (window.unit.bars.as_ref(), &window.order);
    let threshold = window.unit.built_threshold();
    attributes.extend(threshold.map(|height| length("ThresholdHeight", height)));
    if let Some(bars) = bars.filter(|_| window.unit.is_glazed()) {
        attributes.push(text("GlazingBars", &typed(&bars.layout)));
        attributes.push(length("GlazingBarWidth", bars.width));
        attributes.push(text("GlazingBarKind", key_of(bars.kind)));
    }
    // A number without a unit, as the list has it: W/(m²K).
    attributes.extend(order.ug.map(|value| length("Ug", value)));
    attributes.extend(order.uw.map(|value| length("Uw", value)));
    for (name, value) in [
        ("Glass", &order.glass(window.language)),
        ("ColourOutside", &order.colour_outside),
        ("ColourInside", &order.colour_inside),
        ("Remark", &window.remark),
    ] {
        if !value.is_empty() {
            attributes.push(text(name, value));
        }
    }
    wholes.push(ExportWhole {
        wall: None,
        key: window.key(""),
        name: window.title(window.language),
        kind,
        whole: None,
        storey,
        attributes,
        comment: String::new(),
        number: None,
        prefix: String::new(),
    });
}

/// All parts of a roof, of a carport, which is one with its posts, or of a railing in one thing.
fn of_one(
    (key, name): (String, String),
    kind: ExportKind,
    parts: impl Iterator<Item = usize>,
    rows: &mut [ExportElement],
    wholes: &mut Vec<ExportWhole>,
) {
    let whole = wholes.len();
    for place in parts {
        let Some(row) = rows.get_mut(place) else {
            continue;
        };
        if wholes.len() == whole {
            wholes.push(ExportWhole {
                wall: None,
                key: key.clone(),
                name: name.clone(),
                kind,
                whole: None,
                storey: row.storey,
                attributes: Vec::new(),
                comment: String::new(),
                number: None,
                prefix: String::new(),
            });
        }
        row.whole = Some(whole);
    }
}

/// `parts`: the places of the rows by the keys of the parts.
fn of_stair(
    stair: &StairPlan,
    parts: &BTreeMap<&str, usize>,
    rows: &mut [ExportElement],
    wholes: &mut Vec<ExportWhole>,
) {
    let Ok(output) = stair.output() else { return };
    let whole = wholes.len();
    let mut units: Vec<(Unit, usize)> = Vec::new();
    for member in &output.members {
        let row = parts.get(stair.key(&member.key).as_str());
        let Some(row) = row.and_then(|place| rows.get_mut(*place)) else {
            continue;
        };
        if units.is_empty() {
            wholes.push(ExportWhole {
                wall: None,
                key: stair.key(""),
                name: stair.title(stair.language),
                kind: ExportKind::Stair(kind_of(stair)),
                whole: None,
                storey: row.storey,
                attributes: Vec::new(),
                comment: String::new(),
                number: None,
                prefix: String::new(),
            });
        }
        let known = units.iter().find(|(unit, _)| *unit == member.unit);
        let place = known.map(|(_, place)| *place).unwrap_or_else(|| {
            wholes.push(ExportWhole {
                wall: None,
                whole: Some(whole),
                ..of_unit(stair, member.unit, &output.measures)
            });
            units.push((member.unit, wholes.len() - 1));
            wholes.len() - 1
        });
        row.whole = Some(place);
    }
}

fn kind_of(stair: &StairPlan) -> StairKind {
    match stair.form {
        Form::Straight => StairKind::Straight,
        Form::Landing(turn) if turn.half => StairKind::HalfTurn,
        Form::Landing(_) => StairKind::QuarterTurn,
        Form::Winding(winders) if winders.half => StairKind::TwoQuarterWinding,
        Form::Winding(_) => StairKind::QuarterWinding,
    }
}

fn of_unit(stair: &StairPlan, unit: Unit, is: &Measures) -> ExportWhole {
    let name = |en: &'static str, de: &'static str| t(en, de).get(stair.language).to_owned();
    let (key, name, kind) = match unit {
        Unit::Flight(number) => {
            let rises = match is.first {
                Some(first) if number == 1 => first,
                Some(first) => is.rises.saturating_sub(first),
                None => is.rises,
            };
            let kind = ExportKind::Flight {
                is_winding: matches!(stair.form, Form::Winding(_)),
                rises,
                // The last rise leads to a landing or to the upper floor.
                treads: rises.saturating_sub(1),
                rise: is.rise,
                going: is.going,
            };
            let name = format!("{} {number}", name("Flight", "Lauf"));
            (format!("flight{number}"), name, kind)
        }
        Unit::Landing => {
            let name = name("Landing", "Podest");
            ("landing1".to_owned(), name, ExportKind::Landing)
        }
        Unit::Railing(side) => {
            let (key, name) = match side {
                Hand::Left => ("left", name("Railing, left", "Geländer links")),
                Hand::Right => ("right", name("Railing, right", "Geländer rechts")),
            };
            (format!("railing/{key}"), name, ExportKind::Railing)
        }
    };
    ExportWhole {
        wall: None,
        key: stair.key(&key),
        name,
        kind,
        whole: None,
        storey: None,
        attributes: Vec::new(),
        comment: String::new(),
        number: None,
        prefix: String::new(),
    }
}
