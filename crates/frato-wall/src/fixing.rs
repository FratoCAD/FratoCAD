//! How a sheet is fastened to the timbers behind it: one rule per layer, and the rows that follow from
//! it. Everything here lies in the plane of the sheet and knows no drawing; the rules are sections 2 and 4
//! of `docs/specs/sheathing-fasteners.md`. The spacings are presets and prove nothing.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_geom::{DVec2, Region};
use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize};

/// So many places one sheet may have.
pub const MAX_PLACES: u32 = 10_000;
/// An outline with more corners is not reckoned.
pub const MAX_CORNERS: usize = 1_000;

/// Sine of 1 degree: up to there two lines run along each other.
const ALONG: f64 = 0.017_5;
/// A timber farther from an edge does not hold it.
const REACH: f64 = 150.0;
/// So long a timber runs along an edge at least, and so long a field row is at least. A shorter edge has no
/// row of its own.
const SHORT: f64 = 100.0;
/// More of a timber's width than this does not move the row farther in.
const WIDTH: f64 = 60.0;
/// A sheet up to this wide has one row for both of its edges.
const NARROW: f64 = 100.0;
/// The least room between a row and the side of its strip. A narrower strip holds no edge.
const ROOM: f64 = 10.0;
/// So far a row ends before a free edge or the end of the timber.
const BEFORE_END: f64 = 20.0;
/// The narrowest strip with a field row.
const FIELD_WIDTH: f64 = 20.0;
/// Timbers this close to each other are taken as touching.
const TOUCHING: f64 = 2.0;
/// Rows this close to each other are one.
const SAME_LINE: f64 = 5.0;
/// A place so little beside a timber still lies on it.
const BESIDE: f64 = 0.5;
const TINY: f64 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FixingKind {
    Staple,
    Nail,
    Screw,
}

/// So far apart fasteners sit that are driven on the site at the joint of two wall elements.
pub const ON_SITE: f64 = 70.0;

/// A size of a staple, nail or screw.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Fastener {
    pub kind: FixingKind,
    pub diameter: f64,
    pub length: f64,
    /// Width of the back; staples only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crown: Option<f64>,
}

impl Fastener {
    /// What is usual on the site: nails there are thinner ring nails.
    pub fn on_site(kind: FixingKind) -> Self {
        let own = Fixing::preset(kind);
        let (diameter, length) = match kind {
            FixingKind::Nail => (2.1, 50.0),
            FixingKind::Staple | FixingKind::Screw => (own.diameter, own.length),
        };
        Self {
            kind,
            diameter,
            length,
            crown: own.crown,
        }
    }
}

/// What differs for rows that can only be driven when the elements stand.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SiteFixing {
    /// Largest spacing along the edges.
    pub spacing: f64,
    /// Another fastener than in the workshop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fastener: Option<Fastener>,
}

/// The rule of one layer or of one sheet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fixing {
    pub kind: FixingKind,
    pub diameter: f64,
    pub length: f64,
    /// Width of the back; staples only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crown: Option<f64>,
    /// Largest spacing along the edges.
    pub edge: f64,
    /// Largest spacing on the timbers between them.
    pub field: f64,
    /// Distance of the first row from the edge; without it the timber behind decides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance: Option<f64>,
    /// Rows at each edge, 1 or 2.
    pub rows: u32,
    /// Without it rows on the site are like all others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<SiteFixing>,
}

/// A value of a rule outside its limits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FixingFault {
    /// The word of the value, as it is typed.
    pub value: &'static str,
    pub least: f64,
    pub most: f64,
}

impl Fixing {
    pub fn preset(kind: FixingKind) -> Self {
        let (diameter, length, crown) = match kind {
            FixingKind::Staple => (1.8, 50.0, Some(11.0)),
            FixingKind::Nail => (2.8, 65.0, None),
            FixingKind::Screw => (4.5, 60.0, None),
        };
        Self {
            kind,
            diameter,
            length,
            crown,
            edge: 150.0,
            field: 300.0,
            distance: None,
            rows: 1,
            site: None,
        }
    }

    /// The rule for the rows on the site, as if it held for all.
    pub fn on_site(&self) -> Self {
        let mut own = self.clone();
        if let Some(site) = own.site.take() {
            own.edge = site.spacing;
            if let Some(other) = site.fastener {
                own.kind = other.kind;
                own.diameter = other.diameter;
                own.length = other.length;
                own.crown = other.crown;
            }
        }
        own
    }

    /// What stands for a rule in a file that says something else. It never passes [`Self::check`].
    fn unreadable() -> Self {
        Self {
            diameter: 0.0,
            ..Self::preset(FixingKind::Staple)
        }
    }

    pub(crate) fn read<'de, D: Deserializer<'de>>(from: D) -> Result<Option<Self>, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Written {
            Rule(Fixing),
            Other(IgnoredAny),
        }
        let written = Option::<Written>::deserialize(from)?;
        Ok(written.map(|own| match own {
            Written::Rule(rule) => rule,
            Written::Other(_) => Self::unreadable(),
        }))
    }

    /// The same rule with another fastener in its preset size.
    pub fn with_kind(&self, kind: FixingKind) -> Self {
        let preset = Self::preset(kind);
        Self {
            edge: self.edge,
            field: self.field,
            distance: self.distance,
            rows: self.rows,
            site: self.site,
            ..preset
        }
    }

    pub fn check(&self) -> Result<(), FixingFault> {
        let is_staple = self.kind == FixingKind::Staple;
        let values = [
            ("size", Some(self.diameter), 0.5, 12.0),
            ("size", Some(self.length), 10.0, 400.0),
            ("crown", self.crown, 4.0, 40.0),
            ("edge", Some(self.edge), 10.0, 1000.0),
            ("field", Some(self.field), 10.0, 1000.0),
            ("distance", self.distance, 5.0, 150.0),
            ("rows", Some(f64::from(self.rows)), 1.0, 2.0),
        ];
        let outside = values.into_iter().find(|(_, value, least, most)| {
            value.is_some_and(|own| !(*least..=*most).contains(&own))
        });
        if let Some((value, _, least, most)) = outside {
            return Err(FixingFault { value, least, most });
        }
        if is_staple != self.crown.is_some() {
            return Err(FixingFault {
                value: "crown",
                least: 4.0,
                most: 40.0,
            });
        }
        if self.site.is_some() {
            self.on_site().check().map_err(|fault| FixingFault {
                value: match fault.value {
                    "edge" => "site",
                    "size" => "site_size",
                    "crown" => "site_kind",
                    other => other,
                },
                ..fault
            })?;
        }
        Ok(())
    }

    /// How deep it has to reach into the timber: 14, 8 and 6 times its diameter.
    pub fn least_depth(&self) -> f64 {
        let times = match self.kind {
            FixingKind::Staple => 14.0,
            FixingKind::Nail => 8.0,
            FixingKind::Screw => 6.0,
        };
        times * self.diameter
    }
}

/// Whether a timber is there when the sheet is fastened in the workshop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stands {
    /// In the element of the sheet.
    Here,
    /// In another element, or in its place before the elements come, as a hip rafter.
    There,
    /// Put on along the elements when they stand, as an upper top plate. The timber of the element behind it has a
    /// row of its own, and the row on this one keeps the spacing of the edges.
    OnTop,
}

