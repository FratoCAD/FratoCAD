//! One DXF record (an entity, a list of groups) into drawing items, before blocks are resolved.

use std::cell::Cell;
use std::collections::HashMap;
use std::f64::consts::TAU;

use frato_geom::DVec3;

use crate::color::ColorSpec;
use crate::encoding::Decoder;
use crate::error::{DxfError, Result};
use crate::note::{Skips, Why};
use crate::text::{clean_mtext, clean_plain};
use crate::token::{Pair, Val};
use crate::xform::{Conic, Ocs, sweep_of, upright_polyline};
use crate::{Anchor, Hatch, Limits, Line, Polyline, Shape, Spline, Text, Vertex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LtSpec {
    ByLayer,
    ByBlock,
    Named(usize),
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Attr {
    pub layer: usize,
    pub color: ColorSpec,
    pub lt: LtSpec,
}

#[derive(Debug, Clone)]
pub(crate) struct Insert {
    /// Upper case, as blocks are looked up.
    pub block: String,
    pub name: String,
    pub origin: DVec3,
    pub ocs: Ocs,
    pub rotation: f64,
    pub scale: DVec3,
    pub cols: usize,
    pub rows: usize,
    pub dx: f64,
    pub dy: f64,
}

#[derive(Debug, Clone)]
pub(crate) enum Item {
    Shape(Shape, Attr),
    Insert(Insert, Attr),
}

pub(crate) struct LayerInfo {
    pub name: String,
    pub color: ColorSpec,
    pub visible: bool,
    pub linetype: usize,
}

/// Layers by name; names are case insensitive, `0` always exists.
pub(crate) struct Layers {
    pub list: Vec<LayerInfo>,
    by_raw: HashMap<Vec<u8>, usize>,
    by_name: HashMap<String, usize>,
    max: usize,
}

impl Layers {
    pub(crate) fn new(max: usize) -> Self {
        let mut l = Self {
            list: Vec::new(),
            by_raw: HashMap::new(),
            by_name: HashMap::new(),
            max,
        };
        l.list.push(LayerInfo {
            name: "0".to_owned(),
            color: ColorSpec::Fixed(crate::Color::WHITE),
            visible: true,
            linetype: 0,
        });
        l.by_name.insert("0".to_owned(), 0);
        l
    }

    pub(crate) fn id(&mut self, raw: &[u8], dec: &Decoder) -> Result<usize> {
        if let Some(&i) = self.by_raw.get(raw) {
            return Ok(i);
        }
        let name = dec.decode(raw);
        let key = name.to_uppercase();
        let i = match self.by_name.get(&key) {
            Some(&i) => i,
            None => {
                if self.list.len() >= self.max {
                    return Err(DxfError::Limit("number of layers"));
                }
                let i = self.list.len();
                self.list.push(LayerInfo {
                    name,
                    color: ColorSpec::Fixed(crate::Color::WHITE),
                    visible: true,
                    linetype: 0,
                });
                self.by_name.insert(key, i);
                i
            }
        };
        if self.by_raw.len() < 1_000_000 {
            self.by_raw.insert(raw.to_vec(), i);
        }
        Ok(i)
    }
}

/// Line type names; index 0 is continuous.
pub(crate) struct Linetypes {
    pub list: Vec<String>,
    by_name: HashMap<String, usize>,
}

impl Linetypes {
    pub(crate) fn new() -> Self {
        let mut by_name = HashMap::new();
        by_name.insert("CONTINUOUS".to_owned(), 0);
        Self {
            list: vec!["Continuous".to_owned()],
            by_name,
        }
    }

    pub(crate) fn id(&mut self, name: &str) -> usize {
        let key = name.to_uppercase();
        if let Some(&i) = self.by_name.get(&key) {
            return i;
        }
        if self.list.len() >= 10_000 {
            return 0;
        }
        let i = self.list.len();
        self.list.push(name.to_owned());
        self.by_name.insert(key, i);
        i
    }

    pub(crate) fn spec(&mut self, name: &str) -> LtSpec {
        match name.trim().to_uppercase().as_str() {
            "" | "BYLAYER" => LtSpec::ByLayer,
            "BYBLOCK" => LtSpec::ByBlock,
            _ => LtSpec::Named(self.id(name.trim())),
        }
    }
}

pub(crate) struct Ctx<'d> {
    pub dec: &'d Decoder,
    pub layers: Layers,
    pub linetypes: Linetypes,
    pub skips: Skips,
    pub limits: &'d Limits,
    pub vertices: usize,
}

impl Ctx<'_> {
    fn add_vertices(&mut self, n: usize) -> Result<()> {
        self.vertices = self.vertices.saturating_add(n);
        if self.vertices > self.limits.max_vertices {
            return Err(DxfError::Limit("number of vertices"));
        }
        Ok(())
    }
}

