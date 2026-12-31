//! Floors that are taken apart into elements: the commands that say where, and what is said about it. How a
//! floor is divided is worked out in `frato-floor`. Specification: `docs/specs/elements.md`, section 3.

use std::collections::BTreeSet;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, ParamSpec, number,
};
use frato_floor::{
    AtJoint, Division, ElementJoint, FloorOutput, LayerPlace, Member, Note, Panel, Role,
};
use frato_geom::{DVec2, DVec3};
use frato_wall::{ElementLimits, LayerRole, MAX_JOINTS, SHORTEST_ELEMENT};
use serde_json::json;

use crate::details::{HEAVIEST, LONGEST, check_limits};
use crate::elements::{
    BuiltElement, NEAR_JOINT, PieceOf, limits_too_small, no_joint_here, too_many_joints, too_near,
    why_too_large,
};
use crate::floor_openings::{floors_at, only_one};
use crate::floor_plan::{FloorPlan, refusal};
use crate::floors::{FLOOR, FLOORS, OF_FLOOR, change_floors, floors_of, unknown_floor};
use crate::hang::{Hang, Laid, THROUGH, Tape, called, has_filled_battens, is_spread, kept, unmade};
use crate::insulation::Filled;
use crate::modules::Module;
use crate::params::{Args, bad};
use crate::recipe::Plans;
use crate::session::Session;
use crate::specs::{choice, p, spec, t};
use crate::u_value::{is_air, said};
use crate::walls::{count, flag, length, next_number, one_of};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "floor.divide" => session.floor_divide(args),
        "floor.joint" => session.floor_joint(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, id, selection| (crate::floors::MODULE.available)(session, id, selection),
};

pub(crate) const WIDTHS: [Choice; 2] = [
    choice("even", "all much the same", "alle möglichst gleich"),
    choice(
        "full",
        "full widths from the first edge on",
        "volle Breiten vom ersten Rand an",
    ),
];
const JOISTS: [Choice; 2] = [
    choice("own", "one for each element", "jedes Element hat einen"),
    choice(
        "shared",
        "one for both elements",
        "einer für beide Elemente",
    ),
];
const WIDEST: ParamSpec = length(
    "widest",
    "Greatest element width (across the joists, 0 for any)",
    "Größte Elementbreite (quer zu den Balken, 0 für beliebig)",
);
const LAP: ParamSpec = length(
    "sheet_lap",
    "Sheets on the joists reach over the joint by",
    "Platten auf den Balken greifen über den Stoß um",
);

