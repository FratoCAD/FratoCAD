//! A window or a house door in a wall as a construction: the bought window, the rules by which it is built in, and
//! what it knows of its wall. What `frato-window` works out from them becomes elements and joints with the words a
//! carpenter uses. `window_follow.rs` keeps it in step with its opening. See `recipe.rs`.

use std::collections::BTreeSet;

use frato_command::{Language, Message, Text};
use frato_geom::{DVec2, DVec3, Frame};
use frato_io_ifc::IfcClass;
use frato_materials::Materials;
use frato_timber::{Element, ElementId, JointParams, ModelError, PlaneCut, Section};
use frato_wall::{LayerRole, Opening, OpeningKind, Side, Wall};
use frato_window::{
    Board, Body, Fit, Hand, Host, HostLayer, Installation, Kind, LayerIs, Member, Opens, Output,
    Place, Role, SillEnds, Subject, Unit, WindowError,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::balance::Mass;
use crate::recipe::{Built, BuiltJoint, BuiltPart, Motion, Numbers};
use crate::roof_plan::{capital, is_word};
use crate::specs::t;
use crate::wall_plan::{direction, inward};
use crate::window_order::{Order, key_of, typed};

/// So much of the thickness of a pane is glass at most: three sheets of 4 mm.
const MOST_GLASS: f64 = 12.0;

/// What stays when the frame, the opening or a gap changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Hold {
    #[default]
    Opening,
    /// The window is ordered already.
    Frame,
}

/// Where an opening is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub(crate) struct Spot {
    /// Its lower corner that is on the left for a person inside, on the inner face of the wall.
    pub corner: DVec3,
    /// The way out, in plan.
    pub out: DVec2,
    /// From the foot of the wall to the lower edge of the opening.
    pub sill: f64,
}

impl Spot {
    pub fn of(wall: &Wall, opening: &Opening) -> Self {
        // Who looks out along the body of the wall sees its start on the left, or on the right.
        let along = match wall.side {
            Side::Left => opening.position,
            Side::Right => opening.position + opening.width,
        };
        let corner = wall.start + direction(wall) * along;
        Self {
            corner: corner.extend(wall.base + opening.sill),
            out: inward(wall),
            sill: opening.sill,
        }
    }

    pub fn is_like(&self, other: &Self) -> bool {
        self.corner.distance(other.corner) < 1e-6 && self.out.distance(other.out) < 1e-9
    }

    /// X to the right of a person inside, Y out, Z up.
    pub fn frame(&self) -> Result<Frame, Message> {
        let right = -self.out.perp();
        Frame::new(self.corner, right.extend(0.0), self.out.extend(0.0))
            .map_err(|error| Message::from(&ModelError::Geometry(error)))
    }
}

/// The wall as its windows see it.
pub(crate) fn host_of(wall: &Wall, opening: &Opening) -> Host {
    let layers = wall
        .layers
        .iter()
        .enumerate()
        .map(|(index, layer)| HostLayer {
            thickness: layer.thickness,
            is: match layer.role {
                LayerRole::Framing => LayerIs::Studs,
                LayerRole::Panel | LayerRole::Boards => LayerIs::Sheet,
                LayerRole::BattensHorizontal | LayerRole::BattensVertical => LayerIs::Battens,
                LayerRole::Solid if wall.bearing() == Some(index) => LayerIs::Studs,
                LayerRole::Solid | LayerRole::Membrane => LayerIs::Other,
            },
        });
    Host {
        layers: layers.collect(),
        width: opening.width,
        height: opening.height,
    }
}

pub(crate) fn kind_of(opening: &Opening) -> Kind {
    match opening.kind {
        OpeningKind::Door => Kind::Door,
        OpeningKind::Window => Kind::Window,
    }
}

fn is_first(field: &u32) -> bool {
    *field == 0
}

