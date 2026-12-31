//! The sections of a DXF file: header, layers, blocks, entities.

use std::collections::HashMap;

use frato_geom::DVec3;

use crate::color::ColorSpec;
use crate::entities::{
    Attr, Ctx, Group, Insert, Item, LtSpec, RawVertex, convert, old_polyline, raw_vertex,
};
use crate::error::{DxfError, Result};
use crate::note::{Skips, Why};
use crate::token::{Pair, Tokenizer, word};
use crate::xform::{Affine, Ocs};
use crate::{Color, Entity, Limits};

#[derive(Debug, Default)]
pub(crate) struct Header {
    pub version: String,
    pub insunits: Option<i64>,
    pub measurement: Option<i64>,
    pub codepage: Option<String>,
}

/// Reads the head of the file only: the version, units and code page. Fails with `NotDxf` when the
/// file does not begin like a DXF file.
pub(crate) fn read_header(data: &[u8], max_pairs: usize) -> Result<Header> {
    let mut tok = Tokenizer::new(data, max_pairs);
    let mut header = Header::default();
    match tok.next() {
        Ok(Some(p)) if p.code == 0 && word(p.val.text()) == b"SECTION" => {}
        _ => return Err(DxfError::NotDxf),
    }
    // Sections up to the first one that is not the header.
    loop {
        match tok.next()? {
            Some(p) if p.code == 2 => {
                if word(p.val.text()) != b"HEADER" {
                    return Ok(header);
                }
                break;
            }
            Some(_) => {}
            None => return Ok(header),
        }
    }
    let mut var: Vec<u8> = Vec::new();
    while let Some(p) = tok.next()? {
        match p.code {
            0 => break,
            9 => var = word(p.val.text()),
            _ => {
                let s = |p: &Pair| String::from_utf8_lossy(p.val.text()).trim().to_owned();
                match (var.as_slice(), p.code) {
                    (b"$ACADVER", 1) => header.version = s(&p),
                    (b"$INSUNITS", 70) => header.insunits = p.val.int(),
                    (b"$MEASUREMENT", 70) => header.measurement = p.val.int(),
                    (b"$DWGCODEPAGE", 3) => header.codepage = Some(s(&p)),
                    _ => {}
                }
            }
        }
    }
    Ok(header)
}

pub(crate) struct Block {
    pub base: DVec3,
    pub items: Vec<Item>,
    pub xref: bool,
    /// Its base point cannot be read, so nobody knows where it goes. A note says so once; its insertions
    /// give nothing.
    pub bad: bool,
}

pub(crate) struct Parsed {
    pub model: Vec<Item>,
    pub blocks: HashMap<String, Block>,
    /// The file has no end: its last element is not sure.
    pub truncated: bool,
}

/// Whether the next pair is this word after the code 0.
fn comes(tok: &mut Tokenizer, name: &[u8]) -> Result<bool> {
    let next = tok.peek()?;
    Ok(next.is_some_and(|p| p.code == 0 && word(p.val.text()) == name))
}

/// Whether the record that was just read is whole: another one follows, or at least began.
fn whole(tok: &mut Tokenizer) -> Result<bool> {
    Ok(tok.peek()?.is_some() || tok.next_began)
}

/// Reads the groups of the next record (the one that starts with code 0) into `buf`.
fn read_record<'a>(tok: &mut Tokenizer<'a>, buf: &mut Vec<Pair<'a>>) -> Result<Option<&'a [u8]>> {
    buf.clear();
    let Some(head) = tok.next()? else {
        return Ok(None);
    };
    let name = head.val.text();
    while let Some(p) = tok.peek()? {
        if p.code == 0 {
            break;
        }
        buf.push(p);
        tok.next()?;
    }
    Ok(Some(name))
}

fn skip_section(tok: &mut Tokenizer) -> Result<()> {
    while !comes(tok, b"EOF")?
        && let Some(p) = tok.next()?
    {
        if p.code == 0 && word(p.val.text()) == b"ENDSEC" {
            break;
        }
    }
    Ok(())
}

