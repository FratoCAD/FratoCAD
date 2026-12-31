//! The layers on the joists and below them: sheets, boards and battens.

use frato_geom::DVec2;
use frato_wall::{Layer, LayerRole, PanelRules, StartEdge};
use i_overlay::core::overlay_rule::OverlayRule;

use crate::area::{Area, Bound, Place, Range, overlap, without};
use crate::division::{Cell, Cells};
use crate::error::{FloorError, Result};
use crate::joists::{Layout, Timber, kept_free};
use crate::laying::{
    Bearing, Field, Lines, Rows, SHORTEST_BATTEN, SMALLEST, SMALLEST_ROOM, Strip, again, combine,
    every, from_edge, middles,
};
use crate::output::{Bays, LayerPlace, LayerRoom, Member, Panel, Role};
use crate::plan::{Floor, GridStart, MAX_PARTS, Section, Spacing};

/// Half of the width of the strip that is looked at under a line.
const NARROW: f64 = 0.1;
/// Less of a layer beyond the elements of a floor is nothing, in square millimetres.
const LEAST_REST: f64 = 10_000.0;

/// A part of the floor that a layer covers by itself.
struct Room {
    /// Comes before the names of its parts.
    prefix: String,
    field: Field,
    /// Where its sheets begin.
    start: StartEdge,
    element: Option<usize>,
}

/// One layer in one room.
struct Course {
    layer: LayerPlace,
    thickness: f64,
    /// Its underside, seen from that of the joists.
    up: f64,
    /// Comes before the names of its parts.
    name: String,
}

pub(crate) struct Layers {
    pub panels: Vec<Panel>,
    pub battens: Vec<Member>,
    /// Between the joists.
    pub bays: Vec<Bays>,
    pub rooms: Vec<LayerRoom>,
}

/// Lays all layers. `area` is the whole outline and `inner` what of it lies behind the timbers along its sides; `bodies`
/// are the timbers in it, seen from above. Every element is covered by itself.
pub(crate) fn layers(
    floor: &Floor,
    (area, inner): (&Area, &Area),
    place: &Place,
    (layout, bodies): (&Layout, &[Vec<DVec2>]),
    cells: &Cells,
) -> Result<Layers> {
    let holes: Vec<(Range, Range)> = floor
        .openings
        .iter()
        .map(|opening| kept_free(opening, floor.along, area, place, 0.0))
        .collect();
    let holes_cut: Vec<Vec<DVec2>> = holes.iter().map(|(x, y)| rectangle(*x, *y)).collect();
    let covered = Field::new(std::slice::from_ref(&area.corners)).without(&holes_cut);
    let mut laying = Laying {
        floor,
        place,
        width: area.size.x,
        joists: joist_lines(inner, layout, &holes, floor.rules.shortest),
        breaks: layout.breaks.clone(),
        length: area.size.y,
        out: Layers {
            panels: Vec::new(),
            battens: Vec::new(),
            bays: Vec::new(),
            rooms: Vec::new(),
        },
    };
    let whole = Room {
        prefix: String::new(),
        field: covered.clone(),
        // Where the grid of the joists begins, the one of the sheets does.
        start: match floor.rules.spacing {
            Spacing::Grid { from, .. } => match from {
                GridStart::First => StartEdge::WallStart,
                GridStart::Last => StartEdge::WallEnd,
                GridStart::Line(point) => StartEdge::Grid(place.plan(point).x),
            },
            Spacing::Even { .. } => StartEdge::WallStart,
        },
        element: None,
    };
    let on_joists = if cells.cells.is_empty() {
        vec![whole]
    } else {
        let numbered = cells.cells.iter().enumerate();
        numbered.map(|cell| on_top(cell, &whole)).collect()
    };
    laying.side(false, &on_joists)?;
    laying.out.bays = if cells.cells.is_empty() {
        vec![Bays {
            outlines: covered.regions()?,
            free: covered.without(bodies).area(),
            element: None,
        }]
    } else {
        let bays = cells.cells.iter().enumerate().map(|(number, cell)| {
            let shapes = combine(&covered.shapes, &cell.shape, OverlayRule::Intersect);
            let field = Field { shapes, ..covered };
            Ok(Bays {
                outlines: field.regions()?,
                free: field.without(bodies).area(),
                element: Some(number),
            })
        });
        bays.collect::<Result<_>>()?
    };
    laying.out.rooms = rooms_of(floor, place, false, &covered, cells)?;
    if !floor.below.is_empty() {
        let bodies = layout.bodies.iter();
        let bodies: Vec<Vec<DVec2>> = bodies.map(|wall| wall.body().to_vec()).collect();
        let ceiling = covered.without(&bodies);
        let ceiling = ceiling.only(|room| room.area() >= SMALLEST_ROOM);
        let below_it = rooms_of(floor, place, true, &ceiling, cells)?;
        laying.out.rooms.extend(below_it);
        let rooms = covered.without(&bodies).rooms().into_iter();
        let rooms = (1..).zip(rooms).map(|(number, field)| Room {
            prefix: format!("m{number}/"),
            // A room is laid from its own edge.
            start: StartEdge::Grid(field.low.x),
            field,
            element: None,
        });
        let mut rooms: Vec<Room> = rooms.collect();
        if !cells.cells.is_empty() {
            let parts = rooms.iter().flat_map(|room| {
                let numbered = cells.cells.iter().enumerate();
                numbered.filter_map(|cell| below(cell, room))
            });
            rooms = parts.collect();
        }
        laying.side(true, &rooms)?;
    }
    Ok(laying.out)
}

