//! Whole boards to order: `list.boards` divides the panels of the drawing among boards of the sizes there are.
//! Specification: `docs/specs/lists.md`.

use std::path::Path;

use frato_command::{
    CommandError, CommandGroup, CommandSpec, CuttingChoice, Fallback, Language, ListView, Message,
    Outcome, ParamKind, PartFilter, Text, plural,
};
use frato_lists::{
    BoardSize, GroupBoards, ListItem, MOST_BOARD_SIZES, Section as ListSection, board_groups,
    board_steps, board_table, board_text, plan_boards,
};
use frato_materials::{Filling, Materials};
use frato_timber::MAX_DIMENSION;
use serde_json::{Value, json};

use crate::commands::{list_error, refused};
use crate::lists::{
    GROUP, LANGUAGE, MOST_NAMED, check_kerf, note_on_saw, round_tenth, shown, typed,
};
use crate::metre_boards::Sorted;
use crate::modules::Module;
use crate::params::{Args, bad, need, shorten};
use crate::session::Session;
use crate::specs::{p, spec, t};
use crate::storey_names::IN_STOREY;
use crate::views::{IN_VIEW, PARTS, among};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "list.boards" => session.list_boards(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |session, _, _| session.need_elements(),
};

/// The boards where neither the command nor the material says a size.
const USUAL_BOARD: &str = "2500x1250";
const USUAL_KERF: f64 = 5.0;

static SPECS: &[CommandSpec] = &[spec(
    "list.boards",
    t("boards", "plattenzuschnitt"),
    t("Boards to order", "Plattenzuschnitt"),
    t(
        "Says how many whole boards of which size to order for the sheathing, and divides the panels among them, with the rest of each board. Without `stock` the sizes in the row of the material count, else 2500x1250. Pieces may lie across a board.",
        "Sagt, wie viele ganze Platten in welchem Format für die Beplankung zu bestellen sind, und verteilt die Zuschnitte darauf, mit dem Rest jeder Platte. Ohne `stock` gelten die Formate in der Zeile des Materials, sonst 2500x1250. Zuschnitte dürfen quer auf der Platte liegen.",
    ),
    CommandGroup::List,
    None,
    &[
        p(
            "stock",
            "Sizes of the boards (for example 2500x1250 or 5x2800x1250)",
            "Plattenformate (zum Beispiel 2500x1250 oder 5x2800x1250)",
            ParamKind::Text,
            Fallback::Optional,
        ),
        p(
            "kerf",
            "Saw kerf",
            "Sägeschnitt",
            ParamKind::Length,
            Fallback::Number(USUAL_KERF),
        ),
        GROUP,
        IN_STOREY,
        IN_VIEW,
        PARTS,
        p("path", "File", "Datei", ParamKind::Path, Fallback::Required),
        LANGUAGE,
    ],
)];

/// Where the sizes for a material are from.
#[derive(Debug, Clone, Copy, PartialEq)]
enum SizesFrom {
    Typed,
    Settings,
    OwnRow,
    Shipped,
    Usual,
}

/// The boards of a drawing and what there is to say about them.
struct Boards {
    groups: Vec<GroupBoards>,
    /// The materials that would need less board if the saw took nothing, planned that way.
    without_kerf: Vec<GroupBoards>,
    /// Each material with its sizes and where they are from.
    origins: Vec<(String, Vec<BoardSize>, SizesFrom)>,
    /// Pieces that are no rectangle: the rectangle around them is reckoned with.
    not_square: usize,
    /// The parts that are in this plan, and those that are not.
    sorted: Sorted,
    /// Timbers of a material that comes in boards. They are in the plan for bars.
    strips: usize,
    /// The saw cut, if it is from the settings.
    saw: Option<Message>,
}

impl Boards {
    fn count(&self) -> usize {
        self.groups
            .iter()
            .map(|group| group.plan.boards.len())
            .sum()
    }
}

