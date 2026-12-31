//! What a plan under the model holds, how it is stored in a file and how it lands in the world.
//!
//! A plan is flat: chains of points in the plan's own millimetres, grouped by layer and colour, and
//! texts. The numbers are whole multiples of 0.01 millimetre, which keeps them small, makes a
//! saved plan read back the same, and is far finer than a drawing ever is. Where the plan lies in
//! the world is a [`Placement`]: a plane, a shift and a turn in it. Moving a plan changes the
//! placement only; the points stay behind an `Arc` that every undo step shares.

use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

use frato_geom::DVec3;
use serde::{Deserialize, Serialize};

use crate::scene::{ScenePlanGroup, ScenePlanText, ScenePlanTextGroup};

/// Millimetres in one stored unit.
pub(crate) const UNIT: f64 = 0.01;
/// Most points of one plan, and of all plans of a drawing.
pub(crate) const MAX_PLAN_POINTS: usize = 12_000_000;
pub(crate) const MAX_TOTAL_POINTS: usize = 24_000_000;
pub(crate) const MAX_PLANS: usize = 16;
pub(crate) const MAX_TEXTS: usize = 100_000;
pub(crate) const MAX_LAYERS: usize = 20_000;
/// Groups of one plan; more colours than this are drawn in the last group.
pub(crate) const MAX_GROUPS: usize = 65_535;
const MAX_TEXT_CHARS: usize = 500;
const MAX_NAME: usize = 200;
/// Furthest that a plan is shifted in its plane, in millimetres.
const MAX_SHIFT: f64 = 1.0e10;

/// The lower left and the upper right corner of a box, in millimetres.
pub(crate) type Extent = ([f64; 2], [f64; 2]);

/// A layer of the file the plan came from.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LayerInfo {
    pub name: String,
    /// Colour of the layer in the file.
    pub colour: [u8; 3],
}

/// The chains of one layer in one colour.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Group {
    pub layer: u32,
    pub colour: [u8; 3],
    /// Where each chain ends in `points`.
    pub ends: Vec<u32>,
    pub closed: Vec<bool>,
    pub points: Vec<[i32; 2]>,
}

impl Group {
    /// The chains, each with its closed mark.
    pub fn chains(&self) -> impl Iterator<Item = (&[[i32; 2]], bool)> + '_ {
        let starts = std::iter::once(0).chain(self.ends.iter().copied());
        starts
            .zip(self.ends.iter().copied())
            .zip(self.closed.iter().copied())
            .filter_map(|((from, to), closed)| {
                let chain = self.points.get(from as usize..to as usize)?;
                Some((chain, closed))
            })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PlanText {
    pub layer: u32,
    pub at: [i32; 2],
    /// In units of 0.01 millimetre.
    pub height: u32,
    pub rotation: f64,
    /// Which point of the text is at `at`: row * 3 + column, with the rows baseline, bottom, middle
    /// and top and the columns left, centre and right (0 to 11). Files of version 1 have none (0).
    pub anchor: u8,
    pub text: String,
}

/// How far across (0 left, 1 right) and up (0 bottom or baseline, 1 top) the text lies from its
/// place, from the anchor code.
pub(crate) fn align_of(anchor: u8) -> [f32; 2] {
    let across = f32::from(anchor % 3) * 0.5;
    let up = match anchor / 3 {
        2 => 0.5,
        3 => 1.0,
        _ => 0.0,
    };
    [across, up]
}

/// The points of a plan. Never changes after it is made.
#[derive(Debug)]
pub(crate) struct PlanData {
    pub layers: Vec<LayerInfo>,
    pub groups: Vec<Group>,
    pub texts: Vec<PlanText>,
    points: usize,
    hash: u64,
    encoded: OnceLock<Arc<Vec<u8>>>,
}

impl PartialEq for PlanData {
    fn eq(&self, other: &Self) -> bool {
        self.hash == other.hash
            && self.points == other.points
            && self.groups.len() == other.groups.len()
            && self.texts.len() == other.texts.len()
    }
}

fn mix(hash: u64, value: u64) -> u64 {
    (hash ^ value)
        .wrapping_mul(0x0000_0100_0000_01b3)
        .rotate_left(23)
}

impl PlanData {
    pub fn new(layers: Vec<LayerInfo>, groups: Vec<Group>, texts: Vec<PlanText>) -> Self {
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        let mut points = 0;
        for group in &groups {
            hash = mix(hash, u64::from(group.layer));
            hash = mix(
                hash,
                u64::from_le_bytes([
                    group.colour[0],
                    group.colour[1],
                    group.colour[2],
                    0,
                    0,
                    0,
                    0,
                    0,
                ]),
            );
            points += group.points.len();
            for point in &group.points {
                hash = mix(
                    hash,
                    (u64::from(point[0] as u32) << 32) | u64::from(point[1] as u32),
                );
            }
            for end in &group.ends {
                hash = mix(hash, u64::from(*end));
            }
            for closed in &group.closed {
                hash = mix(hash, u64::from(*closed));
            }
        }
        for text in &texts {
            hash = mix(
                hash,
                (u64::from(text.at[0] as u32) << 32) | u64::from(text.at[1] as u32),
            );
            hash = mix(hash, text.text.len() as u64 | u64::from(text.anchor) << 32);
        }
        Self {
            layers,
            groups,
            texts,
            points,
            hash,
            encoded: OnceLock::new(),
        }
    }

