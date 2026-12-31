//! Reads placements, profiles and bodies: from the entities of a file to [`Solid`].

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::sync::Arc;

use frato_geom::{Brep, DVec2, DVec3, Frame, Plane, Shape, SharedBrep};

use crate::curve::{Piece, flattened};
use crate::error::IfcError;
use crate::limits::Limits;
use crate::p21::{Entity, Parsed, Value};
use crate::profile::Profile;
use crate::round::{drawn, pipe, turned};
use crate::shape::{Faces, GAP};
use crate::solid::{Change, Flaws, Solid, Taken, corners, polygon, span};

/// So far a tool without an end reaches beyond the material (mm).
const BEYOND: f64 = 100.0;
/// So far (mm) a flat strip may lie off the round face of a pipe or of a body that was turned.
pub(crate) const COARSE: f64 = 0.25;

/// Why an element, or one step of its body, cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Skip {
    NoBody,
    OtherBody,
    TooMuch,
    Profile,
    BadValue,
    Together,
    Placement,
    TooDeep,
}

impl Skip {
    pub fn reason(self) -> (&'static str, &'static str) {
        match self {
            Self::NoBody => ("they have no body", "sie haben keinen Körper"),
            Self::OtherBody => (
                "their body is of a kind that is not read",
                "ihr Körper ist von einer Art, die nicht gelesen wird",
            ),
            Self::TooMuch => (
                "their body has too many faces or pieces",
                "ihr Körper hat zu viele Flächen oder Teile",
            ),
            Self::Profile => (
                "their profile is of a kind that is not read",
                "ihr Profil ist von einer Art, die nicht gelesen wird",
            ),
            Self::BadValue => (
                "they contain invalid numbers or references",
                "sie enthalten ungültige Zahlen oder Verweise",
            ),
            Self::Together => (
                "the solids of their body could not be put together",
                "die Teile ihres Körpers ließen sich nicht zusammensetzen",
            ),
            Self::Placement => (
                "their placement is of a kind not supported",
                "ihre Platzierung ist von einer nicht unterstützten Art",
            ),
            Self::TooDeep => (
                "their references are nested too deeply or circular",
                "ihre Verweise sind zu tief verschachtelt oder zirkulär",
            ),
        }
    }
}

pub(crate) type R<T> = std::result::Result<T, Skip>;

pub(crate) struct Ctx<'a> {
    pub p: &'a Parsed,
    /// Millimetres per file length unit.
    pub unit: f64,
    /// Radians per angle unit of the file.
    pub angle: f64,
    /// Cubic millimetres per unit of volume, if the file names one.
    pub volume: Option<f64>,
    /// So much larger is everything in the mapped item that is being read.
    pub scale: Cell<f64>,
    pub limits: &'a Limits,
    /// Faces read so far, and the corners of all their outlines.
    faces: Cell<usize>,
    corners: Cell<usize>,
    /// Pairs of points of outlines that were compared so far.
    pairs: Cell<usize>,
    /// Solids read so far, in all and for this element.
    solids: Cell<(usize, usize)>,
    /// Many elements share a profile, and checking an outline takes time. The second number of the key
    /// is the scale.
    pub profiles: RefCell<BTreeMap<(u64, u64), R<Profile>>>,
    /// Something of this element that is to be taken off or added could not be read.
    lacking: Cell<bool>,
    /// Something round in this element became flat strips.
    strips: Cell<bool>,
    /// Bytes of text that may still be taken over.
    text: Cell<usize>,
    /// Where a building far from the origin of the file is moved to.
    pub near: Option<Near<'a>>,
}

/// The placement of a building or site that lies far from the origin of the file. Everything is
/// placed as if it lay at the origin, with its axes as they are. What is placed in it, as most things
/// are, loses no digit by that.
pub(crate) struct Near<'a> {
    pub placement: &'a Value,
    /// Where it lies in the file.
    pub origin: DVec3,
    /// Its axes, at the origin.
    axes: Frame,
}

pub(crate) fn num(v: &Value) -> R<f64> {
    let x = match v {
        Value::Int(i) => *i as f64,
        Value::Real(r) => *r,
        _ => return Err(Skip::BadValue),
    };
    if x.is_finite() && x.abs() <= 1e15 {
        Ok(x)
    } else {
        Err(Skip::BadValue)
    }
}

pub(crate) fn positive(x: f64) -> R<f64> {
    if x > 0.0 { Ok(x) } else { Err(Skip::BadValue) }
}

pub(crate) fn items(v: &Value) -> &[Value] {
    match v {
        Value::List(list) => list,
        _ => &[],
    }
}

pub(crate) fn enum_is(v: &Value, wanted: &str) -> bool {
    matches!(v, Value::Enum(e) if e == wanted)
}

fn prefix_scale(v: &Value) -> Option<f64> {
    match v {
        Value::Null => Some(1.0),
        Value::Enum(e) => Some(match e.as_str() {
            "MICRO" => 1e-6,
            "MILLI" => 1e-3,
            "CENTI" => 1e-2,
            "DECI" => 1e-1,
            "DECA" => 1e1,
            "HECTO" => 1e2,
            "KILO" => 1e3,
            _ => return None,
        }),
        _ => None,
    }
}

fn si_mm(unit: &Entity, name: &str) -> Option<f64> {
    if unit.name == "IFCSIUNIT" && enum_is(unit.arg(3), name) {
        prefix_scale(unit.arg(2)).map(|p| p * 1000.0)
    } else {
        None
    }
}

fn is_boolean(e: &Entity) -> bool {
    matches!(
        e.name.as_str(),
        "IFCBOOLEANRESULT" | "IFCBOOLEANCLIPPINGRESULT"
    )
}

impl<'a> Ctx<'a> {
    pub fn new(p: &'a Parsed, limits: &'a Limits) -> Self {
        Self {
            p,
            unit: 1000.0,
            angle: 1.0,
            volume: None,
            scale: Cell::new(1.0),
            limits,
            faces: Cell::new(0),
            corners: Cell::new(0),
            pairs: Cell::new(0),
            solids: Cell::new((0, 0)),
            profiles: RefCell::default(),
            lacking: Cell::new(false),
            strips: Cell::new(false),
            text: Cell::new(limits.max_text),
            near: None,
        }
    }

    /// Takes the thing with this placement for the origin.
    pub fn come_near(&mut self, placement: &'a Value) -> R<()> {
        let there = self.placement(placement)?;
        let axes = Frame::new(DVec3::ZERO, there.x(), there.y()).map_err(|_| Skip::BadValue)?;
        self.near = Some(Near {
            placement,
            origin: there.origin(),
            axes,
        });
        Ok(())
    }

