//! The timbers of a roof and the joints between them, as plain data.

use frato_geom::{DVec2, DVec3, Frame, Plane};

use crate::division::{Joint, JointName};
use crate::dormers::Dormer;
use crate::error::{Gap, Hand, Note, Result};
use crate::meeting::{Abutment, Cover, check_holes};
use crate::openings::{Opening, holes};
use crate::roof::Roof;
use crate::rules::{FramingRules, Section};

/// The trade name of a timber.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    WallPlate,
    MiddlePurlin,
    RidgePurlin,
    RidgeBoard,
    HipRafter,
    /// Between a lower and a higher ridge.
    RidgeHipRafter,
    ValleyRafter,
    /// From the eaves to the ridge, the break, the wall or the verge.
    Rafter,
    /// Ends at a hip rafter.
    HipJack,
    /// Starts at a valley rafter.
    ValleyJack,
    /// Between a valley and a hip rafter.
    CrippleJack,
    CollarTie,
    /// Above and below an opening, between the rafters that run through beside it.
    Header,
    /// Between the headers, at the side of an opening.
    SideRafter,
    /// Under the roof of a dormer.
    DormerRafter,
    /// Flat on the rafters of a main roof, under the jack rafters of a side roof.
    ValleyBoard,
    /// Beside the rafter under the cheek of a dormer, where that does not carry the layers any more.
    Packing,
    /// Of the gable over the header behind a dormer with a ridge: on the header, under the rafters and between both.
    BackSill,
    BackPlate,
    BackStud,
}

impl Role {
    /// Whether it belongs to the gable over the header behind a dormer.
    pub fn is_back(self) -> bool {
        matches!(self, Self::BackSill | Self::BackPlate | Self::BackStud)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::WallPlate => "wall plate",
            Self::MiddlePurlin => "middle purlin",
            Self::RidgePurlin => "ridge purlin",
            Self::RidgeBoard => "ridge board",
            Self::HipRafter => "hip rafter",
            Self::RidgeHipRafter => "hip rafter between ridges",
            Self::ValleyRafter => "valley rafter",
            Self::Rafter => "rafter",
            Self::HipJack => "hip jack rafter",
            Self::ValleyJack => "valley jack rafter",
            Self::CrippleJack => "cripple jack rafter",
            Self::CollarTie => "collar tie",
            Self::Header => "header",
            Self::SideRafter => "side rafter",
            Self::DormerRafter => "dormer rafter",
            Self::ValleyBoard => "valley board",
            Self::Packing => "packing",
            Self::BackSill => "bottom plate",
            Self::BackPlate => "top plate",
            Self::BackStud => "stud",
        }
    }

    pub fn german(self) -> &'static str {
        match self {
            Self::WallPlate => "Fußpfette",
            Self::MiddlePurlin => "Mittelpfette",
            Self::RidgePurlin => "Firstpfette",
            Self::RidgeBoard => "Firstbohle",
            Self::HipRafter => "Gratsparren",
            Self::RidgeHipRafter => "Verfallgratsparren",
            Self::ValleyRafter => "Kehlsparren",
            Self::Rafter => "Sparren",
            Self::HipJack => "Gratschifter",
            Self::ValleyJack => "Kehlschifter",
            Self::CrippleJack => "Doppelschifter",
            Self::CollarTie => "Kehlbalken",
            Self::Header => "Wechsel",
            Self::SideRafter => "Hilfssparren",
            Self::DormerRafter => "Gaubensparren",
            Self::ValleyBoard => "Kehlbohle",
            Self::Packing => "Beiholz",
            Self::BackSill => "Schwelle",
            Self::BackPlate => "Rähm",
            Self::BackStud => "Ständer",
        }
    }

    /// True for the timbers that reach up to the roof surface.
    pub fn carries_roof(self) -> bool {
        !matches!(
            self,
            Self::WallPlate
                | Self::MiddlePurlin
                | Self::RidgePurlin
                | Self::CollarTie
                | Self::ValleyBoard
                | Self::BackSill
                | Self::BackPlate
                | Self::BackStud
        )
    }
}