    pub fn empty() -> Self {
        Self::new(Vec::new(), Vec::new(), Vec::new())
    }

    pub fn point_count(&self) -> usize {
        self.points
    }

    pub fn chain_count(&self) -> usize {
        self.groups.iter().map(|g| g.ends.len()).sum()
    }

    /// The box around all points, in the plan's millimetres.
    pub fn extent(&self) -> Option<Extent> {
        let all = self
            .groups
            .iter()
            .flat_map(|g| g.points.iter())
            .chain(self.texts.iter().map(|t| &t.at));
        let mut found: Option<([i32; 2], [i32; 2])> = None;
        for point in all {
            found = Some(match found {
                None => (*point, *point),
                Some((low, high)) => (
                    [low[0].min(point[0]), low[1].min(point[1])],
                    [high[0].max(point[0]), high[1].max(point[1])],
                ),
            });
        }
        found.map(|(low, high)| {
            (
                low.map(|v| f64::from(v) * UNIT),
                high.map(|v| f64::from(v) * UNIT),
            )
        })
    }

    /// The box around the points of the lines on the layers that `shown` names, around their texts
    /// if they have no lines, without the one point in two hundred furthest out on each side: a
    /// stray point would make a plan of 100 m reach over 10 km.
    pub fn usual_extent(&self, shown: impl Fn(u32) -> bool) -> Option<Extent> {
        const MAX_SAMPLES: usize = 200_000;
        let lines = || self.groups.iter().filter(|g| shown(g.layer));
        let count: usize = lines().map(|g| g.points.len()).sum();
        let every = count.div_ceil(MAX_SAMPLES).max(1);
        let mut points: Vec<[i32; 2]> = lines()
            .flat_map(|g| g.points.iter().copied())
            .step_by(every)
            .collect();
        if points.is_empty() {
            points.extend(self.texts.iter().filter(|t| shown(t.layer)).map(|t| t.at));
        }
        let cut = points.len() / 200;
        let mut ends = |axis: fn(&[i32; 2]) -> i32| {
            points.sort_unstable_by_key(axis);
            let low = points.get(cut).map(axis)?;
            let high = points.get(points.len().checked_sub(cut + 1)?).map(axis)?;
            Some([low, high].map(|v| f64::from(v) * UNIT))
        };
        let ([left, right], [bottom, top]) = (ends(|p| p[0])?, ends(|p| p[1])?);
        Some(([left, bottom], [right, top]))
    }