/// The values of one window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct WindowPlan {
    /// 0 as long as it is not in the drawing.
    pub number: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// That of its wall, as long as it has one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub storey: String,
    /// Of the names that parts get. They are data of the drawing, not of the program window.
    #[serde(default)]
    pub language: Language,
    /// The number of its opening; none if there is no wall around it any more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opening: Option<u32>,
    /// Which field of the opening it stands in, from 0, if timbers divide that.
    #[serde(default, skip_serializing_if = "is_first")]
    pub field: u32,
    #[serde(default)]
    pub hold: Hold,
    #[serde(default)]
    pub unit: Unit,
    #[serde(default)]
    pub rules: Installation,
    /// The wall and the opening as they were when the window was worked out last.
    pub host: Host,
    pub spot: Spot,
    /// Of frame and casement or leaf.
    #[serde(default)]
    pub material: String,
    /// For the order.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub remark: String,
    #[serde(default, skip_serializing_if = "Order::is_empty")]
    pub order: Order,
}

/// What the frame of a window is made of as long as nobody has said it.
pub(crate) const WOOD: Text = t("Wood", "Holz");

/// The density of a part of a window: a frame that nobody has said more of than that it is wood counts as softwood.
pub(crate) fn density_in_window(materials: &Materials, material: &str) -> Option<f64> {
    let softwood = || {
        let is_wood = [WOOD.en, WOOD.de].contains(&material.trim());
        is_wood.then(|| materials.weigh("C24")).flatten()
    };
    materials.weigh(material).or_else(softwood)
}

/// What a window or door weighs by estimate.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct WindowWeight {
    /// Each with its place in the house.
    pub masses: Vec<Mass>,
    /// Whether the box of a shutter was left out.
    pub lacks_box: bool,
    /// The other materials of unknown density. What is made of them is not in the masses.
    pub unknown: BTreeSet<String>,
}

impl WindowPlan {
    pub fn is_door(&self) -> bool {
        self.unit.kind == Kind::Door
    }

    /// The name the user gave the window, or its number.
    pub fn title(&self, language: Language) -> String {
        if !self.name.is_empty() {
            return self.name.clone();
        }
        let word = if self.is_door() {
            t("Door", "Tür")
        } else {
            t("Window", "Fenster")
        };
        format!("{} {}", word.get(language), self.number)
    }

    /// Why this window cannot be, with its name if it has one.
    pub fn refusal(&self, error: &WindowError) -> Message {
        if self.number == 0 && self.name.is_empty() {
            return Message::new(error.to_string(), error.german());
        }
        let title = |language| self.title(language);
        Message::new(
            format!("{}: {error}", title(Language::English)),
            format!("{}: {}", title(Language::German), error.german()),
        )
    }

    pub fn output(&self) -> Result<Output, Message> {
        frato_window::build(&self.unit, &self.rules, &self.host)
            .map_err(|error| self.refusal(&error))
    }

    pub fn fit(&self) -> Result<Fit, Message> {
        frato_window::fit(&self.unit, &self.rules, &self.host).map_err(|error| self.refusal(&error))
    }

    /// What its parts weigh, and where in the house. It is an estimate: nobody knows how the joiner builds it. A pane is
    /// drawn as one sheet and is glass only in part, handles do not count, and the box of a shutter only if its material is
    /// known. For the frame see [`density_in_window`]. Any other material that is not known weighs `instead`.
    pub fn weigh(&self, materials: &Materials, instead: Option<f64>) -> WindowWeight {
        let mut weight = WindowWeight::default();
        let (Ok(output), Ok(place)) = (self.output(), self.spot.frame()) else {
            return weight;
        };
        for member in output.members.iter().filter(|own| own.role != Role::Handle) {
            let Ok(element) = self.element(member, &place) else {
                continue;
            };
            let material = &element.attributes.material;
            let density = match density_in_window(materials, material) {
                None if member.role == Role::ShutterBox => {
                    weight.lacks_box = true;
                    continue;
                }
                own => own.or(instead),
            };
            let Some(density) = density else {
                weight.unknown.insert(material.trim().to_owned());
                continue;
            };
            let (volume, middle) = match &member.body {
                Body::Timber {
                    length,
                    width,
                    height,
                    ..
                } => {
                    let size = DVec3::new(*length, *width, *height);
                    (size.element_product(), size / 2.0)
                }
                Body::Board { outline, thickness } => {
                    let corners = outline.outer();
                    let middle = corners.iter().sum::<DVec2>() / corners.len().max(1) as f64;
                    let filled = if member.role == Role::Pane {
                        thickness.min(MOST_GLASS)
                    } else {
                        *thickness
                    };
                    (outline.area() * filled, middle.extend(thickness / 2.0))
                }
            };
            let middle = element.frame.point_to_world(middle);
            weight.masses.push((volume * density * 1e-9, middle));
        }
        weight
    }