/// What a timber is, whatever its size and its place. The same timber keeps its key when pitch,
/// overhang, spacing or the length of the house change; no two timbers of a roof share one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Key {
    pub what: What,
    /// The side its surface rises from; under a line between two surfaces the lower number.
    pub side: Slope,
    /// The side of the second surface.
    pub other: Option<Slope>,
    /// 0 but for further timbers of the same kind at the same sides, for example where a surface ends
    /// at an inner corner and goes on behind it.
    pub piece: u32,
    /// The dormer whose own roof it belongs to; the sides are those of that roof.
    pub dormer: Option<u32>,
}

/// The number of a side, and which part of its slope: 0 below the first break.
pub type Slope = (usize, usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum What {
    Plate,
    /// By its place in [`FramingRules::middle_purlins`].
    MiddlePurlin(u32),
    /// Under the line where the pitch changes.
    BreakPurlin,
    RidgePurlin,
    RidgeBoard,
    Hip,
    Valley,
    /// Where the surface ends at another roof.
    ValleyBoard,
    Rafter(Row),
    /// What is left of a rafter above an opening.
    RafterAbove(Row, Gap),
    CollarTie(Row),
    PairedTie(Row, Hand),
    /// Around an opening, or of a dormer.
    Opening(Gap, OpeningPart),
    /// Of the gable over the header behind a dormer.
    Back(BackPart),
}

/// A timber of the gable that closes the roof of a dormer over the header behind it. Left and right are as one sees them
/// from outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BackPart {
    Sill,
    PlateLeft,
    PlateRight,
    /// Level, between the hips.
    PlateAbove,
    /// Counted from the left, beginning with 1.
    Stud(u32),
}

impl BackPart {
    fn key(self) -> String {
        match self {
            Self::Sill => "sill".to_owned(),
            Self::PlateLeft => "plate-left".to_owned(),
            Self::PlateRight => "plate-right".to_owned(),
            Self::PlateAbove => "plate-above".to_owned(),
            Self::Stud(number) => format!("stud-{number}"),
        }
    }
}

/// A timber at an opening. Left and right are as one sees them from outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OpeningPart {
    /// The second rafter beside the one that carries the headers, or the one under the cheek of a dormer.
    TrimmerLeft,
    TrimmerRight,
    /// The outer one of two rafters under a cheek.
    SecondLeft,
    SecondRight,
    /// One more outside of them, under what is on the outside of a cheek.
    ThirdLeft,
    ThirdRight,
    /// Beside the outer one, along the cheek.
    PackingLeft,
    PackingRight,
    HeaderBelow,
    HeaderAbove,
    /// The outer one of two headers.
    SecondBelow,
    SecondAbove,
    SideLeft,
    SideRight,
    /// Of a dormer, counted from the left, beginning with 1.
    Rafter(u32),
}

impl OpeningPart {
    fn key(self) -> String {
        let word = match self {
            Self::TrimmerLeft => "trimmer-left",
            Self::TrimmerRight => "trimmer-right",
            Self::SecondLeft => "trimmer-leftb",
            Self::SecondRight => "trimmer-rightb",
            Self::ThirdLeft => "trimmer-leftc",
            Self::ThirdRight => "trimmer-rightc",
            Self::PackingLeft => "packing-left",
            Self::PackingRight => "packing-right",
            Self::HeaderBelow => "header-below",
            Self::HeaderAbove => "header-above",
            Self::SecondBelow => "header-belowb",
            Self::SecondAbove => "header-aboveb",
            Self::SideLeft => "side-left",
            Self::SideRight => "side-right",
            Self::Rafter(number) => return format!("rafter-{number}"),
        };
        word.to_owned()
    }
}

/// Which rafter of a slope. They are counted along the eaves with the house on the left, all slopes at
/// one ridge from the end of the one with the lowest side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Row {
    /// At the verge of this side, or at the wall that goes on upwards there.
    Verge(usize),
    /// Any other rafter with a place of its own, mostly at the end of a hipped ridge.
    Fixed(u32),
    /// Between those of both kinds: after how many of them, and the number from there on, beginning
    /// with 1.
    Between(u32, u32),
    /// Over the header behind a dormer that is lined inside.
    Header,
    /// At a joint between two elements: on one side of it, or in its middle. Left is where the counting
    /// begins.
    Joint(JointName, Option<Hand>),
}