    /// The bytes of the entry in the file, made once.
    pub fn encoded(&self) -> Arc<Vec<u8>> {
        Arc::clone(self.encoded.get_or_init(|| Arc::new(encode(self))))
    }
}

// ---- the entry in the file ----

const MAGIC: &[u8; 4] = b"FRPL";
/// Version 1 has no anchor of a text; it is read, and written no more.
const VERSION: u8 = 2;

fn put(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn zigzag(value: i64) -> u64 {
    ((value << 1) ^ (value >> 63)) as u64
}

fn unzigzag(value: u64) -> i64 {
    ((value >> 1) as i64) ^ -((value & 1) as i64)
}

fn put_text(out: &mut Vec<u8>, text: &str) {
    put(out, text.len() as u64);
    out.extend_from_slice(text.as_bytes());
}

fn encode(data: &PlanData) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.points * 3 + 64);
    out.extend_from_slice(MAGIC);
    out.push(VERSION);
    put(&mut out, data.layers.len() as u64);
    for layer in &data.layers {
        put_text(&mut out, &layer.name);
        out.extend_from_slice(&layer.colour);
    }
    put(&mut out, data.groups.len() as u64);
    for group in &data.groups {
        put(&mut out, u64::from(group.layer));
        out.extend_from_slice(&group.colour);
        put(&mut out, group.ends.len() as u64);
        let mut last = [0_i64; 2];
        for (chain, closed) in group.chains() {
            put(&mut out, ((chain.len() as u64) << 1) | u64::from(closed));
            for point in chain {
                let now = [i64::from(point[0]), i64::from(point[1])];
                put(&mut out, zigzag(now[0] - last[0]));
                put(&mut out, zigzag(now[1] - last[1]));
                last = now;
            }
        }
    }
    put(&mut out, data.texts.len() as u64);
    for text in &data.texts {
        put(&mut out, u64::from(text.layer));
        put(&mut out, zigzag(i64::from(text.at[0])));
        put(&mut out, zigzag(i64::from(text.at[1])));
        put(&mut out, u64::from(text.height));
        out.extend_from_slice(&text.rotation.to_le_bytes());
        out.push(text.anchor);
        put_text(&mut out, &text.text);
    }
    out
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn byte(&mut self) -> Option<u8> {
        let byte = *self.bytes.get(self.at)?;
        self.at += 1;
        Some(byte)
    }

    fn take(&mut self, count: usize) -> Option<&[u8]> {
        let end = self.at.checked_add(count)?;
        let part = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(part)
    }

