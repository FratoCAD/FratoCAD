//! Carries the session's scene over into the 3D view.

use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;

use frato_command::{CommandError, CommandHost, Language};
use frato_geom::DVec3;
use frato_session::{AidKind, Look, Scene as Drawn, SceneAid, Session};
use frato_ui::Marks;
use frato_viewport::{
    Aid, AidColor, AidId, AidShape, Caption, Dimension, Highlight, LineStyle, Marker, Material,
    Part, Scene, SceneItem, millimetres,
};

use crate::quiet;

const STEEL: [f32; 3] = [0.62, 0.66, 0.70];
/// Magenta: neither wood nor steel, nor what marks a selection, a partner or a finding.
const FASTENERS: [u8; 3] = [200, 20, 140];
/// The edges of roofs, as roof tiles.
const TILE: [u8; 3] = [190, 90, 50];

/// What the view shows for a material: the pattern and the colour, from the list of materials. Large flat parts
/// of wood are made of boards.
fn look_of(look: Look, size: Option<DVec3>) -> (Material, [f32; 3]) {
    let is_sheet = size.is_some_and(|size| {
        let mut sides = size.to_array();
        sides.sort_by(f64::total_cmp);
        let [thin, middle, _] = sides;
        middle >= 300.0 && middle >= 8.0 * thin
    });
    if look.pattern == Material::Timber && is_sheet {
        return (Material::Planks, look.colour);
    }
    (look.pattern, look.colour)
}

/// Carries everything over into a view that shows the content `shown` of the same session, see [`Drawn::content`]. After
/// a mere choice that is little. True as [`carry_over`] says.
pub fn carry(drawn: &Drawn, shown: Option<u64>, scene: &mut Scene) -> bool {
    if shown == Some(drawn.content) {
        for item in drawn.items.iter().chain(&drawn.blanks) {
            scene.set_selected(item.id, item.selected);
        }
        carry_rows(drawn, scene);
        return false;
    }
    let is_painted = carry_over(drawn, scene);
    carry_plans(drawn, scene);
    carry_outlines(drawn, scene);
    carry_rows(drawn, scene);
    is_painted
}

/// Changes only what differs, so that a click in a large drawing does not copy it. True if a new
/// element has a colour or one that was there before was given another.
pub fn carry_over(drawn: &Drawn, scene: &mut Scene) -> bool {
    carry_fasteners(drawn, scene);
    carry_aids(drawn, scene);
    let items = || {
        let blanks = drawn.blanks.iter().map(|item| (item, true));
        drawn.items.iter().map(|item| (item, false)).chain(blanks)
    };
    let ids: HashSet<u64> = items().map(|(item, _)| item.id).collect();
    let gone: Vec<u64> = scene
        .entries()
        .iter()
        .map(|entry| entry.item.id)
        .filter(|id| !ids.contains(id))
        .collect();
    if gone.len() > 64 && gone.len() * 2 > scene.len() {
        scene.clear();
    } else {
        for id in gone {
            scene.remove(id);
        }
    }
    let mut is_painted = false;
    for (item, unfinished) in items() {
        let known = scene.entry(item.id);
        let old = known.filter(|old| Arc::ptr_eq(&old.item.mesh, &item.mesh));
        let bounds = match old {
            Some(old) => old.local_bounds().copied(),
            None => item.mesh.bounds(),
        };
        let (material, color) = look_of(item.look, bounds.map(|bounds| bounds.size()));
        let paint = item
            .paint
            .map(|rgb| rgb.map(|part| f32::from(part) / 255.0));
        is_painted |= paint.is_some() && known.is_none_or(|known| known.item.paint != paint);
        let paint = paint.or_else(|| quiet::of(color));
        let same = old.is_some_and(|old| {
            let old = &old.item;
            let looks_same = old.color == color && old.material == material && old.paint == paint;
            old.frame == item.frame
                && looks_same
                && old.filling == item.look.filling
                && old.unfinished == unfinished
        });
        if !same {
            let mesh = Arc::clone(&item.mesh);
            scene.insert(SceneItem {
                material,
                filling: item.look.filling,
                paint,
                unfinished,
                ..SceneItem::new(item.id, mesh, item.frame, color)
            });
        }
        if scene.get(item.id).map(|old| old.selected) != Some(item.selected) {
            scene.set_selected(item.id, item.selected);
        }
    }
    let captions = drawn.labels.iter().map(|own| Caption {
        at: own.place,
        reach: own.reach,
        text: own.text.clone(),
        only_with: own.only_selected.then_some(own.element),
    });
    let captions: Vec<Caption> = captions.collect();
    if captions != scene.captions() {
        scene.set_captions(captions);
    }
    is_painted
}