/// A timber behind the sheet, seen square to it.
#[derive(Debug, Clone, PartialEq)]
pub struct Support {
    /// The side on which the sheet lies: convex, in the plane of the sheet.
    pub outline: Vec<DVec2>,
    /// The way it runs.
    pub along: DVec2,
    pub stands: Stands,
}

/// Where in the sheet a row belongs. `piece` counts from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum RowPlace {
    /// `edge` counts from 0 against the clock from the lowest left corner, the holes after the outline.
    Edge {
        edge: usize,
        is_second: bool,
        piece: usize,
    },
    /// `support` is the place of the timber in the input.
    Field { support: usize, piece: usize },
}

impl RowPlace {
    fn is_second(self) -> bool {
        matches!(self, Self::Edge { is_second, .. } if is_second)
    }

    fn piece(self) -> usize {
        match self {
            Self::Edge { piece, .. } | Self::Field { piece, .. } => piece,
        }
    }

    fn with_piece(mut self, to: usize) -> Self {
        match &mut self {
            Self::Edge { piece, .. } | Self::Field { piece, .. } => *piece = to,
        }
        self
    }
}

/// Fasteners in one line, equally spaced, with one at each end.
#[derive(Debug, Clone, PartialEq)]
pub struct FixingRow {
    pub place: RowPlace,
    pub from: DVec2,
    pub to: DVec2,
    pub count: u32,
    /// As fitted; 0 for a single one.
    pub spacing: f64,
    /// The largest one that the rule allows here.
    pub preset: f64,
    /// Its places lie on no timber of the element of the sheet, so that it is driven when all stand.
    pub is_on_site: bool,
}

impl FixingRow {
    /// Its places count from 0.
    fn at(&self, on: u32) -> DVec2 {
        self.from + (self.to - self.from).normalize_or_zero() * (self.spacing * f64::from(on))
    }
}

/// The rows of a sheet and what there is to say about them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fastened {
    pub rows: Vec<FixingRow>,
    /// Length of every edge, or part of one, that nothing holds.
    pub free: Vec<f64>,
    /// Timbers with less than 10 beside the row.
    pub tight: BTreeSet<usize>,
    /// So many edges have no room for the distance that was asked for.
    pub other_distance: usize,
    /// So many edges have room for one row only.
    pub one_row: usize,
}

impl Fastened {
    pub fn count(&self) -> u32 {
        self.rows.iter().map(|row| row.count).sum()
    }
}

/// Why the rows of a sheet are not reckoned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Beyond {
    /// More than [`MAX_PLACES`].
    Places,
    /// An outline with more than [`MAX_CORNERS`].
    Corners,
}

pub fn fasten(sheet: &Region, supports: &[Support], rule: &Fixing) -> Result<Fastened, Beyond> {
    let edges = edges_of(sheet);
    if edges.len() > MAX_CORNERS {
        return Err(Beyond::Corners);
    }
    let sides: Vec<Seg> = edges.iter().map(|edge| edge.seg).collect();
    let work = Work {
        sheet: sides,
        supports,
        rule,
    };
    let mut told = Fastened::default();
    let holds = work.holds(&edges, &mut told);
    let edge_rows = work.edge_rows(&edges, &holds, &mut told);
    let mut fields = Vec::new();
    for (number, support) in supports.iter().enumerate() {
        fields.extend(work.field_rows(number, support, &edge_rows));
    }
    let lines: Vec<Line> = edge_rows.into_iter().chain(fields).collect();
    let places = lines.iter().map(Line::count);
    if places.fold(0, u32::saturating_add) > MAX_PLACES {
        return Err(Beyond::Places);
    }
    told.rows = work.rows(&lines);
    Ok(told)
}

#[derive(Debug, Clone, Copy)]
struct Seg {
    a: DVec2,
    b: DVec2,
}

impl Seg {
    fn length(&self) -> f64 {
        self.a.distance(self.b)
    }

    fn way(&self) -> DVec2 {
        (self.b - self.a).normalize_or_zero()
    }

    /// Whether it runs along the first axis of the coordinates it is given in.
    fn is_along(&self) -> bool {
        (self.b.y - self.a.y).abs() <= 1.5 * ALONG * self.length()
    }

    fn crosses(&self, s: f64) -> bool {
        (self.a.x <= s) != (self.b.x <= s)
    }

    /// The second coordinate where the first is `s`.
    fn at(&self, s: f64) -> f64 {
        let run = self.b.x - self.a.x;
        if run.abs() < 1e-12 {
            return self.a.y;
        }
        self.a.y + (self.b.y - self.a.y) * ((s - self.a.x) / run)
    }
}

/// Coordinates along a line and square to it, to the left.
#[derive(Debug, Clone, Copy)]
struct Axis {
    origin: DVec2,
    along: DVec2,
}

impl Axis {
    fn local(&self, point: DVec2) -> DVec2 {
        let to = point - self.origin;
        DVec2::new(self.along.dot(to), self.along.perp_dot(to))
    }

    fn world(&self, s: f64, t: f64) -> DVec2 {
        self.origin + self.along * s + self.along.perp() * t
    }

    /// The line that lies so far to the left of this one.
    fn moved(&self, inwards: f64) -> Self {
        Self {
            origin: self.world(0.0, inwards),
            ..*self
        }
    }

    fn all(&self, segs: &[Seg]) -> Vec<Seg> {
        let local = |seg: &Seg| Seg {
            a: self.local(seg.a),
            b: self.local(seg.b),
        };
        segs.iter().map(local).collect()
    }
}

/// An edge of the sheet with the sheet on its left.
#[derive(Debug, Clone, Copy)]
struct Edge {
    seg: Seg,
    before: usize,
    after: usize,
}

fn edges_of(sheet: &Region) -> Vec<Edge> {
    let mut edges: Vec<Edge> = Vec::new();
    let rings = std::iter::once(sheet.outer()).chain(sheet.holes().iter().map(Vec::as_slice));
    for ring in rings {
        let ring = plain_ring(ring);
        let first = edges.len();
        let count = ring.len();
        let onwards = ring.iter().cycle().skip(1);
        for (place, (a, b)) in ring.iter().zip(onwards).enumerate() {
            edges.push(Edge {
                seg: Seg { a: *a, b: *b },
                before: first + (place + count - 1) % count,
                after: first + (place + 1) % count,
            });
        }
    }
    edges
}

/// Without corners that turn nothing, from the lowest left corner on.
fn plain_ring(ring: &[DVec2]) -> Vec<DVec2> {
    let mut ring = ring.to_vec();
    loop {
        let count = ring.len();
        let idle = (0..count).find(|place| {
            let corner = |on: usize| ring.get((place + on) % count).copied();
            let (Some(own), Some(next), Some(before)) = (corner(0), corner(1), corner(count - 1))
            else {
                return false;
            };
            let way = (next - before).normalize_or_zero();
            own.distance(next) < TINY
                || (way.perp_dot(own - before).abs() < TINY && (own - before).dot(next - own) > 0.0)
        });
        match idle {
            Some(place) if count > 3 => {
                ring.remove(place);
            }
            _ => break,
        }
    }
    let mut first = 0;
    let mut lowest = DVec2::INFINITY;
    for (place, corner) in ring.iter().enumerate() {
        let is_level = (corner.y - lowest.y).abs() <= TINY;
        if corner.y < lowest.y - TINY || (is_level && corner.x < lowest.x) {
            (first, lowest) = (place, *corner);
        }
    }
    ring.rotate_left(first);
    ring
}