/// The rooms of the layers on one side of the joists that make no parts or have filled battens. `field` is what they
/// cover in all; they meet at the joints.
fn rooms_of(
    floor: &Floor,
    place: &Place,
    is_below: bool,
    field: &Field,
    cells: &Cells,
) -> Result<Vec<LayerRoom>> {
    let layers = if is_below { &floor.below } else { &floor.above };
    let is_meant = |layer: &Layer| layer.role == LayerRole::Membrane || layer.has_filled_battens();
    if !layers.iter().any(is_meant) {
        return Ok(Vec::new());
    }
    let mut pieces = Vec::new();
    let mut rest = field.clone();
    for (number, cell) in cells.cells.iter().enumerate() {
        let part = |field: &Field, rule| Field {
            shapes: combine(&field.shapes, &cell.shape, rule),
            ..*field
        };
        pieces.push((Some(number), part(field, OverlayRule::Intersect)));
        rest = part(&rest, OverlayRule::Difference);
    }
    if pieces.is_empty() || rest.area() > LEAST_REST {
        pieces.push((None, rest));
    }
    let mut up = if is_below {
        0.0
    } else {
        floor.rules.joist.height
    };
    let mut rooms = Vec::new();
    for (index, layer) in layers.iter().enumerate() {
        let low = if is_below { up - layer.thickness } else { up };
        up = if is_below { low } else { up + layer.thickness };
        if !is_meant(layer) {
            continue;
        }
        for (element, piece) in &pieces {
            let piece = set_back(floor, place, piece, [low, low + layer.thickness]);
            rooms.push(LayerRoom {
                layer: LayerPlace { is_below, index },
                outlines: piece.regions()?,
                area: piece.area(),
                up: low,
                thickness: layer.thickness,
                element: *element,
            });
        }
    }
    Ok(rooms)
}

/// What of a field a layer covers whose faces lie at these heights. All edges are sawn square, so on a sloping floor each
/// layer ends a little further back, as the joists do. A side that is a little askew was made straight for the field, so
/// neither face is sure to clear it.
fn set_back(floor: &Floor, place: &Place, field: &Field, faces: Range) -> Field {
    faces.into_iter().fold(field.clone(), |field, face| {
        match place.plumb_below(&floor.corners, face) {
            Some(outline) => field.within(&[outline]),
            None => field,
        }
    })
}