/// Lays the plan of the command line under the model.
pub fn lay_plan(
    session: &mut Session,
    plan: Option<&std::path::Path>,
    height: f64,
) -> Result<(), CommandError> {
    let Some(plan) = plan else {
        return Ok(());
    };
    let path = std::path::absolute(plan).unwrap_or_else(|_| plan.to_path_buf());
    let params = serde_json::json!({ "path": path, "height": height });
    session.execute("file.import_dxf", &params).map(|_| ())
}

/// The plans under the model as aids of the viewport: one for each layer and colour, locked, so
/// that they give points to snap to but cannot be picked, and one for the texts of each layer.
/// What is the same stays as it is.
pub fn carry_plans(drawn: &Drawn, scene: &mut Scene) {
    let wanted: Vec<_> = drawn
        .plans
        .iter()
        .flat_map(|plan| plan.groups.iter())
        .collect();
    let texts: Vec<_> = drawn
        .plans
        .iter()
        .flat_map(|plan| plan.texts.iter())
        .collect();
    let is_plan = |id: u64| id >= PLAN_AIDS;
    let old: Vec<u64> = scene
        .aids()
        .map(|aid| aid.id)
        .filter(|id| is_plan(*id))
        .collect();
    for id in old {
        if !wanted.iter().any(|group| group.aid == id) && !texts.iter().any(|group| group.aid == id)
        {
            scene.remove_aid(id);
        }
    }
    for group in wanted {
        let same = scene.aid(group.aid).is_some_and(|aid| {
            aid.color == AidColor::Layer(group.colour)
                && matches!(&aid.shape, AidShape::Plan(lines) if Arc::ptr_eq(lines, &group.lines))
        });
        if !same {
            scene.insert_aid(Aid {
                color: AidColor::Layer(group.colour),
                locked: true,
                ..Aid::new(group.aid, AidShape::Plan(Arc::clone(&group.lines)))
            });
        }
    }
    for group in texts {
        let same = scene.aid(group.aid).is_some_and(|aid| {
            aid.color == AidColor::Layer(group.colour)
                && matches!(&aid.shape, AidShape::Texts(texts) if Arc::ptr_eq(texts, &group.texts))
        });
        if !same {
            scene.insert_aid(Aid {
                color: AidColor::Layer(group.colour),
                locked: true,
                ..Aid::new(group.aid, AidShape::Texts(Arc::clone(&group.texts)))
            });
        }
    }
}

/// The edges of roofs without timbers, which show nothing else, and how windows open. Elsewhere the timbers lead to the
/// roof, and an edge would only catch their clicks.
pub fn carry_outlines(drawn: &Drawn, scene: &mut Scene) {
    for (id, outline) in (OUTLINE_AIDS..ROWS_AID).zip(&drawn.outlines) {
        if !outline.is_drawn {
            scene.remove_aid(id);
            continue;
        }
        let shape = AidShape::Polyline {
            points: outline.corners.clone(),
            closed: true,
        };
        if scene.aid(id).is_none_or(|old| old.shape != shape) {
            scene.insert_aid(Aid {
                style: LineStyle::Solid,
                color: AidColor::Layer(TILE),
                ..Aid::new(id, shape)
            });
        }
    }
    let count = u64::try_from(drawn.outlines.len()).unwrap_or(u64::MAX);
    remove_aids(scene, OUTLINE_AIDS.saturating_add(count)..ROWS_AID);
}