fn ring_of(outline: &[DVec2]) -> Vec<Seg> {
    let onwards = outline.iter().cycle().skip(1);
    let pairs = outline.iter().zip(onwards);
    pairs.map(|(a, b)| Seg { a: *a, b: *b }).collect()
}

/// How timbers behind an edge hold it, or a stretch of it.
#[derive(Debug, Clone)]
struct Hold {
    /// The same for all its timbers.
    stands: Stands,
    /// Distance of the first row from the edge.
    inwards: f64,
    /// From the first row on to the second.
    second: Option<f64>,
    supports: Vec<usize>,
    /// Where along the edge.
    pieces: Vec<(f64, f64)>,
}

/// Where a row lies on some strips, and what there was no room for.
struct Spot {
    inwards: f64,
    second: Option<f64>,
    is_one_row: bool,
    is_other_distance: bool,
}

#[derive(Debug, Clone)]
struct Strip {
    support: usize,
    stands: Stands,
    /// From the edge to the timber.
    gap: f64,
    width: f64,
    /// Width of the sheet, where the edge opposite runs along this one.
    across: f64,
    spans: Vec<(f64, f64)>,
}

/// A line of equal spacings; its end places may belong to others.
#[derive(Debug, Clone)]
struct Line {
    place: RowPlace,
    from: DVec2,
    to: DVec2,
    spacings: u32,
    has_first: bool,
    has_last: bool,
    second: Option<f64>,
    supports: Vec<usize>,
    preset: f64,
    is_on_site: bool,
    /// On a timber that is put on top, with a row of the workshop beside it.
    is_beside: bool,
}

impl Line {
    fn new(place: RowPlace, (from, to): (DVec2, DVec2), preset: f64, supports: Vec<usize>) -> Self {
        let spacings = (from.distance(to) / preset - 0.001).ceil().max(1.0);
        Self {
            place,
            from,
            to,
            spacings: spacings.min(f64::from(MAX_PLACES) * 8.0) as u32,
            has_first: true,
            has_last: true,
            second: None,
            supports,
            preset,
            is_on_site: false,
            is_beside: false,
        }
    }

    /// Where it starts or ends, and whether the place there is its own.
    fn end(&self, is_first: bool) -> (DVec2, bool) {
        if is_first {
            (self.from, self.has_first)
        } else {
            (self.to, self.has_last)
        }
    }

    /// Of both rows.
    fn count(&self) -> u32 {
        let own = u32::from(self.has_first) + u32::from(self.has_last);
        let second = self.second.map_or(0, |_| self.spacings);
        let first = self.spacings.saturating_add(own).saturating_sub(1);
        first.saturating_add(second)
    }

    fn length(&self) -> f64 {
        self.from.distance(self.to)
    }

    fn rows(&self) -> impl Iterator<Item = FixingRow> {
        let parts = f64::from(self.spacings);
        let spacing = self.length() / parts;
        let step = (self.to - self.from) / parts;
        let row = |place, aside: DVec2, first: f64, count: u32| {
            let from = self.from + aside + step * first;
            FixingRow {
                place,
                from,
                to: from + step * f64::from(count.saturating_sub(1)),
                count,
                spacing,
                preset: self.preset,
                is_on_site: self.is_on_site,
            }
        };
        let own = u32::from(self.has_first) + u32::from(self.has_last);
        let first = if self.has_first { 0.0 } else { 1.0 };
        let count = (self.spacings + own).saturating_sub(1);
        let mut rows = vec![row(self.place, DVec2::ZERO, first, count)];
        if let (Some(aside), RowPlace::Edge { edge, piece, .. }) = (self.second, self.place) {
            let place = RowPlace::Edge {
                edge,
                is_second: true,
                piece,
            };
            let aside = step.normalize_or_zero().perp() * aside;
            rows.push(row(place, aside, 0.5, self.spacings));
        }
        rows.into_iter().filter(|row| row.count > 0)
    }
}

/// Places of a row, one after the other, that are all driven in the workshop or all on the site.
struct Run {
    first: u32,
    last: u32,
    is_on_site: bool,
}

impl Run {
    fn length(&self) -> u32 {
        self.last - self.first
    }
}

/// A row of an edge before it is laid.
struct Planned<'a> {
    number: usize,
    edge: &'a Edge,
    hold: &'a Hold,
    is_beside: bool,
    is_on_site: bool,
    axis: Axis,
    start: f64,
    end: f64,
    /// The longer row has the place where two meet.
    long: f64,
    pieces: Vec<(f64, f64)>,
}

impl Spot {
    /// Whether every one of these strips has room on both sides of all rows.
    fn fits(&self, strips: &[Strip]) -> bool {
        let last = self.inwards + self.second.unwrap_or(0.0);
        strips.iter().all(|own| {
            self.inwards - own.gap >= ROOM - TINY && own.gap + own.width - last >= ROOM - TINY
        })
    }
}

struct Work<'a> {
    sheet: Vec<Seg>,
    supports: &'a [Support],
    rule: &'a Fixing,
}