    fn varint(&mut self) -> Option<u64> {
        let mut value = 0_u64;
        for shift in (0..64).step_by(7) {
            let byte = self.byte()?;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }

    /// A count that cannot be larger than what is left of the bytes allows, nor than `most`.
    fn count(&mut self, most: usize, per_item: usize) -> Option<usize> {
        let value = usize::try_from(self.varint()?).ok()?;
        let left = self.bytes.len().saturating_sub(self.at);
        (value <= most && value.checked_mul(per_item)? <= left).then_some(value)
    }

    fn text(&mut self, most: usize) -> Option<String> {
        let length = self.count(most, 1)?;
        String::from_utf8(self.take(length)?.to_vec()).ok()
    }

    fn delta(&mut self, last: &mut i64) -> Option<i32> {
        let now = last.checked_add(unzigzag(self.varint()?))?;
        *last = now;
        i32::try_from(now).ok()
    }
}

/// Reads an entry of a file. Anything wrong, or beyond the limits, gives `None`.
pub(crate) fn decode(bytes: &[u8]) -> Option<PlanData> {
    let mut reader = Reader { bytes, at: 0 };
    if reader.take(4)? != MAGIC {
        return None;
    }
    let version = reader.byte()?;
    if version != 1 && version != VERSION {
        return None;
    }
    let mut layers = Vec::new();
    for _ in 0..reader.count(MAX_LAYERS, 4)? {
        let name = reader.text(MAX_NAME * 4)?;
        let colour: [u8; 3] = reader.take(3)?.try_into().ok()?;
        layers.push(LayerInfo { name, colour });
    }
    let mut groups = Vec::new();
    let mut total = 0_usize;
    for _ in 0..reader.count(MAX_GROUPS, 6)? {
        let layer = u32::try_from(reader.varint()?).ok()?;
        if layer as usize >= layers.len() {
            return None;
        }
        let colour: [u8; 3] = reader.take(3)?.try_into().ok()?;
        let chains = reader.count(MAX_PLAN_POINTS, 3)?;
        let mut group = Group {
            layer,
            colour,
            ..Group::default()
        };
        let mut last = [0_i64; 2];
        for _ in 0..chains {
            let head = reader.varint()?;
            let length = usize::try_from(head >> 1).ok()?;
            total = total.checked_add(length)?;
            let left = bytes.len().saturating_sub(reader.at);
            if total > MAX_PLAN_POINTS || length.checked_mul(2)? > left {
                return None;
            }
            for _ in 0..length {
                let x = reader.delta(&mut last[0])?;
                let y = reader.delta(&mut last[1])?;
                group.points.push([x, y]);
            }
            group.ends.push(u32::try_from(group.points.len()).ok()?);
            group.closed.push(head & 1 == 1);
        }
        groups.push(group);
    }
    let mut texts = Vec::new();
    for _ in 0..reader.count(MAX_TEXTS, 12)? {
        let layer = u32::try_from(reader.varint()?).ok()?;
        let x = i32::try_from(unzigzag(reader.varint()?)).ok()?;
        let y = i32::try_from(unzigzag(reader.varint()?)).ok()?;
        let height = u32::try_from(reader.varint()?).ok()?;
        let rotation = f64::from_le_bytes(reader.take(8)?.try_into().ok()?);
        let anchor = if version >= 2 { reader.byte()? } else { 0 };
        let text = reader.text(MAX_TEXT_CHARS * 4)?;
        if !rotation.is_finite() || layer as usize >= layers.len() || anchor > 11 {
            return None;
        }
        texts.push(PlanText {
            layer,
            at: [x, y],
            height,
            rotation,
            anchor,
            text,
        });
    }
    (reader.at == bytes.len()).then(|| PlanData::new(layers, groups, texts))
}

// ---- where the plan lies ----

/// A plane of the world, and the shift and turn of the plan inside it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Placement {
    pub origin: DVec3,
    /// Unit vectors, at right angles to each other.
    pub x: DVec3,
    pub y: DVec3,
    /// Millimetres in the plane, applied after the turn.
    pub shift: [f64; 2],
    /// Radians, counterclockwise seen from the side the normal points to, about the plan's origin.
    pub turn: f64,
}

impl Placement {
    /// The ground at a height.
    pub fn ground(height: f64) -> Self {
        Self {
            origin: DVec3::new(0.0, 0.0, height),
            x: DVec3::X,
            y: DVec3::Y,
            shift: [0.0, 0.0],
            turn: 0.0,
        }
    }

    /// A plane through `origin`; the axes are made unit vectors at right angles, `y` keeps its
    /// side. `None` if they are parallel or the numbers are not usable.
    pub fn in_plane(origin: DVec3, x: DVec3, y: DVec3) -> Option<Self> {
        let x = x.try_normalize()?;
        let y = (y - x * y.dot(x)).try_normalize()?;
        (origin.is_finite() && y.is_finite()).then_some(Self {
            origin,
            x,
            y,
            shift: [0.0, 0.0],
            turn: 0.0,
        })
    }

    /// Plan millimetres to the plane's own coordinates.
    pub fn plane_of(&self, p: [f64; 2]) -> [f64; 2] {
        let (s, c) = self.turn.sin_cos();
        [
            c * p[0] - s * p[1] + self.shift[0],
            s * p[0] + c * p[1] + self.shift[1],
        ]
    }

    /// The plane's own coordinates back to plan millimetres.
    pub fn plan_of(&self, q: [f64; 2]) -> [f64; 2] {
        let (s, c) = self.turn.sin_cos();
        let (dx, dy) = (q[0] - self.shift[0], q[1] - self.shift[1]);
        [c * dx + s * dy, -s * dx + c * dy]
    }

    /// The box in the plane around a box of the plan.
    pub fn around(&self, (low, high): Extent) -> Extent {
        let corners = [low, [high[0], low[1]], high, [low[0], high[1]]].map(|c| self.plane_of(c));
        corners.iter().fold(
            ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
            |(low, high), c| {
                (
                    [low[0].min(c[0]), low[1].min(c[1])],
                    [high[0].max(c[0]), high[1].max(c[1])],
                )
            },
        )
    }

