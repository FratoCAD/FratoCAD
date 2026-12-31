//! The key sets that come with the program. What each key does in the original and where that is
//! published stands in `docs/specs/keys.md`.

use frato_command::Text;
use serde::{Deserialize, Serialize};

/// Which keys are the usual ones. Under both lie the keys that the commands bring along.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeySet {
    /// Letters and digits are keys, as carpenters know them from their drawing program.
    #[default]
    Carpenter,
    /// Every letter goes to the command line.
    Line,
}

/// Asks for every value of the command, also for those that would be taken as they are.
pub(super) const ASKS: &str = " …";
/// Instead of a command: the key is free, although the command brings it along.
const FREE: &str = "";

impl KeySet {
    pub const ALL: [Self; 2] = [Self::Carpenter, Self::Line];

    pub fn title(self) -> Text {
        match self {
            Self::Carpenter => Text::new("Carpenter", "Zimmerer"),
            Self::Line => Text::new("Command line", "Befehlszeile"),
        }
    }

    pub fn help(self) -> Text {
        match self {
            Self::Carpenter => Text::new(
                "Digits and letters are keys: 5 moves, L opens the list of beams. A whole word still goes to the command line.",
                "Ziffern und Buchstaben sind Tasten: 5 verschiebt, L öffnet die Liste der Stäbe. Ein ganzes Wort geht weiterhin in die Befehlszeile.",
            ),
            Self::Line => Text::new(
                "Every letter goes to the command line. Keys are those with Ctrl and Alt and F1 to F12.",
                "Jeder Buchstabe geht in die Befehlszeile. Tasten sind die mit Strg und Alt und F1 bis F12.",
            ),
        }
    }

    /// The keys and what they do: a command with values, as on a line but with its id.
    pub(super) fn table(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Carpenter => CARPENTER,
            Self::Line => &[CHOOSE_NOTHING],
        }
    }
}

/// In every set: Esc leaves what is open, and at last what is selected.
const CHOOSE_NOTHING: (&str, &str) = ("Escape", "edit.select mode=none");

const CARPENTER: &[(&str, &str)] = &[
    ("1 A", "edit.attributes"),
    ("1 Q", "modify.section"),
    ("1 L", "modify.length"),
    ("1 V", "joint.edit"),
    ("4", "modify.rotate"),
    ("5", "modify.move"),
    ("6", "modify.copy"),
    ("7", "modify.stretch"),
    ("8", "beam.create like=selection"),
    ("9", "edit.select mode=last"),
    ("0 L", "aid.line"),
    ("0 P", "aid.point"),
    ("0 R", "aid.rectangle"),
    ("0 G", "aid.grid"),
    ("0 C", "aid.clear"),
    ("K", "aid.point"),
    ("A L", "aid.line"),
    ("A B", "joint.drill"),
    ("A T", "fastener.create"),
    ("L L", "beam.create"),
    ("L S", "beam.create"),
    ("L R", "beam.round"),
    ("L P", "panel.create"),
    ("L D", "beam.create like=selection"),
    ("I W", "wall.create"),
    ("I C", "floor.create"),
    ("I R", "roof.create"),
    ("I O", "wall.opening"),
    ("C W", "joint.notch guests=selection"),
    ("C X", "joint.plane_cut normal=x"),
    ("C Y", "joint.plane_cut normal=y"),
    ("C Z", "joint.plane_cut normal=z"),
    ("V S", "joint.step kind=toe"),
    ("V F", "joint.step kind=heel"),
    ("V D", "joint.step kind=double"),
    ("V K", "joint.half_lap"),
    ("V T", "joint.half_lap"),
    ("V E", "joint.half_lap"),
    ("V B", "joint.birdsmouth"),
    ("V C", "joint.splice"),
    ("V Alt+S", "joint.step kind=toe …"),
    ("V Alt+F", "joint.step kind=heel …"),
    ("V Alt+D", "joint.step kind=double …"),
    ("V Alt+K", "joint.half_lap …"),
    ("V Alt+T", "joint.half_lap …"),
    ("V Alt+E", "joint.half_lap …"),
    ("D", "modify.merge"),
    ("O", "view.measure"),
    ("U", "file.import_cadwork"),
    ("J", "window.show_all"),
    ("/", "window.isolate"),
    ("*", "window.hide"),
    ("Shift+O", "modify.roll"),
    ("Shift+A", "window.show_before"),
    ("Ctrl+A", "edit.select mode=all"),
    ("Ctrl+A T", "edit.select_like by=kind"),
    ("Ctrl+A M", "edit.select_like by=material"),
    ("Ctrl+A N", "edit.select_like by=name"),
    ("Ctrl+A A", "edit.select_like by=group"),
    ("Ctrl+A X", "edit.select_like by=section"),
    ("Ctrl+A L", "edit.select_like by=length"),
    ("Ctrl+A P", "edit.select_like by=number"),
    ("Ctrl+A K", "edit.select_like by=touching"),
    CHOOSE_NOTHING,
    ("Shift+Escape", "edit.select mode=last"),
    (">", "view.fit"),
    ("+", "view.zoom"),
    ("Alt+A", "view.along_width"),
    ("Alt+S", "view.along_length"),
    ("Alt+D", "view.along_height"),
    ("Alt+F", "view.space"),
    ("Alt+Shift+X", "view.right"),
    ("Alt+Shift+Y", "view.front"),
    ("Alt+Shift+Z", "view.top"),
    (".", "view.plane_face"),
    ("Alt+H", "view.plane_view"),
    ("Alt+.", "view.plane_off"),
    ("Alt+W", "view.display"),
    ("F5", "view.projection"),
    ("F8", "view.section"),
    ("Shift+F8", "view.section_off"),
    ("Alt+E", "wall.frame"),
    ("Ctrl+K", "model.check"),
    ("Ctrl+Space", "window.palette"),
    ("Shift+J", "edit.join_mode"),
    ("?", "window.keys"),
    ("Alt+B", FREE),
    ("Alt+G", FREE),
    ("Alt+P", FREE),
    ("Alt+Z", FREE),
    ("Ctrl+J", FREE),
];