impl Session {
    fn list_boards(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let choice = CuttingChoice {
            boards: true,
            stock: args.text("stock").map(str::to_owned),
            kerf: typed(args, "kerf"),
            ..CuttingChoice::default()
        };
        let only = PartFilter {
            group: args.text("group"),
            storey: args.text("storey"),
            view: args.text("view"),
            among: among(args),
            ..PartFilter::default()
        };
        let boards = self.boards(&choice, only)?;
        if boards.groups.is_empty() {
            let left = self.note_on_left_out(&boards.sorted, true);
            let left = left.unwrap_or_else(|| Message::new("", ""));
            if boards.sorted.omitted.is_some() {
                return Err(refused(
                    format!("No new panels to cut. {}", left.en),
                    format!("Keine neuen Platten zum Zuschneiden. {}", left.de),
                ));
            }
            let said = |text: &str, left: String| format!("{text} {left}").trim_end().to_owned();
            return Err(refused(
                said("There are no panels here that come in boards.", left.en),
                said(
                    "Hier gibt es keine Teile, die aus ganzen Platten geschnitten werden.",
                    left.de,
                ),
            ));
        }
        let mut table = board_table(&boards.groups, self.list_language(args));
        table.notes.extend(boards.sorted.omitted.clone());
        self.write_list(Path::new(need(args.text("path"), "path")?), &table, args)?;
        Ok(Outcome {
            value: json!({
                "boards": boards.count(),
                "less_without_kerf": (boards.without_kerf.iter())
                    .map(|group| json!({"material": group.material, "thickness": group.thickness, "order": order_value(group)}))
                    .collect::<Vec<_>>(),
                "groups": boards.groups.iter().map(group_value).collect::<Vec<_>>(),
                "left_out": boards.sorted.neither_value(),
                "not_in_plan": boards.sorted.not_in_boards(),
            }),
            notes: self.notes_on_boards(&boards),
            ..Outcome::default()
        })
    }

    /// The same plan for the window.
    pub(crate) fn board_view(
        &self,
        choice: &CuttingChoice,
        only: PartFilter<'_>,
    ) -> Result<ListView, CommandError> {
        let boards = self.boards(choice, only)?;
        let table = board_table(&boards.groups, self.csv.language);
        let notes = self.notes_on_boards(&boards);
        Ok(shown(table, notes, self.csv.language))
    }

    fn boards(&self, choice: &CuttingChoice, only: PartFilter<'_>) -> Result<Boards, CommandError> {
        // The field above the plan and the settings are one value, so both go before the material.
        let usual = &self.usual_boards;
        let (text, from) = match &choice.stock {
            Some(typed) => (Some(typed), SizesFrom::Typed),
            None => (usual.stock.as_ref(), SizesFrom::Settings),
        };
        let said = text.map(|text| board_sizes(text)).transpose()?;
        let said = said.as_deref().map(|sizes| (sizes, from));
        let kerf = choice.kerf.or(usual.kerf).unwrap_or(USUAL_KERF);
        check_kerf(kerf)?;
        let sorted = self.sorted_out(self.items_to_cut(only)?)?;
        let items = &sorted.sheets;
        let mut strips = 0;
        for bar in &sorted.bars {
            strips += usize::from(self.sizes_of(bar.part.material.trim(), None)?.is_some());
        }
        let mut origins: Vec<(String, Vec<BoardSize>, SizesFrom)> = Vec::new();
        for item in items {
            let material = item.part.material.trim();
            if origins.iter().any(|(own, ..)| own == material) {
                continue;
            }
            if let Some((sizes, from)) = self.sizes_of(material, said)? {
                origins.push((material.to_owned(), sizes, from));
            }
        }
        origins.sort_by(|a, b| a.0.cmp(&b.0));
        let around = |item: &&ListItem| {
            let ListSection::Panel { thickness, width } = item.part.section else {
                return false;
            };
            let whole = thickness * width * item.part.length;
            item.part.gross_volume() < whole * (1.0 - 1e-6)
        };
        let not_square = items.iter().filter(around).count();
        let pieces = board_groups(items, &self.oversize_rules()).map_err(list_error)?;
        let mut groups = Vec::new();
        let mut without_kerf = Vec::new();
        let counts: Vec<usize> = pieces.iter().map(|group| group.pieces.len()).collect();
        for (group, steps) in pieces.into_iter().zip(board_steps(&counts)) {
            let own = origins.iter().find(|(own, ..)| *own == group.material);
            let Some((_, sizes, _)) = own else { continue };
            // Nothing is left between a cut along each edge.
            let is_small = |size: &&BoardSize| size.length.min(size.width) <= 2.0 * kerf;
            if let Some(small) = sizes.iter().find(is_small) {
                return Err(too_small(small, kerf));
            }
            let plan = plan_boards(&group.pieces, sizes, kerf, steps).map_err(list_error)?;
            let planned = |plan| GroupBoards {
                material: group.material.clone(),
                thickness: group.thickness,
                plan,
            };
            // What the saw takes can cost a whole board where two halves are exactly one.
            if kerf > 0.0 {
                let other = plan_boards(&group.pieces, sizes, 0.0, steps).map_err(list_error)?;
                if other.bought() < plan.bought() {
                    without_kerf.push(planned(other));
                }
            }
            groups.push(planned(plan));
        }
        Ok(Boards {
            groups,
            without_kerf,
            origins,
            not_square,
            strips,
            sorted,
            saw: note_on_saw(choice, usual),
        })
    }