/// What the layers on the joists of one element cover. They lap over its joints.
fn on_top((number, cell): (usize, &Cell), whole: &Room) -> Room {
    Room {
        prefix: cell.prefix(),
        field: Field {
            shapes: combine(&whole.field.shapes, &cell.laid(), OverlayRule::Intersect),
            low: DVec2::new(cell.laid[0], cell.y[0]),
            high: DVec2::new(cell.laid[1], cell.y[1]),
        },
        // Its first sheet is whole, seen from where the joists are counted.
        start: match whole.start {
            StartEdge::WallStart => StartEdge::Grid(cell.laid[0]),
            StartEdge::WallEnd => StartEdge::Grid(cell.laid[1]),
            line => line,
        },
        element: Some(number),
    }
}

/// What of a room below the joists belongs to an element.
fn below((number, cell): (usize, &Cell), room: &Room) -> Option<Room> {
    let shapes = combine(&room.field.shapes, &cell.shape, OverlayRule::Intersect);
    let low = room.field.low.max(DVec2::new(cell.x[0], cell.y[0]));
    let high = room.field.high.min(DVec2::new(cell.x[1], cell.y[1]));
    (!shapes.is_empty()).then(|| Room {
        prefix: format!("{}{}", cell.prefix(), room.prefix),
        field: Field { shapes, low, high },
        start: StartEdge::Grid(low.x),
        element: Some(number),
    })
}

fn rectangle(x: Range, y: Range) -> Vec<DVec2> {
    let corners = [(x[0], y[0]), (x[1], y[0]), (x[1], y[1]), (x[0], y[1])];
    corners.map(|(x, y)| DVec2::new(x, y)).to_vec()
}

/// The square millimetres of the floor without what the openings keep free.
pub(crate) fn covered(floor: &Floor, area: &Area, place: &Place) -> f64 {
    let twice: f64 = crate::area::nexts(&area.corners)
        .map(|(a, b)| a.perp_dot(b))
        .sum();
    let holes = floor.openings.iter().map(|opening| {
        let (x, y) = kept_free(opening, floor.along, area, place, 0.0);
        (x[1] - x[0]) * (y[1] - y[0])
    });
    twice / 2.0 - holes.sum::<f64>()
}

struct Laying<'a> {
    floor: &'a Floor,
    place: &'a Place,
    /// Of the whole floor, across the joists.
    width: f64,
    joists: Lines,
    /// Where joists go on in other lines, and how far they run past that.
    breaks: Vec<(f64, f64)>,
    /// Of the whole floor, along the joists.
    length: f64,
    out: Layers,
}

