//! The site list: with which screws the elements are held together, where the head of each row is, and which sheets have to
//! stay off until it is driven. Specification: `docs/specs/element-screws.md`, section 4.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use frato_command::{
    ByRuleView, Cell, Choice, Column, CommandError, CommandGroup, CommandSpec, Fallback, Language,
    Message, Outcome, ParamKind, Table, Text, plural,
};
use frato_geom::{DVec2, DVec3};
use frato_lists::{Filter, ListTable, RowKind, TableRow};
use frato_timber::{ElementId, Fastener, JointId, JointParams, Kind};
use frato_wall::Situation;
use serde_json::{Value, json};

use crate::boards::short;
use crate::detail_groups::situation_name;
use crate::doc::Doc;
use crate::element_screws::{Around, RowState, ScrewRow, base_of, told, walls_in};
use crate::lists::{GROUP, LANGUAGE, Listed, groups};
use crate::modules::Module;
use crate::params::Args;
use crate::recipe::Recipe;
use crate::screw_remarks::{Remark, said_about, screw_name, wall_name};
use crate::session::Session;
use crate::specs::{p, spec, t};
use crate::storey_names::IN_STOREY;
use crate::views::{IN_VIEW, PARTS, among};

/// By this name `list.export` knows it.
pub(crate) const SCREW_LIST: &str = "element_screws";

pub(crate) const CHOICE: Choice = Choice {
    key: SCREW_LIST,
    label: Text::new("Screws between elements", "Montageliste"),
    also: &["sitelist", "montageliste", "elementschrauben"],
};

/// So far behind the head there has to be room for the driver, and near the timber nothing may lie either.
const BEHIND: [f64; 2] = [40.0, 150.0];
/// A sheet lies square to a direction that has a larger share than this along its normal.
const SQUARE: f64 = 0.7;

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "list.element_screws" => session.list_element_screws(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

static SPECS: &[CommandSpec] = &[spec(
    "list.element_screws",
    t("sitelist", "montageliste"),
    t("Screws between elements", "Montageliste"),
    t(
        "Lists the screws that hold the elements together by rule: joint, elements, size, number, spacing, where the head is, what is bored and which sheets have to stay off until they are driven. Presets, not a proof.",
        "Listet die Schrauben, die die Elemente nach Regel zusammenhalten: Verbindung, Elemente, Größe, Anzahl, Abstand, Seite des Kopfes, was gebohrt ist und welche Platten bis zum Verschrauben offen bleiben. Vorgaben, kein Nachweis.",
    ),
    CommandGroup::List,
    None,
    &[
        GROUP,
        IN_STOREY,
        IN_VIEW,
        PARTS,
        p("path", "File", "Datei", ParamKind::Path, Fallback::Optional),
        LANGUAGE,
    ],
)];

const COLUMNS: [Column; 14] = [
    column("joint", "Joint", "Verbindung", ""),
    column("made", "Driven", "Verschraubt", ""),
    column("situation", "Situation", "Stelle", ""),
    column("element", "Element", "Element", ""),
    column("other_element", "To element", "An Element", ""),
    column("screw", "Screw", "Schraube", ""),
    column("count", "Number", "Anzahl", ""),
    column("spacing", "Spacing", "Abstand", "mm"),
    column("timber", "Head at", "Kopf an", ""),
    column("from", "From", "Von", ""),
    column("bore", "Bored", "Gebohrt", ""),
    column("open", "Stay off until then", "Bleibt bis dahin offen", ""),
    column("by_hand", "Changed", "Geändert", ""),
    column("remark", "Remark", "Bemerkung", ""),
];
/// Where the number of screws is, which adds up.
const COUNT: usize = 6;

const fn column(
    key: &'static str,
    en: &'static str,
    de: &'static str,
    unit: &'static str,
) -> Column {
    Column {
        key,
        label: t(en, de),
        unit,
    }
}

fn text(text: impl Into<String>) -> Cell {
    let text = text.into();
    if text.is_empty() {
        Cell::Empty
    } else {
        Cell::Text(text)
    }
}

// ---- sheets that stay off ----

/// A sheet in a layer of a wall.
struct Sheet {
    id: ElementId,
    is_inside: bool,
}

/// The sheets of all walls, and the wall of every part.
pub(crate) struct Sheets<'a> {
    doc: &'a Doc,
    of_wall: BTreeMap<u32, Vec<Sheet>>,
    /// With the way out of the wall.
    walls: BTreeMap<ElementId, u32>,
    outward: BTreeMap<u32, DVec3>,
    around: OnceCell<Around>,
}

