//! The roofs of gable and hipped dormers: side roofs that end at the surface the dormer stands on.
//! Specification: `docs/specs/dormers.md`, section 10.

use std::collections::HashMap;

use crate::back::back_depth;
use crate::dormers::{Dormer, DormerKind, DormerShape};
use crate::error::{Measure, Note, Result, RoofError};
use crate::faces::{Beside, Solid, faces, solids};
use crate::framing::{Around, Connection, End, Framing, Key, Member, Role, frame_around};
use crate::layers::{Covering, LaidOn, Loft, RoofLayers, cover_back, cover_into};
use crate::meeting::{Abutment, Over, Slant, ValleyBoard, common, flat};
use crate::plan::{Eaves, Loop, RoofPlan, Side};
use crate::roof::{Roof, Surface, solve};
use crate::rules::{EavesCut, FramingRules, MAX_MEMBERS, RidgeTimber, Section};
use crate::spread::eaves_direction;
use crate::stick::Outline;

const DEGREE: f64 = std::f64::consts::PI / 180.0;
const PITCHES: std::ops::RangeInclusive<f64> = 5.0 * DEGREE - 1e-9..=75.0 * DEGREE + 1e-9;
/// How high the foot purlins on the cheeks are.
const PLATE: f64 = 60.0;
/// How wide the ridge board is.
const BOARD: f64 = 40.0;
/// Of the ridge between the hips and the main roof.
const LEAST_RIDGE: f64 = 100.0;
/// The side that is open towards the main roof. The first is the front, the other two are the cheeks.
pub(crate) const BACK: usize = 2;

/// The roof of a gable or a hipped dormer.
#[derive(Debug, Clone, PartialEq)]
pub struct DormerRoof {
    /// Its outline over the studs: the front, the cheek on the right as seen from outside, the back, and the
    /// cheek on the left.
    pub plan: RoofPlan,
    pub rules: FramingRules,
    /// With its surfaces run on under the main roof.
    pub whole: Roof,
    /// How thick the gable over the header behind it is; none if it is not lined inside.
    pub(crate) back: Option<f64>,
    pub(crate) abutment: Abutment,
}

/// What stands on a roof surface, for the layers of that.
pub(crate) struct Standing {
    pub over: Vec<Over>,
    /// Front and cheeks, and what lies behind the opening.
    pub held: Vec<Outline>,
    /// Of one with a ridge.
    pub ridged: Option<Ridged>,
}

/// What of a roof with a ridge lies on the layers of the roof surface below it.
pub(crate) struct Ridged {
    /// How high the rafters are.
    pub rafters: f64,
    /// The layers over each surface up to the planes in which they end, and the timbers. The valley boards lie below the
    /// layers that end at the valley.
    pub bodies: Vec<Solid>,
}

/// The roof of a dormer on a roof; none for a shed dormer, whose only surface follows from its shape.
pub fn dormer_roof(
    roof: &Roof,
    rules: &FramingRules,
    dormer: &Dormer,
) -> Result<Option<DormerRoof>> {
    let (index, shape) = dormer.on(roof, rules)?;
    let surface = roof.surfaces.get(index).ok_or(RoofError::Unsolved)?;
    dormer.side_roof(surface, &shape, rules)
}

/// The largest full ten below a height, or the height itself if there is none.
fn whole_tens(height: f64) -> f64 {
    let whole = (height / 10.0 + 1e-6).floor() * 10.0;
    if whole > 0.0 { whole } else { height }
}

impl Dormer {
    /// Where the parts of a dormer with a ridge lie.
    pub(crate) fn ridged_shape(
        &self,
        surface: &Surface,
        rules: &FramingRules,
    ) -> Result<DormerShape> {
        let dormer = self.id;
        if !PITCHES.contains(&self.pitch) {
            return Err(RoofError::DormerRoofPitch { dormer });
        }
        let rafter = self.rafter.or(rules.rafter);
        let (steep, flat, cos) = (surface.pitch.tan(), self.pitch.tan(), self.pitch.cos());
        let is_sound =
            rafter.width > 0.0 && rafter.height > 0.0 && 2.0 * rafter.width <= self.width;
        if !is_sound {
            return Err(RoofError::Measure(Measure::Section));
        }
        let above = (rafter.height - self.notch(rules, rafter.height)) / cos;
        let (seat, plate) = (self.front - above, self.front - above - PLATE);
        let least = self.studs * steep + PLATE + above;
        if self.front <= least {
            return Err(RoofError::DormerTooLow { dormer, least });
        }
        let half = self.width / 2.0;
        let least = (half + LEAST_RIDGE) * steep - half * flat;
        if self.kind == DormerKind::Hip && self.front < least {
            return Err(RoofError::DormerNoRidge { dormer, least });
        }
        Ok(DormerShape {
            foot: self.place.extend(surface.height_at(self.place)),
            right: eaves_direction(surface),
            uphill: surface.uphill,
            slope: surface.pitch,
            depth: self.front / steep,
            opening: seat / steep,
            top: (self.front + half * flat) / steep,
            rafter,
            underside: self.front - rafter.height / cos,
            plate,
        })
    }