/// The groups of one record.
pub(crate) struct Group<'p, 'a> {
    pub pairs: &'p [Pair<'a>],
    bad: Cell<bool>,
}

impl<'p, 'a> Group<'p, 'a> {
    pub(crate) fn new(pairs: &'p [Pair<'a>]) -> Self {
        Self {
            pairs,
            bad: Cell::new(false),
        }
    }

    pub(crate) fn find(&self, code: i32) -> Option<Val<'a>> {
        self.pairs.iter().find(|p| p.code == code).map(|p| p.val)
    }

    pub(crate) fn has(&self, code: i32) -> bool {
        self.pairs.iter().any(|p| p.code == code)
    }

    pub(crate) fn real(&self, code: i32, default: f64) -> f64 {
        match self.find(code) {
            None => default,
            Some(v) => v.real().unwrap_or_else(|| {
                self.bad.set(true);
                default
            }),
        }
    }

    pub(crate) fn int(&self, code: i32, default: i64) -> i64 {
        match self.find(code) {
            None => default,
            Some(v) => v.int().unwrap_or_else(|| {
                self.bad.set(true);
                default
            }),
        }
    }

    /// The number of one group, for elements that repeat a code.
    fn value(&self, pair: &Pair) -> f64 {
        pair.val.real().unwrap_or_else(|| {
            self.bad.set(true);
            0.0
        })
    }

    pub(crate) fn text(&self, code: i32) -> &'a [u8] {
        self.find(code).map_or(&[][..], |v| v.text())
    }

    /// The n-th point: groups 10/20/30, 11/21/31, ...
    fn point(&self, n: i32) -> DVec3 {
        DVec3::new(
            self.real(10 + n, 0.0),
            self.real(20 + n, 0.0),
            self.real(30 + n, 0.0),
        )
    }

    fn ocs(&self) -> Ocs {
        if self.has(210) || self.has(220) || self.has(230) {
            Ocs::new(DVec3::new(
                self.real(210, 0.0),
                self.real(220, 0.0),
                self.real(230, 0.0),
            ))
        } else {
            Ocs::new(DVec3::Z)
        }
    }

    pub(crate) fn is_bad(&self) -> bool {
        self.bad.get()
    }
}

pub(crate) fn attr(g: &Group, ctx: &mut Ctx) -> Result<Attr> {
    let raw = g.text(8);
    let layer = ctx
        .layers
        .id(if raw.is_empty() { b"0" } else { raw }, ctx.dec)?;
    let color = ColorSpec::from_groups(
        g.find(62).and_then(|v| v.int()),
        g.find(420).and_then(|v| v.int()),
    );
    let lt = ctx.linetypes.spec(&ctx.dec.decode(g.text(6)));
    Ok(Attr { layer, color, lt })
}

fn kind_name(kind: &[u8]) -> String {
    String::from_utf8_lossy(kind).to_ascii_uppercase()
}

fn degrees(d: f64) -> f64 {
    d.to_radians()
}

