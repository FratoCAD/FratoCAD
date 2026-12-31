//! One body: its attributes, and the way from the body down to its points.

use std::collections::{BTreeMap, HashMap, HashSet};

use frato_command::Message;
use frato_geom::DVec3;
use frato_geom::brep::{Curve, Edge, EdgeUse, Face, Loop, Piece};

use crate::AcisBody;
use crate::geometry::{self, Fields, Found, Placement, Problem};
use crate::stream::{Record, Stream};
use crate::token::Token::{Int, Real, Ref};

/// `seen` holds the records of the segment that already belong to something; no record may be used
/// twice.
pub(crate) fn read_body(
    stream: &Stream,
    (segment, record): (usize, u32),
    seen: &mut HashSet<u32>,
    scale: f64,
    tolerance: f64,
) -> AcisBody {
    let mut reader = Reader {
        stream,
        segment,
        place: Placement {
            x: DVec3::X,
            y: DVec3::Y,
            z: DVec3::Z,
            origin: DVec3::ZERO,
            scale,
        },
        seen,
        vertices: HashMap::new(),
        edges: HashMap::new(),
        body: AcisBody::default(),
        missing: BTreeMap::new(),
    };
    reader.body.brep.tolerance = tolerance;
    if let Err(problem) = reader.body(record) {
        reader.miss(Part::Body, problem);
    }
    let missing = reader.missing.iter();
    reader.body.notes = missing
        .map(|((part, problem), count)| note(*part, problem, *count))
        .collect();
    reader.body
}

/// What of a body can be missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    Body,
    Face,
    Line,
}

struct Reader<'s, 'a> {
    stream: &'s Stream<'a>,
    segment: usize,
    place: Placement,
    /// This also ends every chain that runs in a circle.
    seen: &'s mut HashSet<u32>,
    vertices: HashMap<u32, u32>,
    edges: HashMap<u32, KnownEdge>,
    body: AcisBody,
    missing: BTreeMap<(Part, Problem), usize>,
}

/// What became of an edge record.
#[derive(Clone, Copy)]
enum KnownEdge {
    /// Its place in the list of edges, and whether the record runs the other way.
    Line { index: u32, reversed: bool },
    /// It has no length and is only this point.
    Point(u32),
}

