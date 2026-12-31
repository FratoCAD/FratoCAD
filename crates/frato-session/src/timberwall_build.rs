//! The timbers and joints of a timber-framed wall. `timberwall_plan.rs` says where they lie; the joints are those that a user
//! would set by hand. Specification: `docs/specs/timber-frame-wall.md`, section 3.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::Message;
use frato_geom::{DVec2, DVec3, Frame, Region};
use frato_timber::suggest::{Refusal, StepOptions, TenonOptions, step, tenon};
use frato_timber::{
    Axes, Element, ElementId, End, Face, Fastener, FastenerKind, FastenerParts, HalfLap, IssueKind,
    JointId, JointParams, Kind, Model, Role, Section, Splice, SpliceKind, StepKind, Tenon,
    TenonDirection, TenonShape, Trim,
};

use crate::handwork::held;
use crate::pegs::{room, thinner_note};
use crate::recipe::{Built, BuiltJoint, BuiltPart};
use crate::roof_plan::is_word;
use crate::specs::t;
use crate::timberwall_plan::{
    Bay, EPS, Edge, Laid, LaidSide, Post, PostIs, Strut, TimberwallPlan, both, share, unfit,
};

/// How far a tenon stays away from the end of a sill or a plate, and what stays below one in its timber, in mm.
const FROM_END: f64 = 50.0;
const BELOW: f64 = 10.0;
/// What stays between two tenons in one timber, and a length below which none is shortened, see `Model::part_tenons`.
const BETWEEN: f64 = 10.0;
const SHORT: f64 = 30.0;
/// A tenon of a brace is at least this wide.
const THIN: f64 = 20.0;
/// So many places are named, the others are counted.
const MOST_NAMED: usize = 6;