/// The fasteners of sheets, all under one number.
pub fn carry_rows(drawn: &Drawn, scene: &mut Scene) {
    if drawn.sheathing.is_empty() {
        if scene.aid(ROWS_AID).is_some() {
            scene.remove_aid(ROWS_AID);
        }
        return;
    }
    let is_there = scene.aid(ROWS_AID).is_some_and(
        |old| matches!(&old.shape, AidShape::Strokes(lines) if Arc::ptr_eq(lines, &drawn.sheathing)),
    );
    if !is_there {
        scene.insert_aid(Aid {
            color: AidColor::Layer(FASTENERS),
            locked: true,
            ..Aid::new(ROWS_AID, AidShape::Strokes(Arc::clone(&drawn.sheathing)))
        });
    }
}

fn remove_aids(scene: &mut Scene, ids: Range<AidId>) {
    let gone: Vec<AidId> = scene.aids().map(|aid| aid.id).collect();
    for id in gone.into_iter().filter(|id| ids.contains(id)) {
        scene.remove_aid(id);
    }
}

/// The construction, such as a roof, behind something the view calls an aid.
pub fn construction_of(drawn: &Drawn, id: AidId) -> Option<u64> {
    let place = id.checked_sub(OUTLINE_AIDS)?;
    let outline = drawn.outlines.get(usize::try_from(place).ok()?)?;
    Some(outline.construction)
}

/// Nothing to look at yet: neither timbers nor a roof nor a plan under them. Aids alone do not
/// count, or the first line one draws would move the view.
pub fn is_blank(scene: &Scene) -> bool {
    scene.is_empty() && !scene.aids().any(|aid| aid.id >= OUTLINE_AIDS)
}

/// Whether plans are all that the drawing holds: no timbers, also none that are hidden or still being
/// built, and no roof.
pub fn is_plan_only(session: &Session, drawn: &Drawn) -> bool {
    !drawn.plans.is_empty() && drawn.outlines.is_empty() && session.elements().is_empty()
}

/// The edges of roofs and the like have numbers from here on; those of construction aids are small.
const OUTLINE_AIDS: u64 = 1 << 39;
/// The rows of fasteners on sheets.
const ROWS_AID: u64 = PLAN_AIDS - 1;
/// The plans' aids have numbers from here on.
const PLAN_AIDS: u64 = 1 << 40;

/// A bolt or plate has no id of its own. It gets its place in the list, and its joint as the owner.
fn carry_fasteners(drawn: &Drawn, scene: &mut Scene) {
    let mut count = 0;
    for (id, item) in (0..).zip(&drawn.fasteners) {
        count = id + 1;
        let same = scene.part(id).is_some_and(|old| {
            old.owner == item.joint && Arc::ptr_eq(&old.mesh, &item.mesh) && old.frame == item.frame
        });
        if !same {
            let mesh = Arc::clone(&item.mesh);
            scene.insert_part(Part::new(id, item.joint, mesh, item.frame, STEEL));
        }
    }
    let gone: Vec<u64> = scene.parts().map(|part| part.id).collect();
    for id in gone.into_iter().filter(|id| *id >= count) {
        scene.remove_part(id);
    }
}

/// The axes of one grid share the id of the aid, so the view counts the pieces and
/// [`aid_of`] leads back.
fn carry_aids(drawn: &Drawn, scene: &mut Scene) {
    let mut count = 0;
    for (id, aid) in (0..).zip(&drawn.aids) {
        count = id + 1;
        let Some(shape) = shape(aid) else {
            scene.remove_aid(id);
            continue;
        };
        if scene.aid(id).is_none_or(|old| old.shape != shape) {
            scene.insert_aid(Aid::new(id, shape));
        }
    }
    remove_aids(scene, count..OUTLINE_AIDS);
}

