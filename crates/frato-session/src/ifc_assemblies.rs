//! The assemblies of a drawing in an IFC file, among the walls, roofs and stairs that are there already.
//!
//! A part can only be in one thing there, and that one in one other. So every assembly gets its place between them: inside
//! the wall that all its parts are from, around the wall that is wholly in it.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::Message;
use frato_io_ifc::{ExportElement, ExportKind, ExportWhole};

use crate::assemblies::{Assemblies, Assembly};

/// Most names in a message.
const MOST_NAMES: usize = 5;

/// What became of the assemblies.
#[derive(Default)]
pub(crate) struct Written {
    pub written: usize,
    /// Those with parts in several storeys.
    spread: Vec<String>,
    /// The parts that are not with their assembly but with their wall or roof.
    elsewhere: BTreeSet<usize>,
}

impl Written {
    /// Which ones are missing in the file.
    pub fn left_out(&self) -> Option<Message> {
        (!self.spread.is_empty()).then(|| {
            let mut names: Vec<&str> = self.spread.iter().map(String::as_str).collect();
            names.truncate(MOST_NAMES);
            let more = match self.spread.len() > MOST_NAMES {
                true => ", …",
                false => "",
            };
            let names = format!("{}{more}", names.join(", "));
            Message::new(
                format!("Assemblies with parts in several storeys are not in the file, their parts stand in their storeys: {names}."),
                format!("Baugruppen mit Teilen in mehreren Geschossen stehen nicht in der Datei, ihre Teile stehen in ihren Geschossen: {names}."),
            )
        })
    }

    /// Parts that stand somewhere else than in the drawing.
    pub fn placed_otherwise(&self) -> Option<Message> {
        (!self.elsewhere.is_empty()).then(|| {
            let count = self.elsewhere.len();
            Message::new(
                format!("Parts that are in the file with their wall, roof or stair and not with their assembly, which holds only some of it: {count}."),
                format!("Teile, die in der Datei bei ihrer Wand, ihrem Dach oder ihrer Treppe stehen und nicht bei ihrer Baugruppe, weil diese nur einen Teil davon enthält: {count}."),
            )
        })
    }
}

/// The wholes from the innermost one outwards, beginning with `at`.
fn outwards(wholes: &[ExportWhole], at: Option<usize>) -> impl Iterator<Item = usize> {
    let above = |at: &usize| wholes.get(*at).and_then(|whole| whole.whole);
    // Each whole is in another one, so this ends.
    std::iter::successors(at, above).take(wholes.len())
}