/// Converts one entity record. Elements that cannot be drawn are counted in `ctx.skips`.
pub(crate) fn convert(kind: &[u8], g: &Group, ctx: &mut Ctx, out: &mut Vec<Item>) -> Result<()> {
    let name = kind_name(kind);
    match name.as_str() {
        "VIEWPORT" | "ATTDEF" | "SEQEND" | "ENDBLK" | "ENDSEC" | "BLOCK" => return Ok(()),
        _ => {}
    }
    if g.int(67, 0) == 1 {
        ctx.skips.add(Why::PaperSpace, &name);
        return Ok(());
    }
    if g.int(60, 0) == 1 {
        ctx.skips.add(Why::Hidden, &name);
        return Ok(());
    }
    let a = attr(g, ctx)?;
    let shapes: Vec<Shape> = match name.as_str() {
        "LINE" => {
            let (p, q) = (g.point(0), g.point(1));
            if (p - q).length() > 0.0 {
                vec![Shape::Line(Line { a: p, b: q })]
            } else {
                degenerate(g, ctx, &name)
            }
        }
        "POINT" => vec![Shape::Point(g.point(0))],
        "CIRCLE" | "ARC" => {
            let ocs = g.ocs();
            let r = g.real(40, 0.0);
            let (t0, sweep) = if name == "ARC" {
                let (s, e) = (degrees(g.real(50, 0.0)), degrees(g.real(51, 0.0)));
                (s, sweep_of(s, e))
            } else {
                (0.0, TAU)
            };
            let conic = Conic {
                c: ocs.to_world(g.point(0)),
                u: ocs.x * r,
                v: ocs.y * r,
                t0,
                sweep,
            };
            one(conic.into_shape(), g, ctx, &name)
        }
        "ELLIPSE" => {
            let ocs = g.ocs();
            let major = g.point(1);
            let ratio = g.real(40, 1.0);
            let (s, e) = (g.real(41, 0.0), g.real(42, TAU));
            let conic = Conic {
                c: g.point(0),
                u: major,
                v: ocs.z.cross(major) * ratio,
                t0: s,
                sweep: sweep_of(s, e),
            };
            one(conic.into_shape(), g, ctx, &name)
        }
        "LWPOLYLINE" => one(lwpolyline(g, ctx)?, g, ctx, &name),
        "SPLINE" => one(spline(g, ctx)?, g, ctx, &name),
        "TEXT" => one(text(g, ctx, Kind::Text).map(Shape::Text), g, ctx, &name),
        "ATTRIB" => {
            if g.int(70, 0) & 1 == 1 {
                Vec::new()
            } else {
                one(text(g, ctx, Kind::Attrib).map(Shape::Text), g, ctx, &name)
            }
        }
        "MTEXT" => {
            // Groups after "101 Embedded Object" belong to the column data, not to the text.
            let cut = g
                .pairs
                .iter()
                .position(|p| p.code == 101)
                .unwrap_or(g.pairs.len());
            let main = Group::new(g.pairs.get(..cut).unwrap_or(g.pairs));
            let t = text(&main, ctx, Kind::Mtext).map(Shape::Text);
            if main.is_bad() {
                g.bad.set(true);
            }
            one(t, g, ctx, &name)
        }
        "HATCH" => one(hatch(g, ctx)?.map(Shape::Hatch), g, ctx, &name),
        "SOLID" | "TRACE" | "3DFACE" => {
            let ocs = if name == "3DFACE" {
                Ocs::new(DVec3::Z)
            } else {
                g.ocs()
            };
            let p: Vec<DVec3> = (0..4).map(|i| ocs.to_world(g.point(i))).collect();
            // The fourth corner of a SOLID is the third in the outline.
            let order: [usize; 4] = if name == "3DFACE" {
                [0, 1, 2, 3]
            } else {
                [0, 1, 3, 2]
            };
            let mut v: Vec<Vertex> = order
                .iter()
                .filter_map(|&i| p.get(i).copied())
                .map(|pos| Vertex { pos, bulge: 0.0 })
                .collect();
            if v.len() == 4
                && let (Some(a), Some(b)) = (v.get(2), v.get(3))
                && (a.pos - b.pos).length() < 1e-12
            {
                v.pop();
            }
            ctx.add_vertices(v.len())?;
            vec![Shape::Polyline(Polyline {
                vertices: v,
                closed: true,
                normal: DVec3::Z,
            })]
        }
        "LEADER" => {
            let mut v = Vec::new();
            for p in g.pairs {
                match p.code {
                    10 => v.push(DVec3::new(g.value(p), 0.0, 0.0)),
                    20 => {
                        if let Some(l) = v.last_mut() {
                            l.y = g.value(p);
                        }
                    }
                    30 => {
                        if let Some(l) = v.last_mut() {
                            l.z = g.value(p);
                        }
                    }
                    _ => {}
                }
            }
            if v.len() >= 2 {
                ctx.add_vertices(v.len())?;
                vec![Shape::Polyline(Polyline {
                    vertices: v
                        .into_iter()
                        .map(|pos| Vertex { pos, bulge: 0.0 })
                        .collect(),
                    closed: false,
                    normal: DVec3::Z,
                })]
            } else {
                Vec::new()
            }
        }
        "INSERT" | "DIMENSION" => {
            let dim = name == "DIMENSION";
            let raw = g.text(2);
            if raw.is_empty() {
                if dim {
                    ctx.skips.add(Why::DimensionWithoutDrawing, "");
                }
                return Ok(());
            }
            let block = ctx.dec.decode(raw);
            let ocs = if dim { Ocs::new(DVec3::Z) } else { g.ocs() };
            let (scale, cols, rows) = if dim {
                (DVec3::ONE, 1, 1)
            } else {
                (
                    DVec3::new(g.real(41, 1.0), g.real(42, 1.0), g.real(43, 1.0)),
                    g.int(70, 1).clamp(1, 1_000_000) as usize,
                    g.int(71, 1).clamp(1, 1_000_000) as usize,
                )
            };
            let insert = Insert {
                block: block.to_uppercase(),
                name: block,
                origin: if dim {
                    DVec3::ZERO
                } else {
                    ocs.to_world(g.point(0))
                },
                ocs,
                rotation: if dim { 0.0 } else { degrees(g.real(50, 0.0)) },
                scale,
                cols,
                rows,
                dx: if dim { 0.0 } else { g.real(44, 0.0) },
                dy: if dim { 0.0 } else { g.real(45, 0.0) },
            };
            if g.is_bad() {
                ctx.skips.add(Why::Invalid, &name);
            } else {
                out.push(Item::Insert(insert, a));
            }
            return Ok(());
        }
        "RAY"
        | "XLINE"
        | "MLINE"
        | "IMAGE"
        | "WIPEOUT"
        | "OLE2FRAME"
        | "3DSOLID"
        | "BODY"
        | "REGION"
        | "SURFACE"
        | "MESH"
        | "TOLERANCE"
        | "SHAPE"
        | "UNDERLAY"
        | "PDFUNDERLAY"
        | "DGNUNDERLAY"
        | "DWFUNDERLAY"
        | "LIGHT"
        | "SECTION"
        | "HELIX"
        | "ARC_DIMENSION"
        | "LARGE_RADIAL_DIMENSION"
        | "MULTILEADER"
        | "MLEADER"
        | "TABLE"
        | "POLYLINE" => {
            if name == "POLYLINE" || name == "MESH" {
                ctx.skips.add(Why::Mesh, &name);
            } else {
                ctx.skips.add(Why::Unsupported, &name);
            }
            return Ok(());
        }
        _ => {
            ctx.skips.add(Why::Unsupported, &name);
            return Ok(());
        }
    };
    if g.is_bad() {
        ctx.skips.add(Why::Invalid, &name);
        return Ok(());
    }
    for s in shapes {
        out.push(Item::Shape(s, a));
    }
    Ok(())
}