    /// How deep its rafters are notched over the foot purlins, square to their underside. A hip rafter comes down over the
    /// corner by the same upright measure and must not reach the walls below the purlins.
    fn notch(&self, rules: &FramingRules, height: f64) -> f64 {
        let notch = rules
            .birdsmouth_on(self.studs, self.pitch)
            .min(height / 3.0);
        match self.kind {
            DormerKind::Hip => notch.min(PLATE * self.pitch.cos()),
            DormerKind::Shed | DormerKind::Gable => notch,
        }
    }

    /// Of the roof beyond the studs of the cheeks. It covers what is on them.
    pub(crate) fn over_sides(&self) -> f64 {
        match self.kind {
            DormerKind::Shed => self.cladding,
            DormerKind::Gable | DormerKind::Hip => self.side_overhang.max(self.cladding),
        }
    }

    pub(crate) fn side_roof(
        &self,
        main: &Surface,
        shape: &DormerShape,
        rules: &FramingRules,
    ) -> Result<Option<DormerRoof>> {
        if self.kind == DormerKind::Shed {
            return Ok(None);
        }
        let half = self.width / 2.0;
        let place = |aside: f64, up: f64| self.place + shape.right * aside + shape.uphill * up;
        let before = self.overhang.max(self.cladding);
        let eaves = |overhang| {
            Side::Eaves(Eaves {
                height: shape.foot.z + self.front,
                pitch: self.pitch,
                overhang,
                breaks: Vec::new(),
            })
        };
        let front = match self.kind {
            DormerKind::Hip => eaves(before),
            _ => Side::Gable { overhang: before },
        };
        let cheek = eaves(self.over_sides());
        let plan = RoofPlan {
            outline: Loop {
                corners: vec![
                    place(-half, 0.0),
                    place(half, 0.0),
                    place(half, shape.opening),
                    place(-half, shape.opening),
                ],
                sides: vec![front, cheek.clone(), Side::Gable { overhang: 0.0 }, cheek],
            },
            courtyards: Vec::new(),
        };
        let up = shape.opening * shape.slope.tan();
        let abutment = Abutment {
            side: BACK,
            reach: shape.top - shape.opening,
            foot: shape.foot + (shape.uphill * shape.opening).extend(up),
            uphill: shape.uphill,
            pitch: shape.slope,
            // The main surface goes on under all of the dormer.
            overhang: shape.opening + before + 100.0,
            outline: flat(&main.polygon),
            board: ValleyBoard::default(),
            at_opening: true,
            cladding: None,
        };
        let whole = solve(&plan.running_on(std::slice::from_ref(&abutment))?)?;
        Ok(Some(DormerRoof {
            rules: self.own_rules(shape, rules),
            plan,
            whole,
            back: self
                .lined
                .then(|| back_depth(rules.rafter.width * shape.slope.cos())),
            abutment,
        }))
    }

    /// The timbers of a dormer with a ridge, by the usual rules of its roof.
    fn own_rules(&self, shape: &DormerShape, rules: &FramingRules) -> FramingRules {
        let Section { width, height } = shape.rafter;
        let (flat, cos) = (self.pitch.tan(), self.pitch.cos());
        let plumb = height / cos;
        // Over a hip between two equal pitches the slope is that of the diagonal.
        let hip = (flat / std::f64::consts::SQRT_2).atan();
        let section = |width, height| Section {
            width,
            height: whole_tens(height),
        };
        FramingRules {
            rafter: shape.rafter,
            spacing: rules.spacing,
            birdsmouth: self.notch(rules, height),
            eaves_cut: EavesCut::Plumb,
            plate: Some(Section {
                width: self.studs,
                height: PLATE,
            }),
            // Its lower edges lie no deeper than the edge of the gable under it.
            ridge: RidgeTimber::Board(section(BOARD, plumb - BOARD / 2.0 * flat)),
            hip: section(width, plumb * hip.cos()),
            shortest: rules.shortest,
            ..FramingRules::default()
        }
    }