impl Work<'_> {
    /// The rows of these lines, parted where the timber under them changes from the workshop to the site. A place without
    /// a timber is left out, and one of a second row right beside another place.
    fn rows(&self, lines: &[Line]) -> Vec<FixingRow> {
        let mut pieces: BTreeMap<RowPlace, usize> = BTreeMap::new();
        let mut parted: Vec<(FixingRow, Vec<Run>)> = Vec::new();
        let site_crown = self.rule.on_site().crown;
        let widest = self
            .rule
            .crown
            .unwrap_or_default()
            .max(site_crown.unwrap_or_default());
        let mut near = Near {
            width: ROOM.max(widest),
            places: HashMap::new(),
        };
        // At a joint the row on the site owns the corner. Lay it before a
        // workshop row can run past its own plate. Field rows follow both.
        let mut order: Vec<_> = lines
            .iter()
            .flat_map(|line| line.rows().map(move |row| (line, row)))
            .collect();
        order.sort_by_key(|(_, row)| {
            (
                row.place.is_second(),
                matches!(row.place, RowPlace::Field { .. }),
                !row.is_on_site,
            )
        });
        let has_second = order.last().is_some_and(|(_, row)| row.place.is_second());
        let mut edges: Vec<(DVec2, DVec2, f64)> = Vec::new();
        for (number, (line, row)) in order.into_iter().enumerate() {
            let along = (line.to - line.from).normalize_or_zero();
            let next = pieces.entry(row.place.with_piece(0)).or_default();
            *next = (*next).max(row.place.piece() + 1);
            let mut runs: Vec<Run> = Vec::new();
            for on in 0..row.count {
                let at = row.at(on);
                let Some(is_on_site) = self.is_on_site(at) else {
                    continue;
                };
                if !row.place.is_second() {
                    let first = on == 0 && line.has_first;
                    let last = on + 1 == row.count && line.has_last;
                    let field_end = match row.place {
                        RowPlace::Field { support, .. } if first || last => {
                            self.supports.get(support)
                        }
                        _ => None,
                    };
                    let past_plate = !row.is_on_site && is_on_site;
                    if (field_end.is_some() || past_plate)
                        && edges.iter().any(|&(point, way, spacing)| {
                            // Parallel rows on neighbouring timbers each hold their own.
                            // Only a place on this end of this timber can take the
                            // field place, not one on the lintel beyond the stud.
                            let gap = at.distance(point);
                            along.perp_dot(way).abs() > ALONG
                                && gap < row.preset.min(spacing) - 1e-6
                                && field_end.is_none_or(|timber| {
                                    gap <= line.end(!first).0.distance(point)
                                        && far_from(&timber.outline, point) <= BESIDE
                                })
                        })
                    {
                        continue;
                    }
                }
                if has_second || widest > 0. {
                    let crown = if is_on_site {
                        site_crown
                    } else {
                        self.rule.crown
                    };
                    let place = Taken {
                        at,
                        crown,
                        row: number,
                        line,
                    };
                    if near.has(&place, row.place.is_second()) {
                        continue;
                    }
                    near.add(place);
                }
                if matches!(
                    row.place,
                    RowPlace::Edge {
                        is_second: false,
                        ..
                    }
                ) {
                    edges.push((at, along, row.preset));
                }
                match runs.last_mut() {
                    Some(own) if own.last + 1 == on && own.is_on_site == is_on_site => {
                        own.last = on
                    }
                    _ => runs.push(Run {
                        first: on,
                        last: on,
                        is_on_site,
                    }),
                }
            }
            parted.push((row, runs));
        }
        // Edges first, the second row behind its first one.
        parted.sort_by_key(|(row, _)| match row.place {
            RowPlace::Edge {
                edge,
                is_second,
                piece,
            } => (0, edge, piece, is_second),
            RowPlace::Field { support, piece } => (1, support, piece, false),
        });
        let mut rows = Vec::new();
        for (row, runs) in parted {
            // The longest piece keeps the name.
            let longest = runs.iter().map(Run::length).max();
            let named = runs.iter().position(|own| Some(own.length()) == longest);
            for (
                number,
                Run {
                    first,
                    last,
                    is_on_site,
                },
            ) in runs.into_iter().enumerate()
            {
                let mut place = row.place;
                if Some(number) != named {
                    let next = pieces.entry(row.place.with_piece(0)).or_default();
                    place = place.with_piece(*next);
                    *next += 1;
                }
                rows.push(FixingRow {
                    place,
                    from: row.at(first),
                    to: row.at(last),
                    count: last - first + 1,
                    spacing: if last > first { row.spacing } else { 0.0 },
                    is_on_site,
                    ..row
                });
            }
        }
        rows
    }

    /// Whether what is driven here finds no timber of the element of the sheet but another one; `None` without any.
    fn is_on_site(&self, place: DVec2) -> Option<bool> {
        let (mut here, mut other) = (f64::INFINITY, f64::INFINITY);
        for support in self.supports {
            let far = far_from(&support.outline, place);
            let least = match support.stands {
                Stands::Here => &mut here,
                Stands::There | Stands::OnTop => &mut other,
            };
            *least = least.min(far);
            if here <= BESIDE {
                return Some(false);
            }
        }
        (here.min(other) <= TOUCHING + TINY).then_some(other <= BESIDE || other < here)
    }

    /// What holds each edge, the nearest timbers first; nothing for a free one.
    fn holds(&self, edges: &[Edge], told: &mut Fastened) -> Vec<Vec<Hold>> {
        let is_short: Vec<bool> = edges.iter().map(|e| is_short(e.seg.length())).collect();
        let is_short = |edge: usize| is_short.get(edge).copied().unwrap_or(false);
        // Of more than two short edges in a chain, a round hole, none holds anything.
        let mut chain = vec![false; edges.len()];
        for (number, edge) in edges.iter().enumerate() {
            if is_short(edge.before) && is_short(number) && is_short(edge.after) {
                for place in [edge.before, number, edge.after] {
                    if let Some(own) = chain.get_mut(place) {
                        *own = true;
                    }
                }
            }
        }
        let is_chain = |edge: usize| chain.get(edge).copied().unwrap_or(false);
        // A chain is told once, with its whole length: by its first edge, or by the first of a whole ring.
        let chain_from = |first: usize| {
            let onwards = |edge: &usize| edges.get(*edge).map(|own| own.after);
            let ring = std::iter::successors(Some(first), onwards);
            let ring = ring
                .enumerate()
                .take_while(|(on, edge)| is_chain(*edge) && (*on == 0 || *edge != first));
            let lengths = ring.filter_map(|(_, edge)| Some(edges.get(edge)?.seg.length()));
            lengths.sum::<f64>()
        };
        let mut holds = Vec::new();
        let mut is_whole = false;
        for (number, edge) in edges.iter().enumerate() {
            if edge.before >= number {
                let ring = number..=edge.before;
                is_whole = ring.into_iter().all(is_chain);
            }
            if is_chain(number) {
                let is_first = if is_whole {
                    edge.before >= number
                } else {
                    !is_chain(edge.before)
                };
                if is_first {
                    told.free.push(chain_from(number));
                }
                holds.push(Vec::new());
                continue;
            }
            let before = (told.one_row, told.other_distance);
            let mut hold = self.hold(edge, false, told);
            hold.extend(self.hold(edge, true, told));
            // Told once for an edge with a row on both.
            told.one_row = told.one_row.min(before.0 + 1);
            told.other_distance = told.other_distance.min(before.1 + 1);
            if hold.is_empty() {
                told.free.push(edge.seg.length());
            }
            holds.push(hold);
        }
        holds
    }

    /// Each stretch of an edge is held by the nearest timbers there. Those that one row can lie on share it if they are in
    /// the same element. What is put on top holds it once more.
    fn hold(&self, edge: &Edge, is_on_top: bool, told: &mut Fastened) -> Vec<Hold> {
        let axis = Axis {
            origin: edge.seg.a,
            along: edge.seg.way(),
        };
        let length = edge.seg.length();
        let sheet = axis.all(&self.sheet);
        let strips = self
            .supports
            .iter()
            .enumerate()
            .filter(|(_, support)| (support.stands == Stands::OnTop) == is_on_top)
            .filter_map(|(number, support)| {
                let is_along = axis.along.perp_dot(support.along).abs() <= ALONG;
                let outline = axis.all(&ring_of(&support.outline));
                is_along
                    .then(|| strip((number, support.stands), &sheet, &outline, length))
                    .flatten()
            });
        let mut strips: Vec<Strip> = strips.collect();
        strips.sort_by(|a, b| a.gap.total_cmp(&b.gap));
        let enough = SHORT.min(length) - 1.0;
        let mut groups: Vec<Vec<Strip>> = Vec::new();
        let mut holds: Vec<Hold> = Vec::new();
        for strip in strips {
            let held: Vec<(f64, f64)> = holds.iter().flat_map(|own| own.pieces.clone()).collect();
            let left = without(&strip.spans, &held);
            if left.iter().all(|own| own.1 - own.0 < enough) {
                continue;
            }
            let shared = groups.iter_mut().find_map(|group| {
                if group.iter().any(|own| own.stands != strip.stands) {
                    return None;
                }
                group.push(strip.clone());
                if self.spot(group).is_some_and(|spot| spot.fits(group)) {
                    return Some(());
                }
                group.pop();
                None
            });
            if shared.is_none() {
                groups.push(vec![strip]);
            }
            holds = self.stretches(&axis, length, &groups);
        }
        let spots = groups.iter().filter_map(|group| self.spot(group));
        let (mut is_one_row, mut is_other_distance) = (false, false);
        for (spot, group) in spots.zip(&groups) {
            is_one_row |= spot.is_one_row;
            is_other_distance |= spot.is_other_distance;
            let gap = group.iter().map(|own| own.gap).fold(0.0, f64::max);
            if spot.inwards - gap < ROOM - TINY {
                let narrow = group.iter().filter(|own| own.width < 2.0 * ROOM - TINY);
                told.tight.extend(narrow.map(|own| own.support));
            }
        }
        told.one_row += usize::from(is_one_row);
        told.other_distance += usize::from(is_other_distance);
        holds
    }

    /// Where the row lies on these strips; `None` without any.
    fn spot(&self, strips: &[Strip]) -> Option<Spot> {
        let gap = strips.iter().map(|strip| strip.gap).reduce(f64::max)?;
        let width = strips.iter().map(|strip| strip.width).reduce(f64::min)?;
        let across = strips.iter().map(|strip| strip.across).reduce(f64::min)?;
        let used = width.min(WIDTH);
        let mut rows = self.rule.rows;
        let is_one_row = rows > 1 && (across <= NARROW + TINY || used / 3.0 < ROOM - TINY);
        if is_one_row {
            rows = 1;
        }
        let usual = if across <= NARROW + TINY {
            width / 2.0
        } else {
            used / (f64::from(rows) + 1.0)
        };
        let mut spot = Spot {
            inwards: gap + usual,
            second: (rows > 1).then_some(used / 3.0),
            is_one_row,
            is_other_distance: false,
        };
        if let Some(asked) = self.rule.distance {
            let last = asked + spot.second.unwrap_or(0.0);
            let has_room = asked - gap >= ROOM - TINY && gap + width - last >= ROOM - TINY;
            if has_room {
                spot.inwards = asked;
            } else {
                spot.is_other_distance = true;
            }
        }
        Some(spot)
    }

    /// Where along an edge the rows on these groups of strips run. What a nearer group holds is not held twice.
    fn stretches(&self, edge: &Axis, length: f64, groups: &[Vec<Strip>]) -> Vec<Hold> {
        let mut held: Vec<(f64, f64)> = Vec::new();
        let mut holds = Vec::new();
        for group in groups {
            let Some(spot) = self.spot(group) else {
                continue;
            };
            let mut hold = Hold {
                stands: group.first().map_or(Stands::Here, |strip| strip.stands),
                inwards: spot.inwards,
                second: spot.second,
                supports: group.iter().map(|strip| strip.support).collect(),
                pieces: Vec::new(),
            };
            let row = edge.moved(hold.inwards);
            hold.pieces = self.pieces(&row, (0.0, length), &hold, &held);
            let more = self.others_under(&row, &hold);
            hold.supports.extend(more);
            held.extend(&hold.pieces);
            holds.push(hold);
        }
        holds
    }

    /// Further timbers that the row runs along on, as one nogging behind the other.
    fn others_under(&self, row: &Axis, hold: &Hold) -> Vec<usize> {
        let all = self.supports.iter().enumerate();
        let others = all.filter(|(number, own)| {
            let is_along = row.along.perp_dot(own.along).abs() <= ALONG;
            let is_new = is_along && !hold.supports.contains(number);
            let has_room = is_new && has_room(row, own, hold.second.unwrap_or(0.0));
            let span = has_room.then(|| clip(&row.all(&ring_of(&own.outline))));
            span.flatten()
                .is_some_and(|span| !within(&[span], &hold.pieces).is_empty())
        });
        others.map(|(number, _)| number).collect()
    }

    /// The parts of a row on its own timbers and on what lies across, apart from what is `held` already. Where timbers of
    /// another element go on in the same line for long enough, they have a row of their own.
    fn pieces(
        &self,
        axis: &Axis,
        whole: (f64, f64),
        hold: &Hold,
        held: &[(f64, f64)],
    ) -> Vec<(f64, f64)> {
        let enough = SHORT.min(whole.1 - whole.0) - 1.0;
        let is_along = |own: &Support| axis.along.perp_dot(own.along).abs() <= ALONG;
        let room = |own: &Support| has_room(axis, own, hold.second.unwrap_or(0.0));
        let is_apart = |own: &Support| {
            let is_other = own.stands != hold.stands && is_along(own) && room(own);
            let span = is_other.then(|| clip(&axis.all(&ring_of(&own.outline))));
            let span = span.flatten().map(|span| within(&[span], &[whole]));
            span.is_some_and(|span| total(&span) >= enough)
        };
        let is_parted = self.supports.iter().any(is_apart);
        let mut pieces = self.held(axis, &[whole], |number, support| {
            hold.supports.contains(&number)
                || !is_along(support)
                || room(support) && !(is_parted && is_apart(support))
        });
        pieces.retain(|piece| self.runs_along(axis, *piece, &hold.supports));
        if is_parted || !held.is_empty() {
            pieces = without(&pieces, held);
            pieces.retain(|piece| {
                piece.1 - piece.0 >= enough && self.runs_along(axis, *piece, &hold.supports)
            });
        }
        pieces
    }

    fn edge_rows(&self, edges: &[Edge], holds: &[Vec<Hold>], told: &mut Fastened) -> Vec<Line> {
        let mut lines: Vec<Line> = Vec::new();
        // Longest first, so that of two rows in one line the longer one stays.
        let mut order: Vec<Planned> = Vec::new();
        for (number, (edge, own)) in edges.iter().zip(holds).enumerate() {
            if own.is_empty() || is_short(edge.seg.length()) {
                continue;
            }
            let along = Axis {
                origin: edge.seg.a,
                along: edge.seg.way(),
            };
            // What is put on top and what is behind it hold the edge both.
            let mut held_by: [Vec<(f64, f64)>; 2] = Default::default();
            let mut around = (f64::INFINITY, f64::NEG_INFINITY);
            let on_top = own.iter().filter(|own| own.stands == Stands::OnTop).count();
            for hold in own {
                let is_on_top = hold.stands == Stands::OnTop;
                let others = if is_on_top {
                    on_top
                } else {
                    own.len() - on_top
                };
                let [below, above] = &mut held_by;
                let held = if is_on_top { above } else { below };
                let axis = along.moved(hold.inwards);
                let ends = |own_end, next, is_start| {
                    let at = EndOf {
                        own_end,
                        is_start,
                        is_on_top,
                    };
                    end_at(&axis, at, edges, holds, next)
                };
                let start = ends(0.0, edge.before, true);
                let end = ends(edge.seg.length(), edge.after, false);
                if end - start <= TINY {
                    continue;
                }
                around = (around.0.min(start), around.1.max(end));
                let pieces = self.pieces(&axis, (start, end), hold, held);
                held.extend(&pieces);
                let ends = (pieces.first(), pieces.last());
                let long = match (others, ends) {
                    (1, _) => end - start,
                    (_, (Some(first), Some(last))) => last.1 - first.0,
                    _ => continue,
                };
                order.push(Planned {
                    number,
                    edge,
                    hold,
                    is_beside: is_on_top && own.len() > on_top,
                    is_on_site: hold.stands != Stands::Here,
                    axis,
                    start,
                    end,
                    long,
                    pieces,
                });
            }
            let bare = without(&[around], &held_by.concat());
            let bare = bare.iter().map(|own| own.1 - own.0);
            told.free.extend(bare.filter(|own| !is_short(*own)));
        }
        // In whole steps, off the middle between two where many a measure lies: with a tolerance between each two the
        // order would not be one.
        order.sort_by_key(|own| {
            let steps = (own.long / TINY + 0.123).round() as i64;
            // The rows on the site have the corners: they lie on the timber that is not there before.
            (!own.is_on_site, Reverse(steps), own.number)
        });
        // Who has a place at the start and at the end of its edge; rows with one beside them for themselves.
        let mut has_end: BTreeSet<(usize, bool, bool)> = BTreeSet::new();
        for planned in order {
            let Planned {
                number,
                edge,
                hold,
                is_beside,
                is_on_site,
                axis,
                start,
                end,
                pieces,
                ..
            } = planned;
            let site = self.rule.site;
            let site = site.filter(|_| hold.stands == Stands::There);
            let spacing = site.map_or(self.rule.edge, |site| site.spacing);
            // Where a longer row runs in the same line already.
            let (mut others, mut is_only_other) = (Vec::new(), true);
            for line in &lines {
                let (a, b) = (axis.local(line.from), axis.local(line.to));
                let is_along = (b.y - a.y).abs() <= ALONG * line.length();
                if is_along && (a.y + b.y).abs() / 2.0 <= SAME_LINE {
                    others.push((a.x.min(b.x) - TINY, a.x.max(b.x) + TINY));
                    is_only_other &= line.is_on_site != is_on_site;
                }
            }
            for (from, to) in without(&pieces, &others) {
                let is_met = |s: f64| {
                    let near = |other: &(f64, f64)| {
                        (s - other.0).abs() <= 1.0 || (s - other.1).abs() <= 1.0
                    };
                    others.iter().any(near)
                };
                let (is_start, is_end) = (from - start <= TINY, end - to <= TINY);
                let (meets_first, meets_last) = (is_met(from), is_met(to));
                let from_end = if is_start || meets_first {
                    0.0
                } else {
                    BEFORE_END
                };
                let to_end = if is_end || meets_last {
                    0.0
                } else {
                    BEFORE_END
                };
                let (from, to) = (from + from_end, to - to_end);
                if to - from <= TINY || (!is_only_other && is_short(to - from)) {
                    continue;
                }
                let place = RowPlace::Edge {
                    edge: number,
                    is_second: false,
                    piece: 0,
                };
                let ends = (axis.world(from, 0.0), axis.world(to, 0.0));
                let mut line = Line::new(place, ends, spacing, hold.supports.clone());
                line.second = hold.second;
                line.is_on_site = is_on_site;
                line.is_beside = is_beside;
                let has = |next, is_start| has_end.contains(&(next, is_start, is_beside));
                line.has_first = !meets_first && !(is_start && has(edge.before, false));
                line.has_last = !meets_last && !(is_end && has(edge.after, true));
                if is_start {
                    has_end.insert((number, true, is_beside));
                }
                if is_end {
                    has_end.insert((number, false, is_beside));
                }
                lines.push(line);
            }
        }
        self.corners_of_the_workshop(&mut lines);
        // Along each edge, whatever row was laid first.
        let along = |line: &Line| match line.place {
            RowPlace::Edge { edge, .. } => {
                let seg = edges.get(edge).map(|own| own.seg);
                let way = seg.map_or(0.0, |seg| seg.way().dot(line.from - seg.a));
                (edge, way)
            }
            RowPlace::Field { support, .. } => (support, 0.0),
        };
        lines.sort_by(|a, b| {
            let (own, other) = (along(a), along(b));
            let beside = b.is_beside.cmp(&a.is_beside);
            own.0
                .cmp(&other.0)
                .then(beside)
                .then(own.1.total_cmp(&other.1))
        });
        let mut last = (usize::MAX, 0);
        for line in &mut lines {
            if let RowPlace::Edge { edge, piece, .. } = &mut line.place {
                last = if last.0 == *edge {
                    (*edge, last.1 + 1)
                } else {
                    (*edge, 0)
                };
                *piece = last.1;
            }
        }
        lines
    }

    /// A corner that lies on a timber of the element after all, as on the rim of a floor beside a joist of the next one,
    /// goes to the row of the workshop that ends there.
    fn corners_of_the_workshop(&self, lines: &mut [Line]) {
        for number in 0..lines.len() {
            for is_first in [true, false] {
                let own = lines.get(number).filter(|line| line.is_on_site);
                let Some((at, true)) = own.map(|line| line.end(is_first)) else {
                    continue;
                };
                if self.is_on_site(at) != Some(false) {
                    continue;
                }
                let ends = lines.iter().enumerate();
                let ends = ends.filter(|(_, line)| !line.is_on_site);
                let mut ends = ends
                    .flat_map(|(on, line)| [true, false].map(|first| (on, first, line.end(first))));
                let taker = ends.find(|(_, _, (place, has))| !has && place.distance(at) <= TINY);
                let Some((taker, takes_first, _)) = taker else {
                    continue;
                };
                for (line, end, has) in [(number, is_first, false), (taker, takes_first, true)] {
                    if let Some(line) = lines.get_mut(line) {
                        *(if end {
                            &mut line.has_first
                        } else {
                            &mut line.has_last
                        }) = has;
                    }
                }
            }
        }
    }

    fn field_rows(&self, number: usize, support: &Support, edge_rows: &[Line]) -> Vec<Line> {
        let Some(origin) = support.outline.first() else {
            return Vec::new();
        };
        let axis = Axis {
            origin: *origin,
            along: support.along.normalize_or_zero(),
        };
        let mut lines: Vec<Line> = Vec::new();
        for (level, from, to) in self.middles(&axis, support) {
            let axis = Axis {
                origin: axis.world(0.0, level),
                along: axis.along,
            };
            let own = clip(&axis.all(&ring_of(&support.outline)));
            let inside = within(&self.inside(&axis), &own.into_iter().collect::<Vec<_>>());
            // The rows along this timber, and where others cross it.
            let (mut carried, mut crossed) = (Vec::new(), Vec::new());
            for line in edge_rows {
                let (a, b) = (axis.local(line.from), axis.local(line.to));
                if (b.y - a.y).abs() <= ALONG * line.length() {
                    if line.supports.contains(&number) {
                        carried.push((a.x.min(b.x), a.x.max(b.x)));
                    }
                } else if a.y.min(b.y) <= 1.0 && a.y.max(b.y) >= -1.0 {
                    let share = (-a.y / (b.y - a.y)).clamp(0.0, 1.0);
                    crossed.push(a.x + (b.x - a.x) * share);
                }
            }
            crossed.sort_by(f64::total_cmp);
            for run in without(&within(&inside, &[(from, to)]), &carried) {
                let mut stops = vec![run.0];
                let between = |s: &&f64| **s > run.0 + TINY && **s < run.1 - TINY;
                stops.extend(crossed.iter().filter(between));
                stops.push(run.1);
                for (from, to) in stops.iter().zip(stops.iter().skip(1)) {
                    let is_met = |s: f64| {
                        crossed.iter().any(|own| (own - s).abs() <= TINY)
                            || carried
                                .iter()
                                .any(|own| (own.0 - s).abs() <= TINY || (own.1 - s).abs() <= TINY)
                    };
                    let reach = |s: f64, way: f64| {
                        if is_met(s) {
                            return Some(s);
                        }
                        let beyond = crossed.iter().filter(|own| {
                            let far = (**own - s) * way;
                            far > 0.0 && far <= SHORT + TINY
                        });
                        let next =
                            beyond.min_by(|a, b| (*a - s).abs().total_cmp(&(*b - s).abs()))?;
                        let gap = (s.min(*next), s.max(*next));
                        let held = total(&self.held(&axis, &[gap], |_, _| true));
                        (gap.1 - gap.0 - held <= TOUCHING + TINY).then_some(*next)
                    };
                    let (first, last) = (reach(*from, -1.0), reach(*to, 1.0));
                    let (start, end) = (first.unwrap_or(*from), last.unwrap_or(*to));
                    if is_short(end - start) {
                        continue;
                    }
                    let start = if first.is_some() {
                        start
                    } else {
                        start + BEFORE_END
                    };
                    let end = if last.is_some() {
                        end
                    } else {
                        end - BEFORE_END
                    };
                    let place = RowPlace::Field {
                        support: number,
                        piece: lines.len(),
                    };
                    let ends = (axis.world(start, 0.0), axis.world(end, 0.0));
                    let mut line = Line::new(place, ends, self.rule.field, vec![number]);
                    line.is_on_site = support.stands != Stands::Here;
                    line.has_first = first.is_none();
                    line.has_last = last.is_none();
                    if line.rows().next().is_some() {
                        lines.push(line);
                    }
                }
            }
        }
        lines
    }

    /// The middle lines of what the sheet covers of a timber: distance from the axis, start and end.
    fn middles(&self, axis: &Axis, support: &Support) -> Vec<(f64, f64, f64)> {
        let sheet = axis.all(&self.sheet);
        let corners = support.outline.iter().map(|corner| axis.local(*corner));
        let corners: Vec<DVec2> = corners.collect();
        let least = corners.iter().copied().fold(DVec2::INFINITY, DVec2::min);
        let most = corners
            .iter()
            .copied()
            .fold(DVec2::NEG_INFINITY, DVec2::max);
        let mut stops = vec![least.x, most.x];
        let inside = |s: &f64| *s > least.x && *s < most.x;
        stops.extend(sheet.iter().map(|side| side.a.x).filter(inside));
        // Between these crossings an edge can enter or leave the timber without a sheet corner.
        // The middle line is clipped to the sheet afterwards.
        for side in &sheet {
            for level in [least.y, most.y] {
                if level > side.a.y.min(side.b.y) && level < side.a.y.max(side.b.y) {
                    let share = (level - side.a.y) / (side.b.y - side.a.y);
                    let s = side.a.x + share * (side.b.x - side.a.x);
                    if inside(&s) {
                        stops.push(s);
                    }
                }
            }
        }
        stops.sort_by(f64::total_cmp);
        let mut runs: Vec<(f64, f64, f64)> = Vec::new();
        for (from, to) in stops.iter().zip(stops.iter().skip(1)) {
            if to - from < 1e-6 {
                continue;
            }
            let middle = (from + to) / 2.0;
            let mut crossed: Vec<(f64, bool)> = sheet
                .iter()
                .filter(|side| side.crosses(middle))
                .map(|side| (side.at(middle), side.is_along()))
                .collect();
            crossed.sort_by(|a, b| a.0.total_cmp(&b.0));
            for [low, high] in crossed.as_chunks::<2>().0 {
                if low.0.max(least.y) >= high.0.min(most.y) {
                    continue;
                }
                // An edge that crosses the timber only shortens the line.
                let bottom = if low.1 { low.0.max(least.y) } else { least.y };
                let top = if high.1 { high.0.min(most.y) } else { most.y };
                if top - bottom < FIELD_WIDTH - TINY {
                    continue;
                }
                let level = (bottom + top) / 2.0;
                let same = |run: &&mut (f64, f64, f64)| (run.0 - level).abs() < 1.0;
                match runs.iter_mut().filter(same).find(|run| from - run.2 < 1e-3) {
                    Some(run) => run.2 = run.2.max(*to),
                    None => runs.push((level, *from, *to)),
                }
            }
        }
        runs
    }

    /// The parts of a line on the sheet with one of the timbers behind them that count.
    fn held(
        &self,
        axis: &Axis,
        spans: &[(f64, f64)],
        counts: impl Fn(usize, &Support) -> bool,
    ) -> Vec<(f64, f64)> {
        let behind = self.supports.iter().enumerate();
        let behind = behind.filter(|(number, own)| counts(*number, own));
        let behind = behind.filter_map(|(_, own)| clip(&axis.all(&ring_of(&own.outline))));
        let mut behind: Vec<(f64, f64)> = behind.collect();
        behind.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut joined: Vec<(f64, f64)> = Vec::new();
        for span in behind {
            match joined.last_mut() {
                Some(last) if span.0 - last.1 <= TOUCHING + TINY => last.1 = last.1.max(span.1),
                _ => joined.push(span),
            }
        }
        within(&within(spans, &joined), &self.inside(axis))
    }

    fn runs_along(&self, axis: &Axis, piece: (f64, f64), numbers: &[usize]) -> bool {
        let own = numbers
            .iter()
            .filter_map(|number| self.supports.get(*number));
        let spans = own.filter_map(|own| clip(&axis.all(&ring_of(&own.outline))));
        let spans: Vec<(f64, f64)> = spans.collect();
        !within(&[piece], &spans).is_empty()
    }

    /// The parts of an endless line inside the sheet.
    fn inside(&self, axis: &Axis) -> Vec<(f64, f64)> {
        // Turned by a right angle: the line stands on the second axis then.
        let turned = |seg: &Seg| {
            let (a, b) = (axis.local(seg.a), axis.local(seg.b));
            Seg {
                a: DVec2::new(a.y, a.x),
                b: DVec2::new(b.y, b.x),
            }
        };
        let sides = self.sheet.iter().map(turned);
        let crossed = sides
            .filter(|side| side.crosses(0.0))
            .map(|side| side.at(0.0));
        let mut crossed: Vec<f64> = crossed.collect();
        crossed.sort_by(f64::total_cmp);
        let pairs = crossed.as_chunks::<2>().0;
        pairs.iter().map(|[from, to]| (*from, *to)).collect()
    }
}