/// Adds an assembly for each one of the drawing that has parts among the rows. Those that only join parts have nothing to tell
/// another program and stay out. Without `has_all` some parts of the drawing are not among the rows.
pub(crate) fn add(
    assemblies: &Assemblies,
    has_all: bool,
    rows: &mut [ExportElement],
    wholes: &mut Vec<ExportWhole>,
) -> Written {
    let mut done = Written::default();
    let ids: BTreeMap<u64, usize> = rows
        .iter()
        .enumerate()
        .map(|(at, row)| (row.id, at))
        .collect();
    // How many rows are in each whole, however far down.
    let mut sizes = vec![0; wholes.len()];
    for row in rows.iter() {
        for whole in outwards(wholes, row.whole) {
            if let Some(size) = sizes.get_mut(whole) {
                *size += 1;
            }
        }
    }
    let mut named: BTreeSet<usize> = BTreeSet::new();
    let (_, parents) = assemblies.owners();
    let depth = |own: &Assembly| {
        let above = std::iter::successors(parents.get(&own.id), |id| parents.get(id));
        above.take(parents.len() + 1).count()
    };
    let mut order: Vec<&Assembly> = assemblies.iter().filter(|own| !own.is_plain()).collect();
    order.sort_by_key(|own| depth(own));
    for own in order {
        let leaves = assemblies.leaves(own.id);
        let mut parts: Vec<usize> = leaves
            .iter()
            .filter_map(|id| ids.get(&id.0).copied())
            .collect();
        let all = parts.len();
        // How many of the parts are in each whole, and the one that all of them are in.
        let (counts, home) = loop {
            let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
            let whole_of = |part: &usize| rows.get(*part).and_then(|row| row.whole);
            for whole in parts
                .iter()
                .flat_map(|part| outwards(wholes, whole_of(part)))
            {
                *counts.entry(whole).or_default() += 1;
            }
            let holds = |whole: &usize| counts.get(whole) == Some(&parts.len());
            let first = parts.first().and_then(whole_of);
            let home = outwards(wholes, first).find(holds);
            // The assemblies around this one can lack parts of it too, but nothing goes missing in them that is not in a wall.
            let is_broken = |whole: &usize| {
                let is_there = wholes.get(*whole).is_some_and(|own| {
                    own.whole == home && !matches!(own.kind, ExportKind::Assembly { .. })
                });
                is_there
                    && counts
                        .get(whole)
                        .is_some_and(|count| sizes.get(*whole) != Some(count))
            };
            let broken: BTreeSet<usize> = counts
                .keys()
                .copied()
                .filter(|w| Some(*w) != home && is_broken(w))
                .collect();
            if broken.is_empty() {
                break (counts, home);
            }
            // A wall is not taken apart.
            let (out, stay) = parts.iter().partition(|part| {
                outwards(wholes, whole_of(part)).any(|whole| broken.contains(&whole))
            });
            parts = stay;
            let out: Vec<usize> = out;
            done.elsewhere.extend(out);
        };
        if parts.is_empty() {
            continue;
        }
        // The assembly of a whole wall is the wall. With some of the parts nobody knows whether it is whole.
        let is_free = |whole: &usize| {
            let kind = wholes.get(*whole).map(|whole| whole.kind);
            !named.contains(whole) && !matches!(kind, None | Some(ExportKind::Assembly { .. }))
        };
        let is_same =
            |whole: &usize| has_all && parts.len() == all && sizes.get(*whole) == Some(&all);
        let same = outwards(wholes, home)
            .take_while(|whole| is_same(whole) && is_free(whole))
            .last();
        if let Some(same) = same {
            if let Some(whole) = wholes.get_mut(same) {
                if !own.name.is_empty() {
                    whole.name.clone_from(&own.name);
                }
                whole.comment.clone_from(&own.comment);
                whole.number = own.number;
                whole.prefix.clone_from(&own.prefix);
            }
            named.insert(same);
            done.written += 1;
            continue;
        }
        let inside: Vec<usize> = (counts.keys().copied())
            .filter(|whole| {
                Some(*whole) != home && wholes.get(*whole).is_some_and(|own| own.whole == home)
            })
            .collect();
        let direct: Vec<usize> = (parts.iter().copied())
            .filter(|part| rows.get(*part).is_some_and(|row| row.whole == home))
            .collect();
        let of_wholes = inside.iter().filter_map(|whole| wholes.get(*whole)?.storey);
        let of_rows = direct.iter().filter_map(|part| rows.get(*part)?.storey);
        let storeys: BTreeSet<usize> = of_wholes.chain(of_rows).collect();
        if home.is_none() && storeys.len() > 1 {
            done.spread.push(match own.name.as_str() {
                "" => own.id.to_string(),
                name => name.to_owned(),
            });
            continue;
        }
        let place = wholes.len();
        wholes.push(ExportWhole {
            wall: None,
            key: format!("assembly{}", own.id),
            name: own.name.clone(),
            comment: own.comment.clone(),
            number: own.number,
            prefix: own.prefix.clone(),
            kind: ExportKind::Assembly {
                is_joined: own.joined,
            },
            whole: home,
            storey: storeys.first().copied(),
            attributes: Vec::new(),
        });
        sizes.push(parts.len());
        for whole in inside {
            if let Some(whole) = wholes.get_mut(whole) {
                whole.whole = Some(place);
            }
        }
        for part in direct {
            if let Some(row) = rows.get_mut(part) {
                row.whole = Some(place);
            }
        }
        done.written += 1;
    }
    in_order(rows, wholes);
    done
}

/// Puts what is around something before it, as the file wants it.
fn in_order(rows: &mut [ExportElement], wholes: &mut Vec<ExportWhole>) {
    let mut order: Vec<(usize, usize)> = (0..wholes.len())
        .map(|whole| (outwards(wholes, Some(whole)).count(), whole))
        .collect();
    order.sort_unstable();
    let mut now = vec![0; order.len()];
    for (new, (_, old)) in order.iter().enumerate() {
        if let Some(place) = now.get_mut(*old) {
            *place = new;
        }
    }
    let moved = |whole: Option<usize>| whole.and_then(|whole| now.get(whole).copied());
    let sorted = order.iter().filter_map(|(_, old)| wholes.get(*old));
    let sorted = sorted.map(|own| ExportWhole {
        whole: moved(own.whole),
        ..own.clone()
    });
    *wholes = sorted.collect();
    for row in rows {
        row.whole = moved(row.whole);
    }
}