pub(crate) fn parse(data: &[u8], limits: &Limits, ctx: &mut Ctx) -> Result<Parsed> {
    let mut tok = Tokenizer::new(data, limits.max_pairs);
    let mut parsed = Parsed {
        model: Vec::new(),
        blocks: HashMap::new(),
        truncated: true,
    };
    let mut buf: Vec<Pair> = Vec::new();
    while let Some(p) = tok.next()? {
        if p.code != 0 {
            continue;
        }
        match word(p.val.text()).as_slice() {
            b"EOF" => {
                parsed.truncated = false;
                break;
            }
            b"SECTION" => {}
            _ => continue,
        }
        let Some(name) = tok.next()? else { break };
        match word(name.val.text()).as_slice() {
            b"TABLES" => tables(&mut tok, &mut buf, ctx)?,
            b"BLOCKS" => blocks(&mut tok, &mut buf, ctx, &mut parsed.blocks, limits)?,
            b"ENTITIES" => {
                let mut model = std::mem::take(&mut parsed.model);
                entities(&mut tok, &mut buf, ctx, &mut model)?;
                parsed.model = model;
                // The record that ended the section is ENDSEC (or a damaged file); skip to its end.
                skip_section(&mut tok)?;
            }
            _ => skip_section(&mut tok)?,
        }
    }
    Ok(parsed)
}

fn tables<'a>(tok: &mut Tokenizer<'a>, buf: &mut Vec<Pair<'a>>, ctx: &mut Ctx) -> Result<()> {
    while !comes(tok, b"EOF")? {
        if comes(tok, b"ENDSEC")? {
            tok.next()?;
            break;
        }
        let Some(kind) = read_record(tok, buf)? else {
            break;
        };
        if word(kind) != b"LAYER" {
            continue;
        }
        let g = Group::new(buf);
        let raw = g.text(2);
        if raw.is_empty() {
            continue;
        }
        let id = ctx.layers.id(raw, ctx.dec)?;
        let colour_index = g.find(62).and_then(|v| v.int());
        let spec = ColorSpec::from_groups(
            colour_index.map(|c| c.abs()),
            g.find(420).and_then(|v| v.int()),
        );
        let frozen = g.int(70, 0) & 1 == 1;
        let off = colour_index.is_some_and(|c| c < 0);
        let lt_name = ctx.dec.decode(g.text(6));
        let linetype = match ctx.linetypes.spec(&lt_name) {
            LtSpec::Named(i) => i,
            _ => 0,
        };
        if let Some(layer) = ctx.layers.list.get_mut(id) {
            layer.color = spec;
            layer.visible = !(frozen || off);
            layer.linetype = linetype;
        }
    }
    Ok(())
}

fn blocks<'a>(
    tok: &mut Tokenizer<'a>,
    buf: &mut Vec<Pair<'a>>,
    ctx: &mut Ctx,
    blocks: &mut HashMap<String, Block>,
    limits: &Limits,
) -> Result<()> {
    while !comes(tok, b"EOF")? {
        if comes(tok, b"ENDSEC")? {
            tok.next()?;
            break;
        }
        let Some(kind) = read_record(tok, buf)? else {
            break;
        };
        if word(kind) != b"BLOCK" {
            continue;
        }
        let (name, base, xref, bad) = {
            let g = Group::new(buf);
            let name = ctx.dec.decode(g.text(2));
            let base = DVec3::new(g.real(10, 0.0), g.real(20, 0.0), g.real(30, 0.0));
            let xref = g.int(70, 0) & 4 != 0;
            (name, base, xref, g.is_bad())
        };
        let mut items = Vec::new();
        entities(tok, buf, ctx, &mut items)?;
        // The ENDBLK record.
        if comes(tok, b"ENDBLK")? {
            read_record(tok, buf)?;
        }
        if blocks.len() >= limits.max_blocks {
            return Err(DxfError::Limit("number of blocks"));
        }
        if bad {
            ctx.skips.add(Why::Invalid, "BLOCK");
            items.clear();
        }
        let block = Block {
            base,
            items,
            xref,
            bad,
        };
        blocks.insert(name.to_uppercase(), block);
    }
    Ok(())
}