    /// Whether a material comes in whole boards.
    pub(crate) fn has_sizes(&self, material: &str) -> Result<bool, CommandError> {
        Ok(self.sizes_of(material, None)?.is_some())
    }

    /// The sizes of the boards of a material. Nothing if it does not come in boards.
    fn sizes_of(
        &self,
        material: &str,
        said: Option<(&[BoardSize], SizesFrom)>,
    ) -> Result<Option<(Vec<BoardSize>, SizesFrom)>, CommandError> {
        let row = self.materials.find(material).map(|(row, _)| row);
        let row = row.filter(|row| !row.sheets.is_empty());
        let filling = self.materials.look(material).filling;
        if row.is_none() && !matches!(filling, Filling::Sheet | Filling::Gypsum) {
            return Ok(None);
        }
        if let Some((sizes, from)) = said {
            return Ok(Some((sizes.to_vec(), from)));
        }
        let Some(row) = row else {
            return Ok(Some((board_sizes(USUAL_BOARD)?, SizesFrom::Usual)));
        };
        let sizes = row.sheets.iter().take(MOST_BOARD_SIZES);
        let sizes = sizes.map(|[length, width]| BoardSize {
            length: *length,
            width: *width,
            available: None,
        });
        let from = if row.has_shipped_sheets() {
            SizesFrom::Shipped
        } else {
            SizesFrom::OwnRow
        };
        Ok(Some((sizes.collect(), from)))
    }
}

/// The size is named, for it may be another one than was meant: `2500x1250x3` is 2500 boards of 1250 × 3.
fn too_small(size: &BoardSize, kerf: f64) -> CommandError {
    let say = |language: Language| {
        let text = board_text(&[size.length, size.width], language);
        let kerf = short(kerf, language);
        match (size.available, language) {
            (None, Language::English) => {
                format!("A board of {text} mm is too small to saw with a kerf of {kerf} mm.")
            }
            (None, Language::German) => format!(
                "Eine Platte von {text} mm ist zu klein, um sie mit {kerf} mm Sägeschnitt zu teilen."
            ),
            (Some(count), Language::English) => format!(
                "{count} boards of {text} mm: they are too small to saw with a kerf of {kerf} mm. Of three numbers the first is how many boards there are, as in 5x2800x1250."
            ),
            (Some(count), Language::German) => format!(
                "{count} Platten von {text} mm: Sie sind zu klein, um sie mit {kerf} mm Sägeschnitt zu teilen. Von drei Zahlen ist die erste die Anzahl der Platten, wie in 5x2800x1250."
            ),
        }
    };
    refused(say(Language::English), say(Language::German))
}

/// `2500x1250` is a size, `5x2800x1250` five boards of one. There may be spaces around the sign, as the notes write it.
pub(crate) fn board_sizes(text: &str) -> Result<Vec<BoardSize>, CommandError> {
    let wrong = |word: &str| {
        let word = shorten(word);
        bad(
            "stock",
            format!("{word:?} is not a size in mm like 2500x1250 or 5x2800x1250"),
            format!("„{word}“ ist kein Format in mm wie 2500x1250 oder 5x2800x1250"),
        )
    };
    let mut sizes = Vec::new();
    let sides: Vec<&str> = text.split(['x', 'X', '×', '*']).map(str::trim).collect();
    let text = sides.join("x");
    let words = text.split(|c: char| c.is_whitespace() || c == ';');
    for word in words.filter(|word| !word.is_empty()) {
        let numbers: Vec<&str> = word.split('x').collect();
        let (available, length, width) = match numbers.as_slice() {
            [length, width] => (None, *length, *width),
            [count, length, width] => {
                let count: u32 = count.parse().map_err(|_| wrong(word))?;
                (Some(count), *length, *width)
            }
            _ => return Err(wrong(word)),
        };
        let side = |text: &str| {
            let side: Option<f64> = text.replace(',', ".").parse().ok();
            side.filter(|side| *side >= 1.0 && *side <= MAX_DIMENSION)
        };
        let (Some(length), Some(width)) = (side(length), side(width)) else {
            return Err(wrong(word));
        };
        sizes.push(BoardSize {
            length,
            width,
            available,
        });
        if sizes.len() > MOST_BOARD_SIZES {
            return Err(bad(
                "stock",
                format!("takes at most {MOST_BOARD_SIZES} sizes"),
                format!("Höchstens {MOST_BOARD_SIZES} Formate sind möglich"),
            ));
        }
    }
    if sizes.is_empty() {
        return Err(wrong(""));
    }
    Ok(sizes)
}