/// English and German name of a timber, and of its group.
type Names = [[&'static str; 2]; 2];

const SILL: Names = [["Sill", "Schwelle"], ["Sills", "Schwellen"]];
const PLATE: Names = [["Plate", "Rähm"], ["Plates", "Rähme"]];
const POST: Names = [["Post", "Stiel"], ["Posts", "Stiele"]];
const CORNER: Names = [["Corner post", "Eckstiel"], ["Posts", "Stiele"]];
const RAIL: Names = [["Rail", "Riegel"], ["Rails", "Riegel"]];
const BRACE: Names = [["Brace", "Strebe"], ["Braces", "Streben"]];
const FILL: Names = [["Infill", "Ausfachung"], ["Infill", "Ausfachung"]];

/// A scratch model in which the wall is put together, with the key of each part.
#[derive(Default)]
struct Yard {
    model: Model,
    parts: Vec<(String, ElementId)>,
    joints: Vec<(String, JointId)>,
    tenons: Vec<Peg>,
    /// The bay of what stands between two posts.
    bays: BTreeMap<String, usize>,
    /// Whether a timber was too small for the length of the tenons.
    is_shorter: bool,
    /// Braces that are held by nothing but their cut.
    loose: Vec<Message>,
}

/// A tenon that gets a hole for a wooden pin.
struct Peg {
    key: String,
    id: JointId,
    /// The axes of its side: the hole goes along their Y.
    frame: Frame,
    /// In the post of a corner the rails of both sides end at the same height. So that their pins do not cross, those of one side
    /// lie lower (-1) and those of the other higher (1).
    aside: f64,
    /// Where it is, for a note.
    spot: Message,
}

/// A tenon as it lies in the world.
struct Body {
    guest: ElementId,
    host: ElementId,
    /// In the middle at the shoulder, into the host and along the width, upwards where it has an up.
    foot: DVec3,
    way: DVec3,
    along: DVec3,
    length: f64,
    /// At the shoulder.
    width: f64,
    /// How far the heel comes in along the width for each millimetre of depth, see [`room`].
    slope: f64,
    corners: Vec<DVec3>,
}

impl Body {
    fn of(model: &Model, own: &Tenon) -> Option<Self> {
        let place = model.tenon_place(own)?;
        let fitted = model.built_tenon(own);
        let guest = model.element(own.guest)?.frame;
        let foot = guest.point_to_world(place.foot);
        let [way, along, heel] =
            [place.way, place.along, place.heel].map(|way| guest.vector_to_world(way));
        let along = if along.z < 0.0 { -along } else { along };
        let corners = [0.0, fitted.length]
            .into_iter()
            .flat_map(|out| place.corners(out))
            .map(|corner| guest.point_to_world(corner));
        Some(Self {
            guest: own.guest,
            host: own.host,
            foot,
            way,
            along,
            length: fitted.length,
            width: place.size.y,
            slope: heel.dot(along),
            corners: corners.collect(),
        })
    }

    /// The places for the middle of a pin in the plane of the wall, the best first.
    fn places(&self, pin: f64, aside: f64) -> Vec<DVec3> {
        let wood = 1.5 * pin;
        let deep = [self.length / 2.0, wood, self.length - wood];
        let rooms = deep.map(|deep| (deep, room((self.width, self.slope), deep, pin)));
        let most = rooms.iter().map(|(_, (_, reach))| *reach);
        let most = most.fold(f64::MIN, f64::max);
        if self.length < 2.0 * wood - EPS || most < -EPS {
            return Vec::new();
        }
        let most = most.max(0.0);
        let mut sides = vec![aside * most.min(pin), 0.0];
        for step in 1..=20 {
            let by = pin / 2.0 * f64::from(step);
            if by > most + EPS {
                break;
            }
            sides.extend([by, -by]);
        }
        let all = sides.into_iter().flat_map(|side| {
            let rooms = rooms.iter();
            // Where the heel has come in too far there is no room, not even in the middle.
            let rooms = rooms.filter(move |(_, (_, reach))| {
                *reach >= -EPS && side.abs() <= reach.max(0.0) + EPS
            });
            rooms.map(move |(deep, (middle, _))| {
                self.foot + self.way * *deep + self.along * (middle + side)
            })
        });
        all.collect()
    }

    /// How far the axis of a pin through this place stays away from the tenon, at most as it looks along the pin.
    fn clear_of(&self, place: DVec3, axis: DVec3) -> f64 {
        let across = axis.cross(DVec3::Z);
        let far = [across, DVec3::Z].map(|way| {
            let all = self.corners.iter().map(|corner| (*corner - place).dot(way));
            let (low, high) = all.fold((f64::MAX, f64::MIN), |(low, high), at| {
                (low.min(at), high.max(at))
            });
            low.max(-high).max(0.0)
        });
        far[0].hypot(far[1])
    }
}

/// A pin in the timbers that it goes through.
struct Pin {
    middle: DVec3,
    axis: DVec3,
    half: f64,
    size: f64,
}

impl Pin {
    /// A pin through this place and through all of the host.
    fn through(host: &Element, place: DVec3, axis: DVec3, size: f64) -> Option<Self> {
        let (length, width, height) = beam_of(host)?;
        let middle = DVec3::new(length, width, height) / 2.0;
        let middle = host.frame.point_to_world(middle);
        let along = host.frame.vector_to_local(axis).abs();
        Some(Self {
            middle: place + axis * (middle - place).dot(axis),
            axis,
            half: along.dot(DVec3::new(length, width, height)) / 2.0,
            size,
        })
    }

    /// Whether as much wood is between them as the thicker one is wide.
    fn is_apart(&self, other: &Self) -> bool {
        let least = self.size.midpoint(other.size) + self.size.max(other.size);
        self.distance(other) >= least - EPS
    }

    /// The distance of the axes. The sides of a wall are square to each other, and so are their pins if they are not parallel.
    fn distance(&self, other: &Self) -> f64 {
        let by = other.middle - self.middle;
        let own = by.dot(self.axis);
        if self.axis.dot(other.axis).abs() > 0.5 {
            let beyond = (own.abs() - self.half - other.half).max(0.0);
            return (by - self.axis * own).length().hypot(beyond);
        }
        let there = by.dot(other.axis);
        let rest = by - self.axis * own - other.axis * there;
        let beyond = [(own, self.half), (there, other.half)];
        let beyond = beyond.map(|(at, half)| (at.abs() - half).max(0.0));
        rest.length().hypot(beyond[0]).hypot(beyond[1])
    }
}

/// Length, width and height of a timber.
pub(crate) fn beam_of(element: &Element) -> Option<(f64, f64, f64)> {
    match &element.kind {
        Kind::Beam { section, length } => Some((*length, section.width(), section.height())),
        _ => None,
    }
}

/// Whether so much wood is around a pin in this timber, up to its sides and, in the host, to its ends.
pub(crate) fn has_wood(
    element: &Element,
    place: DVec3,
    axis: DVec3,
    wood: f64,
    has_ends: bool,
) -> bool {
    let Some((length, width, height)) = beam_of(element) else {
        return false;
    };
    let at = element.frame.point_to_local(place);
    let along = element.frame.vector_to_local(axis);
    let within = |at: f64, size: f64| at >= wood - EPS && at <= size - wood + EPS;
    (!has_ends || within(at.x, length))
        && (along.y.abs() > 0.5 || within(at.y, width))
        && (along.z.abs() > 0.5 || within(at.z, height))
}

impl Yard {
    fn add(&mut self, key: String, element: Element) -> Result<ElementId, Message> {
        let id = self.model.add_element(element);
        let id = id.map_err(|error| Message::from(&error))?;
        self.parts.push((key, id));
        Ok(id)
    }

    fn join(&mut self, key: String, params: JointParams) -> Result<JointId, Message> {
        let id = self.model.add_joint(params);
        let id = id.map_err(|error| Message::from(&error))?;
        self.joints.push((key, id));
        Ok(id)
    }
}

/// A sill or a plate in its pieces, from left to right.
struct Run {
    pieces: Vec<(f64, f64, ElementId)>,
    is_plate: bool,
    /// Where it is lapped with that of the next side and of the one before.
    laps: Vec<(f64, f64)>,
}

impl Run {
    /// The timber that a post or a brace meets here, and whether only half of it is there somewhere over the width of that one.
    fn host(&self, x: f64, half: f64) -> Option<(ElementId, bool)> {
        let hits = |from: f64, to: f64| from < x + half - EPS && x - half + EPS < to;
        let mut here = self.pieces.iter().filter(|(from, to, _)| hits(*from, *to));
        let first = here.next()?;
        let is_lapped = self.laps.iter().any(|(from, to)| hits(*from, *to));
        // In a splice the later piece lies on top.
        Some(match here.next_back() {
            Some(second) => (if self.is_plate { first.2 } else { second.2 }, true),
            None => (first.2, is_lapped),
        })
    }
}

/// What everything of one side is made with.
struct Shop<'a> {
    plan: &'a TimberwallPlan,
    own: &'a LaidSide,
    frame: Frame,
}

impl Shop<'_> {
    fn key(&self, part: &str) -> String {
        self.plan.key(self.own.side.number, part)
    }

    /// A timber whose section spans from `origin` along its own Y, into the wall, and its own Z.
    fn timber(
        &self,
        origin: DVec3,
        way: DVec3,
        high: f64,
        length: f64,
        names: Names,
    ) -> Result<Element, Message> {
        let axes = Frame::new(
            self.frame.point_to_world(origin),
            self.frame.vector_to_world(way),
            self.frame.vector_to_world(DVec3::Y),
        );
        let section = Section::Rect {
            width: self.plan.rules.thickness,
            height: high,
        };
        let element = Element::beam(axes.map_err(|_| unfit())?, section, length);
        let element = element.map_err(|error| Message::from(&error))?;
        Ok(self.named(element, names, &self.plan.rules.material))
    }

    fn named(&self, mut element: Element, [name, group]: Names, material: &str) -> Element {
        let language = self.plan.language;
        let say = |[en, de]: [&'static str; 2]| t(en, de).get(language).to_owned();
        let attributes = &mut element.attributes;
        attributes.name = say(name);
        attributes.group = self.plan.title(language);
        attributes.subgroup = say(group);
        material.clone_into(&mut attributes.material);
        element
    }

    /// Where a sill or a plate from `from` to `to` is spliced: the middles of posts from which no other timber is in the way.
    fn cuts(&self, (from, to): (f64, f64), is_plate: bool) -> Option<Vec<f64>> {
        let own = &self.plan.rules;
        let high = if is_plate {
            own.plate_height
        } else {
            own.sill_height
        };
        let Some(longest) = self
            .plan
            .longest
            .filter(|longest| to - from > *longest + EPS)
        else {
            return Some(Vec::new());
        };
        let struts = self.own.bays.iter().flat_map(|bay| {
            let crossed = bay.cross.iter().flatten().filter(|_| !is_plate);
            bay.brace.iter().chain(crossed)
        });
        let ends: Vec<(f64, f64)> = struts
            .map(|strut| {
                let x = if is_plate { strut.head } else { strut.foot };
                (x - strut.half, x + strut.half)
            })
            .collect();
        let half = self.plan.splice(high) / 2.0;
        let is_free = |post: &&Post| {
            let (low, end) = (post.middle() - half - BELOW, post.middle() + half + BELOW);
            let hits = |(a, b): (f64, f64)| a < end && low < b;
            let mut others = self.own.posts.iter().filter(|other| other != post);
            low > from + own.thickness
                && end < to - own.thickness
                && !ends.iter().any(|own| hits(*own))
                && !others.any(|other| hits((other.from, other.to)))
        };
        let posts: Vec<&Post> = self.own.posts.iter().filter(is_free).collect();
        let mut cuts = Vec::new();
        let mut start = from;
        while to - start > longest + EPS {
            // Behind the splice before it, if there is one.
            let from = if cuts.is_empty() {
                start
            } else {
                start + 2.0 * half + BELOW
            };
            let reach = |post: &&&Post| {
                post.middle() - half > from && post.middle() + half - start <= longest + EPS
            };
            let next = |is: PostIs| {
                let fit = posts.iter().filter(reach).filter(|post| post.is == is);
                fit.map(|post| post.middle()).reduce(f64::max)
            };
            let at = next(PostIs::Between).or_else(|| next(PostIs::Beside))?;
            cuts.push(at);
            start = at - half;
        }
        Some(cuts)
    }

    /// The sill or the plate between two places, in as many pieces as its length needs.
    fn run(
        &self,
        yard: &mut Yard,
        (from, to): (f64, f64),
        is_plate: bool,
        first: &str,
        notes: &mut Vec<Message>,
    ) -> Result<Vec<(f64, f64, ElementId)>, Message> {
        let own = &self.plan.rules;
        let (high, z, names, word) = if is_plate {
            let z = self.plan.height - own.plate_height;
            (own.plate_height, z, PLATE, "plate")
        } else {
            (own.sill_height, 0.0, SILL, "sill")
        };
        let splice = self.plan.splice(high);
        if let Some(longest) = self.plan.longest
            && to - from > longest + EPS
            && longest < 3.0 * splice
        {
            let ([en, de], [lap, stoss], [least, ab]) =
                (both(longest), both(splice), both(3.0 * splice));
            return Err(Message::new(
                format!(
                    "Timbers of {en} mm are too short: a splice takes {lap} mm for the tenon of the post above it, so they are at least {least} mm long."
                ),
                format!(
                    "Hölzer von {de} mm sind zu kurz: Ein Stoß braucht wegen des Zapfens im Stiel darüber {stoss} mm, sie sind also mindestens {ab} mm lang."
                ),
            ));
        }
        let cuts = self.cuts((from, to), is_plate).unwrap_or_else(|| {
            let [en, de] = both(to - from);
            let number = self.own.side.number;
            let (what, was) = if is_plate {
                ("plate", "Das Rähm")
            } else {
                ("sill", "Die Schwelle")
            };
            notes.push(Message::new(
                format!("The {what} of side {number} is {en} mm long and stays in one piece: no post has room for a splice at the right place."),
                format!("{was} von Seite {number} ist {de} mm lang und bleibt in einem Stück: An passender Stelle hat kein Stiel Platz für einen Stoß."),
            ));
            Vec::new()
        });
        let starts = std::iter::once(from).chain(cuts.iter().map(|cut| cut - splice / 2.0));
        let ends = cuts.iter().map(|cut| cut + splice / 2.0).chain([to]);
        let mut pieces = Vec::with_capacity(cuts.len() + 1);
        for (at, (start, end)) in starts.zip(ends).enumerate() {
            let timber = self.timber(
                DVec3::new(start, 0.0, z),
                DVec3::X,
                high,
                end - start,
                names,
            )?;
            let key = match at {
                0 => self.key(&format!("{word}/{first}")),
                _ => self.key(&format!("{word}/{first}.{}", at + 1)),
            };
            let id = yard.add(key.clone(), timber)?;
            if let Some((_, _, before)) = pieces.last() {
                let joint = JointParams::Splice(Splice {
                    first: *before,
                    first_end: End::End,
                    second: id,
                    second_end: End::Start,
                    open: Face::ZMax,
                    kind: SpliceKind::HalfLap,
                    length: splice,
                    clearance: 0.0,
                    step: None,
                    face_clearance: 0.0,
                    wedge: 0.0,
                });
                yard.join(format!("{key}/splice"), joint)?;
            }
            pieces.push((start, end, id));
        }
        Ok(pieces)
    }

    /// Joins one end of a timber that stands square on another one.
    fn tenon(
        &self,
        yard: &mut Yard,
        key: String,
        (guest, guest_end): (ElementId, End),
        (host, host_face, room): (ElementId, Face, f64),
        (width, offset_z): (f64, f64),
        (aside, spot): (f64, Message),
    ) -> Result<(), Message> {
        let own = &self.plan.rules;
        let length = own.tenon.min(room - BELOW).max(5.0);
        yard.is_shorter |= length < own.tenon;
        let id = yard.join(
            key.clone(),
            JointParams::Tenon(Tenon {
                guest,
                guest_end,
                host,
                host_face,
                thickness: own.tenon_thickness,
                width,
                length,
                offset_y: 0.0,
                offset_z,
                play: 0.0,
                direction: TenonDirection::Axis,
                shape: TenonShape::Square,
            }),
        )?;
        yard.tenons.push(Peg {
            key,
            id,
            frame: self.frame,
            aside,
            spot,
        });
        Ok(())
    }

    /// The post with its tenons into the sill and the plate.
    fn post(
        &self,
        yard: &mut Yard,
        post: &Post,
        sill: &Run,
        plate: &Run,
    ) -> Result<ElementId, Message> {
        let own = &self.plan.rules;
        let (low, high) = self.plan.heights();
        let wide = post.to - post.from;
        let names = if post.is == PostIs::End { CORNER } else { POST };
        // Its Z looks back along the wall.
        let origin = DVec3::new(post.to, 0.0, low);
        let timber = self.timber(origin, DVec3::Z, wide, high - low, names)?;
        let key = self.key(&format!("post/{}", post.name));
        let id = yard.add(key.clone(), timber)?;
        let x = post.middle();
        let [en, de] = both(x - self.own.side.lead);
        let number = self.own.side.number;
        let spot = Message::new(
            format!("post at {en} mm on side {number}"),
            format!("Stiel bei {de} mm auf Seite {number}"),
        );
        for (run, word, guest_end, face, thick) in [
            (sill, "foot", End::Start, Face::ZMax, own.sill_height),
            (plate, "head", End::End, Face::ZMin, own.plate_height),
        ] {
            // At the end of a timber the tenon keeps away from it.
            let is_end = |at: f64| run.pieces.iter().any(|(a, b, _)| *a == at || *b == at);
            let (width, aside) = if is_end(post.to) {
                let width = shortened(wide);
                (width, (wide - width) / 2.0 - BELOW)
            } else if is_end(post.from) {
                let width = shortened(wide);
                (width, BELOW - (wide - width) / 2.0)
            } else {
                (self.plan.post_tenon().min(wide), 0.0)
            };
            let Some((host, is_half)) = run.host(x - aside, width / 2.0) else {
                continue;
            };
            let room = if is_half { thick / 2.0 } else { thick };
            self.tenon(
                yard,
                format!("{key}/{word}"),
                (id, guest_end),
                (host, face, room),
                (width, aside),
                (0.0, spot.clone()),
            )?;
        }
        Ok(id)
    }

    /// The face and the depth of a post on the side of a bay.
    fn face_of(
        &self,
        posts: &[ElementId],
        at: usize,
        is_left: bool,
    ) -> Option<(ElementId, Face, f64)> {
        let (id, post) = (*posts.get(at)?, self.own.posts.get(at)?);
        let wide = post.to - post.from;
        Some(if post.is == PostIs::OfNeighbour {
            // That post looks along the other side.
            let face = if self.own.side.start == Edge::Inner {
                Face::YMin
            } else {
                Face::YMax
            };
            (id, face, wide)
        } else if is_left {
            (id, Face::ZMin, wide)
        } else {
            (id, Face::ZMax, wide)
        })
    }

    /// See [`Peg::aside`].
    fn pin_aside(&self, at: usize) -> f64 {
        match self.own.posts.get(at) {
            Some(post) if post.is == PostIs::OfNeighbour => 1.0,
            Some(post) if post.name == "end" && self.own.side.end != Edge::Free => -1.0,
            _ => 0.0,
        }
    }

    /// One rail between two places, joined to posts or cut to a brace.
    fn rail(
        &self,
        yard: &mut Yard,
        posts: &[ElementId],
        bay: &Bay,
        name: &str,
        (z, (from, to)): (f64, (f64, f64)),
        brace: Option<ElementId>,
    ) -> Result<ElementId, Message> {
        let high = self.plan.rules.rail_height;
        let origin = DVec3::new(from, 0.0, z);
        let timber = self.timber(origin, DVec3::X, high, to - from, RAIL)?;
        let key = self.key(&format!("rail/{name}"));
        let id = yard.add(key.clone(), timber)?;
        yard.bays.insert(key.clone(), bay.number);
        for (word, guest_end, is_post, is_left, at) in [
            ("left", End::Start, from == bay.from, true, bay.left),
            ("right", End::End, to == bay.to, false, bay.right),
        ] {
            let key = format!("{key}/{word}");
            if is_post {
                let host = self.face_of(posts, at, is_left).ok_or_else(unfit)?;
                let size = (share(high, 0.7), 0.0);
                let peg = (self.pin_aside(at), in_bay(bay.number));
                self.tenon(yard, key, (id, guest_end), host, size, peg)?;
            } else if let Some(host) = brace {
                // The Z of a brace looks to the left.
                let host_face = if is_left { Face::ZMin } else { Face::ZMax };
                let trim = JointParams::Trim(Trim {
                    guest: id,
                    guest_end,
                    host,
                    host_face,
                });
                yard.join(key, trim)?;
            }
        }
        Ok(id)
    }

    /// The tenon of a leaning timber, and whether it is shorter than wanted. Square to the other one it has the less wood for its
    /// width the longer it is, and with a level mortise the less of its end stays, so in a thin brace it gets shorter.
    fn leaning(
        &self,
        model: &Model,
        (guest, host): (ElementId, ElementId),
        room: f64,
    ) -> Result<(JointParams, bool), Refusal> {
        let own = &self.plan.rules;
        let least = THIN.min(own.brace_width / 2.0);
        let mut length = own.tenon.min(room - BELOW).max(5.0);
        loop {
            let options = TenonOptions {
                thickness: own.tenon_thickness,
                width: None,
                length: Some(length),
                direction: Some(own.tenon_direction),
                ..TenonOptions::default()
            };
            let made = tenon(model, guest, host, options);
            let fitted = made.as_ref().ok().and_then(|params| match params {
                JointParams::Tenon(tenon) => Some(model.built_tenon(tenon)),
                _ => None,
            });
            match fitted {
                Some(fitted) if fitted.width >= least - EPS => {
                    return Ok((JointParams::Tenon(fitted), length < own.tenon));
                }
                _ if length > SHORT + EPS => length = (length - 5.0).max(SHORT),
                Some(_) => return Err(IssueKind::TenonOutsideSection),
                None => return made.map(|params| (params, length < own.tenon)),
            }
        }
    }

    /// A leaning timber with its joints below and above.
    fn strut(
        &self,
        yard: &mut Yard,
        (bay, name): (usize, &str),
        strut: &Strut,
        hosts: [(ElementId, f64); 2],
    ) -> Result<ElementId, Message> {
        let own = &self.plan.rules;
        let low = DVec3::new(strut.foot, 0.0, strut.low);
        let high = DVec3::new(strut.head, 0.0, strut.high);
        let way = (high - low).normalize_or(DVec3::Z);
        let up = way.cross(DVec3::Y);
        let origin = low - up * (own.brace_width / 2.0);
        let length = low.distance(high);
        let timber = self.timber(origin, way, own.brace_width, length, BRACE)?;
        let key = self.key(name);
        let id = yard.add(key.clone(), timber)?;
        yard.bays.insert(key.clone(), bay);
        for ((host, room), word, guest_end, face) in [
            (hosts[0], "foot", End::Start, Face::ZMax),
            (hosts[1], "head", End::End, Face::ZMin),
        ] {
            let trial = [id, host].map(|id| yard.model.element(id).cloned());
            let [Some(guest), Some(timber)] = trial else {
                return Err(unfit());
            };
            // Only these two decide how the joint looks.
            let mut trial = Model::default();
            let of = |error| Message::from(&error);
            let a = trial.add_element(guest).map_err(of)?;
            let b = trial.add_element(timber).map_err(of)?;
            let place = |other: ElementId| if other == a { id } else { host };
            let key = format!("{key}/{word}");
            let made = if self.plan.stepped {
                let options = StepOptions {
                    kind: StepKind::Toe,
                    depth: None,
                    heel_depth: None,
                    gap: 0.0,
                    full_width: false,
                };
                step(&trial, a, b, options)
            } else {
                self.leaning(&trial, (a, b), room)
                    .inspect(|(_, is_shorter)| {
                        yard.is_shorter |= *is_shorter;
                    })
                    .map(|(params, _)| params)
            };
            match made {
                Ok(params) => {
                    let joint = yard.join(key.clone(), params.remapped(&place))?;
                    if !self.plan.stepped {
                        yard.tenons.push(Peg {
                            key,
                            id: joint,
                            frame: self.frame,
                            aside: 0.0,
                            spot: in_bay(bay),
                        });
                    }
                }
                Err(issue) => {
                    yard.loose.push(too_thin(&issue));
                    let trim = JointParams::Trim(Trim {
                        guest: id,
                        guest_end,
                        host,
                        host_face: face,
                    });
                    yard.join(key, trim)?;
                }
            }
        }
        Ok(id)
    }

    /// Rails, braces and crossed braces of a bay.
    fn bay(
        &self,
        yard: &mut Yard,
        bay: &Bay,
        posts: &[ElementId],
        (sill, plate): (&Run, &Run),
    ) -> Result<(), Message> {
        let own = &self.plan.rules;
        let left = self.own.posts.get(bay.left).ok_or_else(unfit)?;
        let whole = (bay.from, bay.to);
        let mut below = None;
        if let Some(hole) = &bay.hole {
            let rails = [("sill", hole.sill), ("head", hole.head)];
            for (word, z) in rails {
                let Some(z) = z else { continue };
                let name = format!("o{}/{word}", hole.number);
                let id = self.rail(yard, posts, bay, &name, (z, whole), None)?;
                if word == "sill" {
                    below = Some((id, hole.number));
                }
            }
        }
        let brace = match &bay.brace {
            Some(strut) => {
                let hosts = [
                    (sill, strut.foot, own.sill_height),
                    (plate, strut.head, own.plate_height),
                ];
                let [Some(foot), Some(head)] = hosts.map(|(run, x, high)| {
                    let (id, is_half) = run.host(x, strut.half)?;
                    Some((id, if is_half { high / 2.0 } else { high }))
                }) else {
                    return Err(unfit());
                };
                let name = format!("brace/{}", left.name);
                let id = self.strut(yard, (bay.number, &name), strut, [foot, head])?;
                Some((id, strut))
            }
            None => None,
        };
        for (row, z) in &bay.rows {
            let name = format!("{}/{row}", left.name);
            let Some((id, strut)) = brace else {
                self.rail(yard, posts, bay, &name, (*z, whole), None)?;
                continue;
            };
            let [a, b] = self.plan.beside_brace(bay, strut, *z);
            for (part, name) in [(a, name.clone()), (b, format!("{name}/b"))] {
                if let Some(part) = part {
                    self.rail(yard, posts, bay, &name, (*z, part), Some(id))?;
                }
            }
        }
        if let (Some(cross), Some((rail, number))) = (&bay.cross, below) {
            let mut made = Vec::with_capacity(2);
            for (at, strut) in cross.iter().enumerate() {
                let (id, is_half) = sill.host(strut.foot, strut.half).ok_or_else(unfit)?;
                let room = if is_half {
                    own.sill_height / 2.0
                } else {
                    own.sill_height
                };
                let name = format!("cross/o{number}/{}", at + 1);
                let hosts = [(id, room), (rail, own.rail_height)];
                made.push(self.strut(yard, (bay.number, &name), strut, hosts)?);
            }
            if let [first, second] = made[..] {
                let lap = JointParams::HalfLap(HalfLap {
                    first,
                    second,
                    ratio: 0.5,
                    clearance: 0.0,
                    opposite: false,
                    side_clearance: None,
                    back_cut: None,
                });
                yard.join(self.key(&format!("cross/o{number}/lap")), lap)?;
            }
        }
        Ok(())
    }

    /// What fills the fields of the side. It is there and weighs, but it is no timber to cut.
    fn fill(&self, yard: &mut Yard) -> Result<(), Message> {
        let Some(infill) = &self.plan.infill else {
            return Ok(());
        };
        let thickness = infill.thickness(self.plan.rules.thickness);
        let axes = Frame::new(
            self.frame
                .point_to_world(DVec3::Y * (infill.inset + thickness)),
            self.frame.vector_to_world(DVec3::X),
            self.frame.vector_to_world(DVec3::Z),
        );
        let axes = axes.map_err(|_| unfit())?;
        let mut count: BTreeMap<usize, usize> = BTreeMap::new();
        for field in self.plan.fields(self.own) {
            let bay = self.own.bays.iter().find(|bay| bay.number == field.bay);
            let left = bay.and_then(|bay| self.own.posts.get(bay.left));
            let left = left.ok_or_else(unfit)?;
            let number = count.entry(field.bay).or_default();
            *number += 1;
            let outline = Region::new(field.corners, Vec::new()).map_err(|_| unfit())?;
            let panel = Element::panel(axes, outline, thickness);
            let panel = panel.map_err(|error| Message::from(&error))?;
            let mut panel = self.named(panel, FILL, &infill.material);
            panel.role = Role::Auxiliary;
            panel.is_bought = true;
            let key = self.key(&format!("fill/{}/{number}", left.name));
            yard.add(key, panel)?;
        }
        Ok(())
    }
}

/// Why a brace gets no tenon. One that is too thin for a level mortise may take a square one, and that is said too.
fn too_thin(issue: &IssueKind) -> Message {
    let mut why = Message::from(issue);
    if matches!(issue, IssueKind::TenonTooDeep { .. }) {
        why.en += ". Timbers as thin as this take “tenon_direction=square”.";
        why.de += " Für so dünne Hölzer gibt es „zapfenrichtung=rechtwinklig“.";
    }
    why
}

fn in_bay(number: usize) -> Message {
    Message::new(format!("bay {number}"), format!("Feld {number}"))
}

/// The width of a tenon at the end of its host.
fn shortened(wide: f64) -> f64 {
    let width = wide - FROM_END - BELOW;
    if width >= wide / 2.0 {
        width
    } else {
        wide / 2.0
    }
}

impl TimberwallPlan {
    pub fn build(&self) -> Result<Built, Message> {
        let words = self.infill.iter().map(|own| own.material.as_str());
        if !words.chain([self.name.as_str()]).all(is_word) {
            return Err(unfit());
        }
        let Laid { sides, mut notes } = self.lay()?;
        let mut yard = Yard::default();
        let mut shops = Vec::with_capacity(sides.len());
        for own in &sides {
            let along = own.side.along;
            let frame = Frame::new(
                own.side.origin.extend(self.base),
                along.extend(0.0),
                along.perp().extend(0.0),
            );
            let frame = frame.map_err(|_| unfit())?;
            shops.push(Shop {
                plan: self,
                own,
                frame,
            });
        }
        // Sills and plates come first, because a post of a corner stands in those of its side.
        let mut runs = Vec::with_capacity(shops.len());
        for shop in &shops {
            let mut sill = Vec::new();
            for (at, piece) in shop.own.sills.iter().enumerate() {
                let door = |hole: &&Bay| hole.to <= piece.0 + 1.0 && hole.hole.is_some();
                let door = shop
                    .own
                    .bays
                    .iter()
                    .rev()
                    .find(door)
                    .and_then(|bay| bay.hole);
                let first = match door.filter(|_| at > 0) {
                    Some(hole) => format!("o{}", hole.number),
                    None => "start".to_owned(),
                };
                sill.extend(shop.run(&mut yard, *piece, false, &first, &mut notes)?);
            }
            let whole = (0.0, shop.own.side.run);
            let plate = shop.run(&mut yard, whole, true, "start", &mut notes)?;
            let (side, thick) = (&shop.own.side, self.rules.thickness);
            let mut laps = Vec::new();
            if side.start != Edge::Free {
                laps.push((0.0, thick));
            }
            if side.end != Edge::Free {
                laps.push((side.run - thick, side.run));
            }
            let run = |pieces, is_plate| Run {
                pieces,
                is_plate,
                laps: laps.clone(),
            };
            runs.push((run(sill, false), run(plate, true)));
        }
        self.lap(&mut yard, &shops, &runs)?;
        let mut posts: Vec<Vec<Option<ElementId>>> = Vec::with_capacity(shops.len());
        for (shop, (sill, plate)) in shops.iter().zip(&runs) {
            let mut own = Vec::with_capacity(shop.own.posts.len());
            for post in &shop.own.posts {
                own.push(if post.is == PostIs::OfNeighbour {
                    None
                } else {
                    Some(shop.post(&mut yard, post, sill, plate)?)
                });
            }
            posts.push(own);
        }
        let count = shops.len();
        for (at, (shop, (sill, plate))) in shops.iter().zip(&runs).enumerate() {
            let before = posts.get((at + count - 1) % count);
            let corner = before.and_then(|own| own.last().copied().flatten());
            let own = posts.get(at).into_iter().flatten();
            let own = own.map(|post| post.or(corner));
            let own = own.collect::<Option<Vec<_>>>().ok_or_else(unfit)?;
            for bay in &shop.own.bays {
                shop.bay(&mut yard, bay, &own, (sill, plate))?;
            }
            shop.fill(&mut yard)?;
        }
        self.part(&mut yard, &mut notes)?;
        self.drill(&mut yard, &mut notes)?;
        if let Some(why) = yard.loose.first() {
            let count = yard.loose.len();
            notes.push(Message::new(
                format!("{count} ends of braces have no joint, they are only cut to fit: {}", why.en),
                format!("{count} Strebenenden haben keine Verbindung und sind nur passend geschnitten: {}", why.de),
            ));
        }
        finish(&yard, notes)
    }

    /// Half laps of the sills and the plates at the corners. The post of the corner belongs to the side that ends there, and so its
    /// sill lies on top and its plate below.
    fn lap(&self, yard: &mut Yard, shops: &[Shop<'_>], runs: &[(Run, Run)]) -> Result<(), Message> {
        let count = shops.len();
        for (at, shop) in shops.iter().enumerate() {
            let end = shop.own.side.end;
            let (Some(own), Some(next)) = (runs.get(at), runs.get((at + 1) % count)) else {
                continue;
            };
            if end == Edge::Free {
                continue;
            }
            for (a, b, word) in [(&own.0, &next.0, "sill"), (&own.1, &next.1, "plate")] {
                let (Some((_, _, first)), Some((_, _, second))) =
                    (a.pieces.last(), b.pieces.first())
                else {
                    continue;
                };
                let is_plate = word == "plate";
                let lap = JointParams::HalfLap(HalfLap {
                    first: *first,
                    second: *second,
                    ratio: 0.5,
                    clearance: 0.0,
                    opposite: (end == Edge::Outer) != is_plate,
                    side_clearance: None,
                    back_cut: None,
                });
                yard.join(shop.key(&format!("{word}/lap")), lap)?;
            }
        }
        Ok(())
    }

    /// Makes tenons shorter that would run into each other.
    fn part(&self, yard: &mut Yard, notes: &mut Vec<Message>) -> Result<(), Message> {
        let fresh: BTreeSet<JointId> = yard.tenons.iter().map(|peg| peg.id).collect();
        let hosts: BTreeSet<ElementId> = fresh
            .iter()
            .filter_map(|id| match &yard.model.joint(*id)?.params {
                JointParams::Tenon(own) => Some(own.host),
                _ => None,
            })
            .collect();
        let mut meets = false;
        for host in hosts {
            let done = yard.model.part_tenons(host, &fresh);
            if let Some(done) = done.map_err(|error| Message::from(&error))? {
                yard.is_shorter = true;
                if !done.is_apart {
                    let own = yard.parts.iter().find(|(_, id)| *id == host);
                    if own.is_some_and(|(key, _)| key.contains("/post/")) {
                        return Err(self.too_narrow(&yard.model, host));
                    }
                    meets = true;
                }
            }
        }
        if yard.is_shorter {
            let [en, de] = both(self.rules.tenon);
            notes.push(Message::new(
                format!("Some tenons are shorter than {en} mm, because their timbers are too small for them or two would meet."),
                format!("Einige Zapfen sind kürzer als {de} mm, weil ihre Hölzer dafür zu klein sind oder sich zwei treffen würden."),
            ));
        }
        if meets {
            notes.push(Message::new(
                "In some timbers the tenons still run into each other, however short. Leave more room between them or take shorter tenons.",
                "In einigen Hölzern treffen sich die Zapfen auch gekürzt noch. Lass mehr Platz zwischen ihnen oder nimm kürzere Zapfen.",
            ));
        }
        Ok(())
    }

    /// Why the tenons of rails do not go into a post from two sides.
    fn too_narrow(&self, model: &Model, post: ElementId) -> Message {
        let own = &self.rules;
        let tenon = own.tenon.min(SHORT);
        let is_corner = model.joints().any(|joint| match &joint.params {
            JointParams::Tenon(own) => {
                own.host == post && matches!(own.host_face, Face::YMin | Face::YMax)
            }
            _ => false,
        });
        if is_corner {
            // There the tenons are square to each other, both in the middle of their walls.
            let least = tenon + BETWEEN + f64::midpoint(own.thickness, own.tenon_thickness);
            let ([en, de], [least, ab]) = (both(own.corner_width), both(least));
            Message::new(
                format!(
                    "Corner posts of {en} mm are too narrow: the tenons of the rails of both sides would meet in them. They are at least {least} mm wide."
                ),
                format!(
                    "Eckstiele von {de} mm sind zu schmal: Darin träfen sich die Zapfen der Riegel beider Seiten. Sie sind mindestens {ab} mm breit."
                ),
            )
        } else {
            let least = 2.0 * tenon + BETWEEN;
            let ([en, de], [least, ab]) = (both(own.post_width), both(least));
            Message::new(
                format!(
                    "Posts of {en} mm are too narrow: the tenons of the rails on both sides would meet in them. They are at least {least} mm wide."
                ),
                format!(
                    "Stiele von {de} mm sind zu schmal: Darin träfen sich die Zapfen der Riegel von beiden Seiten. Sie sind mindestens {ab} mm breit."
                ),
            )
        }
    }

    /// A hole for a wooden pin through each tenon. As much wood as it is wide stays between it and the nose of the tenon, the edges
    /// of both timbers and every other pin; where the middle of the tenon does not give that it goes aside, and where nothing does
    /// it is left out. It is given in the guest, so it moves with it.
    fn drill(&self, yard: &mut Yard, notes: &mut Vec<Message>) -> Result<(), Message> {
        let size = self.rules.pins;
        if size <= 0.0 {
            return Ok(());
        }
        let sizes = [
            Some(size),
            self.rules.thinner_pins.filter(|own| *own < size),
        ];
        let mut thinner = 0;
        let pegs = std::mem::take(&mut yard.tenons);
        let mut bodies: Vec<Option<Body>> = Vec::with_capacity(pegs.len());
        let mut hosted: BTreeMap<ElementId, Vec<usize>> = BTreeMap::new();
        for (at, peg) in pegs.iter().enumerate() {
            let joint = yard.model.joint(peg.id).ok_or_else(unfit)?;
            let body = match &joint.params {
                JointParams::Tenon(own) => Body::of(&yard.model, own),
                _ => None,
            };
            if let Some(body) = &body {
                hosted.entry(body.host).or_default().push(at);
            }
            bodies.push(body);
        }
        let mut pins: Vec<Pin> = Vec::new();
        let mut through: BTreeMap<ElementId, Vec<usize>> = BTreeMap::new();
        let mut without: Vec<&Message> = Vec::new();
        let mut holes = Vec::new();
        for (at, (peg, body)) in pegs.iter().zip(&bodies).enumerate() {
            let Some(body) = body else { continue };
            let timbers = [body.guest, body.host].map(|id| yard.model.element(id));
            let [Some(guest), Some(host)] = timbers else {
                return Err(unfit());
            };
            let axis = peg.frame.vector_to_world(DVec3::Y);
            let others = hosted.get(&body.host).into_iter().flatten();
            let others: Vec<&Body> = others
                .filter(|other| **other != at)
                .filter_map(|other| bodies.get(*other)?.as_ref())
                .collect();
            let there: BTreeSet<usize> = [body.guest, body.host]
                .iter()
                .filter_map(|id| through.get(id))
                .flatten()
                .copied()
                .collect();
            let there: Vec<&Pin> = there.iter().filter_map(|pin| pins.get(*pin)).collect();
            let of_size = |size: f64| {
                let wood = 1.5 * size;
                body.places(size, peg.aside).into_iter().find_map(|place| {
                    let pin = Pin::through(host, place, axis, size)?;
                    let fits = has_wood(guest, place, axis, wood, false)
                        && has_wood(host, place, axis, wood, true)
                        && others.iter().all(|other| {
                            other.clear_of(place, axis) >= size / 2.0 + BETWEEN / 2.0 - EPS
                        })
                        && there.iter().all(|other| pin.is_apart(other));
                    fits.then_some((place, pin))
                })
            };
            let found = sizes.into_iter().flatten().find_map(of_size);
            let Some((place, pin)) = found else {
                if !without.contains(&&peg.spot) {
                    without.push(&peg.spot);
                }
                continue;
            };
            for id in [body.guest, body.host] {
                through.entry(id).or_default().push(pins.len());
            }
            let own = pin.size;
            thinner += usize::from(own < size);
            pins.push(pin);
            // From before the outer face.
            let out = peg.frame.point_to_local(place).y + 10.0;
            let start = guest.frame.point_to_local(place - axis * out);
            let bore = Fastener {
                elements: vec![body.guest, body.host],
                axes: Axes {
                    start,
                    direction: guest.frame.vector_to_local(axis),
                    reach: None,
                    step: DVec3::X,
                    count: 1,
                    row_step: DVec3::Z,
                    rows: 1,
                    slot: None,
                },
                parts: FastenerParts::new(FastenerKind::Peg, own),
                least: 2,
                limited: true,
            };
            holes.push((format!("{}/pin", peg.key), bore));
        }
        for (key, bore) in holes {
            yard.join(key, JointParams::Fastener(Box::new(bore)))?;
        }
        if thinner > 0 {
            notes.push(thinner_note(thinner));
        }
        if !without.is_empty() {
            let say = |of: fn(&Message) -> &str, more: &str| {
                let named = without
                    .iter()
                    .take(MOST_NAMED)
                    .map(|spot| of(spot).to_owned());
                let mut named: Vec<String> = named.collect();
                if without.len() > MOST_NAMED {
                    named.push(format!("{} {more}", without.len() - MOST_NAMED));
                }
                named.join(", ")
            };
            let en = say(|spot| &spot.en, "more places");
            let de = say(|spot| &spot.de, "weitere Stellen");
            notes.push(Message::new(
                format!("Holes for pins are missing where less wood than their own diameter would stay around them: {en}. Thinner pins or longer tenons help."),
                format!("Holznagel-Bohrungen fehlen, wo um sie herum weniger Holz bliebe, als sie dick sind: {de}. Dünnere Nägel oder längere Zapfen helfen."),
            ));
        }
        Ok(())
    }
}

/// Reads the parts and joints out of the scratch model.
fn finish(yard: &Yard, notes: Vec<Message>) -> Result<Built, Message> {
    let mut built = Built {
        said_once: notes,
        bays: Some(yard.bays.clone()),
        ..Built::default()
    };
    let mut at: BTreeMap<ElementId, ElementId> = BTreeMap::new();
    // What is changed by hand on a timber counts from the middle of its own beginning, so it goes along when the timber gets
    // another place, and a thicker one stays in the middle.
    let hold = DVec2::splat(0.5);
    for (index, (key, id)) in yard.parts.iter().enumerate() {
        let element = yard.model.element(*id).ok_or_else(unfit)?.clone();
        at.insert(*id, ElementId(index as u64));
        let anchor = held(&element.frame, &element.kind, hold).map_err(|_| unfit())?;
        built.parts.push(BuiltPart {
            key: key.clone(),
            element,
            anchor,
            hold,
            run: None,
        });
    }
    let place = |id: ElementId| at.get(&id).copied().unwrap_or(id);
    for (key, id) in &yard.joints {
        let joint = yard.model.joint(*id).ok_or_else(unfit)?;
        built.joints.push(BuiltJoint {
            key: key.clone(),
            params: joint.params.remapped(&place),
        });
    }
    Ok(built)
}
