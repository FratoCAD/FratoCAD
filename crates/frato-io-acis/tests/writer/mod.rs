//! Writes ACIS streams in the forms that cadwork writes. The tests of other crates use it too.

use std::collections::BTreeMap;
use std::f64::consts::PI;

/// One field of a record.
#[derive(Clone, Copy)]
pub enum F {
    Int(i32),
    Real(f64),
    Bool(bool),
    Ref(usize),
    None,
    Triple([f64; 3]),
    Name(&'static str),
    Open,
    Close,
}

/// One record: its name from the special to the general, and what comes behind the beginning that
/// all records share.
pub type Record = (&'static [&'static str], Vec<F>);

/// How a stream writes the number that stands for a name.
#[derive(Clone, Copy, PartialEq)]
pub enum Numbers {
    /// `body%1`, and later only `%1`.
    Digits,
    /// The same with four bytes for the number.
    Bytes,
    /// The oldest streams write every name out. They have no segments either.
    None,
}

/// The names of a segment so far.
pub struct Names {
    numbers: Numbers,
    known: Vec<&'static str>,
}

impl Names {
    pub fn new(numbers: Numbers) -> Self {
        let known = Vec::new();
        Self { numbers, known }
    }
}

/// The records of one body as one segment, with a name table of its own.
pub fn segment(number: i32, records: &[Record]) -> Vec<u8> {
    segment_with(Numbers::Bytes, number, records)
}

pub fn segment_with(numbers: Numbers, number: i32, records: &[Record]) -> Vec<u8> {
    let names = &mut Names::new(numbers);
    let bytes = written(names, records);
    let length = i32::try_from(bytes.len()).unwrap();
    let mut head = Vec::new();
    put(
        &mut head,
        names,
        &[F::Int(number), F::Int(length), F::Bool(true)],
    );
    head.extend(bytes);
    head
}

pub fn written(names: &mut Names, records: &[Record]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (place, (name, fields)) in records.iter().enumerate() {
        for (at, part) in name.iter().enumerate() {
            let tag = if at + 1 == name.len() { 13 } else { 14 };
            put_name(&mut bytes, names, tag, part);
        }
        // What stands in front of the fields: attributes, one or two numbers and the history. The
        // attributes of a body come right behind it.
        let start = match name.last() {
            Some(&"body") => vec![F::Ref(place + 1), F::Int(-1), F::Int(-1), F::None],
            Some(&"attrib" | &"transform") => vec![F::None, F::Int(-1)],
            _ => vec![F::None, F::Int(-1), F::Int(-1), F::None],
        };
        put(&mut bytes, names, &start);
        put(&mut bytes, names, fields);
        bytes.push(17);
    }
    bytes
}

/// A name is written out once and then replaced by its number.
pub fn put_name(bytes: &mut Vec<u8>, names: &mut Names, tag: u8, name: &'static str) {
    let known = names.known.iter().position(|known| *known == name);
    let place = known.unwrap_or_else(|| {
        names.known.push(name);
        names.known.len() - 1
    });
    let number = u32::try_from(place + 1).unwrap();
    let mut text = Vec::new();
    if known.is_none() || names.numbers == Numbers::None {
        text.extend(name.as_bytes());
    }
    match names.numbers {
        Numbers::Digits => text.extend(format!("%{number}").as_bytes()),
        Numbers::Bytes => {
            text.push(b'%');
            text.extend(number.to_le_bytes());
        }
        Numbers::None => {}
    }
    bytes.extend([tag, u8::try_from(text.len()).unwrap()]);
    bytes.extend(text);
}

pub fn put(bytes: &mut Vec<u8>, names: &mut Names, fields: &[F]) {
    for field in fields {
        match *field {
            F::Int(value) => {
                bytes.push(4);
                bytes.extend(value.to_le_bytes());
            }
            F::Real(value) => {
                bytes.push(6);
                bytes.extend(value.to_le_bytes());
            }
            F::Bool(value) => bytes.push(if value { 10 } else { 11 }),
            F::Ref(record) => {
                bytes.push(12);
                bytes.extend(i32::try_from(record).unwrap().to_le_bytes());
            }
            F::None => {
                bytes.push(12);
                bytes.extend((-1i32).to_le_bytes());
            }
            F::Triple(values) => {
                bytes.push(19);
                values.iter().for_each(|v| bytes.extend(v.to_le_bytes()));
            }
            F::Name(name) => put_name(bytes, names, 13, name),
            F::Open => bytes.push(15),
            F::Close => bytes.push(16),
        }
    }
}