/// An end of a row.
struct EndOf {
    /// Where its edge ends.
    own_end: f64,
    is_start: bool,
    is_on_top: bool,
}

/// Where a row ends at the next edge.
fn end_at(axis: &Axis, end: EndOf, edges: &[Edge], holds: &[Vec<Hold>], next: usize) -> f64 {
    let EndOf {
        own_end,
        is_start,
        is_on_top,
    } = end;
    let Some(edge) = edges.get(next) else {
        return own_end;
    };
    let way = edge.seg.way();
    let turn = axis.along.perp_dot(way);
    if turn.abs() <= ALONG {
        return own_end;
    }
    let meets = |point: DVec2| way.perp_dot(point - axis.origin) / way.perp_dot(axis.along);
    // Of several rows at the next edge the one at this corner, and of two there the one that is driven with this one.
    let corner = if is_start { edge.seg.length() } else { 0.0 };
    let far = |hold: &Hold| {
        let away = |own: &(f64, f64)| (own.0 - corner).max(corner - own.1).max(0.0);
        let far = hold.pieces.iter().map(away).fold(f64::INFINITY, f64::min);
        far + f64::from(u8::from((hold.stands == Stands::OnTop) != is_on_top))
    };
    let own = holds.get(next).into_iter().flatten();
    match own.min_by(|a, b| far(a).total_cmp(&far(b))) {
        Some(hold) => meets(edge.seg.a + way.perp() * hold.inwards),
        // The sheet lies on the left of both edges, so it is an outward corner if the way turns left.
        None => {
            let is_outward = if is_start { turn < 0.0 } else { turn > 0.0 };
            match (is_outward, is_start) {
                (false, _) => own_end,
                (true, true) => meets(edge.seg.a) + BEFORE_END,
                (true, false) => meets(edge.seg.a) - BEFORE_END,
            }
        }
    }
}