    /// What of it stands on the roof surface below it, with layers of a height in all.
    pub(crate) fn standing(
        &self,
        main: &Surface,
        shape: &DormerShape,
        rules: &FramingRules,
        layers: f64,
    ) -> Result<Standing> {
        let over_all = |roof: &Roof| -> Vec<Over> {
            let surfaces = roof.surfaces.iter().map(|surface| Over {
                surface: Slant::of(surface),
                outline: vec![flat(&surface.polygon)],
            });
            surfaces.collect()
        };
        let Some(own) = self.side_roof(main, shape, rules)? else {
            return Ok(Standing {
                over: over_all(&self.roof(shape)),
                held: vec![self.body(shape)],
                ridged: None,
            });
        };
        let seen = own.seen()?;
        let over = over_all(&seen);
        let outlines: Vec<Outline> = over.iter().flat_map(|over| over.outline.clone()).collect();
        let beside = Beside {
            others: vec![(own.abutment.surface(), vec![own.abutment.outline.clone()])],
            ..Beside::default()
        };
        let surfaces = faces(&seen, &beside)?;
        let mut bodies: Vec<Solid> = surfaces.iter().flat_map(|own| own.bodies(layers)).collect();
        bodies.extend(solids(&own.framing()?, |m| m.role != Role::ValleyBoard));
        Ok(Standing {
            held: common(&self.held(shape), &outlines),
            ridged: Some(Ridged {
                rafters: shape.rafter.height,
                bodies,
            }),
            over,
        })
    }

    /// The front, the cheeks with what is on them up to where that ends under the rafters, and all behind the
    /// opening, where the valley boards lie.
    fn held(&self, shape: &DormerShape) -> [Outline; 2] {
        let half = self.width / 2.0;
        let place = |aside: f64, up: f64| self.place + shape.right * aside + shape.uphill * up;
        let steep = shape.slope.tan();
        let tip = |out: f64| (shape.underside - out * self.pitch.tan()).max(0.0) / steep;
        let (on, wide) = (self.cladding, half + self.over_sides() + 100.0);
        let side = [
            (half + on, -on),
            (half + on, tip(on)),
            (half, tip(0.0)),
            (half, shape.opening),
        ];
        let right = side.iter().map(|(aside, up)| place(*aside, *up));
        let left = side.iter().rev().map(|(aside, up)| place(-aside, *up));
        let behind = [
            (-wide, shape.opening),
            (wide, shape.opening),
            (wide, shape.top),
            (-wide, shape.top),
        ];
        [
            right.chain(left).collect(),
            behind.map(|(aside, up)| place(aside, up)).to_vec(),
        ]
    }
}

impl DormerRoof {
    /// The surfaces and lines that one sees.
    pub fn seen(&self) -> Result<Roof> {
        self.whole.ending_at(std::slice::from_ref(&self.abutment))
    }