impl<'a> Sheets<'a> {
    pub fn of(doc: &'a Doc) -> Self {
        let mut own = Self {
            doc,
            of_wall: BTreeMap::new(),
            walls: BTreeMap::new(),
            outward: BTreeMap::new(),
            around: OnceCell::new(),
        };
        for construction in doc.constructions.iter() {
            let Recipe::Walls(plan) = &construction.recipe else {
                continue;
            };
            let walls = construction.part_keys();
            own.walls
                .extend(walls.filter_map(|(key, id)| Some((id, plan.wall_of(key)?))));
            for (id, side) in construction.cladding() {
                let element = doc.model.element(id);
                let is_sheet = element.is_some_and(|own| matches!(own.kind, Kind::Panel { .. }));
                if let (true, Some(wall)) = (is_sheet, own.walls.get(&id)) {
                    own.outward.insert(*wall, side.outward);
                    own.of_wall.entry(*wall).or_default().push(Sheet {
                        id,
                        is_inside: side.inside,
                    });
                }
            }
        }
        own
    }

    /// Where the line through a place, square to the sheet, goes through it: how far away, against the normal.
    fn meets(&self, sheet: &Sheet, place: DVec3) -> Option<(f64, DVec3)> {
        let element = self.doc.model.element(sheet.id)?;
        let Kind::Panel { outline, .. } = &element.kind else {
            return None;
        };
        let local = element.frame.point_to_local(place);
        let is_in = holds(outline.outer(), local.truncate())
            && !(outline.holes().iter()).any(|hole| holds(hole, local.truncate()));
        is_in.then_some((local.z, element.frame.z()))
    }

    /// The sheets that have to stay off until the row is driven, by the wall that they are in: those before the head, and
    /// if the bay that the head is in is closed on both sides, those on the side of the room.
    pub fn before(&self, row: &Fastener) -> Option<(u32, BTreeSet<ElementId>)> {
        let model = &self.doc.model;
        let wall = *self.walls.get(row.elements.first()?)?;
        let sheets = self.of_wall.get(&wall)?;
        let axes = row.world_axes(model)?;
        let away = -axes.direction.normalize_or_zero();
        let outward = *self.outward.get(&wall)?;
        let mut open = BTreeSet::new();
        for at in 0..axes.count {
            let head = axes.start + axes.step * f64::from(at);
            for behind in BEHIND {
                let place = head + away * behind;
                let mut sides = [Vec::new(), Vec::new()];
                for sheet in sheets {
                    let Some((height, normal)) = self.meets(sheet, place) else {
                        continue;
                    };
                    if normal.dot(away).abs() < SQUARE {
                        // How far the sheet is from the head on the way out of the wall. A head beside the wall is in no
                        // bay: there only what comes further inside is in the way.
                        let out = -height * normal.dot(outward);
                        let [inside, outside] = &mut sides;
                        if sheet.is_inside && out < 0.0 {
                            inside.push(sheet.id);
                        } else if !sheet.is_inside && out > 0.0 {
                            outside.push(sheet.id);
                        }
                    } else if behind > BEHIND[0] {
                        // The way back to the head goes through it.
                        if (0.0..=behind).contains(&(height / normal.dot(away))) {
                            open.insert(sheet.id);
                        }
                    }
                }
                let [inside, outside] = sides;
                if !outside.is_empty() {
                    open.extend(inside);
                }
            }
        }
        (!open.is_empty()).then_some((wall, open))
    }