impl Laying<'_> {
    /// The layers on one side of the joists.
    fn side(&mut self, is_below: bool, rooms: &[Room]) -> Result<()> {
        let floor = self.floor;
        let layers = if is_below { &floor.below } else { &floor.above };
        let letter = if is_below { 'u' } else { 'a' };
        for room in rooms {
            let mut up = if is_below {
                0.0
            } else {
                floor.rules.joist.height
            };
            let mut bearing = Bearing {
                is_across: false,
                lines: self.joists.clone(),
                breaks: self.breaks.iter().map(|(at, _)| *at).collect(),
            };
            let mut sheet_layers = 0;
            for (index, layer) in layers.iter().enumerate() {
                let thickness = layer.thickness;
                let course = Course {
                    layer: LayerPlace { is_below, index },
                    thickness,
                    up: if is_below { up - thickness } else { up },
                    name: format!("{letter}{index}/{}", room.prefix),
                };
                let faces = [course.up, course.up + thickness];
                let room = &Room {
                    prefix: room.prefix.clone(),
                    field: set_back(floor, self.place, &room.field, faces),
                    ..*room
                };
                match layer.role {
                    LayerRole::Panel | LayerRole::Boards => {
                        let rules = PanelRules {
                            start_edge: if bearing.is_across {
                                from_edge(&room.field, &bearing)
                            } else {
                                room.start
                            },
                            ..self.sheet_rules(layer.role)
                        };
                        self.sheets(room, &course, &bearing, rules, sheet_layers)?;
                        sheet_layers += 1;
                    }
                    LayerRole::BattensHorizontal | LayerRole::BattensVertical => {
                        let is_across = layer.role == LayerRole::BattensHorizontal;
                        let lines = self.battens(room, &course, is_across)?;
                        let breaks = if is_across {
                            Vec::new()
                        } else {
                            self.breaks.iter().map(|(at, _)| *at).collect()
                        };
                        bearing = Bearing {
                            is_across,
                            lines,
                            breaks,
                        };
                    }
                    LayerRole::Solid | LayerRole::Framing | LayerRole::Membrane => {}
                }
                up += if is_below { -thickness } else { thickness };
            }
        }
        Ok(())
    }

    fn sheet_rules(&self, role: LayerRole) -> PanelRules {
        if role == LayerRole::Boards {
            return PanelRules::boards();
        }
        let sheets = &self.floor.sheets;
        PanelRules {
            sheet_width: sheets.width,
            sheet_length: sheets.length,
            standing: sheets.along_joists,
            start_edge: StartEdge::WallStart,
            row_offset: sheets.row_offset,
            smallest_strip: sheets.smallest_strip,
            joints_on_studs: sheets.joints_on_joists,
            ..PanelRules::default()
        }
    }

    /// Rows of sheets on what bears them, as the layer with this number of those with sheets.
    fn sheets(
        &mut self,
        room: &Room,
        course: &Course,
        bearing: &Bearing,
        rules: PanelRules,
        number: usize,
    ) -> Result<()> {
        let rows = Rows {
            rules,
            length: self.width,
            number,
        };
        for sheet in room.field.sheets(&rows, bearing)? {
            let DVec2 { x, y } = sheet.corner;
            let frame = self.place.frame(x, y, course.up, false);
            self.out.panels.push(Panel {
                key: format!("{}{}", course.name, sheet.key),
                layer: course.layer,
                frame: frame.map_err(|_| FloorError::Unsolved)?,
                outline: sheet.outline,
                thickness: course.thickness,
                element: room.element,
            });
        }
        if self.out.panels.len() > MAX_PARTS {
            return Err(FloorError::TooManyParts);
        }
        Ok(())
    }

    /// The stretches along the joists in which they stand in the same lines, each with the lines there and with where
    /// no joist of that stretch lies under them.
    fn fields(&self) -> Vec<(Range, Lines)> {
        if self.breaks.is_empty() {
            let lines = self.joists.iter().map(|(line, _)| (*line, Vec::new()));
            return vec![([f64::NEG_INFINITY, f64::INFINITY], lines.collect())];
        }
        let ends = self.breaks.iter().copied();
        let ends = ends.chain([(f64::INFINITY, 0.0)]);
        let mut from = (f64::NEG_INFINITY, 0.0);
        let fields = ends.map(|to| {
            let before = std::mem::replace(&mut from, to);
            let whole = [before.0, to.0];
            // What lies here only is a piece of the next stretch that runs past the joint.
            let own = [before.0 + before.1, to.0 - to.1].map(|at| at.clamp(0.0, self.length));
            let is_wide = own[1] - own[0] >= SHORTEST_BATTEN;
            let lines = self.joists.iter().filter_map(|(line, gaps)| {
                let gaps = gaps.iter().filter(|gap| overlap(**gap, whole));
                let wide = gaps
                    .clone()
                    .filter(|gap| !is_wide || gap[1] - gap[0] >= SHORTEST_BATTEN);
                let under = wide.fold(vec![whole], |left, gap| without(&left, *gap));
                let is_of_here = |under: &Range| {
                    if is_wide {
                        own[1].min(under[1]) - own[0].max(under[0]) >= SHORTEST_BATTEN
                    } else {
                        *under == whole
                    }
                };
                let under: Vec<Range> = under.into_iter().filter(is_of_here).collect();
                let bare = under
                    .iter()
                    .fold(vec![whole], |left, own| without(&left, *own));
                (!under.is_empty()).then_some((*line, bare))
            });
            (whole, lines.collect())
        });
        fields.collect()
    }

    /// From where to where the battens of a room lie in a stretch. Those at the edges go along with a joist that
    /// stands aside there.
    fn edges(&self, room: &Room, lines: &Lines) -> Range {
        let half = self.floor.battens.width / 2.0;
        let stack = f64::from(self.floor.rules.edge_count()) * self.floor.rules.joist.width;
        let moved = |edge: f64| {
            let near = |line: f64, by: f64| (line - edge).abs() <= by;
            let is_edge = |(line, _): &&(f64, Vec<Range>)| near(*line, stack / 2.0);
            if !self.joists.iter().any(|own| is_edge(&own)) || lines.iter().any(|own| is_edge(&own))
            {
                return edge;
            }
            let aside = lines.iter().map(|(line, _)| *line);
            let aside = aside.filter(|line| {
                near(*line, 1.5 * stack) && (room.field.low.x..=room.field.high.x).contains(line)
            });
            aside
                .min_by(|a, b| (a - edge).abs().total_cmp(&(b - edge).abs()))
                .unwrap_or(edge)
        };
        let low = moved(room.field.low.x + half);
        let high = moved(room.field.high.x - half);
        [low - half, high + half]
    }

    /// The battens of one layer in one room. Returns the middles of those that lie there.
    fn battens(&mut self, room: &Room, course: &Course, is_across: bool) -> Result<Lines> {
        let rules = self.floor.battens;
        // The first and the last lie flush at the edges, the others on the grid or at the joists.
        let (low, high) = (room.field.low, room.field.high);
        if is_across {
            let others = every(low.y, high.y, rules.spacing);
            let places = middles(low.y, high.y, rules.width, others);
            let strips = room.field.strips(&places, rules.width, true)?;
            self.lay_battens(room, course, true, &strips)?;
            return Ok(places.into_iter().map(|line| (line, Vec::new())).collect());
        }
        let mut lines: Lines = Vec::new();
        for ([from, to], others) in self.fields() {
            if to <= low.y || from >= high.y {
                continue;
            }
            let [left, right] = self.edges(room, &others);
            let own = others.iter().map(|(line, _)| *line);
            let mut places = middles(left, right, rules.width, own.clone());
            if !self.breaks.is_empty() {
                // Behind a joint the first field is wider than the grid. No batten stands aside there: no joist would hold it.
                let edges = [left + rules.width / 2.0, right - rules.width / 2.0];
                places.retain(|at| {
                    let mut lines = edges.into_iter().chain(own.clone());
                    lines.any(|line| (line - at).abs() < SMALLEST)
                });
            }
            let bare = |line: f64| {
                let own = others.iter().find(|own| (own.0 - line).abs() < SMALLEST);
                own.map_or(&[][..], |own| &own.1)
            };
            let mut strips: Vec<Strip> = Vec::new();
            for strip in room.field.strips(&places, rules.width, false)? {
                let whole = [strip.low.square.max(from), strip.high.square.min(to)];
                let gaps = places.get(strip.number).map_or(&[][..], |line| bare(*line));
                let under = gaps
                    .iter()
                    .fold(vec![whole], |left, gap| without(&left, *gap));
                for [low, high] in under {
                    let number = strip.number + lines.len();
                    let last = strips.last().filter(|last| last.number == number);
                    let bound =
                        |at: f64, own: Bound| if at == own.square { own } else { Bound::at(at) };
                    let piece = Strip {
                        number,
                        piece: last.map_or(0, |last| last.piece + 1),
                        low: bound(low, strip.low),
                        high: bound(high, strip.high),
                        ..strip
                    };
                    let least = if self.breaks.is_empty() {
                        SMALLEST
                    } else {
                        SHORTEST_BATTEN
                    };
                    if high - low > least - SMALLEST / 2.0 {
                        strips.push(piece);
                    }
                }
            }
            self.lay_battens(room, course, false, &strips)?;
            let beyond = [[f64::NEG_INFINITY, from], [to, f64::INFINITY]];
            let beyond = beyond.into_iter().filter(|[low, high]| low < high);
            let beyond: Vec<Range> = beyond.collect();
            let with_gaps = places
                .iter()
                .map(|line| (*line, [&beyond[..], bare(*line)].concat()));
            lines.extend(with_gaps);
        }
        Ok(lines)
    }

    fn lay_battens(
        &mut self,
        room: &Room,
        course: &Course,
        is_across: bool,
        strips: &[Strip],
    ) -> Result<()> {
        let rules = self.floor.battens;
        for strip in strips {
            let (from, to) = (strip.low.square, strip.high.square);
            let frame = if is_across {
                self.place.frame(from, strip.sides[0], course.up, false)
            } else {
                self.place.frame(strip.sides[1], from, course.up, true)
            };
            let (number, end) = (strip.number, again(strip.piece));
            self.out.battens.push(Member {
                key: format!("{}batten{number}{end}", course.name),
                role: if is_across {
                    Role::Batten
                } else {
                    Role::CounterBatten
                },
                frame: frame.map_err(|_| FloorError::Unsolved)?,
                length: to - from,
                section: Section {
                    width: rules.width,
                    height: course.thickness,
                },
                cuts: Vec::new(),
                layer: Some(course.layer),
                element: room.element,
            });
        }
        if self.out.battens.len() > MAX_PARTS {
            return Err(FloorError::TooManyParts);
        }
        Ok(())
    }
}