    /// Whether the plan lies level with its axes along those of the world, before its own turn.
    pub fn is_ground(&self) -> bool {
        self.x == DVec3::X && self.y == DVec3::Y
    }

    pub fn plane_to_world(&self, q: [f64; 2]) -> DVec3 {
        self.origin + self.x * q[0] + self.y * q[1]
    }

    /// The coordinates in the plane of a point of the world, which is projected onto it.
    pub fn world_plane_of(&self, p: DVec3) -> [f64; 2] {
        let d = p - self.origin;
        [d.dot(self.x), d.dot(self.y)]
    }

    pub fn world(&self, p: [f64; 2]) -> DVec3 {
        self.plane_to_world(self.plane_of(p))
    }

    /// The placement after the point at `from` (in the plane) is brought to `to` and the plan is
    /// turned by `turn` about `to`.
    pub fn moved(&self, from: [f64; 2], to: [f64; 2], turn: f64) -> Self {
        let (s, c) = turn.sin_cos();
        let (dx, dy) = (self.shift[0] - from[0], self.shift[1] - from[1]);
        Self {
            shift: [to[0] + c * dx - s * dy, to[1] + s * dx + c * dy],
            turn: self.turn + turn,
            ..*self
        }
    }

    pub fn is_sound(&self) -> bool {
        let finite =
            |v: DVec3| v.is_finite() && v.abs().max_element() <= frato_timber::MAX_COORDINATE;
        finite(self.origin)
            && self.x.is_finite()
            && self.y.is_finite()
            && (self.x.length() - 1.0).abs() < 1e-6
            && (self.y.length() - 1.0).abs() < 1e-6
            && self.x.dot(self.y).abs() < 1e-6
            && self
                .shift
                .iter()
                .all(|v| v.is_finite() && v.abs() <= MAX_SHIFT)
            && self.turn.is_finite()
    }
}

// ---- one plan of the drawing ----

#[derive(Debug, Clone)]
pub(crate) struct PlanItem {
    pub id: u64,
    pub name: String,
    pub visible: bool,
    pub placement: Placement,
    /// Layers of the plan that are switched off, by index into `data.layers`.
    pub hidden: Vec<u32>,
    /// What the reader took off the coordinates of each layer (millimetres):
    /// `file = here + offset`. Empty if it took nothing off.
    pub offsets: Vec<[f64; 2]>,
    pub data: Arc<PlanData>,
    world: OnceLock<Picture>,
}

/// What the viewport is given of a plan; made once for a placement.
#[derive(Debug, Clone)]
pub(crate) struct Picture {
    pub groups: Arc<Vec<ScenePlanGroup>>,
    pub texts: Arc<Vec<ScenePlanTextGroup>>,
}

impl PartialEq for PlanItem {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
            && self.name == other.name
            && self.visible == other.visible
            && self.placement == other.placement
            && self.hidden == other.hidden
            && self.offsets == other.offsets
            && (Arc::ptr_eq(&self.data, &other.data) || self.data == other.data)
    }
}

/// The id of the aid the viewport draws a group of a plan as. Construction aids have small numbers.
pub(crate) fn aid_id(plan: u64, group: usize) -> u64 {
    (1 << 40) + plan * 65_536 + group as u64
}

/// The id of the aid that the texts of one layer of a plan are drawn as.
pub(crate) fn text_aid_id(plan: u64, layer: u32) -> u64 {
    (1 << 41) + plan * 65_536 + u64::from(layer)
}

impl PlanItem {
    pub fn new(id: u64, name: String, placement: Placement, data: PlanData) -> Self {
        Self {
            id,
            name,
            visible: true,
            placement,
            hidden: Vec::new(),
            offsets: Vec::new(),
            data: Arc::new(data),
            world: OnceLock::new(),
        }
    }

    /// A copy whose picture is made anew when asked for; for every change.
    pub fn changed(&self) -> Self {
        Self {
            world: OnceLock::new(),
            ..self.clone()
        }
    }

    pub fn layer_shown(&self, layer: u32) -> bool {
        !self.hidden.contains(&layer)
    }