    /// The elements that the rule screws together: that of the first timber, and that on the other side. Each place of a
    /// row goes through its own timbers, so the last one can be a further sheet or joist of the floor that the head is in.
    fn held(
        &self,
        key: &str,
        row: &ScrewRow,
        fastener: &Fastener,
        elements: &HashMap<ElementId, (u32, String)>,
    ) -> [Option<(u32, String)>; 2] {
        let Some(first) = fastener.elements.first() else {
            return [None, None];
        };
        let home = elements.get(first);
        let walls = walls_in(key).unwrap_or_default();
        // The wall of the rule that a timber is in. A floor is in none, nor is the wall below.
        let side = |id: &ElementId| self.walls.get(id).filter(|wall| walls.contains(wall));
        let is_beyond = |id: &&ElementId| match row.situation {
            // Both are in the same wall.
            Situation::Joint | Situation::BattenPlate => elements.get(id) != home,
            _ => side(id) != side(first),
        };
        let mut beyond = fastener.elements.iter().filter(is_beyond);
        let other = match row.situation {
            // Of several elements of a floor the one with the first number, whether by its sheets or its joists.
            Situation::BattenFloor => {
                let sheets = self.sheets_below(fastener).into_iter();
                let all = beyond.copied().chain(sheets);
                let floors = all.filter_map(|id| elements.get(&id));
                floors.min_by_key(|own| own.0)
            }
            _ => beyond.find_map(|id| elements.get(id)),
        };
        [home.cloned(), other.cloned()]
    }

    /// The sheets of floors that the screws of a row go into.
    fn sheets_below(&self, row: &Fastener) -> Vec<ElementId> {
        let around = self.around.get_or_init(|| Around::of(self.doc));
        let Some(axes) = row.world_axes(&self.doc.model) else {
            return Vec::new();
        };
        let length = row.parts.length.unwrap_or(BEHIND[1]);
        let heads = (0..axes.count).map(|at| axes.start + axes.step * f64::from(at));
        heads.flat_map(|head| around.below(head, length)).collect()
    }

    /// From which side a row is driven.
    fn from(&self, row: &Fastener) -> Text {
        let axes = row.world_axes(&self.doc.model);
        let into = axes.map_or(DVec3::ZERO, |axes| axes.direction.normalize_or_zero());
        let wall = row.elements.first().and_then(|id| self.walls.get(id));
        let outward = wall.and_then(|wall| self.outward.get(wall));
        let out = outward.map_or(0.0, |outward| outward.dot(into));
        match (into.z, out) {
            (up, _) if up > SQUARE => t("below", "unten"),
            (up, _) if up < -SQUARE => t("above", "oben"),
            (_, out) if out > SQUARE => t("inside", "innen"),
            (_, out) if out < -SQUARE => t("outside", "außen"),
            _ => t("the bay", "Gefach"),
        }
    }
}

/// Whether a place lies within a ring.
fn holds(ring: &[DVec2], place: DVec2) -> bool {
    let nexts = ring.iter().cycle().skip(1);
    ring.iter().zip(nexts).fold(false, |is_in, (a, b)| {
        let spans = (a.y > place.y) != (b.y > place.y);
        is_in ^ (spans && place.x < (b.x - a.x) * (place.y - a.y) / (b.y - a.y) + a.x)
    })
}

/// Says which walls stay open, once for each: `6 sheets of Süd have to stay off until the elements are screwed.`
pub(crate) fn say_open<'a>(doc: &Doc, rows: impl Iterator<Item = &'a Fastener>) -> Option<Message> {
    let mut rows = rows.peekable();
    rows.peek()?;
    let sheets = Sheets::of(doc);
    let mut open: BTreeMap<u32, BTreeSet<ElementId>> = BTreeMap::new();
    for (wall, own) in rows.filter_map(|row| sheets.before(row)) {
        open.entry(wall).or_default().extend(own);
    }
    if open.is_empty() {
        return None;
    }
    let said = |language: Language| {
        let german = language == Language::German;
        // Copies of a wall have the same name.
        let mut by_name: Vec<(String, usize)> = Vec::new();
        for (wall, own) in &open {
            let name = wall_name(doc, *wall, language);
            match by_name.iter_mut().find(|(known, _)| *known == name) {
                Some((_, count)) => *count += own.len(),
                None => by_name.push((name, own.len())),
            }
        }
        let named = by_name.iter().map(|(name, count)| match german {
            true => format!("{count} an {name}"),
            false => format!("{count} of {name}"),
        });
        let named = named.collect::<Vec<_>>().join(", ");
        let count: usize = open.values().map(BTreeSet::len).sum();
        if german {
            let word = plural(count, "Platte muss", "Platten müssen");
            format!(
                "{count} {word} offen bleiben, bis die Elemente verschraubt sind ({named}); die Montageliste nennt sie."
            )
        } else {
            let word = plural(count, "sheet has", "sheets have");
            format!(
                "{count} {word} to stay off until the elements are screwed ({named}); the site list names them."
            )
        }
    };
    Some(Message::new(
        said(Language::English),
        said(Language::German),
    ))
}

