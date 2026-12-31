//! The words of kinds, grains and units: the key that commands and files use, and the labels. One
//! table for the commands, the files and the window.

use crate::{Grain, Kind, Unit};

impl Kind {
    /// In the order in which lists have them: what a carpenter looks for first comes first.
    pub const ALL: [Self; 14] = [
        Self::Solid,
        Self::Glued,
        Self::Sheet,
        Self::Insulation,
        Self::Membrane,
        Self::Gypsum,
        Self::Mineral,
        Self::Masonry,
        Self::Concrete,
        Self::Plaster,
        Self::Covering,
        Self::Steel,
        Self::Glass,
        Self::Other,
    ];

    /// Its place in [`Kind::ALL`].
    pub fn place(self) -> usize {
        Self::ALL.iter().position(|kind| *kind == self).unwrap_or(0)
    }

    /// The word of commands and English files.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Glued => "glued",
            Self::Sheet => "sheet",
            Self::Gypsum => "gypsum",
            Self::Insulation => "insulation",
            Self::Mineral => "mineral",
            Self::Masonry => "masonry",
            Self::Concrete => "concrete",
            Self::Plaster => "plaster",
            Self::Covering => "covering",
            Self::Membrane => "membrane",
            Self::Steel => "steel",
            Self::Glass => "glass",
            Self::Other => "other",
        }
    }

    pub const fn label_en(self) -> &'static str {
        match self {
            Self::Solid => "Solid timber",
            Self::Glued => "Glued timber",
            Self::Sheet => "Wood-based sheet",
            Self::Gypsum => "Gypsum",
            Self::Insulation => "Insulation",
            Self::Mineral => "Concrete or masonry",
            Self::Masonry => "Masonry",
            Self::Concrete => "Concrete",
            Self::Plaster => "Plaster and screed",
            Self::Covering => "Covering",
            Self::Membrane => "Foil or membrane",
            Self::Steel => "Steel",
            Self::Glass => "Glass",
            Self::Other => "Other",
        }
    }

    /// The German word, also in German files.
    pub const fn label_de(self) -> &'static str {
        match self {
            Self::Solid => "Vollholz",
            Self::Glued => "Brettschichtholz",
            Self::Sheet => "Holzwerkstoffplatte",
            Self::Gypsum => "Gips",
            Self::Insulation => "Dämmstoff",
            Self::Mineral => "Beton oder Mauerwerk",
            Self::Masonry => "Mauerwerk",
            Self::Concrete => "Beton",
            Self::Plaster => "Putz und Estrich",
            Self::Covering => "Belag",
            Self::Membrane => "Folie oder Bahn",
            Self::Steel => "Stahl",
            Self::Glass => "Glas",
            Self::Other => "Sonstiges",
        }
    }

    /// Other words that name it, in commands and files. Alpha 0.2.0 wrote the first of `Sheet` and `Insulation`.
    pub const fn also(self) -> &'static [&'static str] {
        match self {
            Self::Solid => &["Massivholz", "Solid wood"],
            Self::Glued => &["Leimholz", "BSH", "Glulam"],
            Self::Sheet => &["Platte", "Platten", "Panel", "Board"],
            Self::Insulation => &["Dämmung", "Dämmstoffe"],
            Self::Membrane => &["Folie", "Folien", "Bahn", "Foil"],
            Self::Gypsum => &["Gipsplatte", "Gipsplatten", "Gypsum board"],
            Self::Mineral | Self::Masonry | Self::Concrete => &[],
            Self::Plaster => &["Putz", "Estrich", "Screed"],
            Self::Steel => &["Metall", "Metal"],
            Self::Covering | Self::Glass | Self::Other => &[],
        }
    }

    /// The kind that a key or a word of either language names.
    pub fn from_word(word: &str) -> Option<Self> {
        let word = word.trim().to_lowercase();
        let is = |kind: &Self| {
            let words = [kind.key(), kind.label_de(), kind.label_en()];
            let mut words = words.iter().chain(kind.also());
            words.any(|own| own.to_lowercase() == word)
        };
        Self::ALL.into_iter().find(is)
    }
}

impl Grain {
    pub const ALL: [Self; 6] = [
        Self::Timber,
        Self::Glued,
        Self::Planks,
        Self::Strands,
        Self::Board,
        Self::Plain,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::Timber => "timber",
            Self::Glued => "glued",
            Self::Planks => "planks",
            Self::Strands => "strands",
            Self::Board => "board",
            Self::Plain => "plain",
        }
    }

    pub const fn label_en(self) -> &'static str {
        match self {
            Self::Timber => "Timber",
            Self::Glued => "Glued timber",
            Self::Planks => "Boards",
            Self::Strands => "Strands",
            Self::Board => "Board",
            Self::Plain => "Plain",
        }
    }

    pub const fn label_de(self) -> &'static str {
        match self {
            Self::Timber => "Vollholz",
            Self::Glued => "Leimholz",
            Self::Planks => "Bretter",
            Self::Strands => "Späne",
            Self::Board => "Platte",
            Self::Plain => "Glatt",
        }
    }

    /// Other words that name it; alpha 0.2.0 wrote the one of `Timber`.
    pub const fn also(self) -> &'static [&'static str] {
        match self {
            Self::Timber => &["Holz", "Wood"],
            _ => &[],
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        let word = word.trim().to_lowercase();
        let is = |grain: &Self| {
            let words = [grain.key(), grain.label_de(), grain.label_en()];
            let mut words = words.iter().chain(grain.also());
            words.any(|own| own.to_lowercase() == word)
        };
        Self::ALL.into_iter().find(is)
    }
}

impl Unit {
    pub const ALL: [Self; 4] = [
        Self::CubicMetre,
        Self::SquareMetre,
        Self::Metre,
        Self::Piece,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Self::CubicMetre => "m3",
            Self::SquareMetre => "m2",
            Self::Metre => "m",
            Self::Piece => "piece",
        }
    }

    /// What stands in a German file and beside a price.
    pub const fn symbol_de(self) -> &'static str {
        match self {
            Self::CubicMetre => "m³",
            Self::SquareMetre => "m²",
            Self::Metre => "m",
            Self::Piece => "Stück",
        }
    }

    /// Other words that name it.
    pub const fn also(self) -> &'static [&'static str] {
        match self {
            Self::CubicMetre => &["m³", "cbm", "fm", "Festmeter", "Kubikmeter", "cu m"],
            Self::SquareMetre => &["m²", "qm", "Quadratmeter", "sq m"],
            Self::Metre => &["lfm", "lfdm", "lm", "Laufmeter", "Meter", "metre"],
            Self::Piece => &["Stück", "Stk", "St", "Stck", "pcs", "pc", "each"],
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        // `Stk.`, `lfd. m`, `€/m³` and `per m2` are what price lists have.
        let word = word.trim().to_lowercase();
        let word = word.trim_start_matches(['€', ' ']);
        let before = ["eur/", "eur /", "/", "per ", "je ", "pro "];
        let word = (before.iter().find_map(|before| word.strip_prefix(before))).unwrap_or(word);
        let word = word.replace('.', "");
        let word = word.trim();
        let word = if word == "lfd m" { "lfdm" } else { word };
        let is = |unit: &Self| {
            let mut also = unit.also().iter();
            unit.key() == word || also.any(|own| own.to_lowercase() == word)
        };
        Self::ALL.into_iter().find(is)
    }
}