/// Reads entities until ENDSEC, ENDBLK or the next BLOCK (not consumed). In a file that was cut off, the
/// element at its end is left out.
fn entities<'a>(
    tok: &mut Tokenizer<'a>,
    buf: &mut Vec<Pair<'a>>,
    ctx: &mut Ctx,
    items: &mut Vec<Item>,
) -> Result<()> {
    let mut sub: Vec<Pair<'a>> = Vec::new();
    while let Some(p) = tok.peek()? {
        if p.code != 0 {
            tok.next()?;
            continue;
        }
        let kind = word(p.val.text());
        if matches!(
            kind.as_slice(),
            b"ENDSEC" | b"ENDBLK" | b"BLOCK" | b"SECTION" | b"EOF"
        ) {
            break;
        }
        let Some(name) = read_record(tok, buf)? else {
            break;
        };
        if !whole(tok)? {
            break;
        }
        match kind.as_slice() {
            b"POLYLINE" => {
                let mut vertices: Vec<RawVertex> = Vec::new();
                while comes(tok, b"VERTEX")? {
                    read_record(tok, &mut sub)?;
                    vertices.push(raw_vertex(&Group::new(&sub)));
                    if vertices.len() > ctx.limits.max_vertices {
                        return Err(DxfError::Limit("number of vertices"));
                    }
                }
                if tok.peek()?.is_none() {
                    // More vertices may have followed.
                    break;
                }
                end_of_chain(tok, &mut sub)?;
                let g = Group::new(buf);
                old_polyline(&g, &vertices, ctx, items)?;
            }
            b"INSERT" => {
                let wants_attribs = Group::new(buf).int(66, 0) == 1;
                convert(name, &Group::new(buf), ctx, items)?;
                if wants_attribs {
                    while comes(tok, b"ATTRIB")? {
                        let n = read_record(tok, &mut sub)?.unwrap_or(&b"ATTRIB"[..]);
                        if whole(tok)? {
                            convert(n, &Group::new(&sub), ctx, items)?;
                        }
                    }
                    end_of_chain(tok, &mut sub)?;
                }
            }
            _ => convert(name, &Group::new(buf), ctx, items)?,
        }
    }
    Ok(())
}

fn end_of_chain<'a>(tok: &mut Tokenizer<'a>, buf: &mut Vec<Pair<'a>>) -> Result<()> {
    if comes(tok, b"SEQEND")? {
        read_record(tok, buf)?;
    }
    Ok(())
}

/// What an element takes over from the block insertion it sits in.
#[derive(Clone, Copy)]
struct Parent {
    layer: usize,
    color: Option<Color>,
    lt: Option<usize>,
}

pub(crate) struct Instantiator<'p> {
    pub blocks: &'p HashMap<String, Block>,
    pub layer_colors: Vec<Color>,
    pub layer_lts: Vec<usize>,
    pub limits: &'p Limits,
    pub skips: &'p mut Skips,
    pub out: Vec<Entity>,
    pub vertices: usize,
    visits: usize,
}

impl<'p> Instantiator<'p> {
    pub(crate) fn new(
        blocks: &'p HashMap<String, Block>,
        layer_colors: Vec<Color>,
        layer_lts: Vec<usize>,
        limits: &'p Limits,
        skips: &'p mut Skips,
    ) -> Self {
        Self {
            blocks,
            layer_colors,
            layer_lts,
            limits,
            skips,
            out: Vec::new(),
            vertices: 0,
            visits: 0,
        }
    }

    pub(crate) fn run(&mut self, model: &[Item]) -> Result<()> {
        let root = Parent {
            layer: 0,
            color: None,
            lt: None,
        };
        self.emit(model, &Affine::IDENTITY, root, 0, &mut Vec::new())
    }

    fn visit(&mut self) -> Result<()> {
        self.visits += 1;
        if self.visits > self.limits.max_entities.saturating_mul(2) {
            return Err(DxfError::Limit("block expansion"));
        }
        Ok(())
    }

