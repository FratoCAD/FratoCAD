//! The switches for the points the pointer snaps to, and the two sets of mouse buttons. Both are kept
//! in the settings.

use std::collections::BTreeMap;

use frato_command::{CommandGroup, CommandSpec, Text};
use frato_viewport::{MouseScheme, SnapKind, SnapKinds};

use crate::settings::MOUSE_SETS;

pub const MOUSE: CommandSpec = CommandSpec {
    id: "view.mouse",
    word: Text::new("mouse", "maus"),
    label: Text::new("Other mouse buttons", "Andere Maustasten"),
    help: Text::new(
        "Changes between two sets of mouse buttons. In one the right button adds to the selection \
         and turns the view, in the other the middle one turns it. The command line says what they do.",
        "Wechselt zwischen zwei Belegungen der Maustasten. In der einen wählt die rechte Taste dazu und \
         dreht die Ansicht, in der anderen dreht die mittlere. Die Befehlszeile sagt, was sie tun.",
    ),
    group: CommandGroup::Edit,
    shortcut: None,
    params: &[],
};

const fn switch(id: &'static str, word: Text, label: Text, help: Text) -> CommandSpec {
    CommandSpec {
        id,
        word,
        label,
        help,
        group: CommandGroup::Edit,
        shortcut: None,
        params: &[],
    }
}

/// The part of the id behind [`FAMILY`] is the name in the settings.
pub const COMMANDS: [CommandSpec; 6] = [
    switch(
        "snap.end",
        Text::new("corners", "ecken"),
        Text::new("Snap to corners and ends", "Ecken und Enden fangen"),
        Text::new(
            "Ends of edges and lines, corners of parts and of a cut.",
            "Enden von Kanten und Linien, Ecken der Hölzer und eines Schnitts.",
        ),
    ),
    switch(
        "snap.mid",
        Text::new("middles", "mitten"),
        Text::new("Snap to middles", "Mitten fangen"),
        Text::new(
            "The middle of an edge, a line or a flat face.",
            "Die Mitte einer Kante, einer Linie oder einer ebenen Fläche.",
        ),
    ),
    switch(
        "snap.intersection",
        Text::new("crossings", "kreuzungen"),
        Text::new("Snap to crossings", "Kreuzungen fangen"),
        Text::new(
            "Where two edges or lines cross.",
            "Wo sich zwei Kanten oder Linien kreuzen.",
        ),
    ),
    switch(
        "snap.perpendicular",
        Text::new("squareon", "lot"),
        Text::new("Snap square to a line", "Lot auf Linien fangen"),
        Text::new(
            "The point of a construction line that lies square across from the last point.",
            "Der Punkt einer Hilfslinie, der dem letzten Punkt im rechten Winkel gegenüberliegt.",
        ),
    ),
    switch(
        "snap.edge",
        Text::new("edges", "kanten"),
        Text::new("Snap to edges", "Kanten fangen"),
        Text::new(
            "Any place on an edge or a line.",
            "Jede Stelle auf einer Kante oder Linie.",
        ),
    ),
    switch(
        "snap.axis",
        Text::new("axes", "achsen"),
        Text::new("Snap to the main axes", "Hauptachsen fangen"),
        Text::new(
            "The origin 0;0;0, the X, Y and Z axis, and their parallels through the last point.",
            "Der Nullpunkt 0;0;0, X-, Y- und Z-Achse und ihre Parallelen durch den letzten Punkt.",
        ),
    ),
];

const FAMILY: &str = "snap.";

/// The kinds of points behind a switch. A point on a surface has none: without it the pointer would
/// have no place at all.
fn kinds_of(name: &str) -> &'static [SnapKind] {
    match name {
        "end" => &[
            SnapKind::EdgeEnd,
            SnapKind::CutCorner,
            SnapKind::SectionCorner,
        ],
        "mid" => &[SnapKind::EdgeMidpoint, SnapKind::FaceCentre],
        "intersection" => &[SnapKind::Intersection],
        "perpendicular" => &[SnapKind::Perpendicular],
        "edge" => &[SnapKind::OnEdge],
        "axis" => &[SnapKind::Origin, SnapKind::AxisLine],
        _ => &[],
    }
}