/// What the window says of the rows: which rule they follow, or that somebody changed them, and how they follow it again.
pub(crate) fn by_rule(doc: &Doc) -> BTreeMap<JointId, ByRuleView> {
    let wants = doc.constructions.iter().flat_map(|own| &own.screws);
    let wants: BTreeSet<&str> = wants.map(|want| want.key.as_str()).collect();
    let rows = doc.element_screws.iter().filter_map(|(key, row)| {
        let joint = row.joint?;
        let walls = walls_in(key)?;
        let named = |language| {
            let names = walls.iter().map(|wall| wall_name(doc, *wall, language));
            names.collect::<Vec<_>>().join(" / ")
        };
        let name = situation_name(row.situation);
        let (en, de) = (
            format!("“{}”, {}", name.en, named(Language::English)),
            format!("„{}“, {}", name.de, named(Language::German)),
        );
        let is_by_hand = row.state == RowState::ByHand;
        let said = if is_by_hand {
            Message::new(
                format!("Changed by hand. The rule was {en}."),
                format!("Von Hand geändert. Die Regel war {de}."),
            )
        } else {
            Message::new(
                format!("By the rule {en}."),
                format!("Nach der Regel {de}."),
            )
        };
        let follow = || ("wall.screws", json!({ "joint": joint.0, "follow": true }));
        let follow = (is_by_hand && wants.contains(base_of(key))).then(follow);
        Some((joint, ByRuleView { said, follow }))
    });
    rows.collect()
}

// ---- the list ----

/// One row of screws.
struct Line<'a> {
    row: &'a ScrewRow,
    joint: u64,
    fastener: &'a Fastener,
    length: f64,
    remarks: Vec<&'a Remark>,
    open: BTreeSet<ElementId>,
    from: Text,
    /// Number and name of the elements that it holds together, first that of the first timber.
    elements: [Option<(u32, String)>; 2],
}

impl Line<'_> {
    fn count(&self) -> u32 {
        self.fastener
            .axes
            .count
            .saturating_mul(self.fastener.axes.rows)
    }

    fn spacing(&self) -> f64 {
        if self.fastener.axes.count > 1 {
            self.fastener.axes.step.length()
        } else {
            0.0
        }
    }

    fn screw(&self, language: Language) -> String {
        let parts = &self.fastener.parts;
        screw_name(parts.diameter, self.length, parts.screw_head, language)
    }

    fn bored(&self, language: Language) -> String {
        let german = language == Language::German;
        let parts = &self.fastener.parts;
        let (hole, thread) = (parts.hole(), parts.thread_hole());
        let first = match (hole > 0.0, german) {
            (false, _) => return if german { "nein" } else { "no" }.to_owned(),
            (true, true) => format!("erstes Holz {}", short(hole, language)),
            (true, false) => format!("first timber {}", short(hole, language)),
        };
        match (thread > 0.0, german) {
            (false, _) => first,
            (true, true) => format!("{first}, zweites {}", short(thread, language)),
            (true, false) => format!("{first}, second {}", short(thread, language)),
        }
    }

    fn cells(&self, doc: &Doc, language: Language) -> Vec<Cell> {
        let german = language == Language::German;
        let called = |id: &ElementId| doc.model.called(*id);
        let element = |own: &Option<(u32, String)>| {
            own.as_ref().map_or(Cell::Empty, |(number, name)| {
                text(format!("{number} {name}"))
            })
        };
        let [first, last] = &self.elements;
        let made = match (self.row.is_in_workshop, german) {
            (true, true) => "Werkstatt",
            (true, false) => "workshop",
            (false, true) => "Baustelle",
            (false, false) => "site",
        };
        let by_hand = match (self.row.state == RowState::ByHand, german) {
            (true, true) => "von Hand",
            (true, false) => "by hand",
            _ => "",
        };
        let remarks = self.remarks.iter().map(|own| own.why(language));
        let spacing = self.spacing();
        vec![
            Cell::Integer(i64::try_from(self.joint).unwrap_or(i64::MAX)),
            text(made),
            text(situation_name(self.row.situation).get(language)),
            element(first),
            element(last),
            text(self.screw(language)),
            Cell::Integer(self.count().into()),
            if spacing > 0.0 {
                Cell::Number {
                    value: spacing,
                    decimals: 0,
                }
            } else {
                Cell::Empty
            },
            self.fastener
                .elements
                .first()
                .map_or(Cell::Empty, |id| text(called(id))),
            text(self.from.get(language)),
            text(self.bored(language)),
            text(self.open.iter().map(called).collect::<Vec<_>>().join(", ")),
            text(by_hand),
            text(remarks.collect::<Vec<_>>().join("; ")),
        ]
    }

    fn value(&self) -> Value {
        let element = |own: &Option<(u32, String)>| {
            own.as_ref()
                .map(|(number, name)| json!({ "number": number, "name": name }))
        };
        let [first, last] = &self.elements;
        let parts = &self.fastener.parts;
        let remarks = self.remarks.iter().map(|own| own.why(Language::English));
        json!({
            "joint": self.joint,
            "situation": self.row.situation,
            "in_workshop": self.row.is_in_workshop,
            "by_hand": self.row.state == RowState::ByHand,
            "element": element(first),
            "other_element": element(last),
            "diameter": parts.diameter,
            "length": self.length,
            "head": parts.screw_head,
            "count": self.count(),
            "spacing": self.spacing().round(),
            "timbers": self.fastener.elements.iter().map(|id| id.0).collect::<Vec<_>>(),
            "from": self.from.en,
            "stay_off": self.open.iter().map(|id| id.0).collect::<Vec<_>>(),
            "remarks": remarks.collect::<Vec<_>>(),
        })
    }
}