fn degenerate(_g: &Group, ctx: &mut Ctx, name: &str) -> Vec<Shape> {
    ctx.skips.add(Why::Degenerate, name);
    Vec::new()
}

fn one(shape: Option<Shape>, g: &Group, ctx: &mut Ctx, name: &str) -> Vec<Shape> {
    match shape {
        Some(s) => {
            ctx.vertices = ctx.vertices.saturating_add(s.vertex_count());
            vec![s]
        }
        None => {
            if !g.is_bad() {
                ctx.skips.add(Why::Degenerate, name);
            }
            Vec::new()
        }
    }
}

fn lwpolyline(g: &Group, ctx: &mut Ctx) -> Result<Option<Shape>> {
    let ocs = g.ocs();
    let elevation = g.real(38, 0.0);
    let mut raw: Vec<(f64, f64, f64)> = Vec::new();
    for p in g.pairs {
        let value = || g.value(p);
        match p.code {
            10 => raw.push((value(), 0.0, 0.0)),
            20 => {
                if let Some(l) = raw.last_mut() {
                    l.1 = value();
                }
            }
            42 => {
                if let Some(l) = raw.last_mut() {
                    l.2 = value();
                }
            }
            _ => {}
        }
    }
    ctx.add_vertices(raw.len())?;
    if raw.len() < 2 {
        return Ok(None);
    }
    let mut poly = Polyline {
        vertices: raw
            .into_iter()
            .map(|(x, y, bulge)| Vertex {
                pos: ocs.to_world(DVec3::new(x, y, elevation)),
                bulge,
            })
            .collect(),
        closed: g.int(70, 0) & 1 == 1,
        normal: ocs.z,
    };
    upright_polyline(&mut poly);
    Ok(Some(Shape::Polyline(poly)))
}

