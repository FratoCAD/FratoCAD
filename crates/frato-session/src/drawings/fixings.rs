//! The sheathing switch belongs to the whole plan, not to the current view.
use std::collections::{BTreeMap, BTreeSet};

use frato_command::{Language, Message, plural};
use frato_drawing::{FixingRow, PlanFixing, Sheet, ThingKind};
use frato_geom::{DVec2, Frame, Region};
use frato_timber::{ElementId, Kind};
use serde_json::Value;

use super::seen::Seen;
use super::stored::{Drawing, request_in};
use crate::Session;
use crate::plan_sheets::{Request, Scope};
use crate::sheathing::fixing_text;
use crate::sheathing_rows::{SheathingRow, SheetFixing};

impl Drawing {
    pub(super) fn sheathing(&self) -> &'static str {
        if self.recipe.get("sheathing").and_then(Value::as_str) == Some("rows") {
            "rows"
        } else {
            "none"
        }
    }

    pub(super) fn can_show_rows(&self) -> bool {
        self.recipes()
            .filter_map(|(_, recipe)| request_in(recipe))
            .any(|request| {
                request.ground.is_none()
                    && request.permit.is_none()
                    && request.load.is_none()
                    && !matches!(request.scope, Scope::Part(_))
                    && request.views.as_slice() != ["isometric"]
            })
    }

    pub(super) fn set_sheathing(&mut self, value: &str) {
        for (_, recipe) in self.recipes_mut() {
            if let Some(map) = recipe.as_object_mut() {
                if value == "rows" {
                    map.insert("sheathing".to_owned(), Value::from("rows"));
                } else {
                    map.remove("sheathing");
                }
            }
        }
    }

    /// An unreadable option must not make the entire recipe unreadable.
    pub(super) fn check_sheathing(&mut self) -> bool {
        let unknown = self.recipes().any(|(_, recipe)| {
            recipe
                .get("sheathing")
                .is_some_and(|v| v.as_str() != Some("rows"))
        });
        let value = if unknown { "none" } else { self.sheathing() };
        self.set_sheathing(value);
        unknown
    }
}

pub(super) fn unknown_values(said: Option<Message>, names: &[String]) -> Option<Message> {
    if names.is_empty() {
        return said;
    }
    let names = names.join(", ");
    let mut note = said.unwrap_or_else(|| Message::new("", ""));
    if !note.en.is_empty() {
        note.en.push(' ');
        note.de.push(' ');
    }
    note.en += &format!(
        "{names}: unknown value of sheathing. Fastening rows are not shown. Saving here drops the unknown value."
    );
    note.de += &format!(
        "{names}: unbekannter Wert für „sheathing“. Befestigungsreihen werden nicht gezeigt. Beim Speichern geht der unbekannte Wert verloren."
    );
    Some(note)
}

fn site_label(group: &[&SheetFixing], language: Language) -> Option<String> {
    let first = group.iter().find(|own| own.on_site() > 0)?;
    let site = group.iter().map(|own| own.on_site()).sum();
    let edges = group.iter().map(|own| own.on_site_as_edges()).sum();
    let mut text = first.text_for(language, site, edges);
    if first.rule.site.is_none() {
        text.push_str(match language {
            Language::English => ", on site",
            Language::German => ", Baustelle",
        });
    }
    Some(text)
}

/// A list numbers its edges afresh. A plan must not pass a hidden row on to a sill.
/// For a rectangle the four sides are known in the sheet frame. For a cut sheet
/// the number is only unique within one outline. Guard it with the edge count and
/// the local span too: another opening can have the same number of sides and even
/// reuse the opening number. A rigid motion of the wall does not change the span.
struct Outline {
    count: usize,
    rectangle: Option<DVec2>,
    parted: BTreeSet<String>,
}

