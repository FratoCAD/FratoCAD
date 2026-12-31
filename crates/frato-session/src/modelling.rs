//! Modelling commands: divide, panels by outline, selecting by likeness.

use std::collections::{BTreeMap, BTreeSet};

use frato_command::{CommandError, Message, ObjectRef, Outcome, plural};
use frato_geom::{DVec2, DVec3, Frame, Plane, Region};
use frato_timber::{Copies, Element, ElementId, JointId, JointParams, Model, Outward, Spread};
use serde_json::{Value, json};

use crate::by_value::Profile;
pub(crate) use crate::by_value::world_box;
use crate::commands::{geometry_error, model_error};
use crate::constructions::{copy_along, follow, no_longer_on_site, note_copies};
use crate::doc::{Doc, PRODUCTION};
use crate::engine::Key;
use crate::joints::describe;
use crate::moving::{Direction, key_of_shift, told_with};
use crate::params::{Args, bad, need, parse};
use crate::recipe::Motion;
use crate::session::Session;
use crate::sheathing_rows::FastenerCounts;
use crate::storey_names::rename_copies;
use crate::tied::Mirrored;

/// Most copies one command makes (the model's limit).
const MOST_COPIES: usize = 10_000;

fn join_copies(
    doc: &mut Doc,
    copies: &Copies,
    spreads: &[Spread],
) -> Result<Outward, CommandError> {
    let marks = doc.part_marks();
    doc.model
        .join_each_where(copies, spreads, &|id| {
            marks.get(&id) != Some(&crate::building::Mark::Demolished)
        })
        .map_err(model_error)
}

/// Copies the assemblies, walls and roofs of which all parts were copied, and answers with the copies.
/// There is one motion for each copy, from the original.
pub(crate) fn finish_copies(
    doc: &mut Doc,
    copies: &Copies,
    motions: &[Motion],
    outcome: &mut Outcome,
) -> Result<(), CommandError> {
    doc.assemblies.copy_along(&copies.elements)?;
    rename_copies(&mut doc.model, &copies.elements)?;
    doc.copy_marks(None, copies.elements.iter().copied());
    copy_along(doc, copies, motions, &mut outcome.notes)?;
    doc.copy_bought(&copies.elements)?;
    doc.copy_fixings(None, copies.elements.iter().copied())?;
    let spreads: Vec<Spread> = motions.iter().map(Motion::spread).collect();
    let mut outward = join_copies(doc, copies, &spreads)?;
    leave_to_the_rule(doc, copies, &mut outward)?;
    say_outward(&doc.model, &outward, &mut outcome.notes);
    // A wall that was copied without its neighbours has no studs for a corner.
    let elements = copies.elements.iter().map(|(_, copy)| *copy);
    let elements = elements.filter(|id| doc.model.element(*id).is_some());
    let joints = copies.joints.iter().chain(&outward.made);
    let joints = joints.map(|(_, copy)| *copy);
    let joints = joints.filter(|id| doc.model.joint(*id).is_some());
    outcome.value = json!({
        "elements": elements.map(|id| id.0).collect::<Vec<_>>(),
        "joints": joints.map(|id| id.0).collect::<Vec<_>>(),
    });
    Ok(())
}

/// A copied wall gets its rows of screws from its own rule, so what was made after those of the original goes again.
fn leave_to_the_rule(
    doc: &mut Doc,
    copies: &Copies,
    outward: &mut Outward,
) -> Result<(), CommandError> {
    let by_rule = doc.element_screws.by_rule();
    let owners = doc.constructions.owners();
    let owned = copies.elements.iter();
    let owned = owned.filter(|(_, copy)| owners.contains_key(copy));
    let owned: BTreeSet<ElementId> = owned.map(|(source, _)| *source).collect();
    let is_theirs = |model: &Model, source: &JointId| {
        let joint = model.joint(*source).filter(|_| by_rule.contains(source));
        joint.is_some_and(|joint| joint.params.elements().iter().any(|id| owned.contains(id)))
    };
    outward.lost.retain(|source| !is_theirs(&doc.model, source));
    let made = std::mem::take(&mut outward.made);
    for (source, copy) in made {
        if is_theirs(&doc.model, &source) {
            doc.model.remove_joint(copy).map_err(model_error)?;
        } else {
            outward.made.push((source, copy));
        }
    }
    Ok(())
}

