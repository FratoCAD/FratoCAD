//! `roof.layers`: what lies on, between and below the rafters of a roof. How it is laid and why is in
//! `docs/specs/roof.md`, section 8.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Language, Message, Outcome,
    ParamKind, ParamSpec, number,
};
use frato_geom::{Areas, DVec2, Frame, POINT_TOLERANCE, Plane, Region};
use frato_roof::{
    BattenPiece, Ceiling, Covering, Key, LaidOn, LayerBatten, LayerPlace, LayerSheet, Member, Roof,
    RoofLayers, cover_on,
};
use frato_timber::{Element, ElementId, JointParams, Kind, Model, PlaneCut, Section};
use frato_wall::{Layer, LayerRole, Wall};
use serde_json::{Value, json};

use crate::constructions::Construction;
use crate::doc::Doc;
use crate::gables;
use crate::params::{Args, bad, shorten};
use crate::recipe::{Built, BuiltJoint, BuiltPart, Plans, Recipe};
use crate::roof_elements::RoofOutput;
use crate::roof_plan::{RoofPlan, end};
use crate::roofs::{OF_ROOF, ROOFS, nothing_to_change, roofs_of};
use crate::session::Session;
use crate::specs::{PRESET, choice, p, spec, t};
use crate::wall_layers::{carry_fixings, read, write};
use crate::wall_plan::{direction, inward};
use crate::walls::{flag, length, one_of, plans_of};

const BUILD_UPS: [Choice; 3] = [
    choice(
        "tiles",
        "For tiles: boarding, membrane, counter battens, battens",
        "Ziegeldach: Schalung, Folie, Konterlattung, Lattung",
    ),
    choice(
        "insulated",
        "The same, insulated between the rafters and lined below",
        "Dasselbe, zwischen den Sparren gedämmt und innen bekleidet",
    ),
    choice("none", "None", "Ohne"),
];
/// Walls that may stand under one roof and run up to it.
const MAX_WALLS: usize = 200;

const fn text(name: &'static str, en: &'static str, de: &'static str) -> ParamSpec {
    p(name, en, de, ParamKind::Text, Fallback::Optional)
}

pub(crate) const LAYERS: CommandSpec = spec(
    "roof.layers",
    t("rooflayers", "dachaufbau"),
    t("Layers of the roof", "Dachaufbau"),
    t(
        "Lays boards, sheets, counter battens and battens on the rafters, insulation between them and a lining below: a ready build-up by one word, or your own layers as text. Without anything it is that of a tiled roof. The battens are spread evenly between eaves and ridge; what the maker of the tiles gives as gauge counts. The sizes are usual ones and no proof of strength.",
        "Legt Schalung, Platten, Konterlattung und Lattung auf die Sparren, Dämmung dazwischen und eine Bekleidung darunter: einen fertigen Aufbau mit einem Wort oder eigene Schichten als Text. Ohne Angabe ist es der eines Ziegeldachs. Die Latten verteilen sich gleichmäßig zwischen Traufe und First; maßgebend ist das Lattmaß des Ziegelherstellers. Die Maße sind übliche Werte und kein statischer Nachweis.",
    ),
    CommandGroup::Modify,
    None,
    &[
        OF_ROOF,
        one_of("build_up", "Build-up", "Aufbau", &BUILD_UPS),
        text(
            "above",
            "Layers on the rafters, from below (boards 24; membrane 1; counterbattens 30; battens 30, or `none`)",
            "Schichten auf den Sparren, von unten nach oben (schalung 24; folie 1; konterlattung 30; lattung 30, oder „ohne“)",
        ),
        text(
            "between",
            "Between the rafters (insulation 200 Mineral wool, or `none`)",
            "Zwischen den Sparren (dämmung 200 Mineralwolle, oder „ohne“)",
        ),
        text(
            "below",
            "Layers below the rafters, from above (membrane 1; battens 30; panel 12.5 Gypsum board, or `none`)",
            "Schichten unter den Sparren, von oben nach unten (folie 1; lattung 30; platte 12,5 Gipsplatte, oder „ohne“)",
        ),
        length("gauge", "Greatest gauge of the battens", "Größtes Lattmaß"),
        length(
            "first_batten",
            "Upper edge of the first batten above the eaves",
            "Oberkante der ersten Latte über der Traufe",
        ),
        length(
            "last_batten",
            "Upper edge of the last batten below the ridge",
            "Oberkante der letzten Latte unter dem First",
        ),
        length("batten_width", "Width of battens", "Breite der Latten"),
        length(
            "counter_width",
            "Width of counter battens",
            "Breite der Konterlatten",
        ),
        length(
            "batten_length",
            "Longest piece of a batten",
            "Größte Länge einer Latte",
        ),
        length(
            "batten_spacing",
            "Spacing of battens below the rafters",
            "Lattenabstand unter den Sparren",
        ),
        length("board_width", "Width of boards", "Brettbreite"),
        length("board_length", "Length of boards", "Brettlänge"),
        length("sheet_width", "Width of sheets", "Plattenbreite"),
        length("sheet_length", "Length of sheets", "Plattenlänge"),
        flag(
            "sheets_along",
            "Sheets run with the rafters",
            "Platten laufen in Sparrenrichtung",
        ),
        length("row_offset", "Offset of rows", "Versatz der Reihen"),
        length("smallest_strip", "Narrowest strip", "Schmalster Streifen"),
        flag(
            "joints_on_rafters",
            "Joints on rafters",
            "Stöße auf Sparren",
        ),
        ROOFS,
        text(
            "ceiling",
            "Ceiling: ridge, collar or finished height in mm",
            "Kehldecke: First, Kehlbalken oder fertige Höhe in mm",
        ),
        PRESET,
    ],
);