    /// The key of a part in the drawing, from that in `frato-window`.
    pub fn key(&self, part: &str) -> String {
        format!("win{}/{part}", self.number)
    }

    /// Whether the part of this key comes with the window from the joiner.
    pub fn is_bought(&self, key: &str) -> bool {
        let part = key.split_once('/').map_or("", |(_, part)| part);
        !part.contains('/') && !part.starts_with("support")
    }

    /// The IFC class of a bought part that is no timber and no sheet.
    pub fn class_of(&self, key: &str) -> Option<IfcClass> {
        match key.split_once('/')?.1 {
            "handle" => Some(IfcClass::Accessory),
            "box" => Some(IfcClass::Shutter),
            _ => None,
        }
    }

    /// How it opens, and at which side the hinges are for a person inside, if it has them at a side; of a sliding one the
    /// side of the leaf that moves. In the words of the commands.
    pub fn opens(&self) -> (&'static str, Option<&'static str>) {
        let opens = match self.unit.opens {
            Opens::Fixed => "fixed",
            Opens::Turn => "turn",
            Opens::Tilt => "tilt",
            Opens::TiltTurn => "tilt_turn",
            Opens::Slide => "slide",
            Opens::LiftSlide => "lift_slide",
        };
        let hinge = match (self.unit.opens, self.unit.hinge) {
            (Opens::Fixed | Opens::Tilt, _) => None,
            (_, Hand::Left) => Some("left"),
            (_, Hand::Right) => Some("right"),
        };
        (opens, hinge)
    }

    /// Whether a ground plan shows its leaves open: those of a door that turn.
    pub fn swings(&self) -> bool {
        let unit = &self.unit;
        let turns = matches!(unit.opens, Opens::Turn | Opens::TiltTurn);
        unit.is_door() && (turns || !unit.is_glazed())
    }

    pub fn build(&self) -> Result<Built, Message> {
        let (outside, inside) = (&self.rules.outside, &self.rules.inside);
        let words = [
            &self.name,
            &self.material,
            &self.remark,
            &self.rules.support.material,
            &self.rules.surround.material,
            &outside.reveal_material,
            &outside.sill_material,
            &outside.wedge_material,
            &inside.reveal_material,
            &inside.sill_material,
        ];
        // A file may hold anything.
        if !words.iter().all(|word| is_word(word)) || !self.order.is_sound() {
            return Err(Message::new(
                "The values of the window do not fit together.",
                "Die Werte des Fensters passen nicht zusammen.",
            ));
        }
        let place = self.spot.frame()?;
        let upright = Frame::new(place.origin(), place.x(), DVec3::Z);
        let anchor = upright.map_err(|error| Message::from(&ModelError::Geometry(error)))?;
        let output = self.output()?;
        let mut built = Built::default();
        for (index, member) in output.members.iter().enumerate() {
            let element = self
                .element(member, &place)
                .map_err(|error| Message::from(&error))?;
            built.parts.push(BuiltPart {
                key: self.key(&member.key),
                element,
                anchor,
                hold: DVec2::ZERO,
                run: None,
            });
            if let Body::Timber { cut: Some(cut), .. } = &member.body {
                built.joints.push(BuiltJoint {
                    key: self.key(&format!("{}/cut", member.key)),
                    params: JointParams::PlaneCut(PlaneCut {
                        element: ElementId(index as u64),
                        point: cut.point,
                        normal: cut.normal,
                        keep: cut.point - cut.normal * 100.0,
                    }),
                });
            }
        }
        built.outlines = in_world(&output, &place);
        Ok(built)
    }