/// Lengths that are exactly at a limit are common, as at a ridge, and turning a house rounds them.
fn is_short(length: f64) -> bool {
    length < SHORT - TINY
}

/// What the timber covers of the sheet along an edge, in the coordinates of that edge.
fn strip(
    (support, stands): (usize, Stands),
    sheet: &[Seg],
    outline: &[Seg],
    length: f64,
) -> Option<Strip> {
    let mut stops = vec![0.0, length];
    let corners = sheet.iter().chain(outline).map(|side| side.a.x);
    stops.extend(corners.filter(|s| *s > 0.0 && *s < length));
    stops.sort_by(f64::total_cmp);
    let mut strip = Strip {
        support,
        stands,
        gap: 0.0,
        width: f64::INFINITY,
        across: f64::INFINITY,
        spans: Vec::new(),
    };
    for (from, to) in stops.iter().zip(stops.iter().skip(1)) {
        if to - from < 1e-6 {
            continue;
        }
        let middle = (from + to) / 2.0;
        let mut sides: Vec<&Seg> = outline.iter().filter(|own| own.crosses(middle)).collect();
        sides.sort_by(|a, b| a.at(middle).total_cmp(&b.at(middle)));
        let [low, high] = sides.as_slice() else {
            continue;
        };
        // Where an end cut runs through, the timber is not measured.
        if !low.is_along() || !high.is_along() {
            continue;
        }
        let beyond = sheet.iter().filter(|own| own.crosses(middle));
        let beyond = beyond.filter(|own| own.at(middle) > TINY);
        let opposite = beyond.min_by(|a, b| a.at(middle).total_cmp(&b.at(middle)));
        if opposite.is_none_or(|own| own.at(middle) <= low.at(middle)) {
            continue;
        }
        let across = opposite.filter(|own| own.is_along());
        let measure = |s: f64| {
            let gap = low.at(s).max(0.0);
            let end = across.map_or(f64::INFINITY, |own| own.at(s));
            (gap, high.at(s).min(end) - gap, end)
        };
        let (first, last) = (measure(*from), measure(*to));
        let width = first.1.min(last.1);
        let gap = first.0.max(last.0);
        if width < ROOM - TINY || gap > REACH + TINY {
            continue;
        }
        strip.gap = strip.gap.max(gap);
        strip.width = strip.width.min(width);
        strip.across = strip.across.min(first.2.min(last.2));
        match strip.spans.last_mut() {
            Some(last) if from - last.1 < 1e-6 => last.1 = *to,
            _ => strip.spans.push((*from, *to)),
        }
    }
    (!strip.spans.is_empty()).then_some(strip)
}