    /// Whether another so many bytes of text may be taken over.
    pub fn has_room(&self, count: usize) -> bool {
        // What it takes to store a text, however short.
        const EACH: usize = 64;
        let left = self.text.get().checked_sub(count.saturating_add(EACH));
        self.text.set(left.unwrap_or(0));
        left.is_some()
    }

    /// A text of the file. It ends after some thousand characters.
    pub fn words(&self, v: &Value) -> String {
        const MOST_LETTERS: usize = 4_000;
        match v {
            Value::Text(text) if self.has_room(text.len().min(MOST_LETTERS)) => {
                text.chars().take(MOST_LETTERS).collect()
            }
            _ => String::new(),
        }
    }

    pub fn ent(&self, v: &Value) -> R<&'a Entity> {
        match v {
            Value::Ref(id) => self.p.entities.get(id).ok_or(Skip::BadValue),
            _ => Err(Skip::BadValue),
        }
    }

    pub fn ent_named(&self, v: &Value, name: &str) -> R<&'a Entity> {
        let entity = self.ent(v)?;
        if entity.name == name {
            Ok(entity)
        } else {
            Err(Skip::BadValue)
        }
    }

    pub fn len(&self, v: &Value) -> R<f64> {
        let long = num(v)? * self.unit * self.scale.get();
        // Scaled again and again it could become endless.
        if long.abs() <= 1e18 {
            Ok(long)
        } else {
            Err(Skip::BadValue)
        }
    }

    pub fn coords(&self, v: &Value, scaled: bool) -> R<DVec3> {
        let list = items(v);
        if !(2..=3).contains(&list.len()) {
            return Err(Skip::BadValue);
        }
        let mut c = [0.0; 3];
        for (slot, value) in c.iter_mut().zip(list) {
            *slot = if scaled {
                self.len(value)?
            } else {
                num(value)?
            };
        }
        Ok(DVec3::from_array(c))
    }

    pub fn point(&self, v: &Value) -> R<DVec3> {
        self.coords(self.ent_named(v, "IFCCARTESIANPOINT")?.arg(0), true)
    }

    pub fn direction(&self, v: &Value) -> R<Option<DVec3>> {
        if matches!(v, Value::Null) {
            return Ok(None);
        }
        let d = self.coords(self.ent_named(v, "IFCDIRECTION")?.arg(0), false)?;
        if d.length() > 1e-12 {
            Ok(Some(d))
        } else {
            Err(Skip::BadValue)
        }
    }

    fn make_frame(origin: DVec3, z: Option<DVec3>, x: Option<DVec3>) -> R<Frame> {
        let z = z
            .unwrap_or(DVec3::Z)
            .try_normalize()
            .ok_or(Skip::BadValue)?;
        let x = x.unwrap_or(if z.x.abs() > 0.9 { DVec3::Y } else { DVec3::X });
        let x = x - z * x.dot(z);
        Frame::new(origin, x, z.cross(x)).map_err(|_| Skip::BadValue)
    }

    pub fn axis3(&self, v: &Value) -> R<Frame> {
        let e = self.ent_named(v, "IFCAXIS2PLACEMENT3D")?;
        Self::make_frame(
            self.point(e.arg(0))?,
            self.direction(e.arg(1))?,
            self.direction(e.arg(2))?,
        )
    }

    /// A place given in `base`; without one it is `base` itself.
    fn axis3_in(&self, v: &Value, base: &Frame) -> R<Frame> {
        match v {
            Value::Null => Ok(*base),
            place => base
                .compose(&self.axis3(place)?)
                .map_err(|_| Skip::BadValue),
        }
    }

    fn axis2(&self, v: &Value) -> R<Frame> {
        let e = self.ent_named(v, "IFCAXIS2PLACEMENT2D")?;
        let origin = self.point(e.arg(0))?;
        Self::make_frame(
            DVec3::new(origin.x, origin.y, 0.0),
            None,
            self.direction(e.arg(1))?,
        )
    }

    /// A placement in the plane or in space.
    pub fn axis(&self, v: &Value) -> R<Frame> {
        if self.ent(v)?.name == "IFCAXIS2PLACEMENT2D" {
            self.axis2(v)
        } else {
            self.axis3(v)
        }
    }

    /// The world frame of an `IfcObjectPlacement`.
    pub fn placement(&self, v: &Value) -> R<Frame> {
        self.chain(v, None).map(|(frame, _)| frame)
    }

    /// Where an object with the placement `v` lies, seen from the object that has the placement
    /// `other` and lies at `at` in the world. Most openings are placed in their element, and then no
    /// digit is lost however far the building is from the origin.
    pub fn placed_in(&self, v: &Value, other: &Value, at: &Frame) -> R<Frame> {
        match self.chain(v, Some(other))? {
            (frame, true) => Ok(frame),
            (frame, false) => at.relative(&frame).map_err(|_| Skip::BadValue),
        }
    }

    /// Follows a chain of placements up to the one that is `until`, or else to the world. Tells which
    /// of both it is.
    fn chain(&self, v: &Value, until: Option<&Value>) -> R<(Frame, bool)> {
        let bad = |_| Skip::BadValue;
        let (mut frame, mut place) = (Frame::WORLD, v);
        for _ in 0..=self.limits.max_nesting {
            if until == Some(place) {
                return Ok((frame, true));
            }
            if let Some(near) = &self.near {
                if near.placement == place {
                    return Ok((near.axes.compose(&frame).map_err(bad)?, false));
                }
                if matches!(place, Value::Null) {
                    return Ok((frame.moved(-near.origin).map_err(bad)?, false));
                }
            }
            if matches!(place, Value::Null) {
                return Ok((frame, false));
            }
            let e = self.ent(place)?;
            if e.name != "IFCLOCALPLACEMENT" {
                return Err(if e.name == "IFCGRIDPLACEMENT" {
                    Skip::Placement
                } else {
                    Skip::BadValue
                });
            }
            frame = self.axis3(e.arg(1))?.compose(&frame).map_err(bad)?;
            place = e.arg(0);
        }
        Err(Skip::TooDeep)
    }

    /// Refuses to compare more pairs of points than one file may ask for.
    pub fn count_pairs(&self, a: usize, b: usize) -> R<()> {
        let all = self.pairs.get().saturating_add(a.saturating_mul(b));
        if all > self.limits.max_point_pairs {
            return Err(Skip::TooMuch);
        }
        self.pairs.set(all);
        Ok(())
    }

    /// Starts with the next element.
    pub fn start(&self) {
        self.solids.set((self.solids.get().0, 0));
        self.lacking.set(false);
        self.strips.set(false);
    }

    /// Notes that something of this element is not taken over.
    pub fn lack(&self) {
        self.lacking.set(true);
    }

    pub fn is_lacking(&self) -> bool {
        self.lacking.get()
    }

    pub fn has_strips(&self) -> bool {
        self.strips.get()
    }

    /// Refuses a body of too many solids, and one after too many in all: a small file can name the
    /// same one again and again, and that at every level.
    fn count_solid(&self) -> R<()> {
        let (all, here) = self.solids.get();
        if here >= self.limits.max_solids || all >= self.limits.max_solids_in_all {
            return Err(Skip::TooMuch);
        }
        self.solids.set((all + 1, here + 1));
        Ok(())
    }

    pub fn count_solids(&self, count: usize) -> R<()> {
        (0..count).try_for_each(|_| self.count_solid())
    }

    /// The same for faces.
    pub fn count_faces(&self, count: usize) -> R<()> {
        let all = self.faces.get().saturating_add(count);
        if count > self.limits.max_faces || all > self.limits.max_faces_in_all {
            return Err(Skip::TooMuch);
        }
        self.faces.set(all);
        Ok(())
    }

    /// The same for the corners of one outline of a face, of which its body has `here` so far. In a
    /// body that closes all round there are fewer than six for each face.
    pub fn count_corners(&self, here: &mut usize, count: usize) -> R<()> {
        const EACH: usize = 6;
        let count = count.max(1);
        *here = here.saturating_add(count);
        let all = self.corners.get().saturating_add(count);
        if *here > self.limits.max_faces.saturating_mul(EACH)
            || all > self.limits.max_faces_in_all.saturating_mul(EACH)
        {
            return Err(Skip::TooMuch);
        }
        self.corners.set(all);
        Ok(())
    }

    /// The body of an element or an opening, whose placement is `base`.
    pub fn body_of(&self, product: &Entity, base: &Frame) -> R<Solid> {
        self.union(&self.parts_of(product)?, base, 0)
    }

    /// What the body of an element or an opening is put together from.
    pub fn parts_of(&self, product: &Entity) -> R<Vec<&'a Value>> {
        /// How a representation is written that is a body, whatever it is called.
        const BODIES: [&str; 11] = [
            "SweptSolid",
            "AdvancedSweptSolid",
            "Clipping",
            "CSG",
            "Brep",
            "AdvancedBrep",
            "SolidModel",
            "Tessellation",
            "SurfaceModel",
            "MappedRepresentation",
            "Facetation",
        ];
        /// What is no body, although it is written like one.
        const AIDS: [&str; 6] = [
            "Clearance",
            "Reference",
            "Surface",
            "Box",
            "Axis",
            "FootPrint",
        ];
        let shape = product.arg(6);
        if matches!(shape, Value::Null) {
            return Err(Skip::NoBody);
        }
        let shape = self.ent_named(shape, "IFCPRODUCTDEFINITIONSHAPE")?;
        let (mut named, mut nameless) = (Vec::new(), Vec::new());
        for rep in items(shape.arg(2)) {
            let rep = self.ent(rep)?;
            if rep.name != "IFCSHAPEREPRESENTATION" {
                continue;
            }
            match (rep.arg(1), rep.arg(2)) {
                (Value::Text(name), _) if name == "Body" => named.extend(items(rep.arg(3))),
                // Some programs give their bodies names of their own, or none.
                (Value::Text(name), _) if AIDS.contains(&name.as_str()) => {}
                (_, Value::Text(kind)) if BODIES.contains(&kind.as_str()) => {
                    nameless.extend(items(rep.arg(3)));
                }
                _ => {}
            }
        }
        Ok(if named.is_empty() { nameless } else { named })
    }

    /// Solids that make one body. Those that cannot be read are missing, as long as one can and there
    /// is an end to them.
    fn union(&self, parts: &[&Value], base: &Frame, depth: usize) -> R<Solid> {
        let mut solids = Vec::new();
        let mut failed = None;
        for part in parts {
            match self.solid(part, base, depth) {
                Ok(solid) => solids.push(solid),
                Err(skip @ (Skip::TooMuch | Skip::TooDeep)) => return Err(skip),
                Err(skip) => failed = failed.or(Some(skip)),
            }
        }
        if solids.is_empty() {
            return Err(failed.unwrap_or(Skip::NoBody));
        }
        if failed.is_some() {
            self.lack();
        }
        Ok(Solid::union(solids))
    }

    fn solid(&self, v: &Value, base: &Frame, depth: usize) -> R<Solid> {
        if depth > self.limits.max_nesting {
            return Err(Skip::TooDeep);
        }
        self.count_solid()?;
        let bad = |_| Skip::BadValue;
        let e = self.ent(v)?;
        let shape = match e.name.as_str() {
            "IFCEXTRUDEDAREASOLID" => return self.extruded(e, base),
            "IFCEXTRUDEDAREASOLIDTAPERED" => self.tapered(e, base)?,
            "IFCREVOLVEDAREASOLID" => return self.revolved(e, base),
            "IFCSWEPTDISKSOLID" | "IFCSWEPTDISKSOLIDPOLYGONAL" => return self.pipe(e, base),
            "IFCMAPPEDITEM" => return self.mapped(e, base, depth),
            "IFCBOOLEANRESULT" | "IFCBOOLEANCLIPPINGRESULT" => {
                return self.combined(e, base, depth);
            }
            "IFCCSGSOLID" => return self.solid(e.arg(0), base, depth + 1),
            "IFCBLOCK" => {
                let size = DVec3::new(
                    self.len(e.arg(1))?,
                    self.len(e.arg(2))?,
                    self.len(e.arg(3))?,
                );
                Shape::block(self.axis3_in(e.arg(0), base)?, size).map_err(bad)?
            }
            "IFCRIGHTCIRCULARCYLINDER" => {
                let (height, radius) = (self.len(e.arg(1))?, self.len(e.arg(2))?);
                Shape::cylinder(self.axis3_in(e.arg(0), base)?, radius, height).map_err(bad)?
            }
            "IFCTRIANGULATEDFACESET" | "IFCPOLYGONALFACESET" => made_of(&self.face_set(e, base)?)?,
            "IFCFACETEDBREP" => self.shells(&[e.arg(0)], base)?,
            "IFCFACETEDBREPWITHVOIDS" => {
                // Whichever way round the file has them, the hollows are taken away.
                let outside = Solid::Shape(self.shells(&[e.arg(0)], base)?);
                let hollow = |shell: &Value| {
                    let shape = self.shells(&[shell], base)?;
                    Ok(Taken::Solid(Solid::Shape(shape)))
                };
                let hollows = items(e.arg(1)).iter().map(hollow).collect::<R<Vec<_>>>()?;
                return Ok(Solid::Less(Box::new(outside), hollows));
            }
            "IFCADVANCEDBREP" => return self.advanced(&[e.arg(0)], base),
            "IFCADVANCEDBREPWITHVOIDS" => {
                let shells = std::iter::once(e.arg(0)).chain(items(e.arg(1)));
                return self.advanced(&shells.collect::<Vec<_>>(), base);
            }
            "IFCSHELLBASEDSURFACEMODEL" | "IFCFACEBASEDSURFACEMODEL" => {
                let shells: Vec<&Value> = items(e.arg(0)).iter().collect();
                if shells.iter().any(|shell| self.is_advanced(shell)) {
                    let shells = shells.iter().map(|shell| self.advanced(&[shell], base));
                    return Ok(Solid::union(shells.collect::<R<Vec<_>>>()?));
                }
                self.shells(&shells, base)?
            }
            _ => return Err(Skip::OtherBody),
        };
        Ok(Solid::Shape(shape))
    }

    /// The solid that each area of a profile makes, with its round holes, which are taken away: then
    /// they can become drillings.
    fn areas(&self, profile: Profile, one: &dyn Fn(&Profile) -> R<Solid>) -> R<Solid> {
        match profile {
            Profile::Many(all) => {
                self.count_solids(all.len())?;
                let all = all.iter().map(one).collect::<R<Vec<_>>>()?;
                Ok(Solid::union(all))
            }
            other => one(&other),
        }
    }

    fn extruded(&self, e: &Entity, base: &Frame) -> R<Solid> {
        let bad = |_| Skip::BadValue;
        let mut frame = self.axis3_in(e.arg(1), base)?;
        let direction = self.direction(e.arg(2))?.ok_or(Skip::BadValue)?;
        let direction = direction.try_normalize().ok_or(Skip::BadValue)?;
        let depth = positive(self.len(e.arg(3))?)?;
        let profile = self.profile(e.arg(0))?;
        if direction.z.abs() < 1.0 - 1e-9 {
            // Drawn at a slant: its ends are not square to its sides.
            if direction.z.abs() < 1e-6 {
                return Err(Skip::BadValue);
            }
            return self.areas(profile, &|profile| {
                let (at, region) = self.as_region(profile)?;
                self.count_faces(region.outer().len())?;
                self.strips_of(profile);
                let at = frame.compose(&at).map_err(bad)?;
                let along = frame.vector_to_world(direction * depth);
                Ok(Solid::Shape(made_of(&Faces::prism(&at, &region, along))?))
            });
        }
        if direction.z < 0.0 {
            frame = frame.moved(frame.z() * -depth).map_err(bad)?;
        }
        self.areas(profile, &|profile| {
            if let Profile::Outline { region, .. } = profile {
                let holes = region.holes().iter().map(Vec::len).sum::<usize>();
                self.count_faces(region.outer().len() + holes)?;
            }
            let (shape, bores) = match profile {
                Profile::Rect { x, y, frame: at } => {
                    let middle = frame.compose(at).map_err(bad)?;
                    let corner = middle.moved((middle.x() * *x + middle.y() * *y) / -2.0);
                    let size = DVec3::new(*x, *y, depth);
                    (Shape::block(corner.map_err(bad)?, size), &[][..])
                }
                Profile::Circle {
                    radius,
                    frame: at,
                    bores,
                } => {
                    let at = frame.compose(at).map_err(bad)?;
                    (Shape::cylinder(at, *radius, depth), bores.as_slice())
                }
                Profile::Outline { region, bores, .. } => {
                    let shape = Shape::prism(frame, region.clone(), depth);
                    (shape, bores.as_slice())
                }
                Profile::Many(_) => return Err(Skip::Profile),
            };
            let shape = shape.map_err(bad)?;
            let shape = match profile {
                Profile::Outline {
                    round: Some(rings), ..
                } => self.rounded(shape, drawn(rings, &frame, depth), frame),
                _ => Solid::Shape(shape),
            };
            if bores.is_empty() {
                return Ok(shape);
            }
            self.count_solids(bores.len())?;
            let bore = |(centre, radius): &(DVec2, f64)| {
                let at = frame.moved(frame.vector_to_world(centre.extend(0.0)));
                let hole = Shape::cylinder(at.map_err(bad)?, *radius, depth);
                Ok(Taken::Solid(Solid::Shape(hole.map_err(bad)?)))
            };
            let bores = bores.iter().map(bore).collect::<R<Vec<_>>>()?;
            Ok(Solid::Less(Box::new(shape), bores))
        })
    }

    /// A column or a pole that gets thinner: another profile of the same kind at the other end.
    fn tapered(&self, e: &Entity, base: &Frame) -> R<Shape> {
        let frame = self.axis3_in(e.arg(1), base)?;
        let along = self.direction(e.arg(2))?.and_then(DVec3::try_normalize);
        let along = along.ok_or(Skip::BadValue)? * positive(self.len(e.arg(3))?)?;
        let rings = |profile: &Value, by: DVec3| -> R<Vec<Vec<DVec3>>> {
            let profile = self.profile(profile)?;
            self.strips_of(&profile);
            // Two circles have as many strips, however large they are.
            let (at, region) = match &profile {
                Profile::Circle {
                    radius,
                    frame,
                    bores,
                } if bores.is_empty() => (*frame, polygon(*radius).map_err(|_| Skip::BadValue)?),
                profile => self.as_region(profile)?,
            };
            let rings = std::iter::once(region.outer());
            let rings = rings.chain(region.holes().iter().map(Vec::as_slice));
            let place = |p: &DVec2| frame.point_to_world(at.point_to_world(p.extend(0.0)) + by);
            Ok(rings.map(|ring| ring.iter().map(place).collect()).collect())
        };
        let (low, high) = (rings(e.arg(0), DVec3::ZERO)?, rings(e.arg(4), along)?);
        // Between two sides that do not run the same way there is no flat face.
        let ways = |ring: &[DVec3]| -> Vec<DVec3> {
            let next = ring.iter().cycle().skip(1);
            let ways = ring
                .iter()
                .zip(next)
                .map(|(a, b)| (*b - *a).normalize_or_zero());
            ways.collect()
        };
        let fits = low.len() == high.len()
            && low.iter().zip(&high).all(|(low, high)| {
                let mut both = ways(low).into_iter().zip(ways(high));
                low.len() == high.len() && both.all(|(a, b)| a.distance(b) < 1e-6)
            });
        if !fits {
            return Err(Skip::Profile);
        }
        self.count_faces(low.iter().map(Vec::len).sum())?;
        made_of(&Faces::through(&[low, high], false))
    }

    /// The flat shape with the body that has its round faces and lies along X of `axes`. Without one,
    /// the note tells of strips.
    fn rounded(&self, flat: Shape, exact: Option<Brep>, axes: Frame) -> Solid {
        if let Some(exact) = exact {
            let exact = Arc::new(exact);
            Solid::Round { flat, exact, axes }
        } else {
            self.strips.set(true);
            Solid::Shape(flat)
        }
    }

    /// Notes if something round of a profile is flat strips now, full circles too.
    fn strips_of(&self, profile: &Profile) {
        let has = match profile {
            Profile::Rect { .. } | Profile::Many(_) => false,
            Profile::Circle { .. } => true,
            Profile::Outline { round, bores, .. } => round.is_some() || !bores.is_empty(),
        };
        if has {
            self.strips.set(true);
        }
    }

    /// A profile that is turned round an axis in its plane: a bent beam, a knob, a bend of a pipe.
    fn revolved(&self, e: &Entity, base: &Frame) -> R<Solid> {
        let frame = self.axis3_in(e.arg(1), base)?;
        let axis = self.ent_named(e.arg(2), "IFCAXIS1PLACEMENT")?;
        let centre = self.point(axis.arg(0))?;
        let way = self.direction(axis.arg(1))?.unwrap_or(DVec3::Z);
        let way = way.try_normalize().ok_or(Skip::BadValue)?;
        let angle = positive(num(e.arg(3))? * self.angle)?.min(TAU);
        let closes = angle > TAU - 1e-6;
        let round_it = {
            let x = way.any_orthonormal_vector();
            let axis = Frame::new(centre, x, way.cross(x)).map_err(|_| Skip::BadValue)?;
            frame.compose(&axis).map_err(|_| Skip::BadValue)?
        };
        self.areas(self.profile(e.arg(0))?, &|profile| {
            let (at, region) = self.as_region(profile)?;
            let rings = std::iter::once(region.outer());
            let rings = rings.chain(region.holes().iter().map(Vec::as_slice));
            let rings: Vec<Vec<DVec3>> = rings
                .map(|ring| {
                    let corners = ring
                        .iter()
                        .map(|p| at.point_to_world(p.extend(0.0)) - centre);
                    corners.collect()
                })
                .collect();
            let all = || rings.iter().flatten();
            let reach = all().map(|p| p.cross(way).length()).fold(0.0, f64::max);
            let steps = steps_of(positive(reach)?, angle);
            self.count_faces(all().count().saturating_mul(steps))?;
            let stations = (0..=steps).take(if closes { steps } else { steps + 1 });
            let stations = stations.map(|step| {
                let (sin, cos) = (angle * step as f64 / steps as f64).sin_cos();
                let turned = |p: &DVec3| {
                    let along = way * p.dot(way);
                    let off = *p - along;
                    frame.point_to_world(centre + along + off * cos + way.cross(off) * sin)
                };
                let rings = rings.iter().map(|ring| ring.iter().map(turned).collect());
                rings.collect::<Vec<Vec<DVec3>>>()
            });
            let stations: Vec<_> = stations.collect();
            let flat = made_of(&Faces::through(&stations, closes))?;
            let rings = self.rings(profile);
            let exact = rings.and_then(|rings| turned(&rings, &frame, &round_it, angle));
            // Along the way that its middle takes.
            let (sin, cos) = (angle / 2.0).sin_cos();
            let far = |p: &DVec3| p.cross(way).length();
            let out = all().max_by(|a, b| far(a).total_cmp(&far(b)));
            let out = out.map_or(DVec3::ZERO, |p| {
                frame.vector_to_world(*p - way * p.dot(way))
            });
            let along = round_it.z().cross(out) * cos - out * sin;
            let axes = Frame::new(round_it.origin(), along, round_it.z().cross(along));
            Ok(self.rounded(flat, exact, axes.unwrap_or(round_it)))
        })
    }

    /// A disk or a ring that runs along a line: a handrail, a bar, a pipe.
    fn pipe(&self, e: &Entity, base: &Frame) -> R<Solid> {
        let bad = |_| Skip::BadValue;
        let mut left = self.limits.max_points;
        let round = self.curve(e.arg(0), &mut left, 0)?;
        let (line, _) = flattened(&round, COARSE, self.limits.max_points)?;
        let last = line.len().saturating_sub(1) as f64;
        let starts = num(e.arg(3)).unwrap_or(0.0) > 0.0;
        if self.ent(e.arg(0))?.name == "IFCPOLYLINE"
            && (starts || num(e.arg(4)).is_ok_and(|end| end < last))
        {
            // Only a part of the line is meant.
            self.lack();
        }
        let line: Vec<DVec3> = line.iter().map(|p| base.point_to_world(*p)).collect();
        let radius = positive(self.len(e.arg(1))?)?;
        let inner = match e.arg(2) {
            Value::Null => None,
            inner => Some(self.len(inner)?).filter(|inner| *inner > GAP),
        };
        if let [from, to] = line.as_slice() {
            let along = *to - *from;
            let frame = Frame::new(*from, along.any_orthogonal_vector(), {
                along.cross(along.any_orthogonal_vector())
            });
            let frame = frame.map_err(bad)?;
            let disk = |radius: f64| -> R<Solid> {
                let disk = Shape::cylinder(frame, radius, along.length()).map_err(bad)?;
                Ok(Solid::Shape(disk))
            };
            return Ok(match inner {
                Some(inner) => {
                    Solid::Less(Box::new(disk(radius)?), vec![Taken::Solid(disk(inner)?)])
                }
                None => disk(radius)?,
            });
        }
        // With flat strips at the top and at the sides, the box around it is no larger than it is.
        let steps = steps_of(radius, TAU).next_multiple_of(4);
        let circles = 1 + usize::from(inner.is_some());
        self.count_faces(line.len().saturating_mul(steps * circles))?;
        let ways: Option<Vec<DVec3>> = line
            .iter()
            .zip(line.iter().skip(1))
            .map(|(from, to)| (*to - *from).try_normalize())
            .collect();
        let ways = ways.ok_or(Skip::BadValue)?;
        let (Some(first), Some(end)) = (ways.first().copied(), ways.last().copied()) else {
            return Err(Skip::BadValue);
        };
        let ends = line.first().zip(line.last());
        let closes = line.len() > 3 && ends.is_some_and(|(from, to)| from.distance(*to) <= GAP);
        // The first cross-section is square to the line, and each one is pushed along the line up to
        // the plane in which the two pieces of the pipe meet.
        let across = first.cross(DVec3::Z).try_normalize().unwrap_or(DVec3::X);
        let up = across.cross(first);
        let start = line.first().copied().unwrap_or(DVec3::ZERO);
        let circle = |radius: f64, back: bool| {
            let corner = move |step: usize| {
                let step = if back { steps - 1 - step } else { step };
                let angle = TAU * (step as f64 + 0.5) / steps as f64;
                start + (across * angle.cos() + up * angle.sin()) * radius
            };
            (0..steps).map(corner).collect::<Vec<DVec3>>()
        };
        let mut rings = vec![circle(radius, false)];
        rings.extend(inner.map(|inner| circle(inner, true)));
        let count = if closes { ways.len() } else { line.len() };
        let mut stations = Vec::with_capacity(count);
        for (at, place) in line.iter().enumerate().take(count) {
            let before = at.checked_sub(1).and_then(|at| ways.get(at)).copied();
            let after = ways.get(at).copied();
            let (before, after) = match (before, after) {
                (None, Some(after)) if closes => (end, after),
                (before, after) => (
                    before.or(after).unwrap_or(first),
                    after.or(before).unwrap_or(end),
                ),
            };
            let plane = (before + after).try_normalize().ok_or(Skip::BadValue)?;
            let way = if at == 0 { after } else { before };
            // It turns back on itself, and the pieces would meet far away.
            if way.dot(plane) < 0.2 {
                return Err(Skip::BadValue);
            }
            for corner in rings.iter_mut().flatten() {
                *corner += way * ((*place - *corner).dot(plane) / way.dot(plane));
            }
            stations.push(rings.clone());
        }
        let flat = made_of(&Faces::through(&stations, closes))?;
        let radii: Vec<f64> = std::iter::once(radius).chain(inner).collect();
        // Along its longest straight piece and flat on the plane of its bends.
        let pieces = line.iter().zip(line.iter().skip(1));
        let along = pieces.map(|(from, to)| *to - *from);
        let along = along.max_by(|a, b| a.length().total_cmp(&b.length()));
        let along = along.unwrap_or(first).normalize_or_zero();
        let beside = line.iter().map(|p| {
            let off = *p - start;
            off - along * off.dot(along)
        });
        let beside = beside.max_by(|a, b| a.length().total_cmp(&b.length()));
        let beside = beside.filter(|beside| beside.length() > GAP);
        let beside = beside.unwrap_or_else(|| along.any_orthonormal_vector());
        let axes = Frame::new(start, along, beside).map_err(bad)?;
        Ok(self.rounded(flat, pipe(&round, base, &radii), axes))
    }

    /// What a body is that the file describes once for many places. It can be larger there or
    /// mirrored, and that in each direction by itself.
    fn mapped(&self, e: &Entity, base: &Frame, depth: usize) -> R<Solid> {
        let bad = |_| Skip::BadValue;
        let source = self.ent_named(e.arg(0), "IFCREPRESENTATIONMAP")?;
        let operator = self.ent(e.arg(1))?;
        let uneven = match operator.name.as_str() {
            "IFCCARTESIANTRANSFORMATIONOPERATOR3D" => false,
            "IFCCARTESIANTRANSFORMATIONOPERATOR3DNONUNIFORM" => true,
            _ => return Err(Skip::BadValue),
        };
        let factor = |at: usize, other: f64| match operator.arg(at) {
            Value::Null => Ok(other),
            scale => positive(num(scale)?),
        };
        let along = factor(3, 1.0)?;
        let factors = if uneven {
            DVec3::new(along, factor(5, along)?, factor(6, along)?)
        } else {
            DVec3::splat(along)
        };
        let (x, y) = (
            self.direction(operator.arg(0))?,
            self.direction(operator.arg(1))?,
        );
        let (x, y) = (x.unwrap_or(DVec3::X), y.unwrap_or(DVec3::Y));
        let mirrored = match self.direction(operator.arg(4))? {
            Some(z) => x.cross(y).dot(z) < 0.0,
            // Z stays where it is unless X and Y lie otherwise.
            None => x.cross(y).normalize_or_zero().z < -1.0 + 1e-9,
        };
        let target = Frame::new(self.point(operator.arg(2))?, x, y).map_err(bad)?;
        let target = base.compose(&target).map_err(bad)?;

        // What is the same in all directions is done while the body is read.
        let largest = factors.max_element();
        let factors = factors / largest;
        let up = if mirrored { -target.z() } else { target.z() };
        let is_same = !mirrored && factors.min_element() > 1.0 - 1e-9;
        let change = Change {
            x: target.x() * factors.x,
            y: target.y() * factors.y,
            z: up * factors.z,
            origin: target.origin(),
            may_compare: &|corners| self.count_pairs(corners, corners).is_ok(),
        };
        let before = self.scale.replace(self.scale.get() * largest);
        let solid = if is_same {
            self.source(source, &target, depth)
        } else {
            self.source(source, &Frame::WORLD, depth)
        };
        self.scale.set(before);
        let solid = solid?;
        if is_same {
            return Ok(solid);
        }
        let mut flaws = Flaws::default();
        let solid = solid.changed(&change, &mut flaws);
        if flaws.strips {
            self.strips.set(true);
        }
        solid.ok_or(Skip::BadValue)
    }

    /// The body behind a mapped item, with its own origin at `at`.
    fn source(&self, map: &Entity, at: &Frame, depth: usize) -> R<Solid> {
        let bad = |_| Skip::BadValue;
        let origin = self.axis3(map.arg(0))?;
        let to_origin = origin.relative(&Frame::WORLD).map_err(bad)?;
        let rep = self.ent_named(map.arg(1), "IFCSHAPEREPRESENTATION")?;
        let parts: Vec<&Value> = items(rep.arg(3)).iter().collect();
        self.union(&parts, &at.compose(&to_origin).map_err(bad)?, depth + 1)
    }

    /// A union, a common part or a difference. Files write a beam with fifty notches as fifty
    /// differences, each the first operand of the next, so these are taken in a row.
    fn combined(&self, e: &Entity, base: &Frame, depth: usize) -> R<Solid> {
        let operator = e.arg(0);
        let (mut seconds, mut e) = (Vec::new(), e);
        let first = loop {
            seconds.push(e.arg(2));
            let first = e.arg(1);
            match self.ent(first)? {
                next if is_boolean(next) && next.arg(0) == operator => {
                    self.count_solid()?;
                    e = next;
                }
                _ => break self.solid(first, base, depth + 1)?,
            }
        };
        seconds.reverse();
        if enum_is(operator, "UNION") {
            let mut parts = vec![first];
            for second in seconds {
                match self.solid(second, base, depth + 1) {
                    Ok(part) => parts.push(part),
                    Err(_) => self.lack(),
                }
            }
            return Ok(Solid::union(parts));
        }
        let common = enum_is(operator, "INTERSECTION");
        if !common && !enum_is(operator, "DIFFERENCE") {
            return Err(Skip::BadValue);
        }
        let around = first.corners();
        let (mut parts, mut cuts) = (Vec::new(), Vec::new());
        for second in seconds {
            match self.tool(second, base, &around, common, depth + 1) {
                Ok(Some(Taken::Solid(part))) if common => parts.push(part),
                Ok(tool) => cuts.extend(tool),
                Err(_) => self.lack(),
            }
        }
        let rest = Solid::Less(Box::new(first), cuts);
        Ok(if parts.is_empty() {
            rest
        } else {
            Solid::Common(Box::new(rest), parts)
        })
    }

    /// The second operand of a difference or, with `common`, of a common part. `None` if it changes
    /// nothing.
    fn tool(
        &self,
        v: &Value,
        base: &Frame,
        around: &[DVec3],
        common: bool,
        depth: usize,
    ) -> R<Option<Taken>> {
        let e = self.ent(v)?;
        match e.name.as_str() {
            "IFCHALFSPACESOLID" | "IFCBOXEDHALFSPACE" => {
                let (inside, outside) = self.half_space(e, base)?;
                Ok(Some(Taken::Beyond(if common { outside } else { inside })))
            }
            "IFCPOLYGONALBOUNDEDHALFSPACE" => self.bounded(e, base, around, common),
            _ => Ok(Some(Taken::Solid(self.solid(v, base, depth)?))),
        }
    }

    /// The plane of a half space, once with the normal into the half space and once out of it.
    fn half_space(&self, e: &Entity, base: &Frame) -> R<(Plane, Plane)> {
        let plane = self.ent_named(e.arg(0), "IFCPLANE")?;
        let frame = self.axis3_in(plane.arg(0), base)?;
        // With the flag true the half space lies where the normal points away from.
        let into = if enum_is(e.arg(1), "T") {
            -frame.z()
        } else if enum_is(e.arg(1), "F") {
            frame.z()
        } else {
            return Err(Skip::BadValue);
        };
        let plane = |normal| Plane::new(frame.origin(), normal).map_err(|_| Skip::BadValue);
        Ok((plane(into)?, plane(-into)?))
    }

    /// A half space that ends at an outline, which runs along Z of a placement without an end.
    fn bounded(
        &self,
        e: &Entity,
        base: &Frame,
        around: &[DVec3],
        common: bool,
    ) -> R<Option<Taken>> {
        let bad = |_| Skip::BadValue;
        let (inside, outside) = self.half_space(e, base)?;
        let position = self.axis3_in(e.arg(2), base)?;
        let region = self.region(e.arg(3))?;
        let seen: Vec<DVec3> = around.iter().map(|p| position.point_to_local(*p)).collect();
        let outer = region.outer();
        self.count_pairs(outer.len(), seen.len())?;
        let covers = outer
            .iter()
            .zip(outer.iter().cycle().skip(1))
            .all(|(a, b)| {
                let along = (*b - *a).normalize_or_zero();
                let mut off = seen.iter().map(|p| along.perp_dot(p.truncate() - *a));
                off.all(|off| off >= -GAP)
            });
        if covers {
            return Ok(Some(Taken::Beyond(if common { outside } else { inside })));
        }
        let (low, high) = span(seen.iter().map(|point| point.z));
        let frame = position.moved(position.z() * (low - BEYOND)).map_err(bad)?;
        let prism = Shape::prism(frame, region, high - low + 2.0 * BEYOND).map_err(bad)?;
        let ahead = corners(&prism).into_iter();
        let (least, most) = span(ahead.map(|corner| inside.signed_distance(corner)));
        let prism = Solid::Shape(prism);
        Ok(if most <= GAP && !common {
            None
        } else if least >= -GAP {
            Some(Taken::Solid(prism))
        } else {
            let cut = vec![Taken::Beyond(outside)];
            Some(Taken::Solid(Solid::Less(Box::new(prism), cut)))
        })
    }

    /// The faces of a triangulated or polygonal face set, with only the points that they use: some
    /// programs write one list of points for the whole house.
    fn face_set(&self, e: &Entity, base: &Frame) -> R<Faces> {
        let list = self.ent_named(e.arg(0), "IFCCARTESIANPOINTLIST3D")?;
        let list = items(list.arg(0));
        let triangles = e.name == "IFCTRIANGULATEDFACESET";
        let (faces, detour) = if triangles {
            (items(e.arg(3)), items(e.arg(4)))
        } else {
            (items(e.arg(2)), items(e.arg(3)))
        };
        // In the first edition of IFC4 the normals of the triangles are in this place.
        let detour = match detour {
            [Value::Int(_), ..] => detour,
            _ => &[],
        };
        if faces.is_empty() {
            return Err(Skip::NoBody);
        }
        self.count_faces(faces.len())?;
        let mut found = Faces::default();
        let mut known: BTreeMap<usize, u32> = BTreeMap::new();
        let place = |v: &Value| match v {
            Value::Int(i) => i.checked_sub(1).and_then(|i| usize::try_from(i).ok()),
            _ => None,
        };
        let mut count = 0;
        let mut ring = |v: &Value| -> R<Vec<u32>> {
            let mut ring = Vec::new();
            self.count_corners(&mut count, items(v).len())?;
            for corner in items(v) {
                let mut index = place(corner).ok_or(Skip::BadValue)?;
                if !detour.is_empty() {
                    index = detour.get(index).and_then(place).ok_or(Skip::BadValue)?;
                }
                let point = match known.get(&index) {
                    Some(point) => *point,
                    None => {
                        let point = list.get(index).ok_or(Skip::BadValue)?;
                        let point = base.point_to_world(self.coords(point, true)?);
                        let number = new_point(&mut found, point)?;
                        known.insert(index, number);
                        number
                    }
                };
                ring.push(point);
            }
            Ok(ring)
        };
        let mut rings = Vec::with_capacity(faces.len());
        for face in faces {
            rings.push(if triangles {
                vec![ring(face)?]
            } else {
                let face = self.ent(face)?;
                let mut all = vec![ring(face.arg(0))?];
                if face.name == "IFCINDEXEDPOLYGONALFACEWITHVOIDS" {
                    for hole in items(face.arg(1)) {
                        all.push(ring(hole)?);
                    }
                }
                all
            });
        }
        found.rings = rings;
        Ok(found)
    }

    /// The body of these shells of flat faces.
    fn shells(&self, shells: &[&Value], base: &Frame) -> R<Shape> {
        let mut found = Faces::default();
        let mut known: BTreeMap<u64, u32> = BTreeMap::new();
        let mut count = 0;
        for shell in shells {
            let shell = self.ent(shell)?;
            let is_shell = matches!(
                shell.name.as_str(),
                "IFCCLOSEDSHELL" | "IFCOPENSHELL" | "IFCCONNECTEDFACESET"
            );
            if !is_shell {
                return Err(Skip::BadValue);
            }
            let faces = items(shell.arg(0));
            self.count_faces(faces.len().max(1))?;
            for face in faces {
                let mut rings = Vec::new();
                for bound in items(self.ent_named(face, "IFCFACE")?.arg(0)) {
                    let bound = self.ent(bound)?;
                    let ring = self.ent_named(bound.arg(0), "IFCPOLYLOOP")?;
                    let mut corners = Vec::new();
                    self.count_corners(&mut count, items(ring.arg(0)).len())?;
                    for corner in items(ring.arg(0)) {
                        let Value::Ref(id) = corner else {
                            return Err(Skip::BadValue);
                        };
                        let point = match known.get(id) {
                            Some(point) => *point,
                            None => {
                                let point = base.point_to_world(self.point(corner)?);
                                let number = new_point(&mut found, point)?;
                                known.insert(*id, number);
                                number
                            }
                        };
                        corners.push(point);
                    }
                    if enum_is(bound.arg(1), "F") {
                        corners.reverse();
                    }
                    rings.push(corners);
                }
                found.rings.push(rings);
            }
        }
        made_of(&found)
    }

    /// Millimetres per unit of length of the project.
    pub fn length_unit(&self) -> std::result::Result<Option<f64>, IfcError> {
        let bad = || IfcError::Unsupported("length unit");
        let Some(project) = self.p.entities.values().find(|e| e.name == "IFCPROJECT") else {
            return Ok(None);
        };
        let Ok(assignment) = self.ent_named(project.arg(8), "IFCUNITASSIGNMENT") else {
            return Ok(None);
        };
        for unit in items(assignment.arg(0)) {
            let Ok(unit) = self.ent(unit) else { continue };
            if !enum_is(unit.arg(1), "LENGTHUNIT") {
                continue;
            }
            if matches!(unit.name.as_str(), "IFCSIUNIT" | "IFCCONVERSIONBASEDUNIT") {
                return self.millimetres(unit).map(Some).ok_or_else(bad);
            }
        }
        Ok(None)
    }

    /// Radians per unit of angle of the project.
    pub fn angle_unit(&self) -> f64 {
        let factor = self.unit_of("PLANEANGLEUNIT").and_then(|unit| {
            let (factor, _) = self.converted(unit)?;
            Some(factor)
        });
        factor.unwrap_or(1.0)
    }

    /// Cubic millimetres per unit of volume, if the file names one.
    pub fn volume_unit(&self) -> Option<f64> {
        self.cubic_millimetres(self.unit_of("VOLUMEUNIT")?)
    }

    /// The unit that the project uses for something.
    fn unit_of(&self, what: &str) -> Option<&Entity> {
        let project = self.p.entities.values().find(|e| e.name == "IFCPROJECT")?;
        let units = self.ent_named(project.arg(8), "IFCUNITASSIGNMENT").ok()?;
        let mut units = items(units.arg(0)).iter().filter_map(|u| self.ent(u).ok());
        units.find(|unit| enum_is(unit.arg(1), what))
    }

    /// How many of which other unit a unit such as a foot or a degree is; of any other it is one.
    fn converted<'e>(&'e self, unit: &'e Entity) -> Option<(f64, &'e Entity)> {
        if unit.name != "IFCCONVERSIONBASEDUNIT" {
            return Some((1.0, unit));
        }
        let factor = self.ent_named(unit.arg(3), "IFCMEASUREWITHUNIT").ok()?;
        let Value::Typed(_, args) = factor.arg(0) else {
            return None;
        };
        let value = num(args.first()?).ok().filter(|value| *value > 0.0)?;
        Some((value, self.ent(factor.arg(1)).ok()?))
    }

    /// Millimetres per unit, for a metre with a prefix or something like a foot.
    pub fn millimetres(&self, unit: &Entity) -> Option<f64> {
        let (value, base) = self.converted(unit)?;
        Some(value * si_mm(base, "METRE")?).filter(|scale| *scale > 0.0)
    }

    /// The same for a volume. The prefix belongs to the edge of the cube.
    pub fn cubic_millimetres(&self, unit: &Entity) -> Option<f64> {
        let (value, base) = self.converted(unit)?;
        Some(value * si_mm(base, "CUBIC_METRE")?.powi(3)).filter(|scale| *scale > 0.0)
    }
}

/// How many flat strips a turn by this angle takes.
fn steps_of(radius: f64, angle: f64) -> usize {
    let points = Piece::arc(Frame::WORLD, radius, angle).points(COARSE);
    points.len().saturating_sub(1).max(3)
}

fn new_point(faces: &mut Faces, point: DVec3) -> R<u32> {
    let number = u32::try_from(faces.points.len()).map_err(|_| Skip::TooMuch)?;
    faces.points.push(point);
    Ok(number)
}

/// The body of these faces.
pub(crate) fn made_of(faces: &Faces) -> R<Shape> {
    let brep = faces.brep().ok_or(Skip::OtherBody)?;
    let brep = SharedBrep::new(brep).map_err(|_| Skip::BadValue)?;
    let frame = Frame::WORLD;
    Ok(Shape::Body { frame, brep })
}