    /// The lines that say how it opens, in the world.
    pub fn symbols(&self) -> Result<Vec<Vec<DVec3>>, Message> {
        Ok(in_world(&self.output()?, &self.spot.frame()?))
    }

    fn element(&self, member: &Member, place: &Frame) -> Result<Element, ModelError> {
        let frame = place.compose(&member.frame)?;
        let mut element = match &member.body {
            Body::Timber {
                length,
                width,
                height,
                ..
            } => {
                let (width, height) = (*width, *height);
                Element::beam(frame, Section::Rect { width, height }, *length)
            }
            Body::Board { outline, thickness } => {
                Element::panel(frame, outline.clone(), *thickness)
            }
        }?;
        let subject = member.role.subject();
        if subject == Subject::Bought {
            element.role = frato_timber::Role::Auxiliary;
        }
        let words = match subject {
            Subject::Bought if self.is_door() => t("Door", "Tür"),
            Subject::Bought => t("Window", "Fenster"),
            Subject::Outside => t("Outside", "Außen"),
            Subject::Inside => t("Inside", "Innen"),
            Subject::Fixing => t("Fixing", "Befestigung"),
        };
        let attributes = &mut element.attributes;
        attributes.name = match (member.role, self.language) {
            (Role::Frame, Language::English) if self.is_door() => "Door frame".to_owned(),
            (role, Language::English) => capital(role.name()),
            (role, Language::German) => role.german().to_owned(),
        };
        attributes.group = self.title(self.language);
        attributes.subgroup = words.get(self.language).to_owned();
        attributes.material = match member.role {
            Role::Frame | Role::Casement | Role::Leaf | Role::Bar => self.material.clone(),
            Role::Pane => t("Glass", "Glas").get(self.language).to_owned(),
            Role::Handle => t("Metal", "Metall").get(self.language).to_owned(),
            Role::ShutterBox => t("Plastic", "Kunststoff").get(self.language).to_owned(),
            _ => member.material.clone(),
        };
        if member.role == Role::OuterSill {
            let ends = match self.rules.outside.ends {
                SillEnds::Caps => t("with end pieces", "mit Endstücken"),
                SillEnds::TurnedUp => t("ends turned up", "Enden aufgekantet"),
                SillEnds::Plain => t("", ""),
            };
            attributes.comment = ends.get(self.language).to_owned();
        }
        Ok(element)
    }

    /// True if a key such as `win1/outside/left` is one of this window.
    pub fn owns(&self, key: &str) -> bool {
        let window = key.split_once('/').and_then(|(window, _)| {
            let number = window.strip_prefix("win")?;
            number.parse::<u32>().ok()
        });
        window == Some(self.number)
    }

    pub fn renumbered(&self, numbers: &Numbers) -> Self {
        let new = |kind, number| numbers.get(&(kind, number)).copied().unwrap_or(number);
        Self {
            number: new("window", self.number),
            opening: self.opening.map(|opening| new("opening", opening)),
            ..self.clone()
        }
    }

    pub fn moved(&self, motion: &Motion) -> Option<Self> {
        let origin = motion.in_plan(DVec2::ZERO)?;
        let up = motion.up();
        let corner = motion.in_plan(self.spot.corner.truncate())?;
        let spot = Spot {
            corner: corner.extend(self.spot.corner.z + up),
            out: motion.in_plan(self.spot.out)? - origin,
            sill: self.spot.sill,
        };
        Some(Self {
            spot,
            ..self.clone()
        })
    }