    /// The offset of the first layer that is shown.
    pub fn offset(&self) -> [f64; 2] {
        let mut layers = (0_u32..).zip(&self.offsets);
        let shown = layers.find(|(layer, _)| self.layer_shown(*layer));
        shown.map_or([0.0, 0.0], |(_, offset)| *offset)
    }

    /// The box around the shown layers in the plan's millimetres, without stray points.
    pub fn shown_extent(&self) -> Option<Extent> {
        self.data.usual_extent(|layer| self.layer_shown(layer))
    }

    /// What the viewport draws: the chains in the world, one entry per layer and colour.
    pub fn picture(&self) -> Picture {
        self.world
            .get_or_init(|| Picture {
                groups: Arc::new(self.build_groups()),
                texts: Arc::new(self.build_texts()),
            })
            .clone()
    }

    fn build_groups(&self) -> Vec<ScenePlanGroup> {
        let (s, c) = self.placement.turn.sin_cos();
        let (x, y, origin) = (self.placement.x, self.placement.y, self.placement.origin);
        let at = |p: [i32; 2]| {
            let (px, py) = (f64::from(p[0]) * UNIT, f64::from(p[1]) * UNIT);
            let qx = c * px - s * py + self.placement.shift[0];
            let qy = s * px + c * py + self.placement.shift[1];
            origin + x * qx + y * qy
        };
        let mut out = Vec::new();
        for (index, group) in self.data.groups.iter().enumerate() {
            if !self.layer_shown(group.layer) {
                continue;
            }
            let mut lines = Vec::with_capacity(group.ends.len());
            for (chain, closed) in group.chains() {
                let mut line: Vec<DVec3> = chain.iter().map(|p| at(*p)).collect();
                if closed && let Some(first) = line.first().copied() {
                    line.push(first);
                }
                if line.len() >= 2 {
                    lines.push(line);
                }
            }
            if !lines.is_empty() {
                out.push(ScenePlanGroup {
                    aid: aid_id(self.id, index),
                    colour: group.colour,
                    lines: Arc::new(lines),
                });
            }
        }
        out
    }

    /// The texts of the shown layers, one group for each layer that has any.
    fn build_texts(&self) -> Vec<ScenePlanTextGroup> {
        let normal = self.placement.x.cross(self.placement.y);
        let mut by_layer: BTreeMap<u32, Vec<ScenePlanText>> = BTreeMap::new();
        for text in &self.data.texts {
            if !self.layer_shown(text.layer) {
                continue;
            }
            let angle = self.placement.turn + text.rotation;
            let along = [angle.cos(), angle.sin()];
            let direction = self.placement.x * along[0] + self.placement.y * along[1];
            by_layer.entry(text.layer).or_default().push(ScenePlanText {
                at: self
                    .placement
                    .world([f64::from(text.at[0]) * UNIT, f64::from(text.at[1]) * UNIT]),
                height: f64::from(text.height) * UNIT,
                direction,
                up: normal.cross(direction).normalize_or_zero(),
                align: align_of(text.anchor),
                text: text.text.clone(),
            });
        }
        by_layer
            .into_iter()
            .filter_map(|(layer, texts)| {
                let colour = self.data.layers.get(layer as usize)?.colour;
                Some(ScenePlanTextGroup {
                    aid: text_aid_id(self.id, layer),
                    colour,
                    texts: Arc::new(texts),
                })
            })
            .collect()
    }
}

// ---- in the file's model.json ----

/// What `model.json` says about a plan; the points are in an entry of their own.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct PlanFile {
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default = "yes")]
    pub visible: bool,
    pub origin: [f64; 3],
    pub x: [f64; 3],
    pub y: [f64; 3],
    #[serde(default)]
    pub shift: [f64; 2],
    #[serde(default)]
    pub turn: f64,
    #[serde(default)]
    pub hidden: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub offsets: Vec<[f64; 2]>,
}

fn yes() -> bool {
    true
}

/// The name of the entry that holds the points of a plan.
pub(crate) fn entry_name(id: u64) -> String {
    format!("plans/{id}.bin")
}