impl Key {
    /// The key as text, for example `s1/rafter/1.4`, `s1-2/hip`, or `d1/s2/rafter/1.4` on a dormer. `number`
    /// gives the name of a side of the roof; those of a dormer are counted from 1.
    pub fn text(&self, number: impl Fn(usize) -> u32) -> String {
        let number = |side: usize| match self.dormer {
            Some(_) => u32::try_from(side).map_or(0, |side| side + 1),
            None => number(side),
        };
        let slope = |(side, band): Slope| match band {
            0 => number(side).to_string(),
            _ => format!("{}.{band}", number(side)),
        };
        let row = |row: Row| match row {
            Row::Verge(side) => format!("g{}", number(side)),
            Row::Fixed(n) => format!("f{n}"),
            Row::Between(after, n) => format!("{after}.{n}"),
            Row::Header => "header".to_owned(),
            Row::Joint(joint, None) => joint.to_string(),
            Row::Joint(joint, Some(hand)) => format!("{joint}-{}", hand.name()),
        };
        let what = match self.what {
            What::Plate => "plate".to_owned(),
            What::MiddlePurlin(place) => format!("purlin/{place}"),
            What::BreakPurlin => "break".to_owned(),
            What::RidgePurlin => "ridge".to_owned(),
            What::RidgeBoard => "board".to_owned(),
            What::Hip => "hip".to_owned(),
            What::Valley => "valley".to_owned(),
            What::ValleyBoard => "valley-board".to_owned(),
            What::Rafter(place) => format!("rafter/{}", row(place)),
            What::RafterAbove(place, gap) => format!("rafter/{}/{}", row(place), gap.key()),
            What::Opening(gap, part) => format!("{}/{}", gap.key(), part.key()),
            What::Back(part) => part.key(),
            What::CollarTie(place) => format!("tie/{}", row(place)),
            What::PairedTie(place, hand) => format!("tie/{}/{}", row(place), hand.name()),
        };
        let other = self
            .other
            .map(|other| format!("-{}", slope(other)))
            .unwrap_or_default();
        let piece = match self.piece {
            0 => String::new(),
            n => format!("+{n}"),
        };
        let dormer = self.dormer.map(|dormer| format!("d{dormer}/"));
        let dormer = dormer.unwrap_or_default();
        format!("{dormer}s{}{other}/{what}{piece}", slope(self.side))
    }
}

/// A timber as a square-ended blank: the shortest one the finished timber can be cut from. The joints
/// cut it and never make it longer.
#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub key: Key,
    pub role: Role,
    /// Origin at the start reference corner, X along the length, Y across the width, Z up the height.
    /// Rafters start at the bottom.
    pub frame: Frame,
    pub section: Section,
    pub length: f64,
    /// The roof surface it belongs to, by index.
    pub surface: usize,
    /// The second one, for timbers under a hip, a valley or a ridge, and for collar ties.
    pub other_surface: Option<usize>,
}

/// An end of a member: `Start` at local X = 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Start,
    End,
}

/// A side of a member by its local normal: `YMin` at Y = 0, `ZMax` at Z = height, and so on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Face {
    YMin,
    YMax,
    ZMin,
    ZMax,
}

/// What a plane cut is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutReason {
    Eaves,
    Ridge,
    Break,
    Verge,
    Wall,
    /// Against a hip or valley rafter.
    Jack,
    /// Where several hip, valley or common rafters meet.
    Junction,
    /// The bevel on the top of a hip rafter, or of a rafter that reaches over the hip.
    Backing,
    /// Where two purlins meet at an angle.
    Mitre,
    /// Beside an opening.
    Opening,
    /// On the surface of a main roof, or on the boards there.
    Roof,
}