    /// What stands on an order, and the opening and the gaps for it.
    pub fn measures(&self) -> Result<Map<String, Value>, Message> {
        let fit = self.fit()?;
        let mut out = Map::new();
        for (name, value) in [
            ("frame_width", self.unit.width),
            ("frame_height", self.unit.height),
            ("width", self.host.width),
            ("height", self.host.height),
            ("sill", self.spot.sill),
            ("gap_sides", fit.sides),
            ("gap_top", fit.top),
            ("gap_bottom", fit.bottom),
        ] {
            // Halves of differences do not have to show their last digits.
            out.insert(name.into(), json!((value * 1000.0).round() / 1000.0));
        }
        Ok(out)
    }

    /// The values under the names that they have in the commands.
    pub fn view(&self) -> Value {
        let rules = &self.rules;
        let (outside, inside) = (&rules.outside, &rules.inside);
        let board = |board: Board| match board {
            Board::ByWall => Value::Null,
            Board::Thick(thickness) => json!(thickness),
        };
        let (place, setback) = match rules.place {
            Place::Flush => ("flush", None),
            Place::Middle => ("middle", None),
            Place::Front => ("front", None),
            Place::Setback(setback) => ("setback", Some(setback)),
        };
        let bars = self.unit.bars.as_ref();
        let mut view = json!({
            "number": self.number,
            "name": self.title(self.language),
            "language": t("en", "de").get(self.language),
            "opening": self.opening,
            "field": self.field.saturating_add(1),
            "kind": self.unit.kind,
            "hold": self.hold,
            "depth": self.unit.depth,
            "leaves": self.unit.leaves_across(),
            "opens": self.unit.opens,
            "hinge": self.unit.hinge,
            "material": self.material,
            "remark": self.remark,
            "place": place,
            "setback": setback,
            "support": rules.support.kind,
            "support_length": rules.support.length,
            "surround": rules.surround.made,
            "surround_width": rules.surround.width,
            "box_height": rules.shutter.map_or(0.0, |shutter| shutter.height),
            "box_depth": rules.shutter.map(|shutter| shutter.depth),
            "box_place": rules.shutter.map(|shutter| shutter.place),
            "outside": {
                "cover": outside.cover,
                "sheets": outside.sheets,
                "facade": outside.facade,
                "reveal": board(outside.reveal),
                "clear": outside.clear,
                "sill": board(outside.sill),
                "slope": outside.slope,
                "overhang": outside.overhang,
                "tuck": outside.tuck,
                "ends": outside.ends,
                "wedge": outside.wedge,
                "reveal_material": outside.reveal_material,
                "sill_material": outside.sill_material,
            },
            "inside": {
                "cover": inside.cover,
                "sheets": inside.sheets,
                "lining": inside.lining,
                "reveal": board(inside.reveal),
                "sill": board(inside.sill),
                "overhang": inside.overhang,
                "ears": inside.ears,
                "reveal_material": inside.reveal_material,
                "sill_material": inside.sill_material,
            },
        });
        let more = json!({
            "threshold": self.unit.built_threshold().unwrap_or(0.0),
            "bars": bars.map_or_else(String::new, |bars| typed(&bars.layout)),
            "bar_width": bars.map(|bars| bars.width),
            "bar_kind": bars.map(|bars| key_of(bars.kind)),
            "glass": self.order.glass,
            "ug": self.order.ug,
            "uw": self.order.uw,
            "safety": self.order.safety,
            "colour_outside": self.order.colour_outside,
            "colour_inside": self.order.colour_inside,
        });
        if let (Some(object), Value::Object(more)) = (view.as_object_mut(), more) {
            object.extend(more);
            // A window of the drawing was worked out before.
            object.extend(self.measures().unwrap_or_default());
        }
        view
    }
}

fn in_world(output: &Output, place: &Frame) -> Vec<Vec<DVec3>> {
    let symbols = output.symbols.iter();
    let symbols = symbols.map(|line| line.iter().map(|p| place.point_to_world(*p)).collect());
    symbols.collect()
}