/// `bodies` is what the header claims.
pub fn stream(bodies: u32, segments: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = header(bodies);
    bytes.extend(KEY);
    let count = F::Int(i32::try_from(segments.len()).unwrap());
    put(&mut bytes, &mut Names::new(Numbers::None), &[count]);
    bytes.extend(segments.concat());
    bytes.extend(END);
    bytes
}

pub const KEY: &[u8] = b"\x0a\x07\x03key";
pub const END: &[u8] = b"\x0d\x10End-of-ACIS-data";

/// Several bodies in the oldest form: no key and no segments, and the records of all bodies are
/// numbered through.
pub fn old_stream(bodies: &[Vec<Record>]) -> Vec<u8> {
    let mut records = Vec::<Record>::new();
    for body in bodies {
        let before = records.len();
        records.extend(body.iter().cloned().map(|(name, mut fields)| {
            for field in &mut fields {
                if let F::Ref(record) = field {
                    *record += before;
                }
            }
            (name, fields)
        }));
    }
    let mut bytes = header(u32::try_from(bodies.len()).unwrap());
    bytes.extend(written(&mut Names::new(Numbers::None), &records));
    bytes.extend(END);
    bytes
}

pub fn header(bodies: u32) -> Vec<u8> {
    let mut bytes = b"ACIS BinaryFile".to_vec();
    for number in [3200, 0, bodies, 2] {
        bytes.extend(number.to_le_bytes());
    }
    for text in ["cadwork", "ACIS", "today"] {
        bytes.extend([7, u8::try_from(text.len()).unwrap()]);
        bytes.extend(text.as_bytes());
    }
    // One unit is one millimetre, says the header. The numbers are metres all the same.
    put(
        &mut bytes,
        &mut Names::new(Numbers::None),
        &[F::Real(1.0), F::Real(1e-6), F::Real(1e-10)],
    );
    bytes
}

/// Edges, and whether the loop runs against them.
pub type Ring = Vec<(usize, bool)>;

/// A solid by its corners, edges and faces, in metres.
#[derive(Default)]
pub struct Shape {
    pub points: Vec<[f64; 3]>,
    /// From and to, whether the edge runs against its curve, from where to where on it.
    pub edges: Vec<(usize, usize, bool, [f64; 2], Record)>,
    /// Surface, whether the face looks the other way, and its loops.
    pub faces: Vec<(Record, bool, Vec<Ring>)>,
}

pub const LINE: &[&str] = &["straight", "curve"];
pub const CIRCLE: &[&str] = &["ellipse", "curve"];
pub const PLANE: &[&str] = &["plane", "surface"];
pub const CONE: &[&str] = &["cone", "surface"];
pub const ENDLESS: [F; 2] = [F::Bool(false); 2];

/// A circle about an axis along Z, with the way from its centre to its start.
pub fn circle(centre: [f64; 3], start: [f64; 3]) -> Vec<F> {
    let mut fields = [centre, [0.0, 0.0, 1.0], start].map(F::Triple).to_vec();
    fields.push(F::Real(1.0));
    fields.extend(ENDLESS);
    fields
}

/// A cone or cylinder about an axis along Z by one of its circles and what the radius grows by with
/// the height. That is sine / cosine in the format, so both change their sign with the side.
pub fn cone(centre: [f64; 3], radius: f64, growth: f64, inward: bool) -> Record {
    let sign = if inward { -1.0 } else { 1.0 };
    let (sine, cosine) = growth.atan().sin_cos();
    let mut fields = circle(centre, [radius, 0.0, 0.0]);
    fields.extend([sine * sign, cosine * sign, radius].map(F::Real));
    fields.push(F::Bool(false));
    fields.extend([ENDLESS, ENDLESS].concat());
    (CONE, fields)
}

impl Shape {
    /// 200 x 100 x 50 mm.
    pub fn block() -> Self {
        Self::beam([0.2, 0.1, 0.05], 0.0)
    }