impl CutReason {
    pub fn name(self) -> &'static str {
        match self {
            Self::Eaves => "eaves cut",
            Self::Ridge => "ridge cut",
            Self::Break => "cut at the break",
            Self::Verge => "cut at the verge",
            Self::Wall => "cut at the wall",
            Self::Jack => "jack rafter cut",
            Self::Junction => "cut at the junction",
            Self::Backing => "backing",
            Self::Mitre => "mitre",
            Self::Opening => "cut at the opening",
            Self::Roof => "cut at the main roof",
        }
    }

    pub fn german(self) -> &'static str {
        match self {
            Self::Eaves => "Traufschnitt",
            Self::Ridge => "Firstschnitt",
            Self::Break => "Schnitt am Knick",
            Self::Verge => "Schnitt am Ortgang",
            Self::Wall => "Schnitt an der Wand",
            Self::Jack => "Schifterschnitt",
            Self::Junction => "Schnitt am Anfallspunkt",
            Self::Backing => "Abgratung",
            Self::Mitre => "Gehrung",
            Self::Opening => "Schnitt am Wechsel",
            Self::Roof => "Schnitt am Hauptdach",
        }
    }
}

/// A joint between members, which are named by their index.
#[derive(Debug, Clone, PartialEq)]
pub enum Connection {
    /// The rafter loses what lies below the `seat` and behind the `heel`, both faces of the purlin.
    /// `depth` is measured square to the underside of the rafter.
    Birdsmouth {
        rafter: usize,
        purlin: usize,
        seat: Face,
        heel: Face,
        depth: f64,
    },
    /// Two rafters lean against each other.
    RidgePair {
        first: usize,
        first_end: End,
        second: usize,
        second_end: End,
    },
    /// The end of the guest is cut flush with a side of the host.
    Trim {
        guest: usize,
        guest_end: End,
        host: usize,
        host_face: Face,
    },
    /// A plane in the world; the side its normal points to goes.
    PlaneCut {
        member: usize,
        plane: Plane,
        reason: CutReason,
    },
    /// The host loses the shape of the guests: a hip or valley rafter over purlins, a rafter over a
    /// purlin of the next surface, a header over the purlin under it.
    Notch { host: usize, guests: Vec<usize> },
    /// What projects under the meeting of two wall plates. In the member's frame,
    /// the normals point into the corner to remove.
    HipFoot { member: usize, sides: [Plane; 3] },
    /// Two purlins cross at a corner, each cut to half its height.
    Lap { first: usize, second: usize },
}

impl Connection {
    /// The members it joins or cuts.
    pub fn members(&self) -> Vec<usize> {
        match self {
            Self::Birdsmouth { rafter, purlin, .. } => vec![*rafter, *purlin],
            Self::RidgePair { first, second, .. } | Self::Lap { first, second } => {
                vec![*first, *second]
            }
            Self::Trim { guest, host, .. } => vec![*guest, *host],
            Self::PlaneCut { member, .. } | Self::HipFoot { member, .. } => vec![*member],
            Self::Notch { host, guests } => {
                let mut all = vec![*host];
                all.extend(guests);
                all
            }
        }
    }
}

/// A complete station. Board and host keys survive the shortening and removal of other members.
#[derive(Debug, Clone, PartialEq)]
pub struct TieSite {
    pub key: Key,
    pub station: usize,
    pub boards: Vec<Key>,
    pub hosts: [Key; 2],
    pub direction: DVec3,
    /// Lower bolt first, through the middle of the rafter.
    pub axes: [Vec<DVec3>; 2],
}

/// Contact at an opening, even when the end of the blank is already square.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrimmerEnd {
    pub guest: usize,
    pub end: End,
    pub host: usize,
    pub face: Face,
    pub gap: Gap,
}

/// All timbers of a roof.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Framing {
    pub members: Vec<Member>,
    /// Common design underside on purlins, even if all stations were omitted.
    pub tie_level: Option<f64>,
    pub tie_sites: Vec<TieSite>,
    pub trimmer_ends: Vec<TrimmerEnd>,
    pub connections: Vec<Connection>,
    pub notes: Vec<Note>,
}