impl<'a> Reader<'_, 'a> {
    fn miss(&mut self, part: Part, problem: Problem) {
        *self.missing.entry((part, problem)).or_default() += 1;
    }

    /// The record with this number, if it is of the kind that belongs there.
    fn record(&self, number: Option<u32>, base: &[u8]) -> Found<(u32, Record<'a>)> {
        let number = number.ok_or(Problem::Damaged)?;
        let segment = self.stream.segments.get(self.segment);
        let record = usize::try_from(number)
            .ok()
            .and_then(|index| segment?.records.get(index))
            .filter(|record| record.base == base)
            .ok_or(Problem::Damaged)?;
        Ok((number, *record))
    }

    fn fields(&self, number: Option<u32>, base: &[u8]) -> Found<(u32, Fields<'a>)> {
        let (number, record) = self.record(number, base)?;
        Ok((number, Fields::of(self.stream, self.segment, &record)?))
    }

    /// The fields of a record that belongs to exactly one other.
    fn own(&mut self, number: Option<u32>, base: &[u8]) -> Found<Fields<'a>> {
        let (number, fields) = self.fields(number, base)?;
        if self.seen.insert(number) {
            Ok(fields)
        } else {
            Err(Problem::Damaged)
        }
    }

    fn body(&mut self, record: u32) -> Found<()> {
        let fields = self.own(Some(record), b"body")?;
        self.attributes(fields.attributes());
        let [mut lump, wire, transform] = refs(&fields)?;
        if transform.is_some() {
            self.transform(transform)?;
        }
        self.wires(wire);
        while lump.is_some() {
            let fields = self.own(lump, b"lump")?;
            let [next, shell] = refs(&fields)?;
            lump = next;
            let mut piece = Piece::default();
            let complete = self.shells(shell, &mut piece);
            if !piece.shells.is_empty() {
                self.body.brep.pieces.push(piece);
            }
            complete?;
        }
        Ok(())
    }

    /// Colour and database number. A chain that is broken only loses what comes later.
    fn attributes(&mut self, first: Option<u32>) {
        let mut next = first;
        while let Ok((number, record)) = self.record(next, b"attrib")
            && self.seen.insert(number)
            && let Ok(fields) = Fields::of(self.stream, self.segment, &record)
        {
            // Attributes of its own, a number, the next attribute, the one before and the owner.
            let [_, Int(_), Ref(following), Ref(_), Ref(_), own @ ..] = fields.all() else {
                return;
            };
            match (record.kind, own) {
                (b"cwkdbid", [Int(_), Int(id), ..]) => self.body.id = Some(*id),
                (b"rgb_color", [.., Real(red), Real(green), Real(blue)]) => {
                    self.body.colour = Some([*red, *green, *blue].map(|part| part.clamp(0.0, 1.0)));
                }
                _ => {}
            }
            next = *following;
        }
    }

    /// Three rows for the axes, one for the movement, then the scale.
    fn transform(&mut self, record: Option<u32>) -> Found<()> {
        let (_, fields) = self.fields(record, b"transform")?;
        let reals = fields.reals();
        let (rows, _) = reals.as_chunks::<3>();
        let rows: Vec<_> = rows.iter().copied().map(DVec3::from_array).collect();
        let (Some([x, y, z, origin]), Some(scale)) = (rows.first_chunk::<4>(), reals.get(12))
        else {
            return Err(Problem::Damaged);
        };
        let square = [x, y, z]
            .iter()
            .all(|axis| (axis.length() - 1.0).abs() < 1e-6)
            && x.cross(*y).distance(*z) < 1e-6;
        if !square || *scale <= 0.0 {
            return Err(Problem::Distorted);
        }
        self.place = Placement {
            x: *x,
            y: *y,
            z: *z,
            origin: *origin * self.place.scale,
            scale: self.place.scale * scale,
        };
        Ok(())
    }

    fn shells(&mut self, mut shell: Option<u32>, piece: &mut Piece) -> Found<()> {
        while shell.is_some() {
            let fields = self.own(shell, b"shell")?;
            let [next, subshell, face, wire] = refs(&fields)?;
            shell = next;
            self.wires(wire);
            let mut faces = Vec::new();
            let complete = self.faces(face, &mut faces);
            if !faces.is_empty() {
                piece.shells.push(faces);
            }
            complete?;
            if subshell.is_some() {
                return Err(Problem::shape(b"subshell"));
            }
        }
        Ok(())
    }

    fn faces(&mut self, mut next: Option<u32>, faces: &mut Vec<u32>) -> Found<()> {
        while next.is_some() {
            let fields = self.own(next, b"face")?;
            next = fields.refs().first().copied().flatten();
            match self.face(&fields) {
                Ok(face) => {
                    faces.push(place_in(self.body.brep.faces.len())?);
                    self.body.brep.faces.push(face);
                }
                Err(problem) => self.miss(Part::Face, problem),
            }
        }
        Ok(())
    }

    fn face(&mut self, fields: &Fields<'a>) -> Found<Face> {
        let [_, mut ring, _, _, surface] = refs(fields)?;
        let reversed = fields.first_bool()?;
        let (_, record) = self.record(surface, b"surface")?;
        let (surface, opposite) =
            geometry::surface(self.stream, self.segment, &record, &self.place)?;
        let mut loops = Vec::new();
        while ring.is_some() {
            let fields = self.own(ring, b"loop")?;
            let [next, coedge] = refs(&fields)?;
            ring = next;
            loops.push(self.ring(coedge)?);
        }
        Ok(Face {
            surface,
            forward: reversed == opposite,
            loops,
        })
    }

    fn ring(&mut self, first: Option<u32>) -> Found<Loop> {
        let mut uses = Vec::new();
        let mut point = None;
        let mut coedge = first;
        loop {
            let fields = self.own(coedge, b"coedge")?;
            let [next, _, _, edge] = refs(&fields)?;
            let against = fields.first_bool()?;
            match self.edge(edge)? {
                KnownEdge::Line { index, reversed } => uses.push(EdgeUse {
                    edge: index,
                    forward: against == reversed,
                }),
                KnownEdge::Point(vertex) => point = Some(vertex),
            }
            coedge = next;
            if coedge == first {
                break;
            }
        }
        Ok(match point {
            Some(vertex) if uses.is_empty() => Loop::Vertex(vertex),
            _ => Loop::Edges(uses),
        })
    }

    /// Lines without faces. They hang together by their coedges in any way.
    fn wires(&mut self, mut wire: Option<u32>) {
        while wire.is_some() {
            let fields = self.own(wire, b"wire");
            let Ok([next, first]) = fields.and_then(|fields| refs(&fields)) else {
                return self.miss(Part::Line, Problem::Damaged);
            };
            wire = next;
            let mut waiting: Vec<_> = first.into_iter().collect();
            while let Some(coedge) = waiting.pop() {
                if self.seen.contains(&coedge) {
                    continue;
                }
                match self.wire_edge(coedge) {
                    Ok(neighbours) => waiting.extend(neighbours.into_iter().flatten()),
                    Err(problem) => self.miss(Part::Line, problem),
                }
            }
        }
        self.body.brep.wires.sort_unstable();
        self.body.brep.wires.dedup();
    }

    /// Adds the edge of a coedge and names its neighbours.
    fn wire_edge(&mut self, coedge: u32) -> Found<[Option<u32>; 3]> {
        let fields = self.own(Some(coedge), b"coedge")?;
        let [next, previous, partner, edge] = refs(&fields)?;
        if let KnownEdge::Line { index, .. } = self.edge(edge)? {
            self.body.brep.wires.push(index);
        }
        Ok([next, previous, partner])
    }

    fn edge(&mut self, record: Option<u32>) -> Found<KnownEdge> {
        if let Some(known) = record.and_then(|number| self.edges.get(&number)) {
            return Ok(*known);
        }
        let (number, fields) = self.fields(record, b"edge")?;
        let [start, end, _, curve] = refs(&fields)?;
        let vertices = [self.vertex(start)?, self.vertex(end)?];
        let known = if curve.is_none() {
            if vertices[0] != vertices[1] {
                return Err(Problem::Damaged);
            }
            KnownEdge::Point(vertices[0])
        } else {
            let (edge, reversed) = self.read_edge(&fields, vertices, curve)?;
            let index = place_in(self.body.brep.edges.len())?;
            self.body.brep.edges.push(edge);
            KnownEdge::Line { index, reversed }
        };
        self.edges.insert(number, known);
        Ok(known)
    }

    /// The edge along its curve, and whether the record runs the other way.
    fn read_edge(
        &self,
        fields: &Fields<'a>,
        [start, end]: [u32; 2],
        curve: Option<u32>,
    ) -> Found<(Edge, bool)> {
        let (_, record) = self.record(curve, b"curve")?;
        let (curve, opposite) = geometry::curve(self.stream, self.segment, &record, &self.place)?;
        // A reversed edge or curve counts backwards from zero.
        let reversed = fields.first_bool()? != opposite;
        let vertices = if reversed { [end, start] } else { [start, end] };
        let range = match fields.reals().as_slice() {
            [from, to, ..] if from < to && reversed => [-to, -from],
            [from, to, ..] if from < to => [*from, *to],
            // With the larger number first the record says that it knows no range.
            _ => self.range_between(&curve, vertices)?,
        };
        let edge = Edge {
            curve,
            range,
            vertices,
        };
        Ok((edge, reversed))
    }

    fn range_between(&self, curve: &Curve, vertices: [u32; 2]) -> Found<[f64; 2]> {
        let [start, end] = vertices.map(|vertex| {
            let index = usize::try_from(vertex).ok()?;
            geometry::parameter(curve, *self.body.brep.vertices.get(index)?)
        });
        let (Some(start), Some(end)) = (start, end) else {
            return Err(Problem::Damaged);
        };
        let end = geometry::onwards(curve, start, end);
        if start < end {
            Ok([start, end])
        } else {
            Err(Problem::Damaged)
        }
    }

    fn vertex(&mut self, record: Option<u32>) -> Found<u32> {
        if let Some(index) = record.and_then(|number| self.vertices.get(&number)) {
            return Ok(*index);
        }
        let (number, fields) = self.fields(record, b"vertex")?;
        // The edge it belongs to comes first.
        let point = fields.refs().last().copied().flatten();
        let (_, mut fields) = self.fields(point, b"point")?;
        let point = self.place.point(fields.triple()?);
        let index = place_in(self.body.brep.vertices.len())?;
        self.body.brep.vertices.push(point);
        self.vertices.insert(number, index);
        Ok(index)
    }
}