static SPECS: &[CommandSpec] = &[
    spec(
        "floor.divide",
        t("floorelements", "deckenelemente"),
        t("Divide floor into elements", "Decke in Elemente teilen"),
        t(
            "Takes floors apart into elements that are built in the workshop and laid one by one. The joints run with the joists, so that no element is wider, longer or heavier than allowed, clear of openings and posts. An element that would be too long ends over a wall or girder that carries the floor over its whole width. Every element is an assembly. Without a choice all floors are meant.",
            "Teilt Decken in Elemente, die in der Halle gebaut und einzeln verlegt werden. Die Stöße laufen mit den Balken, und zwar so, dass kein Element breiter, länger oder schwerer wird als erlaubt, und nicht durch Öffnungen oder Stützen. Ein Element, das zu lang würde, endet über einer Wand oder einem Unterzug, der die Decke auf ganzer Breite trägt. Jedes Element ist eine Baugruppe. Ohne Auswahl sind alle Decken gemeint.",
        ),
        CommandGroup::Modify,
        None,
        &[
            OF_FLOOR,
            FLOORS,
            WIDEST,
            LONGEST,
            HEAVIEST,
            one_of("widths", "Widths", "Breiten", &WIDTHS),
            one_of("joists", "Joists at a joint", "Balken am Stoß", &JOISTS),
            LAP,
            flag("remove", "No longer in elements", "Nicht mehr in Elementen"),
        ],
    ),
    spec(
        "floor.joint",
        t("floorjoint", "deckenstoß"),
        t("Joint between floor elements", "Deckenstoß setzen"),
        t(
            "Puts a joint between two elements into a floor, moves it or takes it away. It runs with the joists over the whole floor. A click goes to the nearest joist of the grid with room for it, a distance is kept as it is. Further joints come only in a floor that was divided into elements.",
            "Setzt einen Stoß zwischen zwei Elementen in eine Decke, verschiebt ihn oder nimmt ihn weg. Er läuft mit den Balken über die ganze Decke. Ein Klick meint den nächsten Balken des Rasters, an dem Platz ist, ein Abstand gilt genau. Weitere Stöße kommen nur in eine Decke, die in Elemente geteilt wurde.",
        ),
        CommandGroup::Modify,
        None,
        &[
            p(
                "at",
                "Place in the floor",
                "Stelle in der Decke",
                ParamKind::Point,
                Fallback::Optional,
            ),
            FLOOR,
            length(
                "position",
                "Distance from the first edge, across the joists",
                "Abstand vom ersten Rand, quer zu den Balken",
            ),
            count(
                "joint",
                "Number of the joint to change",
                "Nummer des Stoßes, der sich ändert",
            ),
            flag("remove", "Remove joint", "Stoß entfernen"),
        ],
    ),
];

/// A number of millimetres or kilograms in both languages.
pub(crate) fn whole(value: f64) -> (String, String) {
    let text = |language| number(value, 0, language);
    (text(Language::English), text(Language::German))
}

/// A measure of an element that has a limit: how it is said around the number, English and German, the number and the
/// most that is allowed. Without a limit that is 0.
pub(crate) struct Measured {
    pub said: [(&'static str, &'static str); 2],
    pub value: f64,
    pub most: f64,
}

impl Measured {
    pub const fn wide(value: f64, most: f64) -> Self {
        let said = [("is ", " wide"), ("ist ", " breit")];
        Self { said, value, most }
    }

    pub const fn long(value: f64, most: f64) -> Self {
        let said = [("is ", " long"), ("ist ", " lang")];
        Self { said, value, most }
    }

    pub const fn heavy(value: f64, most: f64) -> Self {
        let said = [("weighs ", " kg"), ("wiegt ", " kg")];
        Self { said, value, most }
    }

    /// Only the weight has a unit.
    fn limit(&self, german: bool) -> String {
        let [_, (_, unit)] = self.said;
        let unit = if unit == " kg" { unit } else { "" };
        let (en, de) = whole(self.most);
        format!("{}{unit}", if german { de } else { en })
    }
}

/// `is 3125 wide, which is more than allowed (at most 2550).`: what is over its limit, and that limit. What keeps to
/// its own is not named.
pub(crate) fn over_limits(measures: &[Measured]) -> (String, String) {
    let over = |own: &&Measured| own.most > 0.0 && own.value > own.most;
    let mut named: Vec<&Measured> = measures.iter().filter(over).collect();
    if named.is_empty() {
        named = measures.iter().filter(|own| own.most > 0.0).collect();
    }
    let say = |german: bool, and: &str| {
        let is = named.iter().map(|own| {
            let [en, de] = own.said;
            let (before, after) = if german { de } else { en };
            let (value_en, value_de) = whole(own.value);
            format!(
                "{before}{}{after}",
                if german { value_de } else { value_en }
            )
        });
        let most = named.iter().map(|own| own.limit(german));
        let (is, most): (Vec<_>, Vec<_>) = (is.collect(), most.collect());
        (is.join(and), most.join(and))
    };
    let (is, most) = say(false, " and ");
    let (ist, höchstens) = say(true, " und ");
    (
        format!("{is}, which is more than allowed (at most {most})."),
        format!("{ist}, das ist mehr als erlaubt (höchstens {höchstens})."),
    )
}