/// An old style POLYLINE with its VERTEX records (already collected by the caller).
pub(crate) struct RawVertex {
    pub pos: DVec3,
    pub bulge: f64,
    pub flags: i64,
    /// It has an unreadable number, and so has its polyline.
    pub bad: bool,
}

pub(crate) fn old_polyline(
    g: &Group,
    vertices: &[RawVertex],
    ctx: &mut Ctx,
    out: &mut Vec<Item>,
) -> Result<()> {
    let flags = g.int(70, 0);
    // 16 polygon mesh, 64 polyface mesh: surfaces, not lines.
    if flags & (16 | 64) != 0 {
        ctx.skips.add(Why::Mesh, "POLYLINE");
        return Ok(());
    }
    if g.int(67, 0) == 1 {
        ctx.skips.add(Why::PaperSpace, "POLYLINE");
        return Ok(());
    }
    if g.int(60, 0) == 1 {
        ctx.skips.add(Why::Hidden, "POLYLINE");
        return Ok(());
    }
    let a = attr(g, ctx)?;
    let three_d = flags & 8 != 0;
    let ocs = if three_d { Ocs::new(DVec3::Z) } else { g.ocs() };
    let elevation = g.real(30, 0.0);
    // Vertices of 16 are the frame of a curve fitted polyline: not on the curve.
    let verts: Vec<Vertex> = vertices
        .iter()
        .filter(|v| v.flags & 16 == 0)
        .map(|v| {
            let mut p = v.pos;
            if !three_d && p.z == 0.0 {
                p.z = elevation;
            }
            Vertex {
                pos: ocs.to_world(p),
                bulge: v.bulge,
            }
        })
        .collect();
    ctx.add_vertices(verts.len())?;
    if g.is_bad() || vertices.iter().any(|v| v.bad) {
        ctx.skips.add(Why::Invalid, "POLYLINE");
        return Ok(());
    }
    if verts.len() < 2 {
        ctx.skips.add(Why::Degenerate, "POLYLINE");
        return Ok(());
    }
    let mut poly = Polyline {
        vertices: verts,
        closed: flags & 1 == 1,
        normal: ocs.z,
    };
    upright_polyline(&mut poly);
    out.push(Item::Shape(Shape::Polyline(poly), a));
    Ok(())
}

pub(crate) fn raw_vertex(g: &Group) -> RawVertex {
    RawVertex {
        pos: g.point(0),
        bulge: g.real(42, 0.0),
        flags: g.int(70, 0),
        bad: g.is_bad(),
    }
}

fn spline(g: &Group, ctx: &mut Ctx) -> Result<Option<Shape>> {
    let flags = g.int(70, 0);
    let degree = g.int(71, 3).clamp(0, 64) as usize;
    let mut knots = Vec::new();
    let mut weights = Vec::new();
    let mut control: Vec<DVec3> = Vec::new();
    let mut fit: Vec<DVec3> = Vec::new();
    for p in g.pairs {
        let v = p.val.real();
        if matches!(p.code, 10 | 20 | 30 | 11 | 21 | 31 | 40 | 41) && v.is_none() {
            g.bad.set(true);
            continue;
        }
        let v = v.unwrap_or(0.0);
        match p.code {
            40 => knots.push(v),
            41 => weights.push(v),
            10 => control.push(DVec3::new(v, 0.0, 0.0)),
            20 => {
                if let Some(l) = control.last_mut() {
                    l.y = v;
                }
            }
            30 => {
                if let Some(l) = control.last_mut() {
                    l.z = v;
                }
            }
            11 => fit.push(DVec3::new(v, 0.0, 0.0)),
            21 => {
                if let Some(l) = fit.last_mut() {
                    l.y = v;
                }
            }
            31 => {
                if let Some(l) = fit.last_mut() {
                    l.z = v;
                }
            }
            _ => {}
        }
    }
    ctx.add_vertices(knots.len() + control.len() + fit.len())?;
    let s = Spline {
        degree,
        control,
        weights: if flags & 4 != 0 { weights } else { Vec::new() },
        knots,
        fit,
        closed: flags & 1 != 0,
    };
    if s.control.len() < 2 && s.fit.len() < 2 {
        return Ok(None);
    }
    if !s.valid() {
        ctx.skips.add(Why::SplineFallback, "SPLINE");
    }
    Ok(Some(Shape::Spline(s)))
}

