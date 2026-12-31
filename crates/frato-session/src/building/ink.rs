//! An alteration key is built from the strokes that actually reached this view.
//! Use the exact rings from the wall cut; the mesh has no say in jamb positions.
use frato_command::Message;
use frato_drawing::{Drawn, DrawnKind};
use frato_geom::{Areas, DVec2, DVec3};
use frato_timber::{ElementId, Section};
use std::collections::BTreeSet;

use super::Mark;
use crate::closed::{bodies, stretches};
use crate::doc::Doc;
use crate::ground_plan::Lie;
use crate::recipe::Recipe;
use crate::wall_plan::{direction, inward};

#[derive(Default)]
pub(crate) struct Ink {
    existing: bool,
    demolition: bool,
    new: bool,
    pub lines: Vec<Drawn>,
    pub notes: Vec<Message>,
}

impl Ink {
    pub fn legend(&self, german: bool) -> Option<String> {
        let mut words = Vec::new();
        if self.existing {
            words.push(if german {
                "Bestand: grau, schräg"
            } else {
                "Existing: grey, diagonal"
            });
        }
        if self.demolition {
            words.push(if german {
                "Abbruch: gelb, gestrichelt"
            } else {
                "Demolition: yellow, dashed"
            });
        }
        if self.new {
            words.push(if german {
                "Neubau: rot, gekreuzt"
            } else {
                "New: red, cross-hatched"
            });
        }
        // The layout of a joint sheet combines sentences, not whole paragraphs.
        (!words.is_empty()).then(|| format!("{}.", words.join(". ")))
    }

    pub fn outline(&mut self, mark: Option<Mark>, points: Vec<DVec3>) {
        if points.len() < 2 {
            return;
        }
        let kind = match mark {
            Some(Mark::Existing) => {
                self.existing = true;
                DrawnKind::Existing
            }
            Some(Mark::Demolished) => {
                self.demolition = true;
                DrawnKind::Demolished
            }
            None => {
                self.new = true;
                DrawnKind::NewWork
            }
        };
        self.lines.push(Drawn { kind, points });
    }

    pub fn face(&mut self, mark: Option<Mark>, area: &Areas, world: impl Fn(DVec2) -> DVec3) {
        let Some((low, high)) = area.bounds() else {
            return;
        };
        for ring in area.rings() {
            let first = ring.first().copied();
            self.outline(mark, ring.into_iter().chain(first).map(&world).collect());
        }
        // Centre a stroke even on a narrow post. Limit the count for a very long wall.
        let middle = low.midpoint(high);
        let half = (high - low).length() / 2.;
        let spacing = 140_f64.max(half / 256.);
        let steps = (half / spacing).ceil() as i32;
        for sign in [1., -1.] {
            if mark.is_some() && sign < 0. {
                break;
            }
            let way = DVec2::new(1., sign).normalize();
            for i in -steps..=steps {
                let at = middle + way.perp() * (f64::from(i) * spacing);
                for (from, to) in stretches(area, at, way) {
                    if to - from > 0.1 {
                        self.outline(mark, vec![world(at + way * from), world(at + way * to)]);
                    }
                }
            }
        }
    }

    pub fn walls(&mut self, doc: &Doc, ids: &BTreeSet<ElementId>, cut: f64, level: f64) {
        let lift = |p: DVec2| p.extend(level);
        for c in doc.constructions.iter() {
            let Recipe::Walls(plan) = &c.recipe else {
                continue;
            };
            let here: BTreeSet<_> = c
                .parts()
                .filter_map(|(n, id)| ids.contains(&id).then_some(n))
                .collect();
            for body in bodies(&plan.set) {
                let wall = body.wall();
                if !here.contains(&wall.id.0) {
                    continue;
                }
                let mark = doc.building.mark("wall", wall.id.0);
                self.face(mark, &body.cut_at(wall.base + cut), lift);
                if mark != Some(Mark::Existing) {
                    continue;
                }
                let way = direction(wall);
                let across = inward(wall) * wall.thickness();
                for opening in plan.set.openings.iter().filter(|o| o.wall == wall.id) {
                    if doc.building.mark("opening", opening.id.0).is_some()
                        || cut <= opening.sill
                        || cut >= opening.sill + opening.height
                    {
                        continue;
                    }
                    let a = wall.start + way * opening.position;
                    let b = a + way * opening.width;
                    let ring = [a, b, b + across, a + across];
                    self.face(Some(Mark::Demolished), &Areas::of([ring.as_slice()]), lift);
                }
            }
        }
    }

    pub fn posts(
        &mut self,
        session: &crate::session::Session,
        ids: &BTreeSet<ElementId>,
        level: f64,
    ) {
        let doc = session.history.state();
        let owners = doc.constructions.owners();
        let marks = doc.part_marks();
        let bought = doc.bought();
        for &id in ids {
            if owners.contains_key(&id) || !doc.is_built(id, &bought) {
                continue;
            }
            let Some(post) = doc.model.element(id) else {
                continue;
            };
            if post.frame.x().z.abs() < 0.999_847
                || post.section().is_none()
                || !post
                    .bounds()
                    .is_some_and(|b| b.min.z < level && level < b.max.z)
            {
                continue;
            }
            let lie = Lie::to(post.frame.y().truncate().normalize_or(DVec2::X));
            let section = crate::permit::section_at(session, id, post, level, lie.right, lie.up);
            match section {
                Err(note) => self.notes.push(note),
                Ok(None) => (),
                Ok(Some(cut)) => {
                    let ring = if let Some(Section::Round { diameter }) = post.section() {
                        (0..48)
                            .map(|i| {
                                cut.axis
                                    + DVec2::from_angle(f64::from(i) * std::f64::consts::TAU / 48.)
                                        * (diameter / 2.)
                            })
                            .collect()
                    } else {
                        crate::closed::block((cut.left.x, cut.right.x), (cut.bottom, cut.top))
                            .to_vec()
                    };
                    self.face(
                        marks.get(&id).copied(),
                        &Areas::of([ring.as_slice()]),
                        |p| lie.world(p).extend(level),
                    );
                }
            }
        }
    }
}