/// The number of a joint in a step of a key such as `j2`, `w3-j2` or `j2.1`.
pub(crate) fn joint_in(step: &str) -> Option<u32> {
    let own = step.rsplit_once('-').map_or(step, |(_, own)| own);
    let digits = own.strip_prefix('j')?;
    digits.split('.').next()?.parse().ok()
}

impl FloorPlan {
    /// The elements of the floor. One that is not taken apart is an element itself.
    pub fn elements(&self, output: &FloorOutput) -> Vec<BuiltElement> {
        let title = self.title(self.language);
        if output.elements.is_empty() {
            let local = |place: DVec3| output.frame.point_to_local(place);
            // A girder between the joists hangs along, one under them stands there before.
            let is_flush = |member: &Member| {
                let foot = local(member.frame.origin()).z;
                member.role == Role::Girder && foot + member.section.height > 1.0
            };
            let is_of_joists = |member: &&Member| !matches!(member.role, Role::Girder | Role::Post);
            let members = output.members.iter();
            let members = members.filter(|own| is_of_joists(own) || is_flush(own));
            let members: Vec<&Member> = members.collect();
            let joists = members.iter().copied().filter(is_of_joists);
            let corners = joists.flat_map(|member| {
                let far = DVec3::new(member.length, member.section.width, 0.0);
                [DVec3::ZERO, far].map(|corner| local(member.frame.point_to_world(corner)))
            });
            let (low, high) = corners.fold((DVec3::MAX, DVec3::MIN), |(low, high), corner| {
                (low.min(corner), high.max(corner))
            });
            if !members.iter().any(is_of_joists) {
                return Vec::new();
            }
            let panels: Vec<&Panel> = output.panels.iter().collect();
            let key = format!("f{}/", self.number);
            let is_kept = self.lifts.iter().any(|lift| lift.element == key);
            return vec![BuiltElement {
                hang: self.hang(
                    &key,
                    output,
                    (&members, &panels, None),
                    [low.x, low.y, high.y],
                ),
                parts: self.keys_of(&members, &panels),
                key,
                name: title,
                of: PieceOf::Floor(self.number),
                is_whole: true,
                is_carried: !self.division.joints.is_empty()
                    || self.division.limits.is_some()
                    || is_kept,
                number: 1,
                from: low.x,
                to: high.x,
                along: Some([low.y, high.y]),
                slope: None,
                weight: 0.0,
                joint: None,
                is_unsure: false,
            }];
        }
        let all = output.elements.iter().enumerate();
        let all = all.map(|(place, element)| {
            let members = output.members.iter();
            let members = members.filter(|own| own.element == Some(place));
            let members: Vec<&Member> = members.collect();
            let panels = output.panels.iter();
            let panels = panels.filter(|own| own.element == Some(place));
            let panels: Vec<&Panel> = panels.collect();
            let key = format!("f{}/{}", self.number, element.name);
            let reach = [element.from, element.low, element.high];
            BuiltElement {
                hang: self.hang(&key, output, (&members, &panels, Some(place)), reach),
                parts: self.keys_of(&members, &panels),
                key,
                name: format!("{title} / {}", place + 1),
                of: PieceOf::Floor(self.number),
                is_whole: false,
                is_carried: true,
                number: place + 1,
                from: element.from,
                to: element.to,
                along: Some([element.low, element.high]),
                slope: None,
                weight: element.weight,
                joint: element.joint,
                is_unsure: false,
            }
        });
        all.collect()
    }

    fn keys_of(&self, members: &[&Member], panels: &[&Panel]) -> Vec<String> {
        let members = members.iter().map(|own| &own.key);
        let panels = panels.iter().map(|own| &own.key);
        let all = members.chain(panels);
        all.map(|key| format!("f{}/{key}", self.number)).collect()
    }