fn names() -> impl Iterator<Item = (&'static str, &'static str)> {
    let ids = COMMANDS.iter().map(|spec| spec.id);
    ids.filter_map(|id| Some((id, id.strip_prefix(FAMILY)?)))
}

/// What is not named in the settings is on.
fn is_on(stored: &BTreeMap<String, bool>, name: &str) -> bool {
    stored.get(name).copied().unwrap_or(true)
}

/// The commands whose switch is on.
pub fn switched_on(stored: &BTreeMap<String, bool>) -> Vec<&'static str> {
    let on = names().filter(|(_, name)| is_on(stored, name));
    on.map(|(id, _)| id).collect()
}

/// The kinds of points the pointer snaps to.
pub fn kinds(stored: &BTreeMap<String, bool>) -> SnapKinds {
    let off = names().filter(|(_, name)| !is_on(stored, name));
    let off = off.flat_map(|(_, name)| kinds_of(name));
    off.fold(SnapKinds::ALL, |kinds, kind| kinds.without(*kind))
}

/// Turns a switch over. False if the command is none of [`COMMANDS`].
pub fn toggle(id: &str, stored: &mut BTreeMap<String, bool>) -> bool {
    let Some((_, name)) = names().find(|(own, _)| *own == id) else {
        return false;
    };
    let on = is_on(stored, name);
    stored.insert(name.to_owned(), !on);
    true
}

pub fn mouse(set: &str) -> MouseScheme {
    match set {
        "classic" => MouseScheme::classic(),
        _ => MouseScheme::carpenter(),
    }
}

/// The set after this one.
pub fn next_mouse(set: &str) -> &'static str {
    let at = MOUSE_SETS.iter().position(|own| *own == set).unwrap_or(0);
    let next = MOUSE_SETS.get(at + 1).or(MOUSE_SETS.first());
    next.copied().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_switch_is_kept_by_its_name_and_takes_its_kinds_away() {
        // As a file may say it: one is off, one is on, and one belongs to another version.
        let mut stored: BTreeMap<String, bool> =
            [("mid", false), ("edge", true), ("tangent", false)]
                .map(|(name, on)| (name.to_owned(), on))
                .into();
        let off = |stored: &BTreeMap<String, bool>| -> Vec<SnapKind> {
            let kinds = kinds(stored);
            let mut all = SnapKind::PRIORITY.to_vec();
            all.retain(|kind| !kinds.has(*kind));
            all
        };
        let middles = [SnapKind::EdgeMidpoint, SnapKind::FaceCentre];
        assert_eq!(off(&stored), middles);
        assert!(toggle("snap.mid", &mut stored) && toggle("snap.end", &mut stored));
        // Corners come in three kinds and have one switch.
        let corners = [
            SnapKind::EdgeEnd,
            SnapKind::CutCorner,
            SnapKind::SectionCorner,
        ];
        assert_eq!(off(&stored), corners);
        assert_eq!(stored.get("end"), Some(&false));
        assert!(!switched_on(&stored).contains(&"snap.end"));
        assert!(!toggle("snap.tangent", &mut stored) && !toggle("view.top", &mut stored));
        // Every switch takes something away, and a point on a surface always remains.
        for (id, _) in names() {
            stored.insert(id.replace(FAMILY, ""), false);
        }
        assert_eq!(switched_on(&stored), [""; 0]);
        assert!(COMMANDS.iter().all(|spec| {
            let name = spec.id.replace(FAMILY, "");
            !kinds_of(&name).is_empty()
        }));
        assert!(kinds(&stored).has(SnapKind::Face) && off(&stored).len() == 10);
    }
}
