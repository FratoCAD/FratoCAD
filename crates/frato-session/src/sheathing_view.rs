//! The fasteners of sheets in the viewport: for each row a line on the outer face of the sheet, with a short stroke
//! across at every place. Specification: `docs/specs/sheathing-fasteners.md`, section 7.

use std::sync::Arc;

use frato_command::{
    Choice, CommandError, CommandGroup, CommandSpec, Fallback, Message, Outcome, ParamKind,
};
use frato_geom::DVec3;
use frato_timber::ElementId;
use serde_json::json;

use crate::doc::Doc;
use crate::modules::Module;
use crate::params::Args;
use crate::session::Session;
use crate::sheathing_rows::{Fastening, SheetFixing};
use crate::specs::{choice, p, spec, t};

pub(crate) static MODULE: Module = Module {
    specs: SPECS,
    run: |session, id, args| match id {
        "view.sheathing" => session.view_sheathing(args),
        _ => Err(CommandError::Unknown(id.to_owned())),
    },
    available: |_, _, _| Ok(()),
};

static MODES: [Choice; 3] = [
    choice(
        "auto",
        "On the chosen sheets, walls, floors and roofs",
        "An gewählten Platten, Wänden, Decken und Dächern",
    ),
    choice("on", "On all sheets", "An allen Platten"),
    choice("off", "Not at all", "Gar nicht"),
];

static SPECS: &[CommandSpec] = &[spec(
    "view.sheathing",
    t("showsheathing", "befestigungzeigen"),
    t(
        "Show fastening of sheets",
        "Befestigung der Platten anzeigen",
    ),
    t(
        "Shows the rows of staples, nails or screws on the sheets in the view, as `sheathing.fasten` has set them: only on what is chosen, on all sheets or not at all. It is one setting for the whole drawing and is saved with it.",
        "Zeigt in der Ansicht die Reihen von Klammern, Nägeln oder Schrauben auf den Platten, wie „Beplankung befestigen“ sie festlegt: nur an dem, was gewählt ist, an allen Platten oder gar nicht. Es ist eine Einstellung für die ganze Zeichnung und wird mit ihr gespeichert.",
    ),
    CommandGroup::List,
    None,
    &[p(
        "show",
        "Where",
        "Wo",
        ParamKind::Choice(&MODES),
        Fallback::Text("auto"),
    )],
)];

/// Where the rows are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ShowRows {
    /// On the chosen sheets. Who chooses a wall chooses its sheets.
    #[default]
    Chosen,
    All,
    Never,
}

impl ShowRows {
    pub fn from_key(key: &str) -> Self {
        match key {
            "on" => Self::All,
            "off" => Self::Never,
            _ => Self::Chosen,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Chosen => "auto",
            Self::All => "on",
            Self::Never => "off",
        }
    }
}

/// From the face of the sheet, so that the wood does not cover them.
const OFF_THE_FACE: f64 = 1.0;
/// Half the stroke at a place.
const HALF_STROKE: f64 = 6.0;
/// With more places than this in view only the lines are drawn.
const MAX_STROKES: u32 = 200_000;

/// What was drawn last, with what it was made from.
pub(crate) struct Drawn {
    fastening: Arc<Fastening>,
    sheets: Vec<ElementId>,
    lines: Arc<Vec<[DVec3; 2]>>,
}

fn draw(
    doc: &Doc,
    id: ElementId,
    own: &SheetFixing,
    with_strokes: bool,
    out: &mut Vec<[DVec3; 2]>,
) {
    let Some(element) = doc.model.element(id) else {
        return;
    };
    let frame = &element.frame;
    let Some(bounds) = element.own_bounds() else {
        return;
    };
    let middle = frame.point_to_world((bounds.min + bounds.max) * 0.5);
    for row in &own.rows {
        let outward = match (row.from - middle).dot(frame.z()) >= 0.0 {
            true => frame.z(),
            false => -frame.z(),
        };
        let [a, b] = [row.from, row.to].map(|at| at + outward * OFF_THE_FACE);
        let Some(along) = (b - a).try_normalize() else {
            for way in [frame.x(), frame.y()] {
                out.push([a - way * HALF_STROKE, a + way * HALF_STROKE]);
            }
            continue;
        };
        out.push([a, b]);
        if with_strokes {
            let across = along.cross(outward) * HALF_STROKE;
            let last = f64::from(row.count.saturating_sub(1).max(1));
            out.extend((0..row.count).map(|at| {
                let at = a.lerp(b, f64::from(at) / last);
                [at - across, at + across]
            }));
        }
    }
}

impl Session {
    /// The lines of the rows that the view shows now, none without a rule. The same ones as last time as long as
    /// nothing about them has changed.
    pub(crate) fn drawn_rows(&self) -> Arc<Vec<[DVec3; 2]>> {
        let doc = self.history.state();
        let mode = doc.names.show_rows;
        let is_none = match mode {
            ShowRows::Chosen => self.selection.is_empty(),
            ShowRows::All => false,
            ShowRows::Never => true,
        };
        if is_none || !doc.has_fixings() {
            return Arc::default();
        }
        let fastening = self.fastening();
        let is_shown = |id: &ElementId| {
            let is_wanted = mode == ShowRows::All || self.selection.contains(id);
            is_wanted && !self.visibility.is_hidden(*id)
        };
        let sheets: Vec<ElementId> = fastening.sheets.keys().copied().filter(is_shown).collect();
        let mut kept = self.drawn_rows.borrow_mut();
        if let Some(old) = kept.as_ref()
            && Arc::ptr_eq(&old.fastening, &fastening)
            && old.sheets == sheets
        {
            return Arc::clone(&old.lines);
        }
        let shown = || {
            sheets
                .iter()
                .filter_map(|id| Some((*id, fastening.sheets.get(id)?)))
        };
        let count = shown().fold(0_u32, |sum, (_, own)| sum.saturating_add(own.count()));
        let mut lines = Vec::new();
        for (id, own) in shown() {
            draw(doc, id, own, count <= MAX_STROKES, &mut lines);
        }
        let lines = match kept.take() {
            Some(old) if *old.lines == lines => old.lines,
            _ => Arc::new(lines),
        };
        *kept = Some(Drawn {
            fastening,
            sheets,
            lines: Arc::clone(&lines),
        });
        lines
    }

    fn view_sheathing(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let show = ShowRows::from_key(args.choice("show").unwrap_or_default());
        let mut outcome = self.edit(
            Message::new(
                "Fastening of sheets in the view",
                "Befestigung der Platten in der Ansicht",
            ),
            None,
            move |doc, _| {
                doc.names.show_rows = show;
                Ok(())
            },
        )?;
        outcome.value = json!({ "show": show.key() });
        if show != ShowRows::Never && !self.history.state().has_fixings() {
            outcome.notes.push(Message::new(
                "No sheet has a rule for its fasteners yet; `sheathing.fasten` sets one.",
                "Noch hat keine Platte eine Regel für ihre Befestigung; „Beplankung befestigen“ legt sie fest.",
            ));
        }
        Ok(outcome)
    }
}