/// What there is in a roof and beside it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Around<'a> {
    pub openings: &'a [Opening],
    /// Of a dormer the timbers are what belongs to the roof, and its rafters: its walls are made elsewhere.
    pub dormers: &'a [Dormer],
    /// Where it ends at main roofs. The surfaces are those of the roof that runs on under them
    /// ([`crate::RoofPlan::running_on`]).
    pub abutments: &'a [Abutment],
    /// The side roofs that end at it. The surfaces are whole.
    pub covers: &'a [Cover],
    /// Where it is taken apart into elements; none if it stays as it is.
    pub joints: Option<&'a [Joint]>,
    /// A place where rafters have to stand, and the direction along the eaves of their surfaces.
    pub rafter_at: Option<(DVec2, DVec2)>,
}

/// Puts timbers under the surfaces of a roof.
pub fn frame(roof: &Roof, rules: &FramingRules) -> Result<Framing> {
    frame_around(roof, rules, &Around::default())
}

/// Puts timbers under the surfaces of a roof around what is in it and beside it.
pub fn frame_around(roof: &Roof, rules: &FramingRules, around: &Around) -> Result<Framing> {
    rules.check()?;
    // Near the origin the numbers are exact, wherever the house stands.
    let corner = roof.edges.iter().flatten().next().copied();
    let base = corner.unwrap_or_default().extend(0.0);
    let local = roof.moved(-base);
    let mut openings = around.openings.to_vec();
    for opening in &mut openings {
        opening.middle -= base.truncate();
    }
    let mut dormers = around.dormers.to_vec();
    for dormer in &mut dormers {
        dormer.place -= base.truncate();
    }
    let abutments = around
        .abutments
        .iter()
        .map(|abutment| abutment.moved(-base));
    let abutments: Vec<Abutment> = abutments.collect();
    let covers = around.covers.iter();
    let covers: Vec<Cover> = covers.map(|c| c.moved(-base)).collect();
    let mut joints = around.joints.unwrap_or_default().to_vec();
    for joint in &mut joints {
        joint.at -= base.truncate();
    }
    abutments.iter().try_for_each(Abutment::check)?;
    covers.iter().try_for_each(Cover::check)?;
    let holes = holes(&local, rules, &openings, &dormers)?;
    check_holes(&local, &holes, &abutments, &covers)?;
    let ends = (abutments.as_slice(), covers.as_slice());
    let kept = around.rafter_at;
    let kept = kept.map(|(place, along)| (place - base.truncate(), along));
    let mut framing = crate::timbers::build(&local, rules, holes.clone(), ends, &joints, kept)?;
    for hole in &holes {
        if let Some((dormer, shape)) = &hole.dormer
            && let Some(surface) = local.surfaces.get(hole.surface)
            && let Some(own) = dormer.side_roof(surface, shape, rules)?
        {
            let mut timbers = own.framing()?;
            let count = own.hanging_jacks(&timbers);
            if count > 0 {
                let dormer = dormer.id;
                timbers.notes.push(Note::HangingJacks { dormer, count });
            }
            framing.append(timbers, dormer.id, hole.surface)?;
        }
    }
    let back = |frame: &Frame| Frame::new(frame.origin() + base, frame.x(), frame.y());
    for member in &mut framing.members {
        member.frame = back(&member.frame)?;
    }
    for site in &mut framing.tie_sites {
        for pin in site.axes.iter_mut().flatten() {
            *pin += base;
        }
    }
    for connection in &mut framing.connections {
        if let Connection::PlaneCut { plane, .. } = connection {
            *plane = Plane::new(plane.origin() + base, plane.normal())?;
        }
    }
    Ok(framing)
}

impl Member {
    /// The end of the axis, in the middle of the section.
    pub fn axis(&self, end: End) -> DVec3 {
        let x = match end {
            End::Start => 0.0,
            End::End => self.length,
        };
        let Section { width, height } = self.section;
        self.frame
            .point_to_world(DVec3::new(x, width / 2.0, height / 2.0))
    }
}