    /// How far a layer goes in an element or in the whole floor, filled with this.
    fn rooms_of<'a>(
        output: &'a FloorOutput,
        (place, element): (LayerPlace, Option<usize>),
        material: &'a str,
    ) -> impl Iterator<Item = Filled> + 'a {
        let rooms = output.rooms.iter();
        let rooms = rooms.filter(move |own| own.layer == place && own.element == element);
        rooms.flat_map(move |room| {
            let frame = output.frame.moved(output.frame.z() * room.up).ok();
            let outlines = room.outlines.iter();
            outlines.filter_map(move |outline| {
                Some(Filled {
                    material: material.trim().to_owned(),
                    frame: frame?,
                    outline: outline.clone(),
                    thickness: room.thickness,
                    ends: Vec::new(),
                })
            })
        })
    }

    /// The insulation between the joists of an element and between its battens, or of the whole floor.
    fn filled(&self, output: &FloorOutput, element: Option<usize>) -> Vec<Filled> {
        let mut up = 0.0;
        let layers = self.between.iter().map(|layer| {
            let from = up;
            up += layer.thickness;
            (layer, from, up.min(self.rules.joist.height) - from)
        });
        let layers = layers.filter(|(layer, _, high)| *high > 0.0 && !is_air(said(layer)));
        let layers = layers.flat_map(|(layer, from, thickness)| {
            let own = output.bays.iter().filter(|own| own.element == element);
            let outlines = own.flat_map(|own| &own.outlines);
            outlines.filter_map(move |outline| {
                Some(Filled {
                    material: said(layer).to_owned(),
                    frame: output.frame.moved(output.frame.z() * from).ok()?,
                    outline: outline.clone(),
                    thickness,
                    ends: Vec::new(),
                })
            })
        });
        let sides = [(false, &self.above), (true, &self.below)].into_iter();
        let battens = sides.flat_map(|(is_below, layers)| {
            let layers = layers.iter().enumerate();
            let layers = layers.filter(|(_, layer)| has_filled_battens(layer));
            layers.flat_map(move |(index, layer)| {
                let place = LayerPlace { is_below, index };
                Self::rooms_of(output, (place, element), &layer.fill)
            })
        });
        layers.chain(battens).collect()
    }

    /// The numbers are where the element begins across the joists, and where it begins and ends along them.
    fn hang(
        &self,
        key: &str,
        output: &FloorOutput,
        (members, panels, element): (&[&Member], &[&Panel], Option<usize>),
        [from, low, high]: [f64; 3],
    ) -> Hang {
        let joists = members.iter().copied().filter(|own| {
            let is_joist = matches!(
                own.role,
                Role::Joist | Role::Edge | Role::Trimmer | Role::OnWall | Role::BesideWall
            );
            is_joist && own.length >= THROUGH * (high - low)
        });
        let joists: Vec<&Member> = joists.collect();
        let lines = joists.iter().map(|joist| {
            let start = DVec3::new(0.0, joist.section.width / 2.0, 0.0);
            let ends = [start, start.with_x(joist.length)];
            ends.map(|end| joist.frame.point_to_world(end).truncate())
        });
        let lines: Vec<[DVec2; 2]> = lines.collect();
        let laid = |is_below: bool| {
            let layers = if is_below { &self.below } else { &self.above };
            let mut behind = if is_below {
                0.0
            } else {
                self.rules.joist.height
            };
            let laid = layers.iter().enumerate().map(|(index, layer)| {
                let own = LayerPlace { is_below, index };
                let place = Some(own);
                let rooms = is_spread(layer)
                    .then(|| Self::rooms_of(output, (own, element), said(layer)).collect());
                let middle = behind + layer.thickness / 2.0;
                behind += layer.thickness;
                let sheets = panels.iter().filter(|own| Some(own.layer) == place);
                let sheets = sheets.flat_map(|own| self.keys_of(&[], &[*own]));
                let sheets: Vec<String> = sheets.collect();
                Laid {
                    name: layer.name.clone(),
                    material: layer.material.clone(),
                    thickness: layer.thickness,
                    // Up from the underside of the joists.
                    middle: if is_below { -middle } else { middle },
                    is_unmade: layer.role == LayerRole::Membrane,
                    is_there: !sheets.is_empty() || members.iter().any(|own| own.layer == place),
                    rooms: rooms.unwrap_or_default(),
                    called: called(layer),
                    sheets,
                }
            });
            laid.collect::<Vec<Laid>>()
        };
        let mut layers = laid(true);
        layers.reverse();
        layers.push(Laid {
            is_there: true,
            ..Laid::default()
        });
        layers.extend(laid(false));
        // A rim in front of the joists counts, as the tape is put on it.
        let timbers = members
            .iter()
            .filter(|own| own.layer.is_none() && !matches!(own.role, Role::Girder | Role::Post));
        let timbers: Vec<&Member> = timbers.copied().collect();
        let timbers = self.keys_of(&timbers, &[]);
        let (unmade, spread) = unmade(
            &layers,
            if self.slope.is_some() {
                output.frame.z()
            } else {
                DVec3::Z
            },
        );
        Hang {
            across: output.frame.x(),
            slope: self.slope.map(|_| output.frame.y()),
            origin: output.frame.point_to_world(DVec3::new(from, low, 0.0)),
            tape: Tape::Timbers,
            tape_at: 0.0,
            tape_on: timbers,
            timbers: self.keys_of(&joists, &[]),
            plates: Vec::new(),
            unmade,
            filled: self.filled(output, element),
            is_unsaid: self.between.is_empty(),
            openings: Vec::new(),
            windows_later: false,
            heaviest: self.division.limits.map_or(0.0, |own| own.heaviest),
            roof_windows: 0,
            by_hand: kept(&self.lifts, key, &lines),
            spread,
            dormers: Vec::new(),
        }
    }

    /// How many elements the floor is in.
    pub fn say_elements(&self, output: &FloorOutput) -> Option<Message> {
        let count = output.elements.len();
        let (en, de) = self.titles();
        (count > 0).then(|| {
            Message::new(
                format!("{en} is in {count} elements."),
                format!("{de} ist in {count} Elemente geteilt."),
            )
        })
    }

    pub(crate) fn titles(&self) -> (String, String) {
        (self.title(Language::English), self.title(Language::German))
    }

    /// What is to be said about elements; none for a note about anything else.
    pub fn about_elements(&self, note: &Note) -> Option<Message> {
        let (en, de) = self.titles();
        match note {
            Note::Rows { walls, girders } => {
                let list = |over: &str, at: &str, and: &str| {
                    let walls = walls.iter().map(|wall| format!("{over} {wall}"));
                    let girders = girders.iter().map(|girder| format!("{at} {girder}"));
                    walls.chain(girders).collect::<Vec<_>>().join(and)
                };
                Some(Message::new(
                    format!(
                        "{en} is parted across its joists too, {}: in one piece the elements would be too long, or the joists end there.",
                        list("over wall", "at girder", " and "),
                    ),
                    format!(
                        "{de} ist auch quer zu den Balken geteilt, {}: Durchgehend wären die Elemente zu lang, oder die Balken enden dort.",
                        list("über Wand", "an Unterzug", " und "),
                    ),
                ))
            }
            Note::TooLarge {
                element,
                width,
                length,
                weight,
                has_room,
            } => {
                let room = why_too_large(*has_room);
                let number = element.map_or(String::new(), |own| format!(" / {}", own + 1));
                let limits = self.division.limits.unwrap_or_default();
                let is = over_limits(&[
                    Measured::wide(*width, limits.widest),
                    Measured::long(*length, limits.longest),
                    Measured::heavy(*weight, limits.heaviest),
                ]);
                Some(Message::new(
                    format!("{en}{number} {}{}", is.0, room.0),
                    format!("{de}{number} {}{}", is.1, room.1),
                ))
            }
            Note::TooManyJoints => {
                let many = limits_too_small();
                Some(Message::new(
                    format!("{en}: {}", many.en),
                    format!("{de}: {}", many.de),
                ))
            }
            Note::NoRoom { joint, from, to } => {
                let from = whole(*from);
                Some(match to.map(whole) {
                    Some(to) => Message::new(
                        format!(
                            "{en}: there is no room at {} for the joint with the number {joint}. It is at {} now.",
                            from.0, to.0
                        ),
                        format!(
                            "{de}: Für Stoß {joint} ist bei {} kein Platz. Er liegt jetzt bei {}.",
                            from.1, to.1
                        ),
                    ),
                    None => Message::new(
                        format!(
                            "{en}: there is no room at {} for the joint with the number {joint}. It is left out.",
                            from.0
                        ),
                        format!(
                            "{de}: Für Stoß {joint} ist bei {} kein Platz. Er ist weggelassen.",
                            from.1
                        ),
                    ),
                })
            }
            _ => None,
        }
    }

    /// What the parameters say about the elements; the rest stays, or is as the fresh limits have it.
    fn set_division(&mut self, fresh: ElementLimits, args: &Args) {
        let division = &mut self.division;
        if args.flag("remove") == Some(true) {
            *division = Division::default();
            return;
        }
        set_limits(division.limits.get_or_insert(fresh), args);
        match args.choice("joists") {
            Some("shared") => division.joists = AtJoint::Shared,
            Some(_) => division.joists = AtJoint::Own,
            None => {}
        }
        division.sheet_lap = args.number("sheet_lap").unwrap_or(division.sheet_lap);
    }

    /// Puts a joint into the floor, or the one with this number somewhere else.
    fn put_joint(
        &mut self,
        (number, named): (Option<u32>, u32),
        place: Place,
    ) -> Result<u32, CommandError> {
        let refused = |error| CommandError::Refused(refusal(&error));
        let mut free = frato_floor::free_lines(&self.floor()).map_err(refused)?;
        let frame = self.worked_out().map_err(CommandError::Refused)?.frame;
        let (param, wanted, along) = match place {
            Place::Pointed(point) => {
                let point = frame.point_to_local(point);
                ("at", point.x, point.y)
            }
            Place::Exact(position) => ("position", position, 0.0),
        };
        let others = self.division.joints.iter();
        let others = others.filter(|joint| Some(joint.id) != number);
        let others: Vec<f64> = others
            .map(|joint| frame.point_to_local(joint.at.extend(frame.origin().z)).x)
            .collect();
        let is_near = |at: f64| {
            let mut near = others.iter();
            near.any(|other| (other - at).abs() < SHORTEST_ELEMENT)
        };
        let away = |line: &f64| (line - wanted).abs();
        free.sort_by(|a, b| away(a).total_cmp(&away(b)));
        let nearest = free.iter().copied().find(|line| !is_near(*line));
        let at = match place {
            Place::Exact(position) => position,
            Place::Pointed(_) => match free.first().filter(|line| away(line) <= NEAR_JOINT) {
                Some(line) => *line,
                None => return Err(no_room(param, wanted, nearest)),
            },
        };
        if is_near(at) {
            return Err(too_near(param));
        }
        let joints = &mut self.division.joints;
        if number.is_none() && joints.len() >= MAX_JOINTS {
            return Err(too_many_joints());
        }
        let next = next_number(joints.iter().map(|joint| joint.id).chain([named]));
        let id = number.unwrap_or(next);
        let world = frame.point_to_world(DVec3::new(at, along, 0.0));
        let joint = ElementJoint {
            id,
            at: world.truncate(),
        };
        let place = joints.iter().position(|own| own.id == id);
        match (place.and_then(|place| joints.get_mut(place)), number) {
            (Some(own), _) => *own = joint,
            (None, Some(number)) => return Err(self.no_joint(number)),
            (None, None) => joints.push(joint),
        }
        let notes = self.worked_out().map_err(CommandError::Refused)?.notes;
        let is_elsewhere = |note: &Note| matches!(note, Note::NoRoom { joint, .. } if *joint == id);
        if notes.iter().any(is_elsewhere) {
            return Err(no_room(param, at, nearest));
        }
        Ok(id)
    }

    /// Takes a joint away that was put there by hand: the one with the number, or the one near the place.
    fn take_joint(
        &mut self,
        number: Option<u32>,
        place: Option<Place>,
    ) -> Result<(), CommandError> {
        let frame = self.worked_out().map_err(CommandError::Refused)?.frame;
        let at = match place {
            Some(Place::Pointed(point)) => Some(frame.point_to_local(point).x),
            Some(Place::Exact(position)) => Some(position),
            None => None,
        };
        let near = |joint: &ElementJoint| match (number, at) {
            (Some(number), _) if joint.id == number => 0.0,
            (None, Some(at)) => {
                let own = frame.point_to_local(joint.at.extend(frame.origin().z));
                (own.x - at).abs()
            }
            _ => f64::INFINITY,
        };
        let joints = self.division.joints.iter().enumerate();
        let nearest = joints.min_by(|a, b| near(a.1).total_cmp(&near(b.1)));
        let nearest = nearest.filter(|(_, joint)| near(joint) <= NEAR_JOINT);
        match (nearest.map(|(index, _)| index), number) {
            (Some(index), _) => {
                self.division.joints.remove(index);
                Ok(())
            }
            (None, Some(number)) => Err(self.no_joint(number)),
            (None, None) => Err(no_joint_here()),
        }
    }

    fn no_joint(&self, number: u32) -> CommandError {
        let floor = self.number;
        bad(
            "joint",
            format!("floor {floor} has no joint {number} that was put there by hand"),
            format!("Decke {floor} hat keinen von Hand gesetzten Stoß {number}"),
        )
    }
}