fn clean_name(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect()
}

/// The plans of the drawing.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Plans {
    pub items: Vec<Arc<PlanItem>>,
}

impl Plans {
    pub fn get(&self, id: u64) -> Option<&Arc<PlanItem>> {
        self.items.iter().find(|item| item.id == id)
    }

    pub fn total_points(&self) -> usize {
        self.items.iter().map(|item| item.data.point_count()).sum()
    }

    pub fn free_id(&self) -> Option<u64> {
        (1..).find(|id| self.items.iter().all(|item| item.id != *id))
    }

    /// The description of the plans for `model.json`; `null` if there are none.
    pub fn to_file(&self) -> serde_json::Value {
        let list: Vec<serde_json::Value> = self
            .items
            .iter()
            .filter_map(|item| {
                let p = &item.placement;
                serde_json::to_value(PlanFile {
                    id: item.id,
                    name: item.name.clone(),
                    visible: item.visible,
                    origin: p.origin.to_array(),
                    x: p.x.to_array(),
                    y: p.y.to_array(),
                    shift: p.shift,
                    turn: p.turn,
                    hidden: item.hidden.clone(),
                    offsets: item.offsets.clone(),
                })
                .ok()
            })
            .collect();
        if list.is_empty() {
            serde_json::Value::Null
        } else {
            serde_json::Value::Array(list)
        }
    }

    /// The entries of the file that hold the points.
    pub fn entries(&self) -> BTreeMap<String, Arc<Vec<u8>>> {
        self.items
            .iter()
            .map(|item| (entry_name(item.id), item.data.encoded()))
            .collect()
    }

    /// The plans that `model.json` names, still without points; see [`Plans::attach`].
    pub fn from_file(value: &serde_json::Value) -> Self {
        let mut plans = Self::default();
        let Some(list) = value.as_array() else {
            return plans;
        };
        for entry in list.iter().take(MAX_PLANS * 4) {
            let Ok(file) = serde_json::from_value::<PlanFile>(entry.clone()) else {
                continue;
            };
            let [ox, oy, oz] = file.origin;
            let [xx, xy, xz] = file.x;
            let [yx, yy, yz] = file.y;
            let Some(mut placement) = Placement::in_plane(
                DVec3::new(ox, oy, oz),
                DVec3::new(xx, xy, xz),
                DVec3::new(yx, yy, yz),
            ) else {
                continue;
            };
            placement.shift = file.shift;
            placement.turn = file.turn;
            if file.id == 0
                || !placement.is_sound()
                || plans.items.len() >= MAX_PLANS
                || plans.get(file.id).is_some()
            {
                continue;
            }
            let mut item = PlanItem::new(
                file.id,
                clean_name(&file.name),
                placement,
                PlanData::empty(),
            );
            item.visible = file.visible;
            item.hidden = file.hidden;
            // They only help to place the next plan, so nothing is lost with odd ones.
            let usable = |v: &f64| v.is_finite() && v.abs() <= MAX_SHIFT;
            if file.offsets.iter().flatten().all(usable) {
                item.offsets = file.offsets;
            }
            plans.items.push(Arc::new(item));
        }
        plans
    }