/// Joints by their kind and how many there are of each, in English and German.
pub(crate) fn counted<'a>(
    model: &Model,
    joints: impl Iterator<Item = &'a JointId>,
) -> (usize, String, String) {
    let mut kinds: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for joint in joints.filter_map(|id| model.joint(*id)) {
        let label = describe(model, &joint.params).label;
        *kinds.entry((label.de, label.en)).or_default() += 1;
    }
    let count = kinds.values().sum();
    let list = |pick: fn(&(&str, &str)) -> String| {
        let kinds = kinds.iter();
        let kinds = kinds.map(|(label, count)| format!("{count} × {}", pick(label)));
        kinds.collect::<Vec<_>>().join(", ")
    };
    (
        count,
        list(|label| label.1.to_owned()),
        list(|label| label.0.to_owned()),
    )
}

/// Says what became of the joints between copied elements and others.
fn say_outward(model: &Model, outward: &Outward, notes: &mut Vec<Message>) {
    let (n, en, de) = counted(model, outward.made.iter().map(|(source, _)| source));
    if n > 0 {
        notes.push(Message::new(
            format!(
                "{n} {} to timbers that were not copied {} made at the copies too: {en}.",
                plural(n, "joint", "joints"),
                plural(n, "was", "were")
            ),
            format!(
                "{n} {} mit nicht kopierten Hölzern {} auch an den Kopien angelegt: {de}.",
                plural(n, "Verbindung", "Verbindungen"),
                plural(n, "wurde", "wurden")
            ),
        ));
    }
    let (n, en, de) = counted(model, outward.lost.iter());
    if n > 0 {
        notes.push(Message::new(
            format!(
                "{n} {} to timbers that were not copied {} missing at the copies, because nothing lies there as at the original: {en}.",
                plural(n, "joint", "joints"),
                plural(n, "is", "are")
            ),
            format!(
                "{n} {} mit nicht kopierten Hölzern {} an den Kopien, weil dort nichts so liegt wie beim Original: {de}.",
                plural(n, "Verbindung", "Verbindungen"),
                plural(n, "fehlt", "fehlen")
            ),
        ));
    }
}

/// Sides of a panel below this are none, in millimetres.
const NARROWEST: f64 = 0.1;

/// The side to which a panel drawn by points grows: the one that looks up; an upright one goes towards +Y, or +X.
fn grows_to(normal: DVec3) -> DVec3 {
    let parts = [normal.z, normal.y, normal.x];
    match parts.into_iter().find(|part| part.abs() > 1e-9) {
        Some(part) if part < 0.0 => -normal,
        _ => normal,
    }
}