/// The first records named in the fields.
fn refs<const N: usize>(fields: &Fields) -> Found<[Option<u32>; N]> {
    let refs = fields.refs();
    refs.first_chunk::<N>().copied().ok_or(Problem::Damaged)
}

fn place_in(length: usize) -> Found<u32> {
    u32::try_from(length).map_err(|_| Problem::Damaged)
}

fn note(part: Part, problem: &Problem, count: usize) -> Message {
    let (en, de) = match (part, count) {
        (Part::Body, _) => (
            "A part of the body is missing".to_owned(),
            "Ein Teil des Körpers fehlt".to_owned(),
        ),
        (Part::Face, 1) => (
            "One face is missing".to_owned(),
            "Eine Fläche fehlt".to_owned(),
        ),
        (Part::Face, _) => (
            format!("{count} faces are missing"),
            format!("{count} Flächen fehlen"),
        ),
        (Part::Line, 1) => (
            "One line is missing".to_owned(),
            "Eine Linie fehlt".to_owned(),
        ),
        (Part::Line, _) => (
            format!("{count} lines are missing"),
            format!("{count} Linien fehlen"),
        ),
    };
    let (why, warum) = match problem {
        Problem::Damaged => (
            "the data is damaged".to_owned(),
            "die Daten sind beschädigt".to_owned(),
        ),
        Problem::Distorted => (
            "it lies mirrored or distorted in the model".to_owned(),
            "er liegt gespiegelt oder verzerrt im Modell".to_owned(),
        ),
        Problem::Shape(shape) => (
            format!("FratoCAD does not know this shape yet ({shape})"),
            format!("diese Form kennt FratoCAD noch nicht ({shape})"),
        ),
    };
    Message::new(format!("{en}: {why}."), format!("{de}: {warum}."))
}
