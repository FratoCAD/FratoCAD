//! `list.check` with `purpose=assembly`: which assemblies no longer fit their number, and what is different about them.
//! The rules are in `docs/specs/checks.md`.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use frato_command::{CommandError, Message, Outcome};
use frato_geom::Frame;
use frato_lists::PartInput;
use frato_timber::{Element, ElementId};
use serde_json::{Value, json};

use crate::assemblies::{Assembly, Member, Place, same_assembly};
use crate::commands::refused;
use crate::diffs;
use crate::doc::PRODUCTION;
use crate::numbers::{answer, label, text};
use crate::params::Args;
use crate::session::Session;

/// How many differences of one assembly are told.
const MOST_TOLD: usize = 5;
/// How many parts of the reference are laid on how many of the other assembly, to find how the two go together.
const MOST_TRIED: usize = 24;

/// What the check knows of the parts: their attributes, and what lists compare.
struct Known<'a> {
    elements: HashMap<ElementId, &'a Element>,
    parts: HashMap<u64, &'a PartInput>,
}

/// One assembly with a number, and which of the kinds it is.
struct Numbered<'a> {
    assembly: &'a Assembly,
    members: Vec<Member>,
    kind: usize,
}

/// What is different about an assembly: in words, and which parts one has to look at.
#[derive(Default)]
struct Differs {
    items: Vec<diffs::Item>,
    elements: BTreeSet<u64>,
}

impl Differs {
    fn tell(&mut self, kind: &'static str, element: ElementId, en: String, de: String) {
        let text = Message::new(en, de);
        self.items.push(diffs::Item { kind, text });
        self.elements.insert(element.0);
    }
}

fn called(assembly: &Assembly) -> (String, String) {
    let id = assembly.id;
    if assembly.name.is_empty() {
        return (format!("assembly {id}"), format!("Baugruppe {id}"));
    }
    let name = &assembly.name;
    (
        format!("assembly {id} “{name}”"),
        format!("Baugruppe {id} „{name}“"),
    )
}