impl Session {
    pub(crate) fn modify_divide(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let (span, note) = self.shift(args, &ids)?;
        let last = args.flag("last") == Some(true);
        let length = span.length();
        if length < frato_geom::POINT_TOLERANCE {
            return Err(bad(
                key_of_shift(args),
                "the stretch has no length",
                "Die Strecke hat keine Länge",
            ));
        }
        let (step, count) = match (args.count("parts"), args.number("spacing")) {
            (Some(parts), None) => {
                let count = parts - 1 + usize::from(last);
                (span / parts as f64, count)
            }
            (None, Some(spacing)) => {
                let fits = length / spacing;
                if fits > MOST_COPIES as f64 + 1.0 {
                    return Err(bad(
                        "spacing",
                        "would make more than 10000 copies",
                        "würde mehr als 10000 Kopien ergeben",
                    ));
                }
                let exact = (fits - fits.round()).abs() * spacing < 1e-6;
                let mut count = if exact { fits.round() } else { fits.floor() } as usize;
                if exact && !last {
                    count = count.saturating_sub(1);
                }
                (span / length * spacing, count)
            }
            _ => {
                return Err(bad(
                    "parts",
                    "give either `parts` or `spacing`",
                    "Entweder „parts“ oder „spacing“",
                ));
            }
        };
        if count == 0 {
            return Err(bad(
                if args.count("parts").is_some() {
                    "parts"
                } else {
                    "spacing"
                },
                "nothing would be copied: split the stretch finer or set `last`",
                "Es würde nichts kopiert: die Strecke feiner teilen oder „last“ setzen",
            ));
        }
        if count > MOST_COPIES {
            return Err(bad(
                "parts",
                "would make more than 10000 copies",
                "würde mehr als 10000 Kopien ergeben",
            ));
        }
        let motions = (1..=count).map(|k| Motion::Move(step * k as f64)).collect();
        let done = self.make_copies(Message::new("Divide", "Verteilen"), ids, motions);
        told_with(done, note)
    }

    /// The plane that is told: by a point and its normal, or square to a direction, through a point or halfway
    /// between the finished originals and their images.
    fn mirror_plane(
        &self,
        args: &Args,
        ids: &[ElementId],
    ) -> Result<(DVec3, DVec3, Option<Message>), CommandError> {
        let by_direction = ["along", "distance", "axes_of"];
        if !by_direction.into_iter().any(|name| args.given(name)) {
            let point = need(args.vector("point"), "point")?;
            let normal = need(args.vector("normal"), "normal")?;
            if normal.length() < 1e-9 {
                return Err(bad(
                    "normal",
                    "the mirror plane needs a direction",
                    "Die Spiegelebene braucht eine Richtung",
                ));
            }
            return Ok((point, normal, None));
        }
        if args.given("normal") {
            return Err(bad(
                "normal",
                "does not go with a direction: the plane is square to it",
                "Das passt nicht zu einer Richtung: Die Ebene steht rechtwinklig dazu",
            ));
        }
        let Direction { unit, note } = self.direction(args, ids)?;
        let point = match (args.number("distance"), args.vector("point")) {
            (None, Some(point)) => point,
            (Some(distance), None) => {
                let hint = if unit.z.abs() < 0.9 {
                    DVec3::Z
                } else {
                    DVec3::X
                };
                let seen = Frame::new(DVec3::ZERO, unit, hint).map_err(geometry_error)?;
                let (low, high) = need(self.box_around(ids, &seen), "elements")?;
                // `-0` touches on the other side.
                let side = if distance.is_sign_negative() {
                    low.x
                } else {
                    high.x
                };
                unit * (side + distance / 2.0)
            }
            (Some(_), Some(_)) => {
                return Err(bad(
                    "point",
                    "give either the clear distance or a point on the plane, not both",
                    "Entweder der lichte Abstand oder ein Punkt auf der Ebene, nicht beides",
                ));
            }
            (None, None) => {
                return Err(bad(
                    "distance",
                    "give the clear distance to the image, or a point on the plane",
                    "Es fehlt der lichte Abstand zum Bild oder ein Punkt auf der Ebene",
                ));
            }
        };
        Ok((point, unit, note))
    }

    /// The same plane, parts and choice about the originals as the command will use.
    pub fn would_mirror(&self, params: &Value) -> Option<(Plane, Vec<u64>, bool)> {
        if self.busy() {
            return None;
        }
        let id = "modify.mirror";
        let (_, spec) = crate::modules::find(id).ok()?;
        let mut args = parse(spec, params, &self.lookup(), false, false).ok()?;
        self.follow_joined(id, &mut args);
        let ids = args.elements("elements")?;
        let (point, normal, _) = self.mirror_plane(&args, ids).ok()?;
        let plane = Plane::new(point, normal).ok()?;
        let copy = args.flag("copy").unwrap_or(args.given("along"));
        Some((plane, ids.iter().map(|id| id.0).collect(), copy))
    }

