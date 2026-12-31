//! What the 3D view shows on the faces of a material: finer than the grain that a row says, and derived from it.

use crate::{Grain, Kind, Material, own_index, own_rows};

/// The pattern of a material in the 3D view. It is written into no file. The one place that decides it is
/// [`Materials::look`](crate::Materials::look); how each looks stands in `docs/specs/viewport.md`, "What things are
/// made of".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Pattern {
    /// One colour, as metal or glass.
    #[default]
    Plain,
    /// Cut from one trunk.
    Timber,
    /// Boards glued one above the other, as glulam.
    Glued,
    /// Boards side by side.
    Planks,
    /// Sheets of large strands, as OSB.
    Strands,
    /// Sheets and blocks without a direction of which nothing more is known.
    Board,
    /// Mineral wool and cellulose.
    Wool,
    /// Wood fibre and wood wool.
    Felt,
    /// Foam of beads, as EPS.
    Beads,
    /// Even foam, as XPS and PUR.
    Foam,
    /// Brick masonry.
    Brick,
    /// Calcium silicate masonry.
    SandLime,
    /// Masonry of large blocks of aerated concrete.
    Aerated,
    /// Plywood and LVL.
    Veneer,
    /// Chipboard.
    Chips,
    /// Cross-laminated panels: boards on the face, layers by turns along and across at the edge.
    Cross,
    Concrete,
    /// Plaster and screed.
    Plaster,
    /// Loose fill.
    Gravel,
    /// Gypsum board.
    Gypsum,
}

impl Pattern {
    pub const ALL: [Self; 20] = [
        Self::Plain,
        Self::Timber,
        Self::Glued,
        Self::Planks,
        Self::Strands,
        Self::Board,
        Self::Wool,
        Self::Felt,
        Self::Beads,
        Self::Foam,
        Self::Brick,
        Self::SandLime,
        Self::Aerated,
        Self::Veneer,
        Self::Chips,
        Self::Cross,
        Self::Concrete,
        Self::Plaster,
        Self::Gravel,
        Self::Gypsum,
    ];

    /// The first six have the words of [`Grain`].
    pub const fn key(self) -> &'static str {
        match self {
            Self::Plain => Grain::Plain.key(),
            Self::Timber => Grain::Timber.key(),
            Self::Glued => Grain::Glued.key(),
            Self::Planks => Grain::Planks.key(),
            Self::Strands => Grain::Strands.key(),
            Self::Board => Grain::Board.key(),
            Self::Wool => "wool",
            Self::Felt => "felt",
            Self::Beads => "beads",
            Self::Foam => "foam",
            Self::Brick => "brick",
            Self::SandLime => "sandlime",
            Self::Aerated => "aerated",
            Self::Veneer => "veneer",
            Self::Chips => "chips",
            Self::Cross => "cross",
            Self::Concrete => "concrete",
            Self::Plaster => "plaster",
            Self::Gravel => "gravel",
            Self::Gypsum => "gypsum",
        }
    }

    /// Whether it has courses, which lie level in a wall that stands.
    pub const fn is_masonry(self) -> bool {
        matches!(self, Self::Brick | Self::SandLime | Self::Aerated)
    }

    /// Whether it lies in the body as the shape of that says; wood goes by the axes of the part alone.
    pub const fn lies_in_body(self) -> bool {
        !matches!(
            self,
            Self::Plain | Self::Timber | Self::Glued | Self::Planks
        )
    }

    /// What a row says by itself.
    const fn of_grain(grain: Grain) -> Self {
        match grain {
            Grain::Timber => Self::Timber,
            Grain::Glued => Self::Glued,
            Grain::Planks => Self::Planks,
            Grain::Strands => Self::Strands,
            Grain::Board => Self::Board,
            Grain::Plain => Self::Plain,
        }
    }

    /// That of a shipped row, by its English name.
    fn of_shipped(name: &str) -> Option<Self> {
        Some(match name {
            "Mineral wool"
            | "Mineral wool 032"
            | "Mineral wool 035"
            | "Impact sound insulation"
            | "Cellulose insulation" => Self::Wool,
            "Wood fibre insulation" | "Wood fibre board" | "Wood wool board" => Self::Felt,
            "EPS 035" => Self::Beads,
            "XPS 035" | "PUR 025" => Self::Foam,
            "Brick masonry" => Self::Brick,
            "Calcium silicate masonry" => Self::SandLime,
            "Aerated concrete masonry" => Self::Aerated,
            "Plywood" | "LVL" => Self::Veneer,
            CHIPBOARD => Self::Chips,
            PANEL => Self::Cross,
            "Concrete" => Self::Concrete,
            "Cement screed"
            | "Lime plaster"
            | "Lime-cement plaster"
            | "Clay plaster"
            | "Gypsum plaster" => Self::Plaster,
            "Loose fill" => Self::Gravel,
            "Gypsum board" | "Gypsum fibre board" => Self::Gypsum,
            _ => return None,
        })
    }

    const fn of_kind(kind: Kind) -> Option<Self> {
        match kind {
            Kind::Insulation => Some(Self::Wool),
            Kind::Mineral | Kind::Concrete => Some(Self::Concrete),
            Kind::Masonry => Some(Self::Brick),
            Kind::Plaster => Some(Self::Plaster),
            Kind::Gypsum => Some(Self::Gypsum),
            _ => None,
        }
    }
}

const CHIPBOARD: &str = "Chipboard";
const PANEL: &str = "Solid wood panel";

/// What a row shows that was found by this name. Where it says only `board` or `plain` it is what the shipped row of
/// the name is made of, else what its kind is. Wood that somebody chose stays; a chipboard has never had the
/// strands of OSB, and the panel that ships has layers under its boards.
pub(crate) fn pattern_of(row: &Material, name: &str) -> Pattern {
    let usual = Pattern::of_grain(row.grain);
    let index = own_index();
    let at = index.find(name).or_else(|| index.find(&row.name));
    let shipped = at.and_then(|(_, at)| own_rows().get(at));
    // A tile of brick is no brick wall.
    // Keep the former kind compatible even when an alias or a pattern matched
    // (e.g. W1 for "Kalksandstein 17,5"), not just an exact catalogue name.
    let shipped = shipped.filter(|own| {
        let former = match own.kind {
            Kind::Plaster if own.name == "Gypsum plaster" => Kind::Gypsum,
            Kind::Masonry | Kind::Concrete | Kind::Plaster => Kind::Mineral,
            kind => kind,
        };
        row.kind == Kind::Other || row.kind == own.kind || row.kind == former
    });
    let own = shipped.map_or("", |own| &own.name);
    let is_open = match row.grain {
        Grain::Board | Grain::Plain => true,
        Grain::Strands => own == CHIPBOARD,
        Grain::Planks => own == PANEL && row.is_as_shipped(),
        Grain::Timber | Grain::Glued => false,
    };
    if !is_open {
        return usual;
    }
    match shipped {
        Some(_) => Pattern::of_shipped(own),
        None => Pattern::of_kind(row.kind),
    }
    .unwrap_or(usual)
}