/// The lines on the joists where joints lie, ascending, each with the stretches where no timber lies under the line.
/// `area` is what the joists may take: what lies beside it has timbers of its own.
fn joist_lines(area: &Area, layout: &Layout, holes: &[(Range, Range)], shortest: f64) -> Lines {
    let along = layout.timbers.iter().filter(|timber| !timber.is_across);
    let mut middles: Vec<f64> = along.map(|timber| timber.joint).collect();
    middles.sort_by(f64::total_cmp);
    middles.dedup_by(|a, b| (*a - *b).abs() < SMALLEST);
    // Both sheets that meet there need the timber.
    let beside = |at: f64| {
        let is_at = |x: Range| x[0] <= at && at <= x[1];
        let spans = area.spans([at - NARROW, at + NARROW]);
        let mut gaps: Vec<Range> = spans.iter().map(|span| span.range()).collect();
        for (_, y) in holes.iter().filter(|(x, _)| is_at(*x)) {
            gaps = without(&gaps, *y);
        }
        for timber in layout.timbers.iter().filter(|timber| is_at(timber.x)) {
            let [low, high] = timber.y_at(at);
            gaps = without(&gaps, [low - SMALLEST, high + SMALLEST]);
        }
        // Between a girder and the edge no joist fits where there is less room than that; no other line is better.
        let girders = layout.timbers.iter();
        let girders = girders.filter(|t| t.role == Role::Girder && is_at(t.x));
        let girders: Vec<Range> = girders.map(Timber::y).collect();
        let near = 2.0 * SMALLEST;
        gaps.retain(|[low, high]| {
            let is_beside =
                |own: &Range| (low - own[1]).abs() < near || (own[0] - high).abs() < near;
            let is_short = high - low < shortest && girders.iter().any(is_beside);
            high - low > SMALLEST && !is_short
        });
        gaps
    };
    let both = |line: f64| [beside(line - NARROW), beside(line + NARROW)].concat();
    let lines = middles.into_iter().map(|line| (line, both(line)));
    lines.collect()
}