fn limit_text(s: String, max: usize, ctx: &mut Ctx) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => {
            ctx.skips.add(Why::TextCut, "");
            let mut s = s;
            s.truncate(i);
            s
        }
        None => s,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Text,
    Attrib,
    Mtext,
}

/// The angle in the world of a text that is turned by `angle` in its own plane.
fn turned(ocs: &Ocs, angle: f64) -> f64 {
    let along = ocs.x * angle.cos() + ocs.y * angle.sin();
    if along.x.abs() + along.y.abs() > 1e-12 {
        along.y.atan2(along.x)
    } else {
        angle
    }
}

fn text(g: &Group, ctx: &mut Ctx, kind: Kind) -> Option<Text> {
    if kind == Kind::Mtext {
        let mut content = String::new();
        for p in g.pairs {
            if p.code == 3 || p.code == 1 {
                content.push_str(&ctx.dec.decode(p.val.text()));
            }
        }
        let content = limit_text(clean_mtext(&content), ctx.limits.max_text, ctx);
        if content.trim().is_empty() {
            return None;
        }
        let rotation = if g.has(11) || g.has(21) {
            g.real(21, 0.0).atan2(g.real(11, 0.0))
        } else {
            // The reference says radians, the files hold degrees. They count in the plane of the text.
            turned(&g.ocs(), degrees(g.real(50, 0.0)))
        };
        Some(Text {
            position: g.point(0),
            anchor: Anchor::from_attachment(g.int(71, 1)),
            height: g.real(40, 0.0),
            rotation,
            width_factor: 1.0,
            content,
        })
    } else {
        let content = limit_text(
            clean_plain(&ctx.dec.decode(g.text(1))),
            ctx.limits.max_text,
            ctx,
        );
        if content.trim().is_empty() {
            return None;
        }
        let ocs = g.ocs();
        // In an ATTRIB group 73 is the length of the field.
        let vertical = if kind == Kind::Attrib { 74 } else { 73 };
        let (h, v) = (g.int(72, 0), g.int(vertical, 0));
        let aligned = (h != 0 || v != 0) && h != 3 && h != 5 && g.has(11);
        let at = if aligned { g.point(1) } else { g.point(0) };
        let anchor = if aligned {
            Anchor::from_text_align(h, v)
        } else {
            // Without the second point the first is the left end of the base line.
            Anchor::BaselineLeft
        };
        let rotation = turned(&ocs, degrees(g.real(50, 0.0)));
        let wf = g.real(41, 1.0);
        Some(Text {
            position: ocs.to_world(at),
            anchor,
            height: g.real(40, 0.0),
            rotation,
            width_factor: if wf > 0.0 { wf } else { 1.0 },
            content,
        })
    }
}

/// The parameter of the point of an ellipse that is seen from its centre at this angle to the long axis.
fn ellipse_parameter(angle: f64, ratio: f64) -> f64 {
    let (s, c) = angle.sin_cos();
    (s / ratio).atan2(c)
}

/// Walks the groups of a hatch in order.
struct Cursor<'p, 'a> {
    pairs: &'p [Pair<'a>],
    pos: usize,
    /// Nothing from here on belongs to what is read now.
    end: usize,
    /// A group was not there.
    lacks: bool,
    /// Codes that do not come any more. Whoever looked for them again and again would go through all of
    /// the hatch each time.
    absent: Vec<i32>,
    /// The mark of the hatch for an unreadable number.
    bad: &'p Cell<bool>,
}