fn shape(aid: &SceneAid) -> Option<AidShape> {
    let point = |index: usize| -> Option<DVec3> { aid.points.get(index).copied() };
    Some(match aid.kind {
        AidKind::Line if aid.endless => AidShape::Endless {
            point: point(0)?,
            direction: point(1)? - point(0)?,
        },
        AidKind::Line => AidShape::Line {
            a: point(0)?,
            b: point(1)?,
        },
        AidKind::Point => AidShape::Point(point(0)?),
        AidKind::Rectangle => AidShape::Polyline {
            points: aid.points.clone(),
            closed: true,
        },
        AidKind::GridAxis => AidShape::Axis {
            a: point(0)?,
            b: point(1)?,
            name: aid.label.clone(),
        },
    })
}

/// The construction aid behind something the view calls an aid.
pub fn aid_of(drawn: &Drawn, id: AidId) -> Option<u64> {
    let aid = drawn.aids.get(usize::try_from(id).ok()?)?;
    Some(aid.id)
}

/// The kept dimensions, each piece a line of its own with the number of the whole. The chosen ones stand out.
fn dimensions(marks: &Marks, drawn: &Drawn) -> Vec<Dimension> {
    let language = match marks.language {
        Language::English => frato_viewport::Language::English,
        Language::German => frato_viewport::Language::German,
    };
    let own = drawn.dimensions.iter().flat_map(|own| {
        let is_selected = marks.aids.contains(&own.id);
        own.pieces.iter().map(move |piece| {
            let [a, b] = piece.points;
            let written = |value: Option<f64>| {
                value.map_or_else(String::new, |value| millimetres(value, language))
            };
            Dimension {
                line: Some(piece.line),
                text: written(piece.distance),
                sum: written(piece.sum),
                is_selected,
                ..Dimension::new(own.id, a, b, language)
            }
        })
    });
    own.collect()
}