/// The number of screws of each kind: `24 x 10 x 120 with a wide flange`.
fn sums(lines: &[Line<'_>]) -> Option<Message> {
    let said = |language| {
        let mut all: BTreeMap<String, u32> = BTreeMap::new();
        for line in lines {
            *all.entry(line.screw(language)).or_default() += line.count();
        }
        let all = all.iter().map(|(screw, count)| match language {
            Language::English => format!("{count} screws {screw}"),
            Language::German => format!("{count} Schrauben {screw}"),
        });
        all.collect::<Vec<_>>().join("; ")
    };
    (!lines.is_empty()).then(|| Message::new(said(Language::English), said(Language::German)))
}

impl Session {
    fn list_element_screws(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let only = self.parts_meant(among(args), args.text("storey"), args.text("view"))?;
        let language = self.list_language(args);
        let (table, value, notes) =
            self.element_screw_table(only.as_ref(), args.text("group"), language)?;
        if let Some(path) = args.text("path") {
            self.write_list(Path::new(path), &table, args)?;
        }
        Ok(Outcome {
            value,
            notes,
            ..Outcome::default()
        })
    }

    /// The same as one of the lists of `list.export`.
    pub(crate) fn listed_element_screws(
        &self,
        only: Option<&BTreeSet<ElementId>>,
        args: &Args,
    ) -> Result<Listed, CommandError> {
        let language = self.list_language(args);
        let (table, _, notes) = self.element_screw_table(only, args.text("group"), language)?;
        Ok(Listed {
            table,
            elements: None,
            notes,
        })
    }

    /// The list, the same as data, and what is to be said of it: rows of which one of the timbers is meant, those of the
    /// building site first.
    pub(crate) fn element_screw_table(
        &self,
        only: Option<&BTreeSet<ElementId>>,
        group: Option<&str>,
        language: Language,
    ) -> Result<(ListTable, Value, Vec<Message>), CommandError> {
        let doc = self.history.state();
        let groups = groups(group);
        let meant: Option<BTreeSet<ElementId>> = if only.is_none() && groups.is_empty() {
            None
        } else {
            let filter = Filter {
                groups,
                ..Filter::default()
            };
            let (items, _) = self.list_items(only, language)?;
            let items = items.iter().filter(|item| filter.takes(item));
            Some(items.map(|item| ElementId(item.part.id)).collect())
        };
        let marks = doc.part_marks();
        let mut skipped = BTreeSet::new();
        let remarks = told(doc);
        let sheets = Sheets::of(doc);
        let elements = self.elements_of_parts();
        let groups = doc.model.fasteners().into_iter();
        let lengths: BTreeMap<JointId, f64> = groups
            .map(|group| {
                let lengths = group.shafts.iter().map(|shaft| shaft.length);
                (group.joint, lengths.fold(0.0, f64::max))
            })
            .collect();
        let mut set: BTreeSet<&str> = BTreeSet::new();
        let mut lines: Vec<Line<'_>> = Vec::new();
        for (key, row) in doc.element_screws.iter() {
            set.insert(base_of(key));
            // A row that is switched off is not there for whoever counts screws.
            let joint = row.joint.and_then(|id| doc.model.joint(id));
            let joint = joint.filter(|own| own.enabled);
            let fastener = joint.and_then(|own| match &own.params {
                JointParams::Fastener(fastener) => Some((own.id, fastener.as_ref())),
                _ => None,
            });
            let Some((joint, fastener)) = fastener else {
                continue;
            };
            let mut timbers = fastener
                .elements
                .iter()
                .filter(|id| meant.as_ref().is_none_or(|m| m.contains(id)))
                .copied()
                .peekable();
            if timbers.peek().is_none() {
                continue;
            }
            // The filter selects a joint; every support decides whether it needs new screws.
            if fastener.elements.iter().all(|id| marks.contains_key(id)) {
                skipped.extend(timbers);
                continue;
            }
            // In the workshop the sheets are not on yet, and what somebody changed is told by the check.
            let is_by_hand = row.state == RowState::ByHand;
            let open = (!row.is_in_workshop).then(|| sheets.before(fastener));
            let own = remarks.iter().filter(|own| own.key == base_of(key));
            lines.push(Line {
                row,
                joint: joint.0,
                fastener,
                length: lengths.get(&joint).copied().unwrap_or_default(),
                remarks: own.filter(|_| !is_by_hand).collect(),
                open: open.flatten().map(|(_, open)| open).unwrap_or_default(),
                from: sheets.from(fastener),
                elements: sheets.held(key, row, fastener, &elements),
            });
        }
        // In the order in which the rows are worked out by situation, and then by their numbers.
        lines.sort_by_key(|line| (line.row.is_in_workshop, line.row.situation, line.joint));
        let mut rows: Vec<TableRow> = Vec::new();
        let blocks: Vec<&[Line<'_>]> = lines
            .chunk_by(|a, b| a.row.is_in_workshop == b.row.is_in_workshop)
            .collect();
        let sum = |lines: &[Line<'_>]| {
            let mut cells = vec![Cell::Empty; COLUMNS.len()];
            let count: u32 = lines.iter().map(Line::count).sum();
            if let Some(cell) = cells.get_mut(COUNT) {
                *cell = Cell::Integer(count.into());
            }
            cells
        };
        for block in &blocks {
            let first = rows.len();
            rows.extend(block.iter().map(|line| TableRow {
                kind: RowKind::Data,
                cells: line.cells(doc, language),
                elements: line.fastener.elements.iter().map(|id| id.0).collect(),
            }));
            if blocks.len() > 1 {
                rows.push(TableRow {
                    kind: RowKind::Subtotal { first, level: 0 },
                    cells: sum(block),
                    elements: Vec::new(),
                });
            }
        }
        let totals = if lines.is_empty() {
            Vec::new()
        } else {
            sum(&lines)
        };
        let mut table = ListTable::from(&Table {
            columns: COLUMNS.to_vec(),
            rows: rows.iter().map(|row| row.cells.clone()).collect(),
            totals,
        });
        table.rows = rows;
        table.title = CHOICE.label.into();
        if let Some(count) = table.columns.get_mut(COUNT) {
            count.sums = true;
        }
        table.head.push(Message::new(
            "Presets, not a proof. Without staples and nails of the sheathing.",
            "Vorgaben, kein Nachweis. Ohne Klammern und Nägel der Beplankung.",
        ));
        table.notes.extend(sums(&lines));
        let mut notes: Vec<_> = doc.output("purchase", skipped).1.into_iter().collect();
        if lines.is_empty() && notes.is_empty() {
            notes.push(Message::new(
                "No elements are screwed together by rule. “elementscrews screw=usual” takes the presets.",
                "Keine Elemente sind nach Regel verschraubt. „elementschrauben schraube=üblich“ nimmt die Vorgaben.",
            ));
        }
        // What has no row is in no line.
        notes.extend(said_about(doc, &remarks, |own| {
            !set.contains(own.key.as_str())
        }));
        let value = json!({ "rows": lines.iter().map(Line::value).collect::<Vec<_>>() });
        Ok((table, value, notes))
    }
}