fn order_value(group: &GroupBoards) -> Vec<Value> {
    let to_order = group.plan.to_order().into_iter();
    let to_order = to_order.map(|(size, count)| json!({"size": size, "count": count}));
    to_order.collect()
}

fn group_value(group: &GroupBoards) -> Value {
    let boards = group.plan.boards.iter().map(|board| {
        json!({
            "size": board.size,
            "pieces": board.pieces,
            "rest": board.rest,
        })
    });
    json!({
        "material": group.material,
        "thickness": group.thickness,
        "order": order_value(group),
        "waste_percent": round_tenth(group.plan.waste_percent()),
        "boards": boards.collect::<Vec<_>>(),
        "not_placed": group.plan.unplaced,
    })
}

/// The first names, and a sign that there are more.
pub(crate) fn few(names: impl ExactSizeIterator<Item = String>) -> String {
    let more = names.len() > MOST_NAMED;
    let mut names: Vec<String> = names.take(MOST_NAMED).collect();
    names.extend(more.then(|| "…".to_owned()));
    names.join("; ")
}

/// Counts what is called the same together: `Fichte` and `Spruce` are one word to the reader.
pub(crate) fn counted(kinds: impl Iterator<Item = (String, usize)>) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for (kind, count) in kinds {
        match out.iter_mut().find(|(own, _)| *own == kind) {
            Some((_, all)) => *all += count,
            None => out.push((kind, count)),
        }
    }
    out
}

pub(crate) fn named(material: &str, known: &Materials, language: Language) -> String {
    if material.is_empty() {
        let none = Text::new("no material", "ohne Material");
        none.get(language).to_owned()
    } else {
        shorten(&known.word(material, language == Language::German))
    }
}

/// With one decimal, if it is not zero.
pub(crate) fn short(value: f64, language: Language) -> String {
    let text = format!("{value:.1}");
    let text = text.trim_end_matches(".0");
    match language {
        Language::English => text.to_owned(),
        Language::German => text.replace('.', ","),
    }
}

/// `OSB/3 22 mm`.
fn kind_of(group: &GroupBoards, known: &Materials, language: Language) -> String {
    let thickness = short(group.thickness, language);
    format!("{} {thickness} mm", named(&group.material, known, language))
}

/// `30 × OSB/3 22 mm (2500 × 1250)` and so on.
fn to_order_text(groups: &[GroupBoards], known: &Materials, language: Language) -> String {
    let kinds = groups.iter().flat_map(|group| {
        let sizes = group.plan.to_order().into_iter();
        sizes.map(|(size, count)| {
            let size = board_text(&size, language);
            let kind = kind_of(group, known, language);
            (format!("{kind} ({size})"), count)
        })
    });
    let kinds = counted(kinds).into_iter();
    few(kinds.map(|(kind, count)| format!("{count} × {kind}")))
}

impl Session {
    fn notes_on_boards(&self, boards: &Boards) -> Vec<Message> {
        let mut notes = notes_on_boards(boards, &self.materials);
        // What is to be ordered goes first.
        let at = usize::from(boards.count() > 0);
        let left = self.note_on_left_out(&boards.sorted, true);
        notes.splice(at..at, left);
        notes
    }
}