/// Whether a timber has room on both sides of a row on this line and of a second one so far beside it.
fn has_room(axis: &Axis, support: &Support, second: f64) -> bool {
    let levels = support.outline.iter().map(|own| axis.local(*own).y);
    let (low, high) = levels.fold((f64::INFINITY, f64::NEG_INFINITY), |own, level| {
        (own.0.min(level), own.1.max(level))
    });
    low <= TINY - ROOM && high >= second + ROOM - TINY
}

/// How far a place lies beside a convex outline; 0 in it.
fn far_from(outline: &[DVec2], place: DVec2) -> f64 {
    let sides = ring_of(outline);
    let turns = || {
        let turns = sides.iter().map(|own| own.way().perp_dot(place - own.a));
        turns.filter(|turn| turn.abs() > TINY)
    };
    if turns().all(|turn| turn > 0.0) || turns().all(|turn| turn < 0.0) {
        return 0.0;
    }
    let far = |own: &Seg| {
        let along = own.way().dot(place - own.a).clamp(0.0, own.length());
        place.distance(own.a + own.way() * along)
    };
    sides.iter().map(far).fold(f64::INFINITY, f64::min)
}

struct Taken<'a> {
    at: DVec2,
    crown: Option<f64>,
    row: usize,
    line: &'a Line,
}