/// How large elements may be as far as the parameters say it.
pub(crate) fn set_limits(limits: &mut ElementLimits, args: &Args) {
    limits.widest = args.number("widest").unwrap_or(limits.widest);
    limits.longest = args.number("longest").unwrap_or(limits.longest);
    limits.heaviest = args.number("heaviest").unwrap_or(limits.heaviest);
    if let Some(widths) = args.choice("widths") {
        limits.is_full = widths == "full";
    }
}

pub(crate) fn check_widest(args: &Args) -> Result<(), CommandError> {
    let widest = args.number("widest").unwrap_or_default();
    if widest > 0.0 && widest < 1000.0 {
        return Err(bad(
            "widest",
            "an element is at least 1000 wide; 0 is for any width",
            "Ein Element darf mindestens 1000 breit werden; 0 heißt beliebig breit",
        ));
    }
    Ok(())
}

/// Where a joint is to be.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Place {
    /// Somebody pointed there.
    Pointed(DVec3),
    /// So far from the first edge, or from the left end of a side.
    Exact(f64),
}

/// `nearest` is the free place that comes next.
fn no_room(param: &str, at: f64, nearest: Option<f64>) -> CommandError {
    let at = whole(at);
    let (en, de) = nearest.map(whole).map_or_else(Default::default, |free| {
        (
            format!("; the nearest place for one is {}", free.0),
            format!("; die nächste freie Stelle ist {}", free.1),
        )
    });
    bad(
        param,
        format!(
            "there is no room for a joint at {}: an opening, a post, another joist or the edge of the floor is in the way{en}",
            at.0
        ),
        format!(
            "Bei {} ist kein Platz für einen Stoß: eine Öffnung, eine Stütze, ein anderer Balken oder der Deckenrand ist im Weg{de}",
            at.1
        ),
    )
}