fn notes_on_boards(boards: &Boards, known: &Materials) -> Vec<Message> {
    let in_both = |say: &dyn Fn(Language) -> String| {
        Message::new(say(Language::English), say(Language::German))
    };
    let mut notes = Vec::new();
    let count = boards.count();
    if count > 0 {
        notes.push(in_both(&|language| {
            let kinds = to_order_text(&boards.groups, known, language);
            match language {
                Language::English => {
                    format!(
                        "{count} {} to order: {kinds}",
                        plural(count, "board", "boards")
                    )
                }
                Language::German => {
                    format!(
                        "{count} {} zu bestellen: {kinds}",
                        plural(count, "Platte", "Platten")
                    )
                }
            }
        }));
    }
    if !boards.without_kerf.is_empty() {
        notes.push(in_both(&|language| {
            let kinds = to_order_text(&boards.without_kerf, known, language);
            match language {
                Language::English => format!(
                    "Without the saw kerf less would be enough: {kinds}. Two halves do not come out of one board when the saw takes some of it. Whoever may make them that much smaller sets the kerf to 0."
                ),
                Language::German => format!(
                    "Ohne den Sägeschnitt würde weniger reichen: {kinds}. Zwei genaue Hälften kommen nicht aus einer Platte, weil die Säge etwas wegnimmt. Dürfen die Zuschnitte um so viel kleiner sein, stell den Sägeschnitt auf 0."
                ),
            }
        }));
    }
    let left: usize = boards.groups.iter().map(|g| g.plan.unplaced.len()).sum();
    if left > 0 {
        notes.push(in_both(&|language| {
            let kinds = boards.groups.iter().filter_map(|group| {
                // The largest is the first.
                let largest = board_text(group.plan.unplaced.first()?, language);
                let up_to = Text::new("up to", "bis").get(language).to_owned();
                let count = group.plan.unplaced.len();
                Some(format!("{count} × {} ({up_to} {largest})", kind_of(group, known, language)))
            });
            let kinds = few(kinds.collect::<Vec<_>>().into_iter());
            match language {
                Language::English => format!(
                    "{left} {} no place, because the boards are too small or used up: {kinds}. These have to be ordered as well: type a larger size.",
                    plural(left, "piece has", "pieces have")
                ),
                Language::German => format!(
                    "{left} {} keinen Platz, weil die Platten zu klein oder aufgebraucht sind: {kinds}. Auch dafür brauchst du Platten: Tipp ein größeres Format ein.",
                    plural(left, "Zuschnitt hat", "Zuschnitte haben")
                ),
            }
        }));
    }
    if !boards.origins.is_empty() {
        notes.push(in_both(&|language| {
            let origins = boards.origins.iter().map(|(material, sizes, from)| {
                let from = match from {
                    SizesFrom::Typed => Text::new("typed", "eingetippt"),
                    SizesFrom::Settings => Text::new("settings", "Einstellungen"),
                    SizesFrom::OwnRow => {
                        Text::new("material row of your own", "eigene Materialzeile")
                    }
                    SizesFrom::Shipped => Text::new("shipped", "mitgeliefert"),
                    SizesFrom::Usual => Text::new("usual size", "übliches Format"),
                };
                let sizes = sizes.iter().map(|size| {
                    let text = board_text(&[size.length, size.width], language);
                    match size.available {
                        Some(count) => format!("{count} × ({text})"),
                        None => text,
                    }
                });
                let sizes = sizes.collect::<Vec<_>>().join(", ");
                let material = named(material, known, language);
                (format!("{material} {sizes} ({})", from.get(language)), 1)
            });
            let origins = few(counted(origins).into_iter().map(|(origin, _)| origin));
            match language {
                Language::English => format!("Sizes: {origins}"),
                Language::German => format!("Formate: {origins}"),
            }
        }));
        notes.extend(boards.saw.clone());
        notes.push(Message::new(
            "Pieces may lie across a board; the plan does not regard the direction of the grain.",
            "Zuschnitte dürfen quer auf der Platte liegen; auf die Faserrichtung achtet der Plan nicht.",
        ));
    }
    if boards.not_square > 0 {
        let count = boards.not_square;
        notes.push(Message::new(
            format!(
                "{count} {} no rectangle or {} an opening: the whole rectangle around it is reckoned with.",
                plural(count, "piece is", "pieces are"),
                plural(count, "has", "have")
            ),
            format!(
                "{count} {} kein Rechteck oder {} einen Ausschnitt: Gerechnet ist das volle Rechteck darum.",
                plural(count, "Zuschnitt ist", "Zuschnitte sind"),
                plural(count, "hat", "haben")
            ),
        ));
    }
    if boards.groups.iter().any(|group| group.plan.is_simple) {
        notes.push(Message::new(
            "There are many pieces, so the plan is made a simpler way: a few boards less may be enough. For a closer plan choose one storey or group at a time.",
            "Es sind viele Zuschnitte, deshalb ist der Plan einfacher gerechnet: Vielleicht reichen ein paar Platten weniger. Genauer wird er, wenn du nur ein Geschoss oder eine Gruppe wählst.",
        ));
    }
    if boards.strips > 0 {
        let count = boards.strips;
        notes.push(Message::new(
            format!(
                "{count} {} of board material {} and {} not among the boards.",
                plural(count, "strip", "strips"),
                plural(count, "is drawn as a beam", "are drawn as beams"),
                plural(count, "is", "are")
            ),
            format!(
                "{count} Streifen aus Plattenmaterial {} gezeichnet und nicht bei den Platten dabei.",
                plural(count, "ist als Balken", "sind als Balken")
            ),
        ));
    }
    notes
}