    /// A box with one corner at the origin of the world. Each of its planes is given by a point
    /// `away` from the first corner, along the plane.
    pub fn beam(size: [f64; 3], away: f64) -> Self {
        let mut shape = Self::default();
        for n in 0..8 {
            let far = |bit: i32, size: f64| f64::from(n / bit % 2) * size;
            let point = [far(1, size[0]), far(2, size[1]), far(4, size[2])];
            shape.points.push(point);
        }
        // Counter-clockwise seen from outside, with the way out and one along the face.
        type V = [f64; 3];
        let (x, y, z): (V, V, V) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
        let back = |v: V| v.map(|part| -part);
        let sides = [
            ([0, 2, 3, 1], back(z), x),
            ([4, 5, 7, 6], z, x),
            ([0, 1, 5, 4], back(y), x),
            ([2, 6, 7, 3], y, x),
            ([0, 4, 6, 2], back(x), y),
            ([1, 3, 7, 5], x, y),
        ];
        let mut known = BTreeMap::new();
        for (corners, normal, along) in sides {
            let mut uses = Vec::new();
            for at in 0..4 {
                let (from, to) = (corners[at], corners[(at + 1) % 4]);
                if let Some(edge) = known.get(&(to, from)) {
                    uses.push((*edge, true));
                    continue;
                }
                known.insert((from, to), shape.edges.len());
                uses.push((shape.edges.len(), false));
                shape.line(from, to);
            }
            let corner = shape.points[corners[0]];
            let origin = F::Triple([0, 1, 2].map(|i| corner[i] + along[i] * away));
            let mut fields = vec![origin, F::Triple(normal), F::Triple(along), F::Bool(false)];
            fields.extend([ENDLESS, ENDLESS].concat());
            shape.faces.push(((PLANE, fields), false, vec![uses]));
        }
        shape
    }

    /// Every second line runs against its curve and every third is given without its range, which
    /// the format says with 1 to 0. The parameter counts half metres; every fifth line says so with
    /// a unit direction and its length behind it, the others with one of length 0.5.
    pub fn line(&mut self, from: usize, to: usize) {
        let number = self.edges.len();
        let (a, b) = (self.points[from], self.points[to]);
        let length: f64 = (0..3).map(|i| (b[i] - a[i]).abs()).sum();
        let against = number % 2 == 1;
        let unit = [0, 1, 2].map(|i| (b[i] - a[i]) / length * if against { -1.0 } else { 1.0 });
        let range = if number.is_multiple_of(3) {
            [1.0, 0.0]
        } else {
            [0.0, length * 2.0]
        };
        let mut fields = if number.is_multiple_of(5) {
            vec![F::Triple(a), F::Triple(unit), F::Real(0.5)]
        } else {
            vec![F::Triple(a), F::Triple(unit.map(|part| part / 2.0))]
        };
        fields.extend(ENDLESS);
        self.edges.push((from, to, against, range, (LINE, fields)));
    }

    /// The block with a hole through its thickness, of 10 mm radius at the bottom and `top` metres
    /// at the top. The hole's surface looks away from its axis or, with `inward`, to it, which the
    /// format says with a negative cosine; the face then says the rest.
    pub fn drilled(top: f64, inward: bool) -> Self {
        let mut shape = Self::block();
        let first = shape.edges.len();
        for (height, radius) in [(0.0, 0.01), (0.05, top)] {
            let point = shape.points.len();
            shape.points.push([0.1 + radius, 0.05, height]);
            // The upper rim is given without its range.
            let range = if height > 0.0 {
                [1.0, 0.0]
            } else {
                [0.0, 2.0 * PI]
            };
            let curve = (CIRCLE, circle([0.1, 0.05, height], [radius, 0.0, 0.0]));
            shape.edges.push((point, point, false, range, curve));
        }
        shape.faces[0].2.push(vec![(first, false)]);
        shape.faces[1].2.push(vec![(first + 1, true)]);
        let side = cone([0.1, 0.05, 0.0], 0.01, (top - 0.01) / 0.05, inward);
        let rims = vec![vec![(first, true)], vec![(first + 1, false)]];
        shape.faces.push((side, !inward, rims));
        shape
    }

    /// A body turned about the Z axis, from its rims upwards: height and radius, how far the centre
    /// lies beside the axis against Y, and the angle at which the circle starts.
    pub fn turned(rims: &[[f64; 4]]) -> Self {
        let mut shape = Self::default();
        for (number, [height, radius, beside, start]) in rims.iter().copied().enumerate() {
            let out = [radius * start.cos(), radius * start.sin(), 0.0];
            shape.points.push([out[0], out[1] - beside, height]);
            let curve = (CIRCLE, circle([0.0, -beside, height], out));
            let edge = (number, number, false, [0.0, 2.0 * PI], curve);
            shape.edges.push(edge);
        }
        // Every other face first, so that they do not simply follow on each other.
        let mut pairs: Vec<_> = rims.windows(2).enumerate().collect();
        pairs.sort_by_key(|(number, _)| number % 2);
        for (number, pair) in pairs {
            let [from, to] = [pair[0], pair[1]];
            let growth = (to[1] - from[1]) / (to[0] - from[0]);
            let side = cone([0.0, 0.0, from[0]], from[1], growth, false);
            let rims = vec![vec![(number, false)], vec![(number + 1, true)]];
            shape.faces.push((side, false, rims));
        }
        let last = rims.len() - 1;
        for (rim, up) in [(0, false), (last, true)] {
            let centre = F::Triple([0.0, 0.0, rims[rim][0]]);
            let normal = F::Triple([0.0, 0.0, if up { 1.0 } else { -1.0 }]);
            let mut fields = vec![centre, normal, F::Triple([1.0, 0.0, 0.0]), F::Bool(false)];
            fields.extend([ENDLESS, ENDLESS].concat());
            let loops = vec![vec![(rim, !up)]];
            shape.faces.push(((PLANE, fields), false, loops));
        }
        shape
    }