/// Takes these floors apart as the parameters say, or puts them together again.
pub(crate) fn divide_floors(
    plans: &mut Plans,
    meant: &BTreeSet<u32>,
    fresh: ElementLimits,
    args: &Args,
) -> Result<(), CommandError> {
    check_widest(args)?;
    change_floors(plans, |floor| {
        if meant.contains(&floor.number) {
            floor.set_division(fresh, args);
        }
        Ok(())
    })
}

/// The floor of a joint: the one that is named, that lies there, or that has the joint.
fn floor_of_joint(plans: &Plans, args: &Args, joint: Option<u32>) -> Result<u32, CommandError> {
    let mut floors: Vec<&FloorPlan> = floors_of(plans).collect();
    if let Some(number) = args.count("floor") {
        let number = u32::try_from(number).unwrap_or(u32::MAX);
        floors.retain(|floor| floor.number == number);
        if floors.is_empty() {
            return Err(unknown_floor(number));
        }
    } else if let Some(joint) = joint {
        let has = |floor: &&FloorPlan| floor.division.joints.iter().any(|own| own.id == joint);
        floors.retain(has);
        if floors.is_empty() {
            return Err(bad(
                "joint",
                format!("no floor has a joint {joint} that was put there by hand"),
                format!("Keine Decke hat einen von Hand gesetzten Stoß {joint}"),
            ));
        }
    }
    if let Some(point) = args.vector("at").filter(|_| floors.len() > 1) {
        floors_at(&mut floors, point)?;
    }
    only_one(&floors)
}