    fn around(&self) -> Around<'_> {
        let (foot, along) = (self.abutment.foot.truncate(), self.abutment.uphill);
        Around {
            abutments: std::slice::from_ref(&self.abutment),
            rafter_at: self.back.map(|_| (foot, along)),
            ..Around::default()
        }
    }

    /// How many jack rafters end at a hip rafter before they reach the plates: beyond the corner of the walls these go no
    /// further, so that nothing is under them.
    pub(crate) fn hanging_jacks(&self, framing: &Framing) -> usize {
        let carried = |jack: usize| {
            framing.connections.iter().any(|connection| {
                matches!(connection, Connection::Birdsmouth { rafter, .. } if *rafter == jack)
                    || matches!(connection, Connection::Notch { host, .. } if *host == jack)
            })
        };
        let members = framing.members.iter().enumerate();
        let jacks = members.filter(|(index, own)| own.role == Role::HipJack && !carried(*index));
        // Those on the main roof stand on the valley boards.
        let stands = |own: &Member| self.abutment.behind(own.axis(End::Start).truncate()) > 0.0;
        jacks.filter(|(_, own)| !stands(own)).count()
    }

    /// Its timbers by themselves.
    pub fn framing(&self) -> Result<Framing> {
        let mut framing = frame_around(&self.whole, &self.rules, &self.around())?;
        self.close_back(&mut framing)?;
        Ok(framing)
    }

    /// Its layers, those of the roof below it: `inside` is how thick the walls are up to the lining.
    pub(crate) fn covering(
        &self,
        dormer: u32,
        layers: &RoofLayers,
        inside: f64,
        loft: &mut Option<Loft>,
        changed: &HashMap<Key, Vec<Member>>,
    ) -> Result<Covering> {
        let mut layers = layers.fitting(self.rules.rafter.height);
        layers.inside = vec![inside; self.plan.outline.sides.len()];
        layers.walls = Vec::new();
        let (framing, around) = (self.framing()?, self.around());
        let local = changed
            .iter()
            .filter(|(key, _)| key.dormer == Some(dormer))
            .map(|(key, pieces)| {
                (
                    Key {
                        dormer: None,
                        ..*key
                    },
                    pieces.clone(),
                )
            })
            .collect();
        let (rules, plan) = (&self.rules, &self.plan);
        layers.check(rules)?;
        let (mut out, retained) = cover_into(
            &self.whole,
            plan,
            (&framing, &local),
            rules,
            &layers,
            &around,
            loft,
        )?;
        let framing = retained.as_ref().unwrap_or(&framing);
        if let Some((face, hips)) = self.back_face(framing, inside, layers.depth_below())? {
            let depth = self.back.unwrap_or_default();
            cover_back(
                (face, &hips),
                framing,
                &layers,
                depth,
                loft.as_ref()
                    .map(|loft| loft.height() - layers.depth_below()),
                &mut out,
            )?;
        }
        let sheets = out.sheets.iter_mut().map(|sheet| &mut sheet.on);
        let battens = out.battens.iter_mut().map(|batten| &mut batten.on);
        let sums = out.sums.iter_mut().map(|sum| &mut sum.on);
        let rows = out.rows.iter_mut().map(|rows| &mut rows.on);
        let fillings = out.fillings.iter_mut().chain(&mut out.spread);
        let fillings = fillings.map(|filling| &mut filling.on);
        let layers = sheets.chain(battens).chain(fillings);
        for on in layers
            .chain(sums)
            .chain(rows)
            .chain(&mut out.shared)
            .chain(&mut out.unheld_edges)
        {
            if let LaidOn::Side((side, _)) = *on {
                *on = LaidOn::Dormer(dormer, side);
            }
        }
        Ok(out)
    }
}

impl Covering {
    pub(crate) fn append(&mut self, more: Self) {
        self.shared.extend(more.shared);
        self.unheld_edges.extend(more.unheld_edges);
        self.sheets.extend(more.sheets);
        self.battens.extend(more.battens);
        self.fillings.extend(more.fillings);
        self.spread.extend(more.spread);
        self.sums.extend(more.sums);
        self.rows.extend(more.rows);
        for note in more.notes {
            if !self.notes.contains(&note) {
                self.notes.push(note);
            }
        }
    }
}

impl Framing {
    /// Adds the timbers of the roof of a dormer, which stands on a surface of this one.
    pub(crate) fn append(&mut self, more: Self, dormer: u32, surface: usize) -> Result<()> {
        let first = self.members.len();
        if first + more.members.len() > MAX_MEMBERS {
            return Err(RoofError::TooManyMembers(MAX_MEMBERS));
        }
        self.members
            .extend(more.members.into_iter().map(|mut member| {
                member.key.dormer = Some(dormer);
                if member.role == Role::Rafter {
                    member.role = Role::DormerRafter;
                }
                (member.surface, member.other_surface) = (surface, None);
                member
            }));
        let connections = more.connections.into_iter();
        self.connections
            .extend(connections.map(|connection| connection.further(first)));
        for note in more.notes {
            let known = self.notes.iter_mut().find_map(|known| match known {
                Note::ShortRafters { count, .. } => Some(count),
                _ => None,
            });
            match (known, note) {
                (Some(known), Note::ShortRafters { count, .. }) => *known += count,
                (_, note) => self.notes.push(note),
            }
        }
        Ok(())
    }
}

impl Connection {
    /// The same with all members this much further on in the list.
    fn further(mut self, by: usize) -> Self {
        match &mut self {
            Self::Birdsmouth { rafter, purlin, .. } => {
                *rafter += by;
                *purlin += by;
            }
            Self::RidgePair { first, second, .. } | Self::Lap { first, second } => {
                *first += by;
                *second += by;
            }
            Self::Trim { guest, host, .. } => {
                *guest += by;
                *host += by;
            }
            Self::PlaneCut { member, .. } | Self::HipFoot { member, .. } => *member += by,
            Self::Notch { host, guests } => {
                *host += by;
                guests.iter_mut().for_each(|guest| *guest += by);
            }
        }
        self
    }
}