    pub(crate) fn modify_mirror(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let ids = need(args.elements("elements"), "elements")?.to_vec();
        let (point, normal, note) = self.mirror_plane(args, &ids)?;
        let copy = args.flag("copy").unwrap_or(args.given("along"));
        let plane = Plane::new(point, normal).ok().filter(|_| !copy);
        self.mirrored = plane.map(|plane| (ids.iter().copied().collect(), plane));
        let mut sheets = ids.iter().copied().collect();
        let counts = FastenerCounts::before(self.history.state(), &sheets);
        let mut done = self.edit(
            Message::new("Mirror", "Spiegeln"),
            None,
            |doc, outcome| {
                let before = doc.model.clone();
                let mut made = doc
                    .model
                    .mirror_elements(&ids, point, normal, copy)
                    .map_err(model_error)?;
                if copy {
                    doc.assemblies.copy_along(&made.elements)?;
                    doc.copy_marks(None, made.elements.iter().copied());
                    note_copies(doc, &ids, true, &mut outcome.notes);
                    doc.copy_bought(&made.elements)?;
                    doc.copy_fixings(None, made.elements.iter().copied())?;
                    let mirror = Spread::Mirror { point, normal };
                    let outward = join_copies(doc, &made, &[mirror])?;
                    say_outward(&doc.model, &outward, &mut outcome.notes);
                    made.joints.extend(outward.made);
                } else {
                    doc.drawings.mirror(&Mirrored {
                        ids: ids.iter().copied().collect(),
                        before: &before,
                        after: &doc.model,
                        point,
                        normal,
                    });
                    // No rule makes a wall the wrong way round.
                    follow(doc, &ids, None, false, &mut outcome.notes)?;
                    let model = &mut doc.model;
                    let outward = model.rejoin_mirrored(&before, &ids, point, normal);
                    let outward = outward.map_err(model_error)?;
                    let (n, en, de) = counted(model, outward.lost.iter());
                    if n > 0 {
                        let joints: Vec<String> =
                            outward.lost.iter().take(10).map(ToString::to_string).collect();
                        let joints = joints.join(", ");
                        outcome.notes.push(Message::new(
                            format!("{n} {} to timbers that were not mirrored no longer {}: {en} ({joints}).",
                                plural(n, "joint", "joints"), plural(n, "fits", "fit")),
                            format!("{n} {} mit nicht gespiegelten Hölzern {} nicht mehr: {de} ({joints}).",
                                plural(n, "Verbindung", "Verbindungen"), plural(n, "passt", "passen")),
                        ));
                    }
                }
                if copy {
                    sheets = made.elements.iter().map(|(_, new)| *new).collect();
                }
                outcome.value = json!({
                    "elements": made.elements.iter().map(|(_, new)| new.0).collect::<Vec<_>>(),
                    "joints": made.joints.iter().map(|(_, new)| new.0).collect::<Vec<_>>(),
                });
                Ok(())
            },
        )?;
        done.notes
            .extend(no_longer_on_site(counts, self.history.state(), &sheets));
        done.notes.extend(note);
        Ok(done)
    }