type Slot = (&'static str, fn(&mut RoofLayers) -> &mut f64);

const LENGTHS: [Slot; 10] = [
    ("first_batten", |layers| &mut layers.gauge.first),
    ("last_batten", |layers| &mut layers.gauge.last),
    ("batten_length", |layers| &mut layers.battens.length),
    ("batten_spacing", |layers| &mut layers.battens.spacing),
    ("board_width", |layers| &mut layers.boards.width),
    ("board_length", |layers| &mut layers.boards.length),
    ("sheet_width", |layers| &mut layers.sheets.width),
    ("sheet_length", |layers| &mut layers.sheets.length),
    ("row_offset", |layers| &mut layers.sheets.row_offset),
    ("smallest_strip", |layers| &mut layers.sheets.smallest_strip),
];

/// The layers on, between and below the rafters of a ready build-up, as text.
fn built_in(key: &str, language: Language, rafter: f64) -> [String; 3] {
    let above = t(
        "boards 24; membrane 1 Underlay membrane; counterbattens 30; battens 30",
        "schalung 24; folie 1 Unterdeckbahn; konterlattung 30; lattung 30",
    );
    let between = match language {
        Language::English => format!("insulation {rafter} Mineral wool"),
        Language::German => format!("dämmung {rafter} Mineralwolle"),
    };
    let below = t(
        "membrane 1 Vapour brake; battens 30; panel 12.5 Gypsum board",
        "folie 1 Dampfbremse; lattung 30; platte 12.5 Gipsplatte",
    );
    let [above, below] = [above, below].map(|text| text.get(language).to_owned());
    match key {
        "none" => [const { String::new() }; 3],
        "insulated" => [above, between, below],
        _ => [above, String::new(), String::new()],
    }
}

/// Reads layers; the word for none leaves nothing.
fn layers(name: &str, text: &str) -> Result<Vec<Layer>, CommandError> {
    let text = text.trim();
    if text.is_empty() || ["none", "ohne"].contains(&text.to_lowercase().as_str()) {
        return Ok(Vec::new());
    }
    read(text).map_err(|_| {
        let text = shorten(text);
        bad(
            name,
            format!(
                "`{text}` cannot be read; write the layers beginning at the rafters, for example `boards 24; membrane 1; counterbattens 30; battens 30`, with the words boards, panel, battens, counterbattens, insulation, membrane, air, or `none`"
            ),
            format!(
                "„{text}“ ist nicht lesbar; die Schichten beginnen an den Sparren, zum Beispiel „schalung 24; folie 1; konterlattung 30; lattung 30“, mit den Wörtern schalung, platte, lattung, konterlattung, dämmung, folie, luft, oder „ohne“"
            ),
        )
    })
}

/// Changes the layers of a roof as far as they are given.
fn set_layers(roof: &mut RoofPlan, args: &Args) -> Result<(), CommandError> {
    let about = ["elements", "roof", "preset"];
    let is_bare = !args.names().iter().any(|name| !about.contains(name));
    let ready = match args.choice("build_up") {
        None if is_bare && roof.layers.is_empty() => Some("tiles"),
        None if is_bare => return Err(nothing_to_change("build_up")),
        ready => ready,
    };
    if !roof.timbers {
        return Err(bad(
            "roof",
            "the roof has no timbers for the layers to lie on; give it some with `rafters` first",
            "Das Dach hat keine Hölzer, auf denen die Schichten liegen; sie kommen mit „sparren“ dazu",
        ));
    }
    let texts = ready.map(|key| built_in(key, roof.language, roof.rules.rafter.height));
    let own = &mut roof.layers;
    if ready.is_some() {
        own.ceiling = None;
    }
    if let Some(value) = args.text("ceiling") {
        own.ceiling = match value.trim().to_lowercase().as_str() {
            "ridge" | "first" => None,
            "collar" | "kehlbalken" => Some(Ceiling::Collar),
            text => Some(Ceiling::Level(
                crate::wall_layers::number(text)
                    .filter(|z| z.abs() <= frato_timber::MAX_COORDINATE)
                    .ok_or_else(|| {
                        bad(
                            "ceiling",
                            "give ridge, collar or a finished height in mm",
                            "First, Kehlbalken oder fertige Höhe in mm angeben",
                        )
                    })?,
            )),
        };
    }
    let [above, between, below] = texts.map_or([None, None, None], |texts| texts.map(Some));
    for (name, ready, slot) in [
        ("above", above, &mut own.above),
        ("between", between, &mut own.between),
        ("below", below, &mut own.below),
    ] {
        if let Some(text) = args.text(name).or(ready.as_deref()) {
            let old = std::mem::replace(slot, layers(name, text)?);
            carry_fixings(&old, slot);
        }
    }
    for (name, slot) in LENGTHS {
        if let Some(value) = args.number(name) {
            *slot(own) = value;
        }
    }
    own.gauge.greatest = args.number("gauge").or(own.gauge.greatest);
    own.battens.width = args.number("batten_width").or(own.battens.width);
    let counter = args.number("counter_width");
    own.battens.counter_width = counter.or(own.battens.counter_width);
    let sheets = &mut own.sheets;
    sheets.along_joists = args.flag("sheets_along").unwrap_or(sheets.along_joists);
    let on_rafters = args.flag("joints_on_rafters");
    sheets.joints_on_joists = on_rafters.unwrap_or(sheets.joints_on_joists);
    roof.check_ceiling().map_err(CommandError::Refused)
}

/// Lets every roof with layers know the walls below it, so that a lining ends at them. One that has none keeps
/// what it knew: so its lining stays when it is copied without its walls, or outlives them.
pub(crate) fn look_around(mut plans: Plans) -> Plans {
    let roofs = roofs_of(&plans).filter(|roof| !roof.layers.is_empty());
    let found: Vec<(u32, Vec<f64>, Vec<[DVec2; 4]>)> = roofs
        .map(|roof| {
            let sides = 0..roof.sides.len();
            let walls: Vec<Option<f64>> =
                sides.map(|side| inner_face(roof, &plans, side)).collect();
            let is_known = roof.layers.inside.len() == roof.sides.len();
            let stays = is_known && walls.iter().all(Option::is_none);
            let plate = roof.rules.plate.map_or(0.0, |plate| plate.width);
            let inside = walls.into_iter().enumerate().map(|(side, wall)| {
                let kept = roof.layers.inside.get(side).filter(|_| stays);
                wall.or(kept.copied()).unwrap_or(plate)
            });
            let walls = if stays {
                roof.layers.walls.clone()
            } else {
                inner_walls(&plans, roof)
            };
            (roof.number, inside.collect(), walls)
        })
        .collect();
    for (number, inside, walls) in found {
        let mut roofs = plans
            .values_mut()
            .filter_map(|plan| match &mut plan.recipe {
                Recipe::Roof(roof) => Some(roof),
                _ => None,
            });
        if let Some(roof) = roofs.find(|roof| roof.number == number) {
            (roof.layers.inside, roof.layers.walls) = (inside, walls);
        }
    }
    plans
}

/// How far behind a side of the outline the wall under it ends on the inside.
fn inner_face(roof: &RoofPlan, plans: &Plans, side: usize) -> Option<f64> {
    let nexts = roof.corners.iter().cycle().skip(1);
    let (from, to) = roof.corners.iter().zip(nexts).nth(side)?;
    let into = (*to - *from).normalize_or_zero().perp();
    let numbers = gables::walls_at(roof, plans, side);
    let walls = plans_of(plans).flat_map(|(_, plan)| &plan.set.walls);
    let faces = walls
        .filter(|wall| numbers.contains(&wall.id.0))
        .map(|wall| {
            let depths = [0.0, wall.thickness()].map(|depth| wall.start + inward(wall) * depth);
            let depths = depths.map(|point| into.dot(point - *from));
            depths[0].max(depths[1])
        });
    faces.reduce(f64::max).map(|face| face.clamp(0.0, 2000.0))
}

/// The walls that run up to the roof, seen from above.
fn inner_walls(plans: &Plans, roof: &RoofPlan) -> Vec<[DVec2; 4]> {
    let walls = plans_of(plans).flat_map(|(_, plan)| &plan.set.walls);
    let up = walls.filter(|wall| {
        let link = gables::link_of(plans, wall.id.0);
        link.is_some_and(|link| link.roof == roof.number && !link.level)
    });
    up.map(body).take(MAX_WALLS).collect()
}

fn body(wall: &Wall) -> [DVec2; 4] {
    let across = inward(wall) * wall.thickness();
    let (from, to) = (wall.start, wall.end);
    if across.dot(direction(wall).perp()) > 0.0 {
        [from, to, to + across, from + across]
    } else {
        [from + across, to + across, to, from]
    }
}

/// A cut through the part with this number; the side the normal points to goes.
fn plane_cut(part: usize, frame: &Frame, plane: &Plane) -> JointParams {
    let point = frame.point_to_local(plane.origin());
    let normal = frame.vector_to_local(plane.normal());
    JointParams::PlaneCut(PlaneCut {
        element: ElementId(part as u64),
        point,
        normal,
        keep: point - normal * 100.0,
    })
}

/// Differences from the recipe when the layers were last laid. No entry means
/// unchanged; an empty row no longer carries a counter batten.
pub(crate) type Supports = HashMap<Key, Vec<Member>>;

/// Only the first piece of a board keeps the construction key. The other
/// pieces are ordinary panels, including after saving and opening again.
#[derive(Default)]
pub(crate) struct LayerParts<'a> {
    deleted: BTreeSet<&'a str>,
    panels: BTreeMap<&'a str, &'a Element>,
    loose: Vec<&'a Element>,
    loose_timbers: Vec<(ElementId, &'a Element)>,
    coverings: BTreeMap<u32, (Covering, Roof)>,
    fitted: HashMap<ElementId, (u32, bool, LayerPlace, bool)>,
    /// Lie at the end of a batten of this roof, but have another section and nothing else in common with it.
    strange: HashMap<ElementId, u32>,
}

impl<'a> LayerParts<'a> {
    pub fn of(doc: &'a Doc, asked: &[&RoofPlan]) -> Self {
        let keys = doc.constructions.iter().flat_map(|c| c.part_keys());
        let keys: BTreeMap<_, _> = keys.map(|(key, id)| (id, key)).collect();
        let mut parts = Self {
            deleted: doc.constructions.deleted(),
            ..Self::default()
        };
        for (id, element) in doc.model.elements() {
            if matches!(element.kind, Kind::Panel { .. }) {
                if let Some(key) = keys.get(&id) {
                    parts.panels.insert(*key, element);
                } else {
                    parts.loose.push(element);
                }
            } else if element.role == frato_timber::Role::Production
                && element.section().is_some()
                && !keys.contains_key(&id)
            {
                parts.loose_timbers.push((id, element));
            }
        }
        if !parts.loose_timbers.is_empty()
            && asked
                .iter()
                .any(|plan| plan.whole().is_ok_and(|r| parts.has_piece(&r)))
        {
            parts.fit_battens(doc);
        }
        parts
    }

    fn has_piece(&self, roof: &Roof) -> bool {
        self.loose_timbers.iter().any(|(_, part)| over(roof, part))
    }

    fn fit_battens(&mut self, doc: &Doc) {
        let pieces = self.loose_timbers.iter();
        let mut pieces: Vec<_> = pieces
            .filter_map(|&(id, part)| Some((id, piece(part)?)))
            .collect();
        pieces.sort_by(|(_, a), (_, b)| a.frame.origin().x.total_cmp(&b.frame.origin().x));
        let sizes = pieces
            .iter()
            .map(|(_, p)| p.section.width.max(p.section.height));
        let largest = sizes.fold(0., f64::max);
        // What a saw parted from a batten stays with it, whatever it is called now. None where two layers claim it.
        let mut sawn = HashMap::new();
        let mut labels = BTreeMap::new();
        for home in doc.constructions.iter() {
            let Recipe::Roof(plan) = &home.recipe else {
                continue;
            };
            if !plan.timbers || plan.layers.is_empty() {
                continue;
            }
            let Ok(roof) = plan.whole() else { continue };
            if self.has_piece(&roof)
                && let Ok(output) = plan.list_output(&roof, Some((home, doc)))
            {
                let group = plan.title(plan.language);
                for sum in &output.covering.sums {
                    labels
                        .entry((plan.number, sum.layer))
                        .or_insert_with(|| (plan.name_of(sum.layer).0, group.clone()));
                }
                for (key, id) in home.part_keys() {
                    let Some((ceiling, layer)) = RoofPlan::layer_of_part(key) else {
                        continue;
                    };
                    if !plan.is_batten(layer) {
                        continue;
                    }
                    let mut before = id;
                    let mut head = doc.model.element(id).and_then(piece);
                    let owner = Some((plan.number, ceiling, layer));
                    while let Some(own) = head
                        && let Some((id, next)) = own.sawn_off(&pieces, largest)
                        && roof.carries(next.middle())
                    {
                        if own.section != next.section && !akin(&doc.model, before, id) {
                            self.strange.insert(id, plan.number);
                            break;
                        }
                        before = id;
                        match sawn.insert(id, owner) {
                            None => {}
                            Some(before) if before == owner => break,
                            Some(before) => {
                                sawn.insert(id, None);
                                if before.is_none() {
                                    break;
                                }
                            }
                        }
                        head = Some(next);
                    }
                }
                self.coverings.insert(plan.number, (output.covering, roof));
            }
        }
        let mut courses = frato_roof::BattenCourses::default();
        for (&number, (covering, roof)) in &self.coverings {
            courses.include(number, &covering.battens, roof);
        }
        for &(id, part) in &self.loose_timbers {
            if let Some(&Some((roof, ceiling, layer))) = sawn.get(&id) {
                self.fitted.insert(id, (roof, ceiling, layer, false));
                continue;
            }
            let Some(piece) = piece(part) else {
                continue;
            };
            let a = &part.attributes;
            // A copy made into a different product keeps the old subgroup,
            // even after both its name and delivery group have been replaced.
            let named = |roof, layer| {
                labels.get(&(roof, layer)).is_some_and(|(name, group)| {
                    a.name == *name
                        || (a.subgroup == *name && (a.name.is_empty() || a.group == *group))
                })
            };
            if let Some((roof, row, aside)) = courses.assign(piece, named) {
                self.fitted
                    .insert(id, (roof, row.on == LaidOn::Ceiling, row.layer, aside));
            }
        }
    }

    fn pieces(&self, roof: &RoofPlan, sheet: &LayerSheet) -> (usize, f64) {
        let key = format!("{}/{}", roof.key_of(sheet.on), sheet.key);
        let full = sheet.outline.area();
        let mut count = usize::from(!self.deleted.contains(key.as_str()));
        let mut left = match self.panels.get(key.as_str()).map(|e| &e.kind) {
            Some(Kind::Panel { outline, .. }) => outline.area(),
            _ if count == 0 => 0.0,
            _ => full,
        };
        if left >= full || self.loose.is_empty() {
            return (count, left);
        }
        // A bevel gives both blanks a strip along the cut. Fit each to
        // the original sheet, then count the strip only once. Names,
        // materials and groups can change independently of the geometry.
        let projected = |origin: DVec2, outline: &Region| {
            let shift = |ring: &[DVec2]| ring.iter().map(|p| *p + origin).collect::<Vec<_>>();
            let holes: Vec<_> = outline.holes().iter().map(|hole| shift(hole)).collect();
            Areas::of([shift(outline.outer()).as_slice()])
                .without(&Areas::of(holes.iter().map(Vec::as_slice)))
        };
        let whole = projected(DVec2::ZERO, &sheet.outline);
        let offset = |element: &Element| sheet.frame.point_to_local(element.frame.origin());
        let mut free = whole.clone();
        if let Some(own) = self.panels.get(key.as_str())
            && let Kind::Panel { outline, .. } = &own.kind
        {
            free = free.without(&projected(offset(own).truncate(), outline));
        }
        for element in &self.loose {
            let Kind::Panel { outline, thickness } = &element.kind else {
                continue;
            };
            if *thickness != sheet.thickness
                || outline.area() >= full
                || element.frame.z().distance(sheet.frame.z()) > 1e-8
                || element.frame.x().distance(sheet.frame.x()) > 1e-8
                || offset(element).z.abs() > 0.01
            {
                continue;
            }
            let piece = projected(offset(element).truncate(), outline);
            // Rounding a cut point onto the polygon grid can leave a
            // sliver along a sloping edge (one grid step per mm of edge).
            let rounding = piece.girth() * 1e-6;
            if piece.without(&whole).area() > rounding {
                continue;
            }
            let added = free.within(&piece).area();
            if added > rounding {
                free = free.without(&piece);
                count += 1;
                left += added;
            }
        }
        (count, left)
    }
}

/// Whether each batten goes on in another one before its start and after its end: the pieces of a row lie one after
/// the other in the list.
fn at_joints(battens: &[LayerBatten]) -> Vec<[bool; 2]> {
    let goes_on = |a: &LayerBatten, b: &LayerBatten| {
        let end = a.frame.origin() + a.frame.x() * a.length;
        (a.on, a.layer) == (b.on, b.layer) && end.distance(b.frame.origin()) <= POINT_TOLERANCE
    };
    let after = battens.iter().zip(battens.iter().skip(1));
    let after: Vec<bool> = after.map(|(a, b)| goes_on(a, b)).chain([false]).collect();
    let before = [false].into_iter().chain(after.iter().copied());
    before
        .zip(after.iter().copied())
        .map(<[bool; 2]>::from)
        .collect()
}

impl RoofPlan {
    pub(crate) fn check_ceiling(&self) -> Result<(), Message> {
        let Some(choice) = self.layers.ceiling else {
            return Ok(());
        };
        if self.layers.below.is_empty() && self.layers.between.is_empty() {
            return Err(Message::new(
                "Give layers below or between the rafters for the ceiling.",
                "Für die Kehldecke Schichten unter oder zwischen den Sparren angeben.",
            ));
        }
        match choice {
            Ceiling::Collar if !self.timbers || self.rules.collar_ties.is_none() => {
                Err(Message::new(
                    "The ceiling needs collar ties. Set ceiling=ridge before removing the ties or timbers.",
                    "Die Kehldecke braucht Kehlbalken oder Zangen. Vor dem Entfernen der Hölzer kehldecke=first setzen.",
                ))
            }
            Ceiling::Level(_) if self.rules.collar_ties.is_some() => Err(Message::new(
                "Use ceiling=collar or remove the ties before giving a height.",
                "kehldecke=kehlbalken setzen oder vor der Höhenangabe die Kehlbalken entfernen.",
            )),
            Ceiling::Level(z) if !z.is_finite() || z.abs() > frato_timber::MAX_COORDINATE => Err(
                Message::new("Invalid ceiling height.", "Ungültige Höhe der Kehldecke."),
            ),
            _ => Ok(()),
        }
    }

    pub(crate) fn ceiling_z(&self) -> Option<f64> {
        let ceiling = self.layers.ceiling?;
        if let Ceiling::Level(z) = ceiling {
            return Some(z);
        }
        let ties = self.rules.collar_ties?;
        let framing = if ties.height == frato_roof::TieHeight::Purlin {
            self.framing(&self.whole().ok()?).ok()?
        } else {
            frato_roof::Framing::default()
        };
        self.layers.finished(&self.rules, &framing)
    }

    pub fn support(member: &Member, part: &Element) -> Option<Member> {
        let Section::Rect { width, height } = part.section()? else {
            return None;
        };
        // A strip in the direction of fall cannot follow a skew rafter. Its top
        // must still lie in the roof plane, not merely project onto it.
        let frame = part.frame;
        let rise = member.frame.point_to_local(frame.origin()).z + height - member.section.height;
        if frame.x().distance(member.frame.x()) > 1e-9
            || frame.z().distance(member.frame.z()) > 1e-9
            || rise.abs() > POINT_TOLERANCE
        {
            return None;
        }
        let mut here = member.clone();
        here.frame = frame;
        here.section = frato_roof::Section { width, height };
        here.length = part.length();
        Some(here)
    }

    fn covering_on(
        &self,
        whole: &Roof,
        output: &RoofOutput,
        changed: &Supports,
    ) -> Result<Covering, Message> {
        let dormers = self.dormers_in_roof();
        let (abutments, covers) = (self.abutments(), self.covers());
        let mut around = self.around(&dormers, &abutments, &covers);
        if self.division.rules.is_some() || !self.division.joints.is_empty() {
            around.joints = Some(&output.joints);
        }
        cover_on(
            whole,
            &self.outline(),
            &output.framing,
            &self.rules,
            &self.layers,
            &around,
            changed,
        )
        .map_err(|error| self.unframed(error, whole))
    }

    /// Only re-lay the covering when a timber changed. Keep the element boundaries,
    /// openings, dormer cheeks and rules of the first layout.
    pub fn lay_on(
        &self,
        whole: &Roof,
        output: &mut RoofOutput,
        changed: &Supports,
    ) -> Result<Option<Message>, Message> {
        if self.layers.is_empty() {
            return Ok(None);
        }
        let mut changed = std::borrow::Cow::Borrowed(changed);
        for key in self.missing_members(&output.framing) {
            changed.to_mut().insert(key, Vec::new());
        }
        if changed.is_empty() {
            return Ok(None);
        }
        let covering = self.covering_on(whole, output, &changed)?;
        let before = std::mem::replace(&mut output.covering, covering);
        let mut fewer = BTreeMap::<LaidOn, i64>::new();
        for (layout, by) in [(&before, 1), (&output.covering, -1)] {
            for on in &layout.shared {
                *fewer.entry(*on).or_default() += by;
            }
            for b in &layout.battens {
                if self
                    .layer(b.layer)
                    .is_some_and(|l| l.role == LayerRole::BattensVertical)
                    && b.key
                        .rsplit('/')
                        .next()
                        .is_some_and(|name| name.starts_with("batten"))
                {
                    *fewer.entry(b.on).or_default() += by;
                }
            }
        }
        // An edge row can be proposed because the original rafter disappeared.
        // Count that place once, whether the old row disappeared too or moved.
        let mut edges = BTreeMap::<LaidOn, i64>::new();
        for on in &output.covering.unheld_edges {
            *edges.entry(*on).or_default() += 1;
        }
        for (on, number) in edges {
            let count = fewer.entry(on).or_default();
            *count = (*count).max(number);
        }
        fewer.retain(|_, count| *count > 0);
        if fewer.is_empty() {
            return Ok(None);
        }
        let count: i64 = fewer.values().sum();
        let where_on = |side: &str, dormer: &str, ceiling: &str| {
            fewer
                .keys()
                .map(|on| match *on {
                    LaidOn::Ceiling => ceiling.to_owned(),
                    LaidOn::Side((index, _)) => format!("{side} {}", self.side_id(index)),
                    LaidOn::Dormer(id, index) => format!("{dormer} {id} {side} {}", index + 1),
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        Ok(Some(Message::new(
            format!(
                "{}: places without a counter batten of their own: {count} ({}).",
                self.title(Language::English),
                where_on("side", "dormer", "ceiling")
            ),
            format!(
                "{}: Stellen ohne eigene Konterlatte: {count} ({}).",
                self.title(Language::German),
                where_on("Seite", "Gaube", "Kehldecke")
            ),
        )))
    }

    /// Adds the parts of all layers. `anchors` are the frames of the sides, `fronts` those of the dormers, `whole` the
    /// battens as they lie on timbers that nobody changed.
    pub fn build_layers(
        &self,
        covering: &Covering,
        (anchors, fronts): (&[Frame], &BTreeMap<u32, Frame>),
        whole: &[LayerBatten],
        built: &mut Built,
    ) -> Result<(), Message> {
        let mut more = Built::default();
        let mut add = |on: LaidOn, key: &str, mut element: Element, layer| {
            let (name, material) = self.name_of(layer);
            let attributes = &mut element.attributes;
            attributes.group = self.title(self.language);
            let (anchor, subgroup) = match on {
                LaidOn::Ceiling => (
                    anchors.first().copied(),
                    t("Ceiling", "Kehldecke").get(self.language).to_owned(),
                ),
                LaidOn::Side((side, _)) => (anchors.get(side).copied(), name.clone()),
                LaidOn::Dormer(id, _) => {
                    let word = t("Dormer", "Gaube").get(self.language);
                    (fronts.get(&id).copied(), format!("{word} {id}"))
                }
            };
            let anchor = anchor.unwrap_or(element.frame);
            attributes.subgroup = subgroup;
            attributes.name = name;
            attributes.material = material;
            let key = format!("{}/{key}", self.key_of(on));
            more.parts.push(BuiltPart {
                key: key.clone(),
                element,
                anchor,
                hold: DVec2::ZERO,
                run: None,
            });
            key
        };
        let whole: HashMap<_, _> = (whole.iter().zip(at_joints(whole)))
            .map(|(batten, joined)| ((batten.on, batten.key.as_str()), (batten, joined)))
            .collect();
        let mut runs = Vec::with_capacity(covering.battens.len());
        let mut joints = Vec::new();
        let joined = at_joints(&covering.battens);
        for (index, (batten, joined)) in covering.battens.iter().zip(joined).enumerate() {
            let section = Section::Rect {
                width: batten.section.width,
                height: batten.section.height,
            };
            let element = Element::beam(batten.frame, section, batten.length)
                .map_err(|error| Message::from(&error))?;
            let key = add(batten.on, &batten.key, element, batten.layer);
            // Where a long row begins elsewhere, its joints are elsewhere too: only its own ends can be compared.
            let run = whole
                .get(&(batten.on, batten.key.as_str()))
                .map(|(whole, was)| {
                    let begin = batten.frame.point_to_local(whole.frame.origin()).x;
                    let ([foot, head], [was_foot, was_head]) = (joined, *was);
                    [
                        if foot || was_foot { 0.0 } else { begin },
                        if (head || was_head) && begin.abs() > POINT_TOLERANCE {
                            batten.length
                        } else {
                            begin + whole.length
                        },
                    ]
                });
            runs.push(run.filter(|[begin, end]| {
                begin.abs() > POINT_TOLERANCE || (end - batten.length).abs() > POINT_TOLERANCE
            }));
            let (mut starts, mut ends) = (0, 0);
            joints.extend(batten.cuts.iter().map(|(at, plane)| {
                let (name, count) = match end(*at) {
                    frato_timber::End::Start => ("start", &mut starts),
                    frato_timber::End::End => ("end", &mut ends),
                };
                *count += 1;
                let name = if *count == 1 {
                    name.to_owned()
                } else {
                    format!("{name}{count}")
                };
                BuiltJoint {
                    key: format!("{key}/cut/{name}"),
                    params: plane_cut(index, &batten.frame, plane),
                }
            }));
        }
        let mut sheets = Vec::with_capacity(covering.sheets.len());
        for sheet in &covering.sheets {
            let element = Element::panel(sheet.frame, sheet.outline.clone(), sheet.thickness)
                .map_err(|error| Message::from(&error))?;
            let key = add(sheet.on, &sheet.key, element, sheet.layer);
            sheets.push((key, sheet));
        }
        for (part, run) in more.parts.iter_mut().zip(runs) {
            part.run = run;
        }
        let first = covering.battens.len();
        for (index, (key, sheet)) in (first..).zip(sheets) {
            for (number, plane) in (1..).zip(&sheet.cuts) {
                joints.push(BuiltJoint {
                    key: format!("{key}/cut/{number}"),
                    params: plane_cut(index, &sheet.frame, plane),
                });
            }
        }
        more.joints = joints;
        more.notes = covering
            .notes
            .iter()
            .cloned()
            .map(|note| self.remark(note))
            .collect();
        built.append(more);
        Ok(())
    }

    /// How the keys of all parts on a surface begin, for example `r1/s2.1` above a break and `r1/d1/s1` on a
    /// dormer.
    pub fn key_of(&self, on: LaidOn) -> String {
        let number = self.number;
        match on {
            LaidOn::Ceiling => format!("r{number}/ceiling"),
            LaidOn::Side((side, 0)) => format!("r{number}/s{}", self.side_id(side)),
            LaidOn::Side((side, band)) => format!("r{number}/s{}.{band}", self.side_id(side)),
            LaidOn::Dormer(id, surface) => format!("r{number}/d{id}/s{}", surface + 1),
        }
    }

    /// The layers above and below the rafters with what the keys of their parts begin with, for each surface.
    pub fn layer_units(&self) -> Vec<(String, &[Layer])> {
        let slopes = self.sides.iter().enumerate().flat_map(|(index, side)| {
            let bands = if side.bend.is_some() { 2 } else { 1 };
            (0..bands).map(move |band| LaidOn::Side((index, band)))
        });
        let dormers = self.dormers.iter();
        // A shed has its first surface, a roof with a ridge those of its front and its cheeks and the gable behind.
        let dormers = dormers.flat_map(|dormer| [0, 1, 2, 3].map(|n| LaidOn::Dormer(dormer.id, n)));
        let slopes = slopes.chain(dormers);
        let slopes = slopes.map(|on| self.key_of(on));
        let units = slopes.flat_map(|slope| {
            [
                (format!("{slope}/a"), self.layers.above.as_slice()),
                (format!("{slope}/u"), self.layers.below.as_slice()),
            ]
        });
        let ceiling = self.layers.ceiling.map(|_| {
            (
                format!("{}/u", self.key_of(LaidOn::Ceiling)),
                self.layers.below.as_slice(),
            )
        });
        units.chain(ceiling).collect()
    }

    /// Whether a part of a layer, such as `r1/s1/a0/r1c2` or `r1/d1/s1/u1/m2/batten3`, lies below the
    /// rafters; none for a key of anything else.
    pub fn layer_side(&self, key: &str) -> Option<bool> {
        Some(matches!(Self::layer_of_part(key)?.1, LayerPlace::Below(_)))
    }

    fn layer_of_part(key: &str) -> Option<(bool, LayerPlace)> {
        let mut steps = key.split('/').skip(1);
        let on = steps.find(|step| !step.starts_with('d'))?;
        let step = steps
            .next()
            .filter(|_| on.starts_with('s') || on == "ceiling")?;
        let place = if let Some(index) = step.strip_prefix('a') {
            LayerPlace::Above(index.parse().ok()?)
        } else {
            LayerPlace::Below(step.strip_prefix('u')?.parse().ok()?)
        };
        Some((on == "ceiling", place))
    }

    fn layer(&self, place: LayerPlace) -> Option<&Layer> {
        match place {
            LayerPlace::Above(index) => self.layers.above.get(index),
            LayerPlace::Between(index) => self.layers.between.get(index),
            LayerPlace::Below(index) => self.layers.below.get(index),
        }
    }

    fn is_batten(&self, place: LayerPlace) -> bool {
        self.layer(place).is_some_and(|layer| {
            matches!(
                layer.role,
                LayerRole::BattensHorizontal | LayerRole::BattensVertical
            )
        })
    }

    /// The name of what lies in a layer, and its material.
    pub fn name_of(&self, place: LayerPlace) -> (String, String) {
        let Some(layer) = self.layer(place) else {
            return (String::new(), String::new());
        };
        let is_below = matches!(place, LayerPlace::Below(_));
        let name = match (layer.role, is_below) {
            (LayerRole::Boards, false) => t("Boarding", "Schalung"),
            (LayerRole::Boards, true) => t("Inner boarding", "Innenschalung"),
            (LayerRole::Panel, false) => t("Roof sheathing", "Dachplatten"),
            (LayerRole::Panel, true) => t("Lining", "Innenbekleidung"),
            (LayerRole::BattensHorizontal, false) => t("Tile battens", "Dachlattung"),
            (LayerRole::BattensHorizontal, true) => t("Battens", "Lattung"),
            (LayerRole::BattensVertical, _) => t("Counter battens", "Konterlattung"),
            (LayerRole::Membrane | LayerRole::Framing | LayerRole::Solid, _) => {
                t("Layer", "Schicht")
            }
        };
        let name = if layer.name.is_empty() {
            name.get(self.language).to_owned()
        } else {
            layer.name.clone()
        };
        (name, layer.material.clone())
    }

    /// The layers as they are typed: above, between and below the rafters.
    pub fn layer_texts(&self) -> [(&'static str, String); 3] {
        let text = |layers: &[Layer]| write(layers, self.language);
        [
            ("layers_above", text(&self.layers.above)),
            ("layers_between", text(&self.layers.between)),
            ("layers_below", text(&self.layers.below)),
        ]
    }

    /// Both orders must see the same shadows on the lining.
    pub(crate) fn list_output(
        &self,
        whole: &Roof,
        site: Option<(&Construction, &Doc)>,
    ) -> Result<RoofOutput, Message> {
        let mut output = self.output(whole)?;
        let empty = Supports::new();
        let supports = site.map_or(&empty, |(home, _)| &home.supports);
        self.lay_on(whole, &mut output, supports)?;
        let Some((home, doc)) = site else {
            return Ok(output);
        };
        use LayerRole::{Framing, Membrane, Solid};
        let continuous = |place| {
            matches!(
                self.layer(place).map(|l| l.role),
                Some(Membrane | Framing | Solid)
            )
        };
        if !output.covering.sums.iter().any(|s| continuous(s.layer))
            && output.covering.fillings.is_empty()
        {
            return Ok(output);
        }
        let mut changed = supports.clone();
        for key in self.missing_members(&output.framing) {
            changed.insert(key, Vec::new());
        }
        let mut free = None;
        for member in &output.framing.members {
            use frato_roof::Role::{MiddlePurlin, RidgePurlin, WallPlate};
            if !matches!(member.role, MiddlePurlin | RidgePurlin | WallPlate) {
                continue;
            }
            let key = member.key.text(|side| self.side_id(side));
            let key = format!("r{}/{key}", self.number);
            let first = home.part(&key).and_then(|id| doc.model.element(id));
            let mut pieces = Vec::new();
            if let Some(part) = first {
                let Some(size) = rectangle(part) else {
                    continue;
                };
                let mut piece = member.clone();
                piece.frame = part.frame;
                piece.length = part.length();
                piece.section = size;
                if piece == *member {
                    continue;
                }
                pieces.push(piece);
            } else if !home.lacks_part(&key) {
                continue;
            }
            let loose = free.get_or_insert_with(|| {
                let keys = doc.constructions.iter().flat_map(|c| c.part_keys());
                Self::loose(&doc.model, keys.map(|(_, id)| id))
            });
            pieces.extend(loose.iter().filter_map(|part| {
                member.purlin_remnant(part.frame, rectangle(part)?, part.length())
            }));
            changed.insert(member.key, pieces);
        }
        if free.is_some() {
            // A purlin edit does not re-cut the panels in the model. Only
            // the continuous layers follow the new shadows.
            let live = self.covering_on(whole, &output, &changed)?;
            let laid = &mut output.covering;
            laid.fillings = live.fillings;
            laid.spread = live.spread;
            laid.sums.retain(|s| !continuous(s.layer));
            laid.sums
                .extend(live.sums.into_iter().filter(|s| continuous(s.layer)));
        }
        Ok(output)
    }

    /// Areas and gauges. Running lengths come from the finished parts, not the layout.
    /// A layer without parts has the area that the rule gives.
    pub fn layer_sums(
        &self,
        site: Option<(&Construction, &Doc)>,
        actual: &mut LayerParts<'_>,
    ) -> Result<Option<Sums>, Message> {
        if self.layers.is_empty() || !self.timbers {
            return Ok(None);
        }
        let covering = match actual.coverings.remove(&self.number) {
            Some((covering, _)) => covering,
            None => self.list_output(&self.whole()?, site)?.covering,
        };
        let places: BTreeSet<_> = covering
            .sums
            .iter()
            .map(|sum| (sum.on == LaidOn::Ceiling, sum.layer))
            .collect();
        let layers = places.into_iter().map(|(ceiling, place)| {
            let here = |on| (on == LaidOn::Ceiling) == ceiling;
            let sums = covering
                .sums
                .iter()
                .filter(|sum| sum.layer == place && here(sum.on));
            let (area, length) = sums.fold((0.0, 0.0), |(area, length), sum| {
                (area + sum.area, length + sum.length)
            });
            let sheets = covering
                .sheets
                .iter()
                .filter(|s| s.layer == place && here(s.on));
            let (mut parts, mut all, mut left) = (0, 0.0, 0.0);
            for sheet in sheets {
                let (count, size) = actual.pieces(self, sheet);
                parts += count;
                all += sheet.outline.area();
                left += size;
            }
            for batten in covering
                .battens
                .iter()
                .filter(|b| b.layer == place && here(b.on))
            {
                all += batten.length;
                let key = format!("{}/{}", self.key_of(batten.on), batten.key);
                if !actual.deleted.contains(key.as_str()) {
                    parts += 1;
                    left += batten.length;
                }
            }
            // What a part covers of the area goes with it.
            let share = if left < all { left / all } else { 1.0 };
            Sum {
                ceiling,
                place,
                area: area * share,
                length: length * share,
                parts,
            }
        });
        let layers = layers.collect();
        Ok(Some(Sums {
            layers,
            covering,
            left: Vec::new(),
            omitted: Vec::new(),
            omitted_mm: 0.,
        }))
    }

    /// The gauges in words, those that are the same on several sides together.
    pub fn gauges(&self, sums: &Sums) -> Vec<Message> {
        let mut told: Vec<(f64, usize, Vec<String>, Vec<String>)> = Vec::new();
        for rows in &sums.covering.rows {
            let (en, de) = match rows.on {
                LaidOn::Ceiling => ("ceiling".to_owned(), "Kehldecke".to_owned()),
                LaidOn::Side((side, band)) => {
                    let id = self.side_id(side);
                    let (en, de) = if band > 0 {
                        (" above the break", " über dem Knick")
                    } else {
                        ("", "")
                    };
                    (format!("side {id}{en}"), format!("Seite {id}{de}"))
                }
                LaidOn::Dormer(id, _) => (format!("dormer {id}"), format!("Gaube {id}")),
            };
            let mut known = told.iter_mut();
            let same = known.find(|(gauge, count, _, _)| {
                (gauge - rows.gauge).abs() < 0.05 && *count == rows.count
            });
            match same {
                // A dormer with a ridge has two sides and one name.
                Some((_, _, english, _)) if english.contains(&en) => {}
                Some((_, _, english, german)) => {
                    english.push(en);
                    german.push(de);
                }
                None => told.push((rows.gauge, rows.count, vec![en], vec![de])),
            }
        }
        let told = told.into_iter().map(|(gauge, count, en, de)| {
            Message::new(
                format!(
                    "Battens on {}: {count} rows, gauge {} mm",
                    en.join(", "),
                    number(gauge, 1, Language::English)
                ),
                format!(
                    "Lattung auf {}: {count} Reihen, Lattmaß {} mm",
                    de.join(", "),
                    number(gauge, 1, Language::German)
                ),
            )
        });
        told.collect()
    }
}

/// What the layers of a roof need.
pub(crate) struct Sums {
    pub layers: Vec<Sum>,
    covering: Covering,
    pub left: Vec<String>,
    pub omitted: Vec<String>,
    pub omitted_mm: f64,
}

/// What one layer needs on all slopes: square millimetres, millimetres of battens, pieces.
pub(crate) struct Sum {
    pub ceiling: bool,
    pub place: LayerPlace,
    pub area: f64,
    pub length: f64,
    pub parts: usize,
}

fn rectangle(part: &Element) -> Option<frato_roof::Section> {
    let Section::Rect { width, height } = part.section()? else {
        return None;
    };
    Some(frato_roof::Section { width, height })
}

/// Whether two timbers still have a name or a group in common. A subgroup stays when a copy becomes another product, so
/// it counts only where the name is empty.
fn akin(model: &Model, first: ElementId, second: ElementId) -> bool {
    let (Some(a), Some(b)) = (model.element(first), model.element(second)) else {
        return false;
    };
    let (a, b) = (&a.attributes, &b.attributes);
    let same = |a: &str, b: &str| !a.is_empty() && a == b;
    same(&a.name, &b.name)
        || same(&a.group, &b.group)
        || (b.name.is_empty() && same(&a.subgroup, &b.subgroup))
}

fn piece(part: &Element) -> Option<BattenPiece> {
    Some(BattenPiece {
        frame: part.frame,
        section: rectangle(part)?,
        length: part.length(),
    })
}

fn over(roof: &Roof, part: &Element) -> bool {
    part.section().is_some_and(|s| {
        let half = frato_geom::DVec3::new(part.length(), s.width(), s.height()) / 2.;
        roof.carries(part.frame.point_to_world(half))
    })
}

impl Sums {
    /// Keyed pieces keep their layer. Each free piece has at most one
    /// course across the whole drawing, regardless of the roofs requested.
    pub fn count_battens(
        &mut self,
        plan: &RoofPlan,
        roof: &Roof,
        home: &Construction,
        session: &Session,
        lengths: &mut Option<HashMap<ElementId, f64>>,
        actual: &LayerParts<'_>,
    ) {
        let doc = session.history.state();
        let mut totals = BTreeMap::new();
        let mut names = BTreeSet::new();
        for sum in &self.layers {
            if plan.is_batten(sum.place) {
                names.insert(plan.name_of(sum.place).0);
                totals.insert((sum.ceiling, sum.place), (0, 0.0));
            }
        }
        if totals.is_empty() {
            return;
        }
        let lengths = lengths.get_or_insert_with(|| session.finished_lengths());
        let mut add = |place, id, part: &Element| {
            if let Some((count, length)) = totals.get_mut(&place)
                && part.role == frato_timber::Role::Production
            {
                *count += 1;
                *length += lengths.get(&id).copied().unwrap_or_else(|| part.length());
            }
        };
        for (key, id) in home.part_keys() {
            if let Some(place) = RoofPlan::layer_of_part(key)
                && let Some(part) = doc.model.element(id)
            {
                add(place, id, part);
                // Loose pieces are named by what the battens are called now.
                if plan.is_batten(place.1) && !part.attributes.name.is_empty() {
                    names.insert(part.attributes.name.clone());
                }
            }
        }

        for &(id, part) in &actual.loose_timbers {
            if let Some(&(roof, ceiling, layer, aside)) = actual.fitted.get(&id) {
                if roof == plan.number {
                    add((ceiling, layer), id, part);
                    if aside {
                        self.left.push(doc.model.called(id));
                    }
                }
            } else if actual.strange.get(&id) == Some(&plan.number)
                || (names.contains(&part.attributes.name)
                    && (over(roof, part) || part.attributes.group == plan.title(plan.language)))
            {
                self.omitted.push(doc.model.called(id));
                self.omitted_mm += lengths.get(&id).copied().unwrap_or_else(|| part.length());
            }
        }
        for sum in &mut self.layers {
            // Keep the original value when only kernel rounding separates a
            // finished course from its drawing, including on opening old files.
            if let Some(&(count, length)) = totals.get(&(sum.ceiling, sum.place))
                && (sum.parts != count || (sum.length - length).abs() >= crate::engine::ROUNDING)
            {
                (sum.parts, sum.length) = (count, length);
            }
        }
    }

    /// For the answer of a command.
    pub fn view(&self, plan: &RoofPlan) -> [(&'static str, Value); 2] {
        let layers = self.layers.iter().map(|sum| {
            let place = match sum.place {
                LayerPlace::Above(_) => "above",
                LayerPlace::Between(_) => "between",
                LayerPlace::Below(_) => "below",
            };
            let (name, material) = plan.name_of(sum.place);
            let mut row = json!({
                "place": place,
                "name": name,
                "material": material,
                "thickness": plan.layer(sum.place).map(|layer| layer.thickness),
                "area_m2": sum.area / 1.0e6,
                "length_m": sum.length / 1.0e3,
                "parts": sum.parts,
            });
            if plan.layers.ceiling.is_some()
                && let Some(values) = row.as_object_mut()
            {
                values.insert(
                    "part".into(),
                    json!(if sum.ceiling { "ceiling" } else { "slope" }),
                );
            }
            row
        });
        let rows = self.covering.rows.iter().map(|rows| {
            let (pitch, gauge, count) = (rows.pitch, rows.gauge, rows.count);
            match rows.on {
                LaidOn::Ceiling => json!({"part":"ceiling"}),
                LaidOn::Side((side, part)) => {
                    let side = plan.side_id(side);
                    json!({ "side": side, "part": part, "pitch": pitch, "gauge": gauge, "rows": count })
                }
                LaidOn::Dormer(id, _) => {
                    json!({ "dormer": id, "pitch": pitch, "gauge": gauge, "rows": count })
                }
            }
        });
        [("layers", layers.collect()), ("battens", rows.collect())]
    }

    /// `Schalung 24` and where it lies.
    pub fn title(plan: &RoofPlan, place: LayerPlace, language: Language) -> (String, String) {
        let where_to = match place {
            LayerPlace::Above(_) => t("On the rafters", "Auf den Sparren"),
            LayerPlace::Between(_) => t("Between the rafters", "Zwischen den Sparren"),
            LayerPlace::Below(_) => t("Below the rafters", "Unter den Sparren"),
        };
        let thickness = plan.layer(place).map_or(0.0, |layer| layer.thickness);
        let decimals = usize::from((thickness - thickness.round()).abs() > 0.05);
        let thickness = number(thickness, decimals, language);
        let (name, _) = plan.name_of(place);
        (
            format!("{name} {thickness}"),
            where_to.get(language).to_owned(),
        )
    }
}

impl Session {
    pub(crate) fn roof_layers(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let meant = self.meant_roofs(args, true)?;
        let title = Message::new("Layers of the roof", "Dachaufbau");
        let before = self.history.snapshot();
        let mut outcome = self.edit_roofs_with(
            title,
            &crate::detail_use::Wanted::Same,
            &meant,
            args,
            true,
            |roof, _| set_layers(roof, args),
        )?;
        if std::sync::Arc::ptr_eq(&before, &self.history.snapshot()) {
            outcome.notes.push(Message::new(
                "The roof layers are unchanged.",
                "Der Dachaufbau ist unverändert.",
            ));
        }
        let plans = self.history.state().constructions.plans();
        for plan in roofs_of(&plans).filter(|roof| meant.contains(&roof.number)) {
            let sums = plan
                .layer_sums(None, &mut LayerParts::default())
                .map_err(CommandError::Refused)?;
            outcome
                .notes
                .extend(sums.iter().flat_map(|sums| plan.gauges(sums)));
        }
        if args.choice("build_up") == Some("insulated")
            && roofs_of(&plans).any(|plan| {
                meant.contains(&plan.number)
                    && plan.layers.ceiling.is_none()
                    && plan.rules.collar_ties.is_some()
                    && self.rooms().rooms.iter().any(|room| {
                        !room
                            .outline
                            .within(&Areas::of([plan.corners.as_slice()]))
                            .is_empty()
                            && plan.whole().is_ok_and(|roof| {
                                roof.surfaces
                                    .iter()
                                    .flat_map(|surface| &surface.polygon)
                                    .any(|p| p.z > room.foot)
                            })
                    })
            })
        {
            outcome.notes.push(Message::new(
                "For a level ceiling below the ties use roof.layers ceiling=collar.",
                "Für eine waagerechte Decke unter den Kehlbalken: dachaufbau kehldecke=kehlbalken.",
            ));
        }
        Ok(outcome)
    }
}