impl Outline {
    fn of(outline: &Region, own: &SheetFixing) -> Self {
        let corners = outline.outer();
        let count = corners.len() + outline.holes().iter().map(Vec::len).sum::<usize>();
        let rectangle = count == 4
            && own.layer.is_some()
            && corners
                .iter()
                .zip(corners.iter().cycle().skip(1))
                .all(|(a, b)| (a.x - b.x).abs() < 1e-6 || (a.y - b.y).abs() < 1e-6);
        let rectangle = rectangle.then(|| {
            let low = corners.iter().copied().fold(DVec2::INFINITY, DVec2::min);
            let high = corners
                .iter()
                .copied()
                .fold(DVec2::NEG_INFINITY, DVec2::max);
            high - low
        });
        let parted = own
            .rows
            .iter()
            .filter_map(|row| {
                let (base, piece) = row.key.rsplit_once('/')?;
                piece.parse::<usize>().ok().map(|_| base.to_owned())
            })
            .collect();
        Self {
            count,
            rectangle,
            parted,
        }
    }

    fn key(&self, frame: &Frame, row: &SheathingRow) -> String {
        let key = &row.key;
        let (base, piece) = key
            .rsplit_once('/')
            .filter(|(_, end)| end.parse::<usize>().is_ok())
            .map_or((key.as_str(), ""), |(base, _)| {
                (base, key.strip_prefix(base).unwrap_or_default())
            });
        if let Some(size) = self.rectangle
            && !self.parted.contains(base)
        {
            for (number, side) in [
                ("edge-1", "bottom"),
                ("edge-2", "right"),
                ("edge-3", "top"),
                ("edge-4", "left"),
            ] {
                if base.contains(number) {
                    // A rectangular offcut can keep the old id, but its sawn edge is new.
                    let guard = format!("{:.0}x{:.0}", size.x * 1000.0, size.y * 1000.0);
                    return base.replace(number, &format!("edge-{side}-{guard}"));
                }
            }
            return key.clone();
        }
        let count = self.count;
        let local = |point| {
            let at = frame.point_to_local(point);
            // Thousandths of a millimetre, independent of round-off far from zero.
            let value = |x: f64| {
                if x.abs() < 0.0005 {
                    0.0
                } else {
                    (x * 1000.0).round()
                }
            };
            format!("{:.0}_{:.0}", value(at.x), value(at.y))
        };
        format!(
            "{base}of{count}-{}-{}{piece}",
            local(row.from),
            local(row.to)
        )
    }
}

impl Session {
    pub(crate) fn plan_fixings(
        &self,
        request: &Request,
        present: &BTreeSet<ElementId>,
    ) -> Vec<PlanFixing> {
        if request.sheathing.as_deref() != Some("rows") || present.is_empty() {
            return Vec::new();
        }
        let all = self.fastening();
        let language = request.language();
        // One label for each different inscription within an element and layer.
        // An undivided construction is one element per layer. Loose sheets stand alone.
        let mut groups = BTreeMap::new();
        for id in present {
            let Some(own) = all.sheets.get(id) else {
                continue;
            };
            let loose = own.layer.is_none().then_some(*id);
            let text = fixing_text(&own.rule, language);
            let site = own.rule.site.map(|_| own.text_for(language, 1, 0));
            let key = (own.layer, own.element.as_deref(), loose, text, site);
            groups.entry(key).or_insert_with(Vec::new).push((*id, own));
        }
        let model = &self.history.state().model;
        let mut result = Vec::new();
        for ((_, _, _, text, _), group) in groups {
            let mut rows = Vec::new();
            let mut sheets = Vec::new();
            for (id, own) in group {
                let Some(sheet) = model.element(id) else {
                    continue;
                };
                let Kind::Panel { outline, thickness } = &sheet.kind else {
                    continue;
                };
                sheets.push(own);
                let keys = Outline::of(outline, own);
                let z = sheet.frame.z();
                for row in &own.rows {
                    // The first place is on one of the two faces, even for one place alone.
                    let outward = if sheet.frame.point_to_local(row.from).z > thickness / 2.0 {
                        z
                    } else {
                        -z
                    };
                    rows.push(FixingRow {
                        key: keys.key(&sheet.frame, row),
                        sheet: id.0,
                        ends: [row.from, row.to],
                        outward,
                        on_site: row.is_on_site,
                    });
                }
            }
            if !rows.is_empty() {
                result.push(PlanFixing {
                    text,
                    site_text: site_label(&sheets, language),
                    rows,
                });
            }
        }
        result
    }