    /// A rectangle: its first side goes from the first to the second point, and the side across from it through the
    /// third one, wherever that lies on it.
    pub(crate) fn panel_rectangle(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let corner = need(args.vector("first"), "first")?;
        let along = need(args.vector("second"), "second")? - corner;
        let across = need(args.vector("third"), "third")? - corner;
        let thickness = self.usual::<crate::UsualPanels>().thickness(args);
        let length = along.length();
        if length < NARROWEST {
            return Err(bad(
                "second",
                "the first two points are the same",
                "Die ersten beiden Punkte sind derselbe",
            ));
        }
        let x = along / length;
        let across = across - x * across.dot(x);
        let width = across.length();
        if width < NARROWEST {
            return Err(bad(
                "third",
                "the third point lies on the line through the first two, so the panel has no width",
                "Der dritte Punkt liegt auf der Linie durch die ersten beiden, die Platte hätte keine Breite",
            ));
        }
        let y = grows_to(x.cross(across / width)).cross(x);
        // The frame begins at the corner from which both sides run forward.
        let origin = if y.dot(across) < 0.0 {
            corner + across
        } else {
            corner
        };
        let frame = Frame::new(origin, x, y).map_err(geometry_error)?;
        let outline = Region::rectangle(length, width).map_err(geometry_error)?;
        let mut element = Element::panel(frame, outline, thickness).map_err(model_error)?;
        self.take_workshop_attributes(&mut element, args, None)?;
        self.edit(
            Message::new(
                "Create panel by three points",
                "Platte durch drei Punkte anlegen",
            ),
            None,
            move |doc, outcome| {
                let id = doc.model.add_element(element).map_err(model_error)?;
                outcome.value = json!({ "element": id.0 });
                Ok(())
            },
        )
    }

    pub(crate) fn panel_outline(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let points = need(args.points("points"), "points")?;
        let holes = args.point_lists("holes").unwrap_or_default();
        let thickness = self.usual::<crate::UsualPanels>().thickness(args);
        let flat = || {
            bad(
                "points",
                "the outline needs three corners that do not lie on a line",
                "Der Umriss braucht drei Ecken, die nicht auf einer Geraden liegen",
            )
        };
        // The plane by Newell's method, which does not depend on which corner comes first.
        let mut normal = DVec3::ZERO;
        for (i, a) in points.iter().enumerate() {
            let b = points.get((i + 1) % points.len()).copied().unwrap_or(*a);
            normal += DVec3::new(
                (a.y - b.y) * (a.z + b.z),
                (a.z - b.z) * (a.x + b.x),
                (a.x - b.x) * (a.y + b.y),
            );
        }
        if points.len() < 3 || normal.length() < 1e-9 {
            return Err(flat());
        }
        let normal = grows_to(normal.normalize());
        let origin = points.first().copied().ok_or_else(flat)?;
        let along = points
            .iter()
            .map(|p| *p - origin)
            .find(|d| d.length() > frato_geom::POINT_TOLERANCE)
            .ok_or_else(flat)?;
        let x = (along - normal * along.dot(normal)).normalize();
        let frame = Frame::new(origin, x, normal.cross(x)).map_err(geometry_error)?;
        let local = |list: &[DVec3]| -> Result<Vec<DVec2>, CommandError> {
            list.iter()
                .map(|p| {
                    let l = frame.point_to_local(*p);
                    if l.z.abs() > 0.1 {
                        Err(bad(
                            "points",
                            "the points do not lie in one plane",
                            "Die Punkte liegen nicht in einer Ebene",
                        ))
                    } else {
                        Ok(DVec2::new(l.x, l.y))
                    }
                })
                .collect()
        };
        let outer = local(points)?;
        let inner = holes
            .iter()
            .map(|hole| local(hole))
            .collect::<Result<Vec<_>, _>>()?;
        let outline = Region::new(outer, inner).map_err(geometry_error)?;
        let mut element = Element::panel(frame, outline, thickness).map_err(model_error)?;
        self.take_workshop_attributes(&mut element, args, None)?;
        self.edit(
            Message::new("Create panel by outline", "Platte nach Umriss anlegen"),
            None,
            move |doc, outcome| {
                let id = doc.model.add_element(element).map_err(model_error)?;
                outcome.value = json!({ "element": id.0 });
                Ok(())
            },
        )
    }