    fn resolve(&self, a: &Attr, parent: Parent) -> (usize, Color, usize) {
        let layer = if a.layer == 0 { parent.layer } else { a.layer };
        let layer_color = self
            .layer_colors
            .get(layer)
            .copied()
            .unwrap_or(Color::WHITE);
        let layer_lt = self.layer_lts.get(layer).copied().unwrap_or(0);
        let color = match a.color {
            ColorSpec::Fixed(c) => c,
            ColorSpec::ByLayer => layer_color,
            ColorSpec::ByBlock => parent.color.unwrap_or(layer_color),
        };
        let lt = match a.lt {
            LtSpec::Named(i) => i,
            LtSpec::ByLayer => layer_lt,
            LtSpec::ByBlock => parent.lt.unwrap_or(layer_lt),
        };
        (layer, color, lt)
    }

    fn emit(
        &mut self,
        items: &[Item],
        xf: &Affine,
        parent: Parent,
        depth: usize,
        stack: &mut Vec<String>,
    ) -> Result<()> {
        for item in items {
            self.visit()?;
            match item {
                Item::Shape(shape, a) => {
                    let (layer, color, linetype) = self.resolve(a, parent);
                    let shape = if depth == 0 {
                        shape.clone()
                    } else {
                        match shape.transformed(xf) {
                            Some((s, straightened)) => {
                                if straightened {
                                    self.skips.add(Why::ArcsStraightened, "");
                                }
                                s
                            }
                            None => {
                                self.skips.add(Why::Degenerate, shape.kind());
                                continue;
                            }
                        }
                    };
                    self.vertices = self.vertices.saturating_add(shape.vertex_count());
                    if self.vertices > self.limits.max_vertices {
                        return Err(DxfError::Limit("number of vertices"));
                    }
                    if self.out.len() >= self.limits.max_entities {
                        return Err(DxfError::Limit("number of elements"));
                    }
                    self.out.push(Entity {
                        layer,
                        color,
                        linetype,
                        shape,
                    });
                }
                Item::Insert(ins, a) => self.insert(ins, a, xf, parent, depth, stack)?,
            }
        }
        Ok(())
    }

    fn insert(
        &mut self,
        ins: &Insert,
        a: &Attr,
        xf: &Affine,
        parent: Parent,
        depth: usize,
        stack: &mut Vec<String>,
    ) -> Result<()> {
        if depth >= self.limits.max_nesting {
            self.skips.add(Why::TooDeep, &ins.name);
            return Ok(());
        }
        let Some(block) = self.blocks.get(&ins.block) else {
            self.skips.add(Why::MissingBlock, &ins.name);
            return Ok(());
        };
        if block.bad {
            return Ok(());
        }
        if block.xref {
            self.skips.add(Why::XRef, &ins.name);
            return Ok(());
        }
        if stack.contains(&ins.block) {
            self.skips.add(Why::CyclicBlock, &ins.name);
            return Ok(());
        }
        let (layer, color, lt) = self.resolve(a, parent);
        let child = Parent {
            layer,
            color: Some(color),
            lt: Some(lt),
        };
        let (s, c) = ins.rotation.sin_cos();
        let ocs: Ocs = ins.ocs;
        let colx = (ocs.x * c + ocs.y * s) * ins.scale.x;
        let coly = (ocs.y * c - ocs.x * s) * ins.scale.y;
        let colz = ocs.z * ins.scale.z;
        let linear = Affine {
            x: colx,
            y: coly,
            z: colz,
            t: DVec3::ZERO,
        };
        let base_shift = linear.vec(block.base);
        stack.push(ins.block.clone());
        let mut result = Ok(());
        'array: for row in 0..ins.rows {
            for col in 0..ins.cols {
                if let Err(e) = self.visit() {
                    result = Err(e);
                    break 'array;
                }
                let (cx, cy) = (col as f64 * ins.dx, row as f64 * ins.dy);
                let offset = ocs.x * (c * cx - s * cy) + ocs.y * (s * cx + c * cy);
                let local = Affine {
                    t: ins.origin + offset - base_shift,
                    ..linear
                };
                let total = xf.after(&local);
                if let Err(e) = self.emit(&block.items, &total, child, depth + 1, stack) {
                    result = Err(e);
                    break 'array;
                }
            }
        }
        stack.pop();
        result
    }
}