    pub fn records(&self, id: i32) -> Vec<Record> {
        let loops: usize = self.faces.iter().map(|face| face.2.len()).sum();
        // Body, colour, number, lump and shell come first.
        let faces = 5;
        let first_loop = faces + 2 * self.faces.len();
        let coedges = first_loop + loops;
        let uses = self.faces.iter().flat_map(|face| face.2.iter().flatten());
        let edges = coedges + uses.count();
        let vertices = edges + 2 * self.edges.len();
        let next = |at: usize, count: usize| {
            if at + 1 < count {
                F::Ref(at + 1)
            } else {
                F::None
            }
        };

        let attribute = |next: F, rest: &[F]| {
            let mut fields = vec![next, F::None, F::Ref(0), F::Int(14_675_654)];
            fields.extend(rest);
            fields
        };
        let mut records: Vec<Record> = vec![
            (
                &["body"],
                vec![F::Int(0), F::Ref(3), F::None, F::None, F::Bool(false)],
            ),
            (
                &["rgb_color", "st", "attrib"],
                attribute(F::Ref(2), &[F::Real(0.5), F::Real(0.25), F::Real(1.0)]),
            ),
            (
                &["cwkdbid", "cwkbase", "attrib"],
                attribute(F::None, &[F::Int(id), F::Int(0)]),
            ),
            (
                &["lump"],
                vec![F::None, F::Ref(4), F::Ref(0), F::Bool(false)],
            ),
            (
                &["shell"],
                vec![
                    F::None,
                    F::None,
                    F::Ref(faces),
                    F::None,
                    F::Ref(3),
                    F::Bool(false),
                ],
            ),
        ];
        let mut ring = first_loop;
        for (at, (surface, reversed, loops)) in self.faces.iter().enumerate() {
            let place = faces + 2 * at;
            let next = match next(at, self.faces.len()) {
                F::Ref(_) => F::Ref(place + 2),
                _ => F::None,
            };
            let mut fields = vec![next, F::Ref(ring), F::Ref(4), F::None, F::Ref(place + 1)];
            fields.extend([F::Bool(*reversed), F::Bool(false), F::Bool(false)]);
            records.push((&["face"], fields));
            records.push(surface.clone());
            ring += loops.len();
        }
        let mut coedge = coedges;
        for (at, (_, _, loops)) in self.faces.iter().enumerate() {
            for (number, uses) in loops.iter().enumerate() {
                let next = match next(number, loops.len()) {
                    F::Ref(_) => F::Ref(records.len() + 1),
                    _ => F::None,
                };
                let face = F::Ref(faces + 2 * at);
                records.push((&["loop"], vec![next, F::Ref(coedge), face, F::Bool(false)]));
                coedge += uses.len();
            }
        }
        for uses in self.faces.iter().flat_map(|face| &face.2) {
            let start = records.len();
            for (at, (edge, against)) in uses.iter().enumerate() {
                let next = F::Ref(start + (at + 1) % uses.len());
                let previous = F::Ref(start + (at + uses.len() - 1) % uses.len());
                let edge = F::Ref(edges + 2 * edge);
                let rest = [F::Bool(*against), F::None, F::None];
                records.push((
                    &["coedge"],
                    [&[next, previous, F::None, edge], &rest[..]].concat(),
                ));
            }
        }
        for (from, to, against, [start, end], curve) in &self.edges {
            let (from, to) = (F::Ref(vertices + 2 * from), F::Ref(vertices + 2 * to));
            let curve_at = F::Ref(records.len() + 1);
            let against = F::Bool(*against);
            records.push((
                &["edge"],
                vec![
                    from,
                    F::Real(*start),
                    to,
                    F::Real(*end),
                    F::None,
                    curve_at,
                    against,
                ],
            ));
            records.push(curve.clone());
        }
        for point in &self.points {
            records.push((&["vertex"], vec![F::None, F::Ref(records.len() + 1)]));
            records.push((&["point"], vec![F::Triple(*point)]));
        }
        records
    }
}