    pub(crate) fn select_like(&mut self, args: &Args) -> Result<Outcome, CommandError> {
        let refs = need(args.elements("elements"), "elements")?.to_vec();
        let field = args
            .text("field")
            .map(str::trim)
            .filter(|key| !key.is_empty());
        let by: Vec<&str> = match (args.choices("by"), field) {
            (Some(by), _) => by.to_vec(),
            (None, Some(_)) => Vec::new(),
            (None, None) => vec!["kind", "material", "section", "length"],
        };
        let keys: BTreeMap<ElementId, Key> = if by.contains(&"equal_part") {
            self.with_engine(|engine| {
                engine.wait_for_plan();
                engine
                    .plan()
                    .map(|plan| plan.parts.iter().map(|p| (p.id, p.key.clone())).collect())
                    .unwrap_or_default()
            })
            .unwrap_or_default()
        } else {
            BTreeMap::new()
        };
        let doc = self.history.state();
        if let Some(key) = field
            && !doc.names.has_field(key)
            && !(doc.model.elements()).any(|(_, own)| own.attributes.user.contains_key(key))
        {
            return Err(bad(
                "field",
                "there is no own field of this name",
                "Es gibt kein eigenes Feld mit diesem Namen",
            ));
        }
        let mut joints = if by.contains(&"joints") {
            kinds_of_joints(&doc.model)
        } else {
            BTreeMap::new()
        };
        let (owners, _) = doc.assemblies.owners();
        let mut names = doc.names.resolver();
        let mut profiles: BTreeMap<ElementId, Profile> = BTreeMap::new();
        for (id, element) in doc.model.elements() {
            let colour = names.seen_colour(&element.attributes, &self.materials);
            let number = doc.number(PRODUCTION, id);
            let mut profile = Profile::of(element, colour, number, keys.get(&id).cloned());
            profile.joints = joints.remove(&id).unwrap_or_default();
            profile.assembly = owners.get(&id).copied();
            profile.field = field.and_then(|key| doc.own_values(id, element).remove(key));
            profiles.insert(id, profile);
        }
        let chosen: Vec<&Profile> = refs.iter().filter_map(|id| profiles.get(id)).collect();
        let mut next = (*self.selection).clone();
        next.extend(refs.iter().copied());
        for (id, profile) in &profiles {
            let is_same = |r: &&&Profile| {
                let (own, other) = (profile.field.as_deref(), r.field.as_deref());
                crate::storey_names::is_same(own.unwrap_or_default(), other.unwrap_or_default())
            };
            if (chosen.iter().filter(is_same)).any(|r| profile.alike(r, &by)) {
                next.insert(*id);
            }
        }
        let mut outcome = Outcome::default();
        if next != *self.selection {
            outcome.changed = next
                .symmetric_difference(&self.selection)
                .map(|id| ObjectRef::Element(id.0))
                .collect();
            self.selection.change_to(next);
            self.selection_changed();
        }
        outcome.value = json!({ "selected": self.selection.len() });
        Ok(outcome)
    }
}

/// The kinds of joint each element has, and whether it is the first that the joint names: the timber with the tenon is not
/// like the one with the mortise.
fn kinds_of_joints(model: &Model) -> BTreeMap<ElementId, BTreeSet<(&'static str, bool)>> {
    let mut all: BTreeMap<_, BTreeSet<_>> = BTreeMap::new();
    for joint in model.joints().filter(|joint| joint.enabled) {
        let kind = describe(model, &joint.params).command;
        let named = joint.params.elements();
        let has_roles = !matches!(
            joint.params,
            JointParams::Drilling(_) | JointParams::Fastener(_)
        );
        for id in joint.elements() {
            let piece = joint.pieces.iter().find(|further| further.id == id);
            let own = piece.map_or(id, |further| further.of);
            let is_first = has_roles && named.first() == Some(&own);
            all.entry(id).or_default().insert((kind, is_first));
        }
    }
    all
}