impl<'a> Cursor<'_, 'a> {
    /// Marks the hatch if the number is there and cannot be read.
    fn checked<T>(&self, number: Option<T>) -> Option<T> {
        if number.is_none() {
            self.bad.set(true);
        }
        number
    }

    /// The value of the next group with this code.
    fn expect(&mut self, code: i32) -> Option<Val<'a>> {
        if self.absent.contains(&code) {
            self.lacks = true;
            return None;
        }
        let rest = self.pairs.get(self.pos..self.end)?;
        let Some(i) = rest.iter().position(|p| p.code == code) else {
            self.lacks = true;
            if self.end == self.pairs.len() {
                self.absent.push(code);
            }
            return None;
        };
        self.pos += i + 1;
        rest.get(i).map(|p| p.val)
    }

    /// The kind of the next edge of this path. Until [`Cursor::leave_edges`] only its own groups are found then.
    fn next_edge(&mut self) -> Option<Val<'a>> {
        // The next edge, the next path, and what comes behind the last one.
        let begins = |p: &Pair| matches!(p.code, 72 | 92 | 75 | 98);
        let rest = self.pairs.get(self.pos..)?;
        let first = rest.iter().position(begins)?;
        let kind = rest.get(first).filter(|p| p.code == 72)?;
        self.pos += first + 1;
        let own = rest.get(first + 1..)?.iter().position(begins);
        self.end = own.map_or(self.pairs.len(), |own| self.pos + own);
        self.lacks = false;
        Some(kind.val)
    }

    fn leave_edges(&mut self) {
        self.end = self.pairs.len();
    }

    fn real(&mut self, code: i32) -> Option<f64> {
        let value = self.expect(code)?;
        self.checked(value.real())
    }

    fn int(&mut self, code: i32) -> Option<i64> {
        let value = self.expect(code)?;
        self.checked(value.int())
    }

    /// The value of the very next group, if it has this code: one that a file may leave out.
    fn optional(&mut self, code: i32) -> Option<f64> {
        let next = self.pairs.get(self.pos).filter(|p| p.code == code)?;
        self.pos += 1;
        self.checked(next.val.real())
    }
}