/// The parts of two assemblies that have no equal at the same place in the other, with their places after the one was
/// laid on the other.
#[derive(Default)]
struct Left<'a> {
    missing: Vec<(&'a Member, Place)>,
    more: Vec<(&'a Member, Place)>,
}

impl<'a> Left<'a> {
    /// The two with `from` of the first lying on `onto` of the second.
    fn laid(a: &'a [Member], from: &Frame, b: &'a [Member], onto: &Frame) -> Self {
        let mut left = Self::default();
        let more = b.iter().map(|own| (own, own.seen_from(onto)));
        left.more = more.collect();
        for own in a {
            let place = own.seen_from(from);
            let mut others = left.more.iter();
            let is_there =
                |(other, at): &(&Member, Place)| other.key == own.key && other.is_at(at, &place);
            match others.position(is_there) {
                Some(at) => {
                    left.more.remove(at);
                }
                None => left.missing.push((own, place)),
            }
        }
        left
    }

    /// The two laid on each other so that as much as possible fits.
    fn least(a: &'a [Member], b: &'a [Member], known: &Known<'_>) -> Self {
        // A part with few equals says more about how the two go together. One that was moved says the wrong thing, so
        // each kind of part has a turn, and then a second one of each.
        let mut kinds: Vec<&[Member]> = a.chunk_by(|m, n| m.key == n.key).collect();
        kinds.sort_by_key(|alike| alike.len());
        let firsts = kinds.iter().filter_map(|alike| alike.first());
        let seconds = kinds.iter().filter_map(|alike| alike.get(1));
        let from: Vec<&Member> = firsts.chain(seconds).take(MOST_TRIED).collect();
        let tried = |is_like: &dyn Fn(&Member, &Member) -> bool| {
            let laid = from.iter().flat_map(|from| {
                let onto = b.iter().filter(|other| is_like(from, other));
                onto.take(MOST_TRIED)
                    .flat_map(Member::ways)
                    .map(|onto| Self::laid(a, from.frame(), b, &onto))
            });
            laid.min_by_key(|left| {
                let spots = left.missing.iter().filter(|(_, place)| {
                    let mut more = left.more.iter();
                    more.any(|(other, at)| other.is_at(at, place))
                });
                (left.missing.len() + left.more.len(), Reverse(spots.count()))
            })
        };
        let left = tried(&|from, other| from.key == other.key);
        let left = left.or_else(|| {
            tried(&|from, other| known.name(from.element) == known.name(other.element))
        });
        left.or_else(|| Some(Self::laid(a, a.first()?.frame(), b, b.first()?.frame())))
            .unwrap_or_default()
    }

    /// Takes the pairs out that go together, for each missing part the nearest, with their places.
    fn pairs(
        &mut self,
        goes: impl Fn(&(&Member, Place), &(&Member, Place)) -> bool,
    ) -> Vec<[(&'a Member, Place); 2]> {
        let mut pairs = Vec::new();
        for own in std::mem::take(&mut self.missing) {
            let others = self.more.iter().enumerate();
            let others = others.filter(|(_, other)| goes(&own, other));
            let others = others
                .map(|(at, (other, place))| (at, own.1.distance(&other.turned_to(place, &own.1))));
            match others.min_by(|(_, m), (_, n)| m.total_cmp(n)) {
                Some((at, _)) => pairs.push([own, self.more.remove(at)]),
                None => self.missing.push(own),
            }
        }
        pairs
    }
}

impl Known<'_> {
    fn name(&self, id: ElementId) -> &str {
        let element = self.elements.get(&id);
        element.map_or("", |element| element.attributes.name.as_str())
    }

    fn label(&self, id: ElementId) -> (String, String) {
        label(id.0, self.name(id))
    }

    /// What is different about the parts at the same place, or of the same name.
    fn between(&self, own: ElementId, other: ElementId) -> Vec<diffs::Item> {
        let parts = |id: ElementId| self.parts.get(&id.0);
        let mut items = match (parts(own), parts(other)) {
            (Some(own), Some(other)) => diffs::describe(own, other).items,
            _ => Vec::new(),
        };
        let group = |id| {
            let element: Option<&&Element> = self.elements.get(&id);
            element.map_or("", |element| element.attributes.group.as_str())
        };
        let (is, was) = (group(other), group(own));
        if is != was {
            let en = format!("group \"{is}\" instead of \"{was}\"");
            let de = format!("Gruppe „{is}“ statt „{was}“");
            let text = Message::new(en, de);
            items.push(diffs::Item {
                kind: "group",
                text,
            });
        }
        if items.is_empty() {
            items.push(diffs::hard_to_say());
        }
        items
    }

    /// How the second assembly differs from the first.
    fn differs(&self, own: &[Member], other: &[Member]) -> Differs {
        let mut differs = Differs::default();
        let mut left = Left::least(own, other, self);
        // What stands at the same place is another part. What is the same part stands elsewhere.
        let mut others = left.pairs(|(_, place), (other, at)| other.is_at(at, place));
        for [(own, place), (other, at)] in left.pairs(|(own, _), (other, _)| own.key == other.key) {
            let ((en, de), (at_en, at_de)) = (self.label(other.element), self.label(own.element));
            let at = other.turned_to(&at, &place);
            let far = place.distance(&at);
            let (far_en, far_de) = (diffs::fine_mm(far, false), diffs::fine_mm(far, true));
            let (en, de) = match (place.is_turned_like(&at), far <= 0.01) {
                (false, true) => (
                    format!("{en} is turned otherwise than {at_en}"),
                    format!("{de} ist anders gedreht als {at_de}"),
                ),
                (false, false) => (
                    format!(
                        "{en} is turned otherwise than {at_en} and lies {far_en} mm away from its place"
                    ),
                    format!(
                        "{de} ist anders gedreht als {at_de} und liegt {far_de} mm neben dessen Platz"
                    ),
                ),
                (true, _) => (
                    format!("{en} lies {far_en} mm away from the place of {at_en}"),
                    format!("{de} liegt {far_de} mm neben dem Platz von {at_de}"),
                ),
            };
            differs.tell("moved", other.element, en, de);
        }
        let name = |member: &Member| self.name(member.element);
        others.extend(left.pairs(|(own, _), (other, _)| name(own) == name(other)));
        for [(own, _), (other, _)] in others {
            let items = self.between(own.element, other.element);
            let words = |of: fn(&Message) -> &str| {
                let words: Vec<&str> = items.iter().map(|item| of(&item.text)).collect();
                words.join(", ")
            };
            let (en, de) = self.label(other.element);
            let en = format!("{en}: {}", words(|text| &text.en));
            let de = format!("{de}: {}", words(|text| &text.de));
            differs.tell("part", other.element, en, de);
        }
        for (own, _) in left.missing {
            let (en, de) = self.label(own.element);
            let en = format!("nothing is there for {en}");
            differs.tell(
                "missing",
                own.element,
                en,
                format!("für {de} fehlt ein Teil"),
            );
        }
        for (other, _) in left.more {
            let (en, de) = self.label(other.element);
            let en = format!("{en} is one too many");
            differs.tell("more", other.element, en, format!("{de} ist zu viel"));
        }
        differs
    }
}

impl Differs {
    /// The differences of one assembly as the other checks tell those of a part.
    fn to_json(&self, assembly: &Assembly) -> Value {
        let items = self.items.iter().map(|item| {
            let words = text(&item.text.en, &item.text.de);
            json!({"kind": item.kind, "text": words})
        });
        let more = self.items.len().saturating_sub(MOST_TOLD);
        let words = |of: fn(&Message) -> &str, and_more: String| {
            let items = self.items.iter().take(MOST_TOLD);
            let mut words: Vec<String> = items.map(|item| of(&item.text).to_owned()).collect();
            words.extend((more > 0).then_some(and_more));
            words.join("; ")
        };
        let en = words(|text| &text.en, format!("and {more} more"));
        let de = words(|text| &text.de, format!("und {more} weitere"));
        let (own_en, own_de) = called(assembly);
        json!({
            "assembly": assembly.id,
            "elements": self.elements,
            "differences": items.collect::<Vec<_>>(),
            "text": text(&format!("{own_en}: {en}"), &format!("{own_de}: {de}")),
        })
    }
}

impl Session {
    /// A partial delivery is allowed. Only report the gap when there are assemblies
    /// besides automatic wall, floor and roof elements and plain edit.join links.
    /// A hand-made assembly can still be waiting for its name and number.
    pub(crate) fn outside_assemblies(
        &self,
        scope: Option<&BTreeSet<ElementId>>,
    ) -> Option<Message> {
        use frato_command::{Language, number, plural};

        let doc = self.history.state();
        let automatic = doc.elements_by_assembly();
        if !doc
            .assemblies
            .iter()
            .any(|a| (!a.joined || !a.is_plain()) && !automatic.contains_key(&a.id))
        {
            return None;
        }
        let (owners, _) = doc.assemblies.owners();
        let bought = doc.bought();
        let marks = doc.part_marks();
        let loose = doc
            .model
            .elements()
            .filter(|(id, part)| {
                !part.is_solid
                    && !owners.contains_key(id)
                    && scope.is_none_or(|parts| parts.contains(id))
                    && doc.is_built(*id, &bought)
                    && marks.get(id) != Some(&crate::building::Mark::Demolished)
            })
            .collect::<Vec<_>>();
        let count = loose.len();
        if count == 0 {
            return None;
        }
        let (kg, unknown) = self
            .with_engine(|engine| {
                engine.wait_for_parts();
                let mut kg = 0.0;
                let mut unknown = count;
                for (id, part) in loose {
                    if let Some(planned) = engine.plan().and_then(|plan| plan.part(id))
                        && let Some(done) = engine.evaluated(&planned.key)
                        && let Some(volume) = done.known_volume()
                        && let Some(density) = self.materials.weigh(&part.attributes.material)
                    {
                        kg += volume * density * 1e-9;
                        unknown -= 1;
                    }
                }
                (kg, unknown)
            })
            .unwrap_or((0.0, count));
        Some(crate::lifting_points::both(|language| {
            let weight = number(kg, 1, language);
            let weight = match (language, unknown) {
                (_, 0) => format!("{weight} kg"),
                (Language::English, n) if n == count => "weight not known".to_owned(),
                (Language::German, n) if n == count => "Gewicht nicht bekannt".to_owned(),
                (Language::English, n) => format!("at least {weight} kg, weight unknown for {n}"),
                (Language::German, n) => {
                    format!("mindestens {weight} kg, Gewicht bei {n} unbekannt")
                }
            };
            match language {
                Language::English => format!(
                    "{count} {} not assigned to any assembly ({weight}).",
                    plural(count, "part", "parts")
                ),
                Language::German => format!(
                    "{count} {} keiner Baugruppe zugeordnet ({weight}).",
                    plural(count, "Teil", "Teile")
                ),
            }
        }))
    }

    /// The assemblies that share a number and are not equal, and the equal ones with different numbers. Those of
    /// elements have a number each and are no matter for this.
    pub(crate) fn check_assemblies(&self, args: &Args) -> Result<Outcome, CommandError> {
        let inputs = self.part_inputs(false, PRODUCTION)?;
        let workpieces = self.workpieces()?;
        let doc = self.history.state();
        let known = Known {
            elements: doc.model.elements().collect(),
            parts: inputs.iter().map(|part| (part.id, part)).collect(),
        };
        let of_elements = doc.elements_by_assembly();
        let mut all: Vec<Numbered<'_>> = Vec::new();
        let mut kinds = 0;
        for assembly in doc.assemblies.iter() {
            if assembly.label().is_none() || of_elements.contains_key(&assembly.id) {
                continue;
            }
            let members = doc.members_of(assembly.id, &workpieces);
            let mut others = all.iter();
            let same = others.find(|other| same_assembly(&other.members, &members));
            let kind = same.map_or(kinds, |other| other.kind);
            kinds = kinds.max(kind + 1);
            all.push(Numbered {
                assembly,
                members,
                kind,
            });
        }
        let scope: BTreeSet<ElementId> = args
            .elements("elements")
            .into_iter()
            .flatten()
            .copied()
            .collect();
        let is_meant = |own: &&Numbered<'_>| {
            let mut members = own.members.iter();
            scope.is_empty() || members.any(|member| scope.contains(&member.element))
        };
        let checked = all.iter().filter(is_meant).count();
        let note = self.outside_assemblies((!scope.is_empty()).then_some(&scope));
        if checked == 0 {
            let mut error = if scope.is_empty() {
                refused(
                    "No assembly has a number yet. `assemblynumbers` numbers them.",
                    "Noch hat keine Baugruppe eine Nummer. `baugruppennummern` nummeriert sie.",
                )
            } else {
                refused(
                    "None of these elements belongs to an assembly with a number that another one could have.",
                    "Keines dieser Hölzer gehört zu einer Baugruppe mit einer Nummer, die auch eine andere haben könnte.",
                )
            };
            if let (CommandError::Refused(why), Some(note)) = (&mut error, note) {
                why.en.push_str(&format!(" {}", note.en));
                why.de.push_str(&format!(" {}", note.de));
            }
            return Err(error);
        }

        let mut groups = Vec::new();
        let mut by_number: BTreeMap<(&str, u32), Vec<&Numbered<'_>>> = BTreeMap::new();
        for own in &all {
            let number = own.assembly.number.unwrap_or_default();
            let same = by_number.entry((&own.assembly.prefix, number)).or_default();
            same.push(own);
        }
        for same in by_number.values() {
            // The reference is the first one of the kind that is there most often.
            let often = |own: &&&Numbered<'_>| same.iter().filter(|o| o.kind == own.kind).count();
            let reference = same
                .iter()
                .min_by_key(|own| (Reverse(often(own)), own.assembly.id));
            let Some(reference) = reference.filter(|_| same.iter().any(&is_meant)) else {
                continue;
            };
            let differing = same.iter().filter(|own| own.kind != reference.kind);
            let mut differing: Vec<&&Numbered<'_>> = differing.collect();
            // Of the assemblies asked about, unless they are the ones that are right.
            if differing.iter().any(|own| is_meant(own)) {
                differing.retain(|own| is_meant(own));
            }
            if differing.is_empty() {
                continue;
            }
            let differs = differing.iter().map(|own| {
                let differs = known.differs(&reference.members, &own.members);
                (own.assembly, differs)
            });
            let differs: Vec<(&Assembly, Differs)> = differs.collect();
            let elements = differs.iter().flat_map(|(_, differs)| &differs.elements);
            let label = reference.assembly.label().unwrap_or_default();
            let (en, de) = called(reference.assembly);
            groups.push(json!({
                "kind": "number_differs",
                "number": label,
                "reference": reference.assembly.id,
                "elements": elements.collect::<BTreeSet<_>>(),
                "parts": differs.iter().map(|(own, differs)| differs.to_json(own)).collect::<Vec<_>>(),
                "text": text(
                    &format!("Number {label} sits on assemblies that differ. Reference: {en}."),
                    &format!("Nummer {label} hängt an Baugruppen, die sich unterscheiden. Bezug: {de}."),
                ),
            }));
        }

        // Equal ones with different numbers. Another text before the number is another row.
        let mut by_kind: BTreeMap<(usize, &str), Vec<&Numbered<'_>>> = BTreeMap::new();
        for own in &all {
            let same = by_kind.entry((own.kind, &own.assembly.prefix)).or_default();
            same.push(own);
        }
        for same in by_kind.values() {
            let numbers: BTreeSet<Option<u32>> = same.iter().map(|o| o.assembly.number).collect();
            if numbers.len() < 2 || !same.iter().any(&is_meant) {
                continue;
            }
            let told = |of: fn(&Assembly) -> String| {
                let all: Vec<String> = same
                    .iter()
                    .take(MOST_TOLD)
                    .map(|o| of(o.assembly))
                    .collect();
                all.join(", ")
            };
            let en = told(|own| format!("{} ({})", called(own).0, own.label().unwrap_or_default()));
            let de = told(|own| format!("{} ({})", called(own).1, own.label().unwrap_or_default()));
            let members = same.iter().flat_map(|own| &own.members);
            let labels: BTreeSet<Option<String>> =
                same.iter().map(|o| o.assembly.label()).collect();
            groups.push(json!({
                "kind": "equal_numbers_differ",
                "numbers": labels,
                "assemblies": same.iter().map(|own| own.assembly.id).collect::<Vec<_>>(),
                "elements": members.map(|member| member.element.0).collect::<BTreeSet<_>>(),
                "text": text(
                    &format!("Equal assemblies carry different numbers: {en}."),
                    &format!("Gleiche Baugruppen tragen verschiedene Nummern: {de}."),
                ),
            }));
        }
        let mut out = answer("assembly", checked, groups);
        out.notes.extend(note);
        Ok(out)
    }
}