impl Taken<'_> {
    /// Narrow timbers side by side each keep their own row, even where the crowns meet: else one of them would lose
    /// all of its fasteners.
    fn is_alongside(&self, other: &Self) -> bool {
        let RowPlace::Field { support, .. } = self.line.place else {
            return false;
        };
        let way = |line: &Line| (line.to - line.from).normalize_or_zero();
        !other.line.supports.contains(&support)
            && way(self.line).perp_dot(way(other.line)).abs() <= ALONG
    }
}

/// Places already taken, in squares wide enough for the largest crown.
struct Near<'a> {
    width: f64,
    places: HashMap<(i64, i64), Vec<Taken<'a>>>,
}

impl<'a> Near<'a> {
    fn square(&self, at: DVec2) -> (i64, i64) {
        let [x, y] = [at.x, at.y].map(|own| (own / self.width).floor() as i64);
        (x, y)
    }

    fn add(&mut self, place: Taken<'a>) {
        self.places
            .entry(self.square(place.at))
            .or_default()
            .push(place);
    }

    fn has(&self, place: &Taken<'a>, second: bool) -> bool {
        let (x, y) = self.square(place.at);
        let around = (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b)));
        let mut squares = around
            .filter_map(|(a, b)| self.places.get(&(x.saturating_add(a), y.saturating_add(b))));
        squares.any(|square| {
            square.iter().any(|other| {
                let gap = place.at.distance(other.at);
                // A second row is deliberately staggered, even where two such
                // rows meet at a corner. Keep its own clearance rule.
                if second {
                    return gap < ROOM - TINY;
                }
                place.row != other.row
                    && place
                        .crown
                        .zip(other.crown)
                        .is_some_and(|(a, b)| gap < (a + b) / 2.0 - TINY)
                    && !place.is_alongside(other)
            })
        })
    }
}

/// The part of the first axis inside a convex outline.
fn clip(outline: &[Seg]) -> Option<(f64, f64)> {
    let mut span: Option<(f64, f64)> = None;
    for side in outline {
        let (a, b) = (side.a, side.b);
        if (a.y <= 0.0) == (b.y <= 0.0) {
            continue;
        }
        let s = a.x + (b.x - a.x) * (-a.y / (b.y - a.y));
        span = Some(span.map_or((s, s), |own| (own.0.min(s), own.1.max(s))));
    }
    span.filter(|own| own.1 - own.0 > TINY)
}

fn total(spans: &[(f64, f64)]) -> f64 {
    spans.iter().map(|span| span.1 - span.0).sum()
}

fn within(spans: &[(f64, f64)], others: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut left = Vec::new();
    for span in spans {
        let shared = others
            .iter()
            .map(|other| (span.0.max(other.0), span.1.min(other.1)));
        left.extend(shared.filter(|own| own.1 - own.0 > TINY));
    }
    left.sort_by(|a, b| a.0.total_cmp(&b.0));
    left
}

fn without(spans: &[(f64, f64)], others: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut left = spans.to_vec();
    for other in others {
        let cut = |span: (f64, f64)| [(span.0, span.1.min(other.0)), (span.0.max(other.1), span.1)];
        left = left.into_iter().flat_map(cut).collect();
        left.retain(|own| own.1 - own.0 > TINY);
    }
    left
}

#[cfg(test)]
mod tests;