fn hatch(g: &Group, ctx: &mut Ctx) -> Result<Option<Hatch>> {
    let ocs = g.ocs();
    let elevation = g.real(30, 0.0);
    let pattern = ctx.dec.decode(g.text(2));
    let solid = g.int(70, 0) == 1;
    let Some(start) = g.pairs.iter().position(|p| p.code == 91) else {
        return Ok(None);
    };
    let mut cur = Cursor {
        pairs: g.pairs,
        pos: start,
        end: g.pairs.len(),
        lacks: false,
        absent: Vec::new(),
        bad: &g.bad,
    };
    let Some(count) = cur.int(91) else {
        return Ok(None);
    };
    let to_world = |x: f64, y: f64| ocs.to_world(DVec3::new(x, y, elevation));
    let mut loops: Vec<Vec<Shape>> = Vec::new();
    for _ in 0..count.clamp(0, 1_000_000) {
        let Some(flags) = cur.int(92) else { break };
        let mut pieces: Vec<Shape> = Vec::new();
        if flags & 2 != 0 {
            // A polyline path.
            let has_bulge = cur.int(72).unwrap_or(0) != 0;
            let closed = cur.int(73).unwrap_or(1) != 0;
            let n = cur.int(93).unwrap_or(0).max(0) as usize;
            let mut vertices = Vec::new();
            for _ in 0..n.min(g.pairs.len()) {
                let (Some(x), Some(y)) = (cur.real(10), cur.real(20)) else {
                    break;
                };
                let bulge = if has_bulge {
                    cur.optional(42).unwrap_or(0.0)
                } else {
                    0.0
                };
                vertices.push(Vertex {
                    pos: to_world(x, y),
                    bulge,
                });
            }
            ctx.add_vertices(vertices.len())?;
            if vertices.len() >= 2 {
                let mut poly = Polyline {
                    vertices,
                    closed,
                    normal: ocs.z,
                };
                upright_polyline(&mut poly);
                pieces.push(Shape::Polyline(poly));
            }
        } else {
            let n = cur.int(93).unwrap_or(0).max(0) as usize;
            for _ in 0..n.min(g.pairs.len()) {
                let Some(kind) = cur.next_edge() else {
                    ctx.skips.add(Why::EdgeWithoutNumbers, "");
                    break;
                };
                let Some(kind) = cur.checked(kind.int()) else {
                    break;
                };
                let piece = match kind {
                    1 => match (cur.real(10), cur.real(20), cur.real(11), cur.real(21)) {
                        (Some(x0), Some(y0), Some(x1), Some(y1)) => Some(Shape::Line(Line {
                            a: to_world(x0, y0),
                            b: to_world(x1, y1),
                        })),
                        _ => None,
                    },
                    2 => {
                        let c = (cur.real(10), cur.real(20), cur.real(40));
                        let a = (cur.real(50), cur.real(51), cur.int(73));
                        match (c, a) {
                            ((Some(x), Some(y), Some(r)), (Some(s), Some(e), ccw)) => {
                                let (s, e) = (degrees(s), degrees(e));
                                // A clockwise edge stores its angles mirrored: it is the counterclockwise
                                // arc from -end to -start.
                                let (s, e) = if ccw.unwrap_or(1) == 0 {
                                    (-e, -s)
                                } else {
                                    (s, e)
                                };
                                Conic {
                                    c: to_world(x, y),
                                    u: ocs.x * r,
                                    v: ocs.y * r,
                                    t0: s,
                                    sweep: sweep_of(s, e),
                                }
                                .into_shape()
                            }
                            _ => None,
                        }
                    }
                    3 => {
                        let c = (cur.real(10), cur.real(20), cur.real(11), cur.real(21));
                        let a = (cur.real(40), cur.real(50), cur.real(51), cur.int(73));
                        match (c, a) {
                            (
                                (Some(x), Some(y), Some(mx), Some(my)),
                                (Some(ratio), Some(s), Some(e), ccw),
                            ) => {
                                // The same as for an arc, but the conic counts by its parameter.
                                let (s, e) = (degrees(s), degrees(e));
                                let (s, e) = if ccw.unwrap_or(1) == 0 {
                                    (-e, -s)
                                } else {
                                    (s, e)
                                };
                                let (s, e) =
                                    (ellipse_parameter(s, ratio), ellipse_parameter(e, ratio));
                                let major = ocs.to_world(DVec3::new(mx, my, 0.0));
                                Conic {
                                    c: to_world(x, y),
                                    u: major,
                                    v: ocs.z.cross(major) * ratio,
                                    t0: s,
                                    sweep: sweep_of(s, e),
                                }
                                .into_shape()
                            }
                            _ => None,
                        }
                    }
                    4 => hatch_spline(&mut cur, &to_world, ctx)?,
                    _ => None,
                };
                if piece.is_none() && cur.lacks {
                    ctx.skips.add(Why::EdgeWithoutNumbers, "");
                }
                // All that a curve may lack is its direction. A whole circle is the same either way.
                let is_open = match &piece {
                    Some(Shape::Arc(_)) => true,
                    Some(Shape::Ellipse(own)) => !own.is_full(),
                    _ => false,
                };
                if is_open && cur.lacks {
                    ctx.skips.add(Why::EdgeWithoutDirection, "");
                }
                pieces.extend(piece);
            }
            cur.leave_edges();
        }
        if !pieces.is_empty() {
            loops.push(pieces);
        }
    }
    if loops.is_empty() {
        return Ok(None);
    }
    Ok(Some(Hatch {
        loops,
        solid,
        pattern,
    }))
}

fn hatch_spline(
    cur: &mut Cursor,
    to_world: &dyn Fn(f64, f64) -> DVec3,
    ctx: &mut Ctx,
) -> Result<Option<Shape>> {
    let (Some(degree), Some(rational), Some(periodic), Some(nk), Some(nc)) = (
        cur.int(94),
        cur.int(73),
        cur.int(74),
        cur.int(95),
        cur.int(96),
    ) else {
        return Ok(None);
    };
    let bound = cur.pairs.len();
    let mut knots = Vec::new();
    for _ in 0..(nk.max(0) as usize).min(bound) {
        match cur.real(40) {
            Some(k) => knots.push(k),
            None => return Ok(None),
        }
    }
    let mut control = Vec::new();
    let mut weights = Vec::new();
    for _ in 0..(nc.max(0) as usize).min(bound) {
        let (Some(x), Some(y)) = (cur.real(10), cur.real(20)) else {
            return Ok(None);
        };
        control.push(to_world(x, y));
        if rational != 0 {
            weights.push(cur.optional(42).unwrap_or(1.0));
        }
    }
    ctx.add_vertices(knots.len() + control.len())?;
    Ok(Some(Shape::Spline(Spline {
        degree: degree.clamp(0, 64) as usize,
        control,
        weights,
        knots,
        fit: Vec::new(),
        closed: periodic != 0,
    })))
}