impl Session {
    fn floor_divide(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        check_limits(args)?;
        let is_removed = args.flag("remove") == Some(true);
        let chosen = args.elements("elements").unwrap_or_default();
        let meant = if args.given("floor") || !chosen.is_empty() {
            self.meant_floors(args, true)?
        } else {
            let plans = self.history.state().constructions.plans();
            floors_of(&plans).map(|floor| floor.number).collect()
        };
        let fresh = self.usual.elements.of_areas();
        let title = Message::new("Divide floor into elements", "Decke in Elemente teilen");
        let mut outcome = self.edit_plans(title, |plans| {
            divide_floors(plans, &meant, fresh, args)?;
            Ok(json!({ "floors": meant }))
        })?;
        let all = meant.into_iter().map(PieceOf::Floor).collect();
        self.answer_elements(&mut outcome, &all, is_removed);
        Ok(outcome)
    }

    fn floor_joint(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let is_removed = args.flag("remove") == Some(true);
        let number = args.count("joint");
        let number = number.map(|number| u32::try_from(number).unwrap_or(u32::MAX));
        let position = args.number("position").map(Place::Exact);
        let place = args.vector("at").map(Place::Pointed).or(position);
        if place.is_none() && !(is_removed && number.is_some()) {
            return Err(bad(
                "at",
                "point at a floor, or give its number and the distance from its first edge",
                "Auf eine Decke zeigen, oder ihre Nummer und den Abstand vom ersten Rand nennen",
            ));
        }
        let mut home = 0;
        let title = Message::new("Joint between floor elements", "Deckenstoß");
        let mut outcome = self.edit_plans(title, |plans| {
            home = floor_of_joint(plans, args, number)?;
            let named = plans.named.highest_joint('f', home);
            let mut joint = None;
            change_floors(plans, |floor| {
                if floor.number != home {
                    return Ok(());
                }
                match place.filter(|_| !is_removed) {
                    Some(place) => joint = Some(floor.put_joint((number, named), place)?),
                    None => floor.take_joint(number, place)?,
                }
                Ok(())
            })?;
            Ok(json!({ "floors": [home], "joint": joint }))
        })?;
        self.answer_elements(&mut outcome, &BTreeSet::from([PieceOf::Floor(home)]), true);
        Ok(outcome)
    }
}