    /// Reads the points of every plan from its entry and takes the entry out of `extras`. A plan
    /// whose entry is missing or damaged is dropped; the answer says which.
    pub fn attach(
        &mut self,
        extras: &mut BTreeMap<String, Vec<u8>>,
    ) -> Vec<frato_command::Message> {
        let mut notes = Vec::new();
        let mut total = 0;
        let mut kept = Vec::new();
        for item in std::mem::take(&mut self.items) {
            let bytes = extras.remove(&entry_name(item.id));
            let data = bytes.as_deref().and_then(decode);
            match data {
                Some(data) if total + data.point_count() <= MAX_TOTAL_POINTS => {
                    total += data.point_count();
                    let hidden = item
                        .hidden
                        .iter()
                        .copied()
                        .filter(|layer| (*layer as usize) < data.layers.len())
                        .collect();
                    let mut full = item.changed();
                    full.data = Arc::new(data);
                    full.hidden = hidden;
                    kept.push(Arc::new(full));
                }
                _ => notes.push(frato_command::Message::new(
                    format!(
                        "The plan \"{}\" is damaged or missing in the file and was left out.",
                        item.name
                    ),
                    format!(
                        "Der Plan „{}“ ist in der Datei beschädigt oder fehlt und wurde weggelassen.",
                        item.name
                    ),
                )),
            }
        }
        self.items = kept;
        // Entries of plans that the file does not name are of no use.
        extras.retain(|name, _| !(name.starts_with("plans/") && name.ends_with(".bin")));
        notes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> PlanData {
        let group = Group {
            layer: 0,
            colour: [10, 20, 30],
            ends: vec![4, 6],
            closed: vec![true, false],
            points: vec![
                [0, 0],
                [1_000_000, 0],
                [1_000_000, 800_000],
                [-5, 800_000],
                [i32::MIN / 2, i32::MAX / 2],
                [7, 7],
            ],
        };
        let layers = vec![LayerInfo {
            name: "Wände ä".into(),
            colour: [1, 2, 3],
        }];
        let text = PlanText {
            layer: 0,
            at: [-300, 400],
            height: 25_000,
            rotation: 0.5,
            anchor: 7,
            text: "Küche 12,5 m²".into(),
        };
        PlanData::new(layers, vec![group], vec![text])
    }

    #[test]
    fn the_entry_reads_back_the_same_and_refuses_what_is_cut_or_changed() {
        let original = data();
        let bytes = original.encoded();
        let back = decode(&bytes).expect("reads back");
        assert_eq!(back.groups, original.groups);
        assert_eq!(back.texts, original.texts);
        assert_eq!(back.layers, original.layers);
        assert_eq!(back, original);
        // An entry of version 1 has no anchor byte for texts; without texts both versions look the
        // same, so changing the version byte makes one, and it reads.
        let plain = PlanData::new(original.layers.clone(), original.groups.clone(), Vec::new());
        let mut old = plain.encoded().to_vec();
        old[4] = 1;
        assert_eq!(decode(&old).expect("version 1 reads"), plain);
        // Every cut of the entry is refused, and no single changed byte makes it panic.
        for cut in 0..bytes.len() {
            assert!(decode(&bytes[..cut]).is_none(), "cut at {cut}");
        }
        for at in 0..bytes.len() {
            let mut damaged = bytes.to_vec();
            damaged[at] ^= 0xff;
            let _ = decode(&damaged);
        }
        // A chain count that the rest of the bytes cannot hold.
        let mut liar = b"FRPL\x01\x00".to_vec();
        liar.extend_from_slice(&[1, 0, 1, 2, 3, 0xff, 0xff, 0xff, 0x7f]);
        assert!(decode(&liar).is_none());
    }

    #[test]
    fn a_move_brings_the_point_to_its_place_and_a_turn_goes_about_it() {
        // Plan point (1000, 0) is at (1000, 0) in the plane. Bring it to (5000, 2000) and turn a
        // quarter circle about it: the plan point (2000, 0), one metre further, then lies one metre
        // to the left of (5000, 2000) turned: (5000, 3000).
        let start = Placement::ground(300.0);
        let moved = start.moved([1000.0, 0.0], [5000.0, 2000.0], std::f64::consts::FRAC_PI_2);
        let near = |a: DVec3, b: DVec3| (a - b).length() < 1e-6;
        assert!(near(
            moved.world([1000.0, 0.0]),
            DVec3::new(5000.0, 2000.0, 300.0)
        ));
        assert!(near(
            moved.world([2000.0, 0.0]),
            DVec3::new(5000.0, 3000.0, 300.0)
        ));
        // And a second move composes: the same point goes on to the next place.
        let again = moved.moved([5000.0, 2000.0], [0.0, 0.0], 0.0);
        assert!(near(
            again.world([1000.0, 0.0]),
            DVec3::new(0.0, 0.0, 300.0)
        ));
        let q = moved.plane_of([123.0, -45.0]);
        let p = moved.plan_of(q);
        assert!((p[0] - 123.0).abs() < 1e-9 && (p[1] + 45.0).abs() < 1e-9);
    }
}