    /// The number selects the sheet even if the name contains punctuation or is ambiguous.
    fn example_rule(&self, parts: &BTreeSet<ElementId>) -> Message {
        let doc = self.history.state();
        let is_sheet = |id| {
            doc.model
                .element(id)
                .is_some_and(|part| matches!(part.kind, Kind::Panel { .. }))
        };
        for own in doc.constructions.iter() {
            for (key, id) in own.part_keys() {
                if !parts.contains(&id) || !is_sheet(id) {
                    continue;
                }
                let Some(at) = own.recipe.layer_at(key) else {
                    continue;
                };
                if !own
                    .recipe
                    .layer(at)
                    .is_some_and(|layer| layer.role == frato_wall::LayerRole::Panel)
                {
                    continue;
                }
                let name = own.recipe.unit_name(at.unit);
                return Message::new(
                    format!(
                        " No rule on these layers. For {}, layer {}: sheathing #{} layer=\"{}\" kind=staples size=1.8x65",
                        name.en,
                        at.typed(Language::English),
                        id.0,
                        at.typed(Language::English)
                    ),
                    format!(
                        " Keine Vorgabe auf diesen Schichten. Für {}, Schicht {}: beplankung #{} schicht=\"{}\" art=Klammern größe=1,8x65",
                        name.de,
                        at.typed(Language::German),
                        id.0,
                        at.typed(Language::German)
                    ),
                );
            }
        }
        if let Some(id) = parts.iter().find(|id| is_sheet(**id)) {
            return Message::new(
                format!(
                    " No rule for this sheet. Try: sheathing #{} only=yes kind=staples size=1.8x65",
                    id.0
                ),
                format!(
                    " Keine Vorgabe für diese Platte. Beispiel: beplankung #{} nur=ja art=Klammern größe=1,8x65",
                    id.0
                ),
            );
        }
        Message::new(
            " No sheets on this plan. Include them with layers=all.",
            " Keine Platten auf diesem Plan. Mit inhalt=alles die Platten einschließen.",
        )
    }

    pub(super) fn said_of_fixings(&self, seen: &Seen, sheet: &Sheet) -> Message {
        let shown = sheet
            .things
            .iter()
            .filter(|thing| !thing.is_hidden && thing.low != thing.high);
        let rows = shown
            .clone()
            .filter(|thing| thing.kind == ThingKind::Fixing)
            .count();
        let texts = shown
            .filter(|thing| thing.key.contains("/fixing/") && thing.key.ends_with("/text"))
            .count();
        let mut note = Message::new(
            format!(
                "Sheathing: {rows} {}, {texts} {}.",
                plural(rows, "row", "rows"),
                plural(texts, "label", "labels")
            ),
            format!(
                "Beplankung: {rows} {}, {texts} {}.",
                plural(rows, "Reihe", "Reihen"),
                plural(texts, "Text", "Texte")
            ),
        );
        if rows != 0 {
            return note;
        }
        let inputs = || {
            seen.requests()
                .filter_map(|(source, _)| seen.input_of(source))
        };
        if inputs().any(|input| !input.fixings.is_empty()) {
            note.en +=
                " No row is visible. Look squarely at the fastened face and check what is hidden.";
            note.de += " Keine Reihe sichtbar. Gerade auf die befestigte Seite schauen und prüfen, was ausgeblendet ist.";
            return note;
        }
        let all = self.fastening();
        let mut parts = inputs().flat_map(|input| &input.parts);
        if parts.any(|part| {
            all.sheets.contains_key(&ElementId(part.id))
                || all.beyond.contains_key(&ElementId(part.id))
        }) {
            note.en += " No rows could be laid out. Check the timbers behind the sheets and the fastening list.";
            note.de +=
                " Keine Reihen möglich. Hölzer hinter den Platten und Beplankungsliste prüfen.";
        } else {
            let parts = inputs()
                .flat_map(|input| input.parts.iter().map(|part| ElementId(part.id)))
                .collect();
            let example = self.example_rule(&parts);
            note.en += &example.en;
            note.de += &example.de;
        }
        note
    }
}