/// Marks what the window points to.
pub fn mark(marks: &Marks, drawn: &Drawn, scene: &mut Scene) {
    let bolts: Vec<(u64, bool)> = scene
        .parts()
        .map(|part| (part.id, Some(part.owner) == marks.joint))
        .collect();
    for (id, selected) in bolts {
        if scene.part(id).is_some_and(|part| part.selected != selected) {
            scene.update_part(id, |part| part.selected = selected);
        }
    }
    let chosen = |id: &AidId| {
        let roof = construction_of(drawn, *id);
        aid_of(drawn, *id).is_some_and(|aid| marks.aids.contains(&aid))
            || roof.is_some() && roof == marks.construction
    };
    let aids: Vec<AidId> = scene.aids().map(|aid| aid.id).filter(chosen).collect();
    scene.select_aids(&aids);
    scene.clear_highlights();
    for id in &marks.found {
        scene.set_highlight(*id, Some(Highlight::Finding));
    }
    let markers = marks.spots.iter().map(|spot| Marker {
        id: u64::try_from(spot.number).unwrap_or(u64::MAX),
        at: spot.place,
        text: spot.number.to_string(),
        kind: Highlight::Finding,
    });
    // Nothing happens at a click on one of these.
    let tags = marks.tags.iter().zip((0..=u64::MAX).rev());
    let tags = tags.map(|(tag, id)| Marker {
        id,
        at: tag.place,
        text: tag.text.clone(),
        kind: Highlight::Partner,
    });
    scene.set_dimensions(dimensions(marks, drawn));
    scene.set_markers(markers.chain(tags).collect());
    for id in &marks.partners {
        scene.set_highlight(*id, Some(Highlight::Partner));
    }
    // Only visible elements have a scene item. The session keeps the real choice throughout.
    if let Some(ids) = &marks.preview {
        scene.clear_selection();
        for &id in ids.iter() {
            scene.set_highlight(id, Some(Highlight::Preview));
        }
    } else {
        for item in &drawn.items {
            scene.set_selected(item.id, item.selected);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use frato_command::CommandHost;
    use frato_session::{Filling, KernelGeometry, Session};
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn bolts_and_aids_lead_back_to_the_model_when_others_go() {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let mut run = |id: &str, params: Value| {
            session.execute(id, &params).unwrap();
            session.wait_idle();
            session.scene()
        };
        // Two crossing beams with a bolt through each half of the crossing.
        for (start, end) in [
            ([0, 0, 0], [1000, 0, 0]),
            ([500, -500, 200], [500, 500, 200]),
        ] {
            run(
                "beam.create",
                json!({"start": start, "end": end, "width": 200, "height": 200}),
            );
        }
        for x in [450, 550] {
            run(
                "fastener.create",
                json!({"start": [x, 0, 400], "end": [x, 0, -100]}),
            );
        }
        run("aid.line", json!({"from": [0, 0, 0], "to": [0, 900, 0]}));
        // Two axes each way: four lines, one aid.
        let drawn = run(
            "aid.grid",
            json!({"x_distances": "4000", "y_distances": "5000"}),
        );
        let axes = drawn.aids.len() - 1;
        let grid = drawn.aids[1].id;
        let mut scene = Scene::new();
        carry_over(&drawn, &mut scene);
        let owners = |scene: &Scene| scene.parts().map(|part| part.owner).collect::<Vec<_>>();
        let joints: Vec<u64> = drawn.fasteners.iter().map(|item| item.joint).collect();
        assert_eq!(owners(&scene), joints);
        assert_eq!(scene.get(2).unwrap().filling, Filling::Timber);
        assert!(joints.len() > 1 && joints[0] != joints[joints.len() - 1]);

        run("joint.delete", json!({"joint": joints[0]}));
        let drawn = run("aid.delete", json!({"aid": drawn.aids[0].id}));
        carry_over(&drawn, &mut scene);
        let kept = joints[joints.len() - 1];
        let left = joints.iter().filter(|joint| **joint == kept).count();
        assert_eq!(owners(&scene), vec![kept; left]);
        // The view counts the pieces anew, so each of them now is another one.
        let mut fresh = Scene::new();
        carry_over(&drawn, &mut fresh);
        let shapes = |scene: &Scene| {
            let aids = scene.aids().map(|aid| aid.shape.clone());
            aids.collect::<Vec<_>>()
        };
        assert_eq!(shapes(&scene), shapes(&fresh));
        assert_eq!(scene.aids().count(), axes);
        let marks = Marks {
            joint: Some(kept),
            aids: vec![grid],
            partners: vec![2],
            ..Marks::default()
        };
        mark(&marks, &drawn, &mut scene);
        assert!(scene.parts().all(|part| part.selected));
        assert!(scene.aids().all(|aid| aid.selected), "all axes are one aid");
        assert_eq!(scene.get(2).unwrap().highlight, Some(Highlight::Partner));
        mark(&Marks::default(), &drawn, &mut scene);
        assert!(!scene.parts().any(|part| part.selected));
        assert_eq!(scene.get(2).unwrap().highlight, None);
    }

    /// Red is `#ff0000`: 1, 0 and 0. A colour is news on a new part and on one that was there,
    /// not when the part only changes its shape.
    #[test]
    fn a_colour_reaches_a_part_that_is_drawn_already_and_goes_again() {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let mut run = |id: &str, params: Value| {
            session.execute(id, &params).unwrap();
            session.wait_idle();
            session.scene()
        };
        let beam = |y: i32, colour: &str| json!({"start": [0, y, 0], "end": [900, y, 0], "colour": colour});
        let give = |colour: &str| json!({"elements": [1], "colour": colour});
        let mut scene = Scene::new();
        // The quiet one of its material.
        let quiet = crate::quiet::of(frato_session::Materials::default().look("").colour);
        for (id, params, is_news, colours) in [
            ("beam.create", beam(0, ""), false, vec![quiet]),
            (
                "edit.attributes",
                give("#ff0000"),
                true,
                vec![Some([1.0, 0.0, 0.0])],
            ),
            (
                "modify.length",
                json!({"elements": [1], "end": "end", "by": 100}),
                false,
                vec![Some([1.0, 0.0, 0.0])],
            ),
            ("edit.attributes", give("ohne"), false, vec![quiet]),
            (
                "beam.create",
                beam(500, "#0000ff"),
                true,
                vec![quiet, Some([0.0, 0.0, 1.0])],
            ),
        ] {
            let drawn = run(id, params);
            assert_eq!(carry_over(&drawn, &mut scene), is_news, "{id} {colours:?}");
            let entries = scene.entries().iter();
            let paints: Vec<_> = entries.map(|entry| entry.item.paint).collect();
            assert_eq!(paints, colours);
        }
    }

    /// Until then its corners are those of the timber without its cuts.
    #[test]
    fn a_part_counts_as_finished_as_soon_as_its_solid_is_there() {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let beam = json!({"start": [0, 0, 0], "end": [900, 0, 0]});
        session.execute("beam.create", &beam).unwrap();
        session.wait_idle();
        let done = session.scene();
        let mut early = (*done).clone();
        early.blanks = std::mem::take(&mut early.items);
        let mut scene = Scene::new();
        carry_over(&early, &mut scene);
        let before = scene.entries()[0].item.unfinished;
        carry_over(&done, &mut scene);
        assert_eq!((before, scene.entries()[0].item.unfinished), (true, false));
    }

    /// What the view shows after each step is what a new view would show, also where only the choice was carried over.
    #[test]
    fn a_view_that_goes_along_shows_what_a_new_one_would() {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let beam = |y: i32| json!({"start": [0, y, 0], "end": [900, y, 0]});
        let (mut scene, mut shown) = (Scene::new(), None);
        for (id, params) in [
            ("beam.create", beam(0)),
            ("beam.create", beam(500)),
            ("edit.select", json!({"elements": [1]})),
            ("edit.select", json!({"elements": [2]})),
            // Two steps before the next picture: a change and a choice.
            ("modify.move", json!({"elements": [1], "by": [0, 0, 70]})),
            ("edit.select", json!({"mode": "all"})),
            ("edit.show", json!({"elements": [1], "mode": "hide"})),
            ("edit.select", json!({"mode": "none"})),
        ] {
            session.execute(id, &params).unwrap();
            session.wait_idle();
            if id == "modify.move" {
                continue;
            }
            let drawn = session.scene();
            let mut fresh = Scene::new();
            carry(&drawn, shown.replace(drawn.content), &mut scene);
            carry(&drawn, None, &mut fresh);
            let seen = |scene: &Scene| {
                let entries = scene.entries().iter().map(|entry| &entry.item);
                let mut all: Vec<_> = entries
                    .map(|item| (item.id, item.selected, item.frame))
                    .collect();
                all.sort_by_key(|(id, ..)| *id);
                all
            };
            assert_eq!(seen(&scene), seen(&fresh), "{id} {params}");
            // Preview the second beam alone, also while the first is chosen or hidden.
            if id == "edit.select" {
                let draft = Marks {
                    preview: Some(Arc::from([2])),
                    ..Marks::default()
                };
                mark(&draft, &drawn, &mut scene);
                assert!(scene.entries().iter().all(|e| !e.item.selected));
                assert_eq!(scene.get(2).unwrap().highlight, Some(Highlight::Preview));
                mark(&Marks::default(), &drawn, &mut scene);
                assert_eq!(seen(&scene), seen(&fresh));
                assert_eq!(scene.get(2).unwrap().highlight, None);
            }
        }
    }

    #[test]
    fn a_material_is_known_by_its_name_and_a_sheet_by_its_shape() {
        let beam = DVec3::new(4000.0, 80.0, 500.0);
        let sheet = DVec3::new(2500.0, 1250.0, 15.0);
        let table = frato_session::Materials::default();
        let cases = [
            ("", beam, Material::Timber),
            ("", sheet, Material::Planks),
            ("KVH-NSI", beam, Material::Timber),
            ("OSB/3", sheet, Material::Strands),
            ("GIPSFASERPLATTE", sheet, Material::Gypsum),
            ("GYPSUM FIBRE BOARD", sheet, Material::Gypsum),
            ("BS 11", beam, Material::Glued),
            ("GL24H", beam, Material::Glued),
            // Names that hold the name of something else.
            ("GLAS", sheet, Material::Plain),
            ("BRETTSPERRHOLZ", sheet, Material::Cross),
            ("BRETTSCHICHTHOLZ", beam, Material::Glued),
            ("SPERRHOLZ", sheet, Material::Veneer),
            ("STEINWOLLE", sheet, Material::Wool),
            ("BSTYP", beam, Material::Timber),
            ("STAHL S235", beam, Material::Plain),
        ];
        for (name, size, material) in cases {
            assert_eq!(look_of(table.look(name), Some(size)).0, material, "{name}");
        }
        let colour = |name| look_of(table.look(name), None).1;
        assert_eq!(colour("FERTIGTEIL X"), colour("FERTIGTEIL X"));
        assert_eq!(colour("C24"), colour(""), "both are softwood");
        assert_ne!(colour("STEINWOLLE"), colour("MAUERWERK"));
    }

    /// A gable roof has two surfaces and so two outlines. The aid beside it stays through all.
    #[test]
    fn the_edges_of_a_roof_lead_to_it_while_it_has_no_timbers() {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let mut scene = Scene::new();
        let mut run = |id: &str, params: Value| {
            session.execute(id, &params).unwrap();
            session.wait_idle();
            let drawn = session.scene();
            carry_over(&drawn, &mut scene);
            carry_plans(&drawn, &mut scene);
            carry_outlines(&drawn, &mut scene);
            let construction = drawn.outlines.first().map(|outline| outline.construction);
            let marks = Marks {
                construction,
                ..Marks::default()
            };
            mark(&marks, &drawn, &mut scene);
            let edges = scene.aids().filter(|aid| {
                let leads = construction_of(&drawn, aid.id);
                leads.is_some() && leads == construction && aid.selected
            });
            (edges.count(), scene.aids().count(), is_blank(&scene))
        };
        run("aid.line", json!({"from": [0, 0, 0], "to": [0, 900, 0]}));
        let corners = [[0, 0, 0], [6000, 0, 0], [6000, 4000, 0], [0, 4000, 0]];
        let roof = json!({"outline": corners, "height": 2500});
        // Its timbers lead to it, so its edges must not take their clicks.
        assert_eq!(run("roof.create", roof), (0, 1, false));
        let timbers = |on: bool| json!({ "timbers": on });
        assert_eq!(run("roof.frame", timbers(false)), (2, 3, false));
        assert_eq!(run("roof.frame", timbers(true)), (0, 1, false));
        assert_eq!(run("roof.frame", timbers(false)), (2, 3, false));
        assert_eq!(run("roof.delete", json!({"roof": 1})), (0, 1, true));
    }

    #[test]
    fn a_plan_is_something_to_look_at_and_an_aid_is_not() {
        let mut session = Session::new(Arc::new(KernelGeometry));
        let mut scene = Scene::new();
        let mut run = |id: &str, params: Value| {
            session.execute(id, &params).unwrap();
            let drawn = session.scene();
            carry_over(&drawn, &mut scene);
            carry_plans(&drawn, &mut scene);
            (is_blank(&scene), is_plan_only(&session, &drawn))
        };
        let grid = json!({"x_distances": "4000", "y_distances": "5000"});
        assert_eq!(run("aid.grid", grid), (true, false));
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("plan.dxf");
        let line = "0\nLINE\n8\n0\n10\n0\n20\n0\n11\n6000\n21\n0\n";
        let text = format!("0\nSECTION\n2\nENTITIES\n{line}0\nENDSEC\n0\nEOF\n");
        std::fs::write(&file, text).unwrap();
        let import = json!({"path": file});
        assert_eq!(run("file.import_dxf", import), (false, true));
        assert!(run("plan.edit", json!({"visible": false})).0);
        // The solid of the beam is not there yet, but the beam is.
        run("plan.edit", json!({"visible": true}));
        let beam = json!({"start": [0, 0, 0], "end": [1000, 0, 0]});
        assert_eq!(run("beam.create", beam), (false, false));
    }
}
