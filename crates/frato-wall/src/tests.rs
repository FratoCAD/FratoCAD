//! Tests with values derived by hand. The derivation stands in the comment above each case.
//!
//! The standard wall used below is 5000 long and 2500 high, with the default rules: studs
//! 60 x 160 at 625 from the wall start, one bottom plate and two top plates of 60. So the studs
//! stand between z = 60 and z = 2500 - 2 * 60 = 2380 and are 2320 long.

use frato_geom::{DVec2, DVec3};

use crate::edge::Foot;
use crate::*;

mod details;
mod drawn;
mod elements;
mod oblique;

const W1: WallId = WallId(1);
const W2: WallId = WallId(2);

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn framing_wall(id: WallId, from: (f64, f64), to: (f64, f64), side: Side) -> Wall {
    Wall::new(
        id,
        DVec2::new(from.0, from.1),
        DVec2::new(to.0, to.1),
        2500.0,
        side,
        vec![Layer::framing(160.0)],
    )
}

fn one(wall: Wall, openings: Vec<Opening>) -> WallSet {
    WallSet {
        walls: vec![wall],
        openings,
        ..WallSet::default()
    }
}

/// The box a member fills in the world.
fn world_box(m: &Member) -> (DVec3, DVec3) {
    let mut low = DVec3::splat(f64::INFINITY);
    let mut high = DVec3::splat(f64::NEG_INFINITY);
    for x in [0.0, m.length] {
        for y in [0.0, m.section.width] {
            for z in [0.0, m.section.height] {
                let p = m.frame.point_to_world(DVec3::new(x, y, z));
                low = low.min(p);
                high = high.max(p);
            }
        }
    }
    (low, high)
}

fn member<'a>(out: &'a WallOutput, key: &str) -> &'a Member {
    out.member(key).unwrap_or_else(|| panic!("no member {key}"))
}

/// The extent along the wall and in height as `[u0, u1, h0, h1]`.
fn extent(out: &WallOutput, key: &str) -> [f64; 4] {
    let m = member(out, key);
    [m.wall_min.x, m.wall_max.x, m.wall_min.z, m.wall_max.z]
}

fn assert_extent(out: &WallOutput, key: &str, expected: [f64; 4]) {
    let got = extent(out, key);
    assert!(
        got.iter().zip(expected).all(|(a, b)| close(*a, b)),
        "{key}: {got:?} instead of {expected:?}"
    );
}

fn count(out: &WallOutput, role: MemberRole) -> usize {
    out.members.iter().filter(|m| m.role == role).count()
}

fn overlap(a: (DVec3, DVec3), b: (DVec3, DVec3)) -> bool {
    let eps = 1e-6;
    a.0.x < b.1.x - eps
        && b.0.x < a.1.x - eps
        && a.0.y < b.1.y - eps
        && b.0.y < a.1.y - eps
        && a.0.z < b.1.z - eps
        && b.0.z < a.1.z - eps
}

/// Every member and panel as a box in the world, for tests of the whole.
fn all_boxes(set: &WallSet, out: &WallOutput) -> Vec<(String, (DVec3, DVec3))> {
    let mut boxes: Vec<(String, (DVec3, DVec3))> = out
        .members
        .iter()
        .map(|m| (m.key.clone(), world_box(m)))
        .collect();
    for panel in &out.panels {
        let Some(wall) = set.walls.iter().find(|w| w.id == panel.wall) else {
            continue;
        };
        let geo = crate::place::WallGeo::new(wall).unwrap();
        let (a, b) = (geo.world(panel.wall_min), geo.world(panel.wall_max));
        boxes.push((panel.key.clone(), (a.min(b), a.max(b))));
    }
    boxes
}

fn assert_nothing_overlaps(set: &WallSet, out: &WallOutput) {
    let boxes = all_boxes(set, out);
    for (i, a) in boxes.iter().enumerate() {
        for b in boxes.iter().skip(i + 1) {
            assert!(!overlap(a.1, b.1), "{} overlaps {}", a.0, b.0);
        }
    }
}

// A plain wall. Studs: end studs at 0..60 and 4940..5000; grid axes at k * 625, k = 1..7 (axis
// 5000 lies inside the end stud and axis 0 as well), so 9 studs of 2320 each. Plates: one bottom
// and two top plates of 5000. Timber: 3 * 5000 + 9 * 2320 = 35880. The clear gaps are 535 next
// to the end studs and 565 between grid studs, none above 625. Both sides of the base line give
// the same wall, mirrored: the body lies at y from -160 to 0 on the right and 0 to 160 on the left.
#[test]
fn plain_wall() {
    for (side, y) in [(Side::Right, (-160.0, 0.0)), (Side::Left, (0.0, 160.0))] {
        let set = one(framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), side), vec![]);
        let out = build(&set).unwrap();
        assert_eq!(out.members.len(), 12);
        assert_eq!(count(&out, MemberRole::Stud), 7);
        assert_eq!(count(&out, MemberRole::EndStud), 2);
        assert_eq!(count(&out, MemberRole::BottomPlate), 1);
        assert_eq!(count(&out, MemberRole::TopPlate), 2);
        for k in 1..=7 {
            let axis = 625.0 * f64::from(k);
            assert_extent(
                &out,
                &format!("w1/l0/stud{k}"),
                [axis - 30.0, axis + 30.0, 60.0, 2380.0],
            );
        }
        assert_extent(&out, "w1/l0/end-stud-end", [4940.0, 5000.0, 60.0, 2380.0]);
        assert_extent(&out, "w1/l0/bottom-plate0", [0.0, 5000.0, 0.0, 60.0]);
        assert_extent(&out, "w1/l0/top-plate1", [0.0, 5000.0, 2380.0, 2440.0]);
        assert_extent(&out, "w1/l0/top-plate2", [0.0, 5000.0, 2440.0, 2500.0]);
        let stud = member(&out, "w1/l0/stud1");
        let (low, high) = world_box(stud);
        assert!(close(low.x, 595.0) && close(high.x, 655.0));
        assert!(close(low.y, y.0) && close(high.y, y.1));
        assert!(close(low.z, 60.0) && close(high.z, 2380.0));
        // Section: 60 along the wall, 160 across; length 2320.
        assert!(close(stud.section.width, 60.0) && close(stud.section.height, 160.0));
        assert!(close(stud.length, 2320.0));
        let sums = out.sums_of(W1).unwrap();
        assert!(close(sums.timber_length, 35880.0));
        assert!(close(sums.gross_area, 12.5e6) && close(sums.net_area, 12.5e6));
    }
}

// A window 1500 wide from x = 1000 to 2500, sill at 900, top at 2100. Beside it: jack studs at
// 940..1000 and 2500..2560 (60 each, from 60 up to 2100), kings at 880..940 and 2560..2620. The
// lintel of two 60 x 160 timbers on edge lies over jacks, 940..2560 (1620 long) and from 2100 to
// 2260; the sill timber lies flat at 840..900 between the jacks (1500 long). Grid axes: 625 is
// free (the king needs 880 - 50 - 30 = 800 at most); 1250 and 1875 lie inside the opening: short
// studs above (2260 to 2380 = 120) and below (60 to 840 = 780); 2500 lies over the right jack:
// only above; 3125, 3750, 4375 are free (above 2620 + 80). Below, the field from 1875 to the middle of the
// jack at 2530 would be 655 wide: the stud of the axis 2500 stands 50 beside the jack, 2390..2450.
// Members: 4 studs + 2 end + 2 kings + 2 jacks + 3 above + 3 below + 2 lintel + 1 sill + 3 plates = 22.
// Timber: plates 15000, 8 full studs 18560, jacks 2 * 2040, above 3 * 120, below 3 * 780,
// lintel 2 * 1620, sill 1500: 45080.
#[test]
fn window_on_grid_studs() {
    let window = Opening::window(OpeningId(1), W1, 1000.0, 1500.0, 1200.0, 900.0);
    let set = one(
        framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), Side::Left),
        vec![window],
    );
    let out = build(&set).unwrap();
    assert_eq!(out.members.len(), 22);
    assert_extent(&out, "w1/l0/o1/jack-left", [940.0, 1000.0, 60.0, 2100.0]);
    assert_extent(&out, "w1/l0/o1/jack-right", [2500.0, 2560.0, 60.0, 2100.0]);
    assert_extent(&out, "w1/l0/o1/king-left", [880.0, 940.0, 60.0, 2380.0]);
    assert_extent(&out, "w1/l0/o1/king-right", [2560.0, 2620.0, 60.0, 2380.0]);
    assert_extent(&out, "w1/l0/o1/lintel1", [940.0, 2560.0, 2100.0, 2260.0]);
    assert_extent(&out, "w1/l0/o1/sill", [1000.0, 2500.0, 840.0, 900.0]);
    for (key, axis, z) in [
        ("above2", 1250.0, (2260.0, 2380.0)),
        ("above3", 1875.0, (2260.0, 2380.0)),
        ("above4", 2500.0, (2260.0, 2380.0)),
        ("below2", 1250.0, (60.0, 840.0)),
        ("below3", 1875.0, (60.0, 840.0)),
        ("below4", 2420.0, (60.0, 840.0)),
    ] {
        assert_extent(
            &out,
            &format!("w1/l0/o1/{key}"),
            [axis - 30.0, axis + 30.0, z.0, z.1],
        );
    }
    for key in ["stud2", "stud3", "stud4"] {
        assert!(out.member(&format!("w1/l0/{key}")).is_none(), "{key}");
    }
    for key in ["stud1", "stud5", "stud6", "stud7"] {
        assert!(out.member(&format!("w1/l0/{key}")).is_some(), "{key}");
    }
    // The two lintel timbers stand at the outer faces of the layer: across 0..60 and 100..160.
    let second = member(&out, "w1/l0/o1/lintel2");
    assert!(close(second.wall_min.y, 100.0) && close(second.wall_max.y, 160.0));
    let sums = out.sums_of(W1).unwrap();
    assert!(close(sums.timber_length, 45080.0));
    assert!(close(sums.net_area, 12.5e6 - 1.8e6));
}

// The same window with other heights. The top plates begin at 2380, the bottom plate ends at 60. Over a
// lintel of 160 that begins at 2120 and under a sill timber that ends at 220 - 60 = 160 there are 100 left:
// studs of 100. Over an opening up to 2200 only 20 would be left and the lintel takes them, 180 high. Of
// two timbers that lie flat on each other, 2200 to 2320, the upper one takes the 60. A sill at 219 leaves
// 99, and the sill timber grows down to the plate. Sheets still meet at 1250 and 1875 over the window,
// where the timber runs up to the plates as before.
#[test]
fn a_rest_too_short_for_studs_goes_to_the_lintel_or_the_sill() {
    for (top, sill, on_edge, upper, lower, (above, below)) in [
        (2120.0, 220.0, true, (2120.0, 2280.0), 160.0, (3, 3)),
        (2200.0, 900.0, true, (2200.0, 2380.0), 840.0, (0, 3)),
        (2200.0, 219.0, false, (2260.0, 2380.0), 60.0, (0, 0)),
    ] {
        let mut wall = framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), Side::Left);
        wall.layers.push(Layer::panel("Sheathing", 15.0, "OSB"));
        wall.framing.lintel_on_edge = on_edge;
        let window = Opening::window(OpeningId(1), W1, 1000.0, 1500.0, top - sill, sill);
        let out = build(&one(wall, vec![window])).unwrap();
        let lintel = [940.0, 2560.0, upper.0, upper.1];
        assert_extent(&out, "w1/l0/o1/lintel2", lintel);
        assert_extent(&out, "w1/l0/o1/sill", [1000.0, 2500.0, lower, sill]);
        assert_eq!(count(&out, MemberRole::CrippleAbove), above, "{top}");
        assert_eq!(count(&out, MemberRole::CrippleBelow), below, "{sill}");
        let mut starts: Vec<f64> = out.panels.iter().map(|p| p.wall_min.x).collect();
        starts.dedup();
        assert_eq!(starts, [0.0, 1250.0, 1875.0, 3125.0, 3750.0]);
    }
}

// Lintel timbers of 60 x 160. In studs 160 deep two stand at the faces, 0..60 and 100..160. In studs 100
// deep one is left, in the middle: 20..80. Lying flat both are 100 wide instead of 160. For studs 40 deep
// even one is too wide.
#[test]
fn a_lintel_is_no_wider_than_the_studs() {
    for (depth, on_edge, expected) in [
        (160.0, true, Some((2, 0.0, 60.0))),
        (100.0, true, Some((1, 20.0, 80.0))),
        (100.0, false, Some((2, 0.0, 100.0))),
        (40.0, true, None),
    ] {
        let mut wall = framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), Side::Left);
        wall.layers = vec![Layer::framing(depth)];
        wall.framing.lintel_on_edge = on_edge;
        let door = Opening::door(OpeningId(1), W1, 1000.0, 900.0, 2000.0);
        let out = build(&one(wall, vec![door]));
        let Some((pieces, from, to)) = expected else {
            let refusal = WallError::LintelDoesNotFit {
                opening: OpeningId(1),
            };
            assert_eq!(out.unwrap_err(), refusal);
            continue;
        };
        let out = out.unwrap();
        assert_eq!(count(&out, MemberRole::Lintel), pieces, "{depth}");
        let first = member(&out, "w1/l0/o1/lintel1");
        let across = (first.wall_min.y, first.wall_max.y);
        assert!(close(across.0, from) && close(across.1, to), "{across:?}");
    }
}

// A door 900 wide from x = 1000 to 1900, 2100 high, down to the floor. The bottom plate is cut
// out: 0..1000 and 1900..5000 (1000 and 3100 long). Jacks 940..1000 and 1900..1960, kings 880..940
// and 1960..2020, lintel 940..1960 (1020 long). Axes 1250 and 1875 lie over the lintel: short
// studs above, none below. Free grid studs: 625 (below 800) and 2500 (above 2020 + 80 = 2100),
// 3125, 3750, 4375. Members: 5 + 2 end + 2 kings + 2 jacks + 2 above + 2 lintel + 2 bottom + 2 top
// = 19.
#[test]
fn door_cuts_the_bottom_plate() {
    let door = Opening::door(OpeningId(1), W1, 1000.0, 900.0, 2100.0);
    let set = one(
        framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), Side::Right),
        vec![door],
    );
    let out = build(&set).unwrap();
    assert_eq!(out.members.len(), 19);
    assert_extent(&out, "w1/l0/bottom-plate0", [0.0, 1000.0, 0.0, 60.0]);
    assert_extent(&out, "w1/l0/bottom-plate1", [1900.0, 5000.0, 0.0, 60.0]);
    assert_extent(&out, "w1/l0/o1/lintel1", [940.0, 1960.0, 2100.0, 2260.0]);
    assert_eq!(count(&out, MemberRole::CrippleAbove), 2);
    assert_eq!(count(&out, MemberRole::CrippleBelow), 0);
    assert_eq!(count(&out, MemberRole::Sill), 0);
    assert!(out.member("w1/l0/stud4").is_some() && out.member("w1/l0/stud2").is_none());
}

// Two walls meet in the corner of a room at P = (0, 0): wall 1 runs east from P with its body to
// the south, wall 2 comes from the north and ends in P with its body to the west. Layers from
// inside: lining 12.5, framing 160, sheathing 22; so t_in = 12.5, t_fr = 160, T = 194.5.
// Wall 1 runs through (it comes first), so its layers project beyond P by t_in = 12.5 (lining),
// t_in + t_fr = 172.5 (framing) and T = 194.5 (sheathing). Its plates are 172.5 + 5000 = 5172.5
// long, the end stud lies at u = -172.5..-112.5 and the nailing stud at -30..30.
// Wall 2 butts: lining ends at P, framing 12.5 beyond (4012.5 long plates, up to wall 1's framing
// face at y = -12.5), sheathing 172.5 beyond. Its end stud then lies at y -12.5..47.5 and
// x = -172.5..-12.5: it touches the framing of wall 1 at y = -12.5 and nothing overlaps.
#[test]
fn room_corner_of_two_walls() {
    let layers = || {
        vec![
            Layer::panel("Lining", 12.5, "GKF"),
            Layer::framing(160.0),
            Layer::panel("Sheathing", 22.0, "OSB"),
        ]
    };
    let mut wall1 = framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), Side::Right);
    wall1.layers = layers();
    let mut wall2 = framing_wall(W2, (0.0, 4000.0), (0.0, 0.0), Side::Right);
    wall2.layers = layers();
    let set = WallSet {
        walls: vec![wall1, wall2],
        ..WallSet::default()
    };
    let out = build(&set).unwrap();
    assert_eq!(out.junctions.len(), 1);
    let junction = out.junctions[0];
    assert_eq!(junction.kind, JunctionKind::Corner);
    assert_eq!((junction.runs_through, junction.butts), (W1, W2));
    assert!(junction.room_corner);

    assert_extent(&out, "w1/l1/bottom-plate0", [-172.5, 5000.0, 0.0, 60.0]);
    assert_extent(&out, "w1/l1/end-stud-start", [-172.5, -112.5, 60.0, 2380.0]);
    assert_extent(&out, "w1/l1/corner-stud-start", [-30.0, 30.0, 60.0, 2380.0]);
    assert_extent(&out, "w2/l1/bottom-plate0", [0.0, 4012.5, 0.0, 60.0]);
    assert_extent(&out, "w2/l1/end-stud-end", [3952.5, 4012.5, 60.0, 2380.0]);
    assert!(out.member("w2/l1/corner-stud-end").is_none());

    let (low, high) = world_box(member(&out, "w2/l1/end-stud-end"));
    assert!(close(low.x, -172.5) && close(high.x, -12.5));
    assert!(close(low.y, -12.5) && close(high.y, 47.5));

    let sheet_extent = |wall: u32, layer: usize| {
        let sheets: Vec<&Panel> = out
            .panels
            .iter()
            .filter(|p| p.wall == WallId(wall) && p.layer == layer)
            .collect();
        let first = sheets
            .iter()
            .map(|p| p.wall_min.x)
            .fold(f64::INFINITY, f64::min);
        let last = sheets
            .iter()
            .map(|p| p.wall_max.x)
            .fold(f64::NEG_INFINITY, f64::max);
        (first, last)
    };
    assert_eq!(sheet_extent(1, 0), (-12.5, 5000.0));
    assert_eq!(sheet_extent(1, 2), (-194.5, 5000.0));
    assert_eq!(sheet_extent(2, 0), (0.0, 4000.0));
    assert_eq!(sheet_extent(2, 2), (0.0, 4172.5));
    // Neither sheet has the length of the studs' layer: to the far face of
    // the other frame on wall 1, just past the lining on wall 2.
    for (id, length) in [(W1, 5172.5), (W2, 4012.5)] {
        let volume = out.sums_of(id).unwrap().framing_volume.unwrap();
        assert!(close(volume, length * 2500.0 * 160.0));
    }

    // The end of wall 2's bottom plate lies against the bottom plate of wall 1.
    let guest = out
        .members
        .iter()
        .position(|m| m.key == "w2/l1/bottom-plate0")
        .unwrap();
    let host = out
        .members
        .iter()
        .position(|m| m.key == "w1/l1/bottom-plate0")
        .unwrap();
    assert!(out.connections.iter().any(|c| c.guest == guest
        && c.host == host
        && c.kind == ConnectionKind::Butt
        && c.guest_end == MemberEnd::End));
    assert_nothing_overlaps(&set, &out);

    // Who runs through can be given.
    let mut swapped = set.clone();
    swapped.run_through.push(RunThrough {
        runs_through: W2,
        butts: W1,
    });
    let out = build(&swapped).unwrap();
    assert_extent(&out, "w2/l1/bottom-plate0", [0.0, 4172.5, 0.0, 60.0]);
    assert_extent(&out, "w1/l1/bottom-plate0", [-12.5, 5000.0, 0.0, 60.0]);
    assert_nothing_overlaps(&swapped, &out);
}

// Wall 2 starts on the base line of wall 1 at x = 2500 and runs north, away from the body of
// wall 1 (south). Its framing layer lies at depth 12.5..172.5 (lining 12.5 first), which on
// wall 1 is u = 2500 + 12.5 to 2500 + 172.5 = 2512.5..2672.5: two studs of 60 at its edges,
// 2512.5..2572.5 and 2612.5..2672.5. The grid stud at 2500 would stand 12.5 from the first one,
// closer than the clear 50, so it moves away to 2512.5 - 50 - 30 = 2432.5.
fn tee_walls() -> Vec<Wall> {
    let mut wall1 = framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), Side::Right);
    wall1.layers = vec![Layer::panel("Lining", 12.5, "GKF"), Layer::framing(160.0)];
    let mut wall2 = framing_wall(W2, (2500.0, 0.0), (2500.0, 3000.0), Side::Right);
    wall2.layers = wall1.layers.clone();
    vec![wall1, wall2]
}

#[test]
fn tee_gets_studs_behind_the_butting_wall() {
    let set = WallSet {
        walls: tee_walls(),
        ..WallSet::default()
    };
    let out = build(&set).unwrap();
    assert_eq!(out.junctions.len(), 1);
    assert_eq!(out.junctions[0].kind, JunctionKind::Tee);
    assert_extent(
        &out,
        "w1/l1/junction-stud2-a",
        [2482.5, 2542.5, 60.0, 2380.0],
    );
    assert_extent(
        &out,
        "w1/l1/junction-stud2-b",
        [2642.5, 2702.5, 60.0, 2380.0],
    );
    assert_extent(&out, "w1/l1/stud4", [2372.5, 2432.5, 60.0, 2380.0]);
    assert_extent(&out, "w2/l1/bottom-plate0", [0.0, 3000.0, 0.0, 60.0]);
    assert_nothing_overlaps(&set, &out);
}

// The host runs along the X axis, its body 172.5 thick (lining 12.5, studs 160) from y = 0 to 172.5. The
// guest ends at it at x = 2500, at y = 0 on the base line, in the body at 86, at the other face or 2.5 short of
// that. From above it is drawn down from y = 3000, body to the left of the page, so its framing stands on
// 2500 - 172.5 = 2327.5 to 2500 - 12.5 = 2487.5; it ends at the face y = 172.5 and is 3000 - 172.5 = 2827.5
// long wherever its line ends. From below it comes up from y = -3000, its framing on 2512.5 to 2672.5, and
// ends at y = 0 after 3000. The host gets studs of 60 at the edges of that.
#[test]
fn a_wall_that_ends_in_another_goes_up_to_its_face() {
    let layers = vec![Layer::panel("Lining", 12.5, "GKF"), Layer::framing(160.0)];
    for (from, length, studs) in [
        (3000.0, 2827.5, [2297.5, 2457.5]),
        (-3000.0, 3000.0, [2482.5, 2642.5]),
    ] {
        for to in [0.0, 86.0, 172.5, if from > 0.0 { 175.0 } else { -2.5 }] {
            let host = framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), Side::Left);
            let guest = framing_wall(W2, (2500.0, from), (2500.0, to), Side::Right);
            let set = WallSet {
                walls: [host, guest]
                    .into_iter()
                    .map(|wall| Wall {
                        layers: layers.clone(),
                        ..wall
                    })
                    .collect(),
                ..WallSet::default()
            };
            let out = build(&set).unwrap();
            assert_extent(&out, "w2/l1/bottom-plate0", [0.0, length, 0.0, 60.0]);
            let volume = out.sums_of(W2).unwrap().framing_volume.unwrap();
            assert!(close(volume, length * 2500.0 * 160.0));
            for (key, at) in ["a", "b"].iter().zip(studs) {
                let key = format!("w1/l1/junction-stud2-{key}");
                assert_extent(&out, &key, [at, at + 60.0, 60.0, 2380.0]);
            }
            assert_nothing_overlaps(&set, &out);
            assert!(ends_in(&set.walls[1], &set.walls[0], 5.0));
        }
    }
    // One that rises 4 on 3 covers 160 * 5 / 4 = 200 of the line, and the studs 30 more on each side.
    let host = framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), Side::Left);
    let guest = framing_wall(W2, (700.0, -2400.0), (2500.0, 0.0), Side::Right);
    let set = WallSet {
        walls: vec![host, guest],
        ..WallSet::default()
    };
    let out = build(&set).unwrap();
    let studs = ["a", "b"].map(|key| extent(&out, &format!("w1/l0/junction-stud2-{key}")));
    assert!(
        close(studs[0][0], 2470.0) && close(studs[1][1], 2730.0),
        "{studs:?}"
    );
}

// All walls are studs of 160 only, wall 1 lies along the X axis with its body from y = 0 to 160.
// - Four ends at (2500, 0): 1 and 2 go on in one line, 3 comes from below and 4 from above, its line on the
//   base line of the others. 4 loses the 160 of the body. 3 and 4 are in one line as well, so it is said
//   what was assumed. The same with wall 1 in one piece.
// - The same three with the partition drawn between them: 1 and 3 are one wall all the same.
// - Two walls back to back, and one that ends between them: at the one it reaches first, 160 before that.
// - The outer corner of a house, where 1 runs through to x = -160, and a wall flush with its outer face there.
// - The inner corner of an L-shaped house, where a partition of 100 begins at the corner: the corner stays
//   what it was, 2 begins 160 later, and the partition ends at wall 1.
// - Wall 1 ends at x = 2600, in wall 2 that begins at y = 100, in wall 1: like at a corner the first runs
//   through, and 2 begins at y = 160, 60 later. If it is said that 2 runs through, 1 ends at its face, x = 2500.
// - A window is where the partition ends: no studs in it, nor in the place of its own studs beside it.
#[test]
fn walls_meet_in_any_number_and_nothing_is_refused() {
    let w = |id: u32, from: (f64, f64), to: (f64, f64), side: Side| {
        framing_wall(WallId(id), from, to, side)
    };
    let (left, right) = (Side::Left, Side::Right);
    let o = (2500.0, 0.0);
    let through = w(1, (0.0, 0.0), (5000.0, 0.0), left);
    let from_below = |id| w(id, (2500.0, -3000.0), o, right);
    let from_above = |id| w(id, (2500.0, 3000.0), o, left);
    let mut partition = w(3, (0.0, 0.0), (0.0, -3000.0), left);
    partition.layers = vec![Layer::framing(100.0)];
    let crossed = vec![
        w(1, (0.0, 0.0), (2600.0, 0.0), left),
        w(2, (2500.0, 100.0), (2500.0, 3000.0), right),
    ];
    let several = Some(Doubt::SeveralEnds);
    let window = Opening::window(OpeningId(7), W1, 2000.0, 540.0, 1200.0, 900.0);
    type Case = (
        Vec<Wall>,
        Vec<Opening>,
        Option<RunThrough>,
        Vec<(u32, [f64; 2])>,
        Vec<(u32, u32, Option<Doubt>)>,
    );
    let cases: Vec<Case> = vec![
        (
            vec![
                w(1, (0.0, 0.0), o, left),
                w(2, o, (5000.0, 0.0), left),
                from_below(3),
                from_above(4),
            ],
            vec![],
            None,
            vec![(1, [0.0, 2500.0]), (3, [0.0, 3000.0]), (4, [0.0, 2840.0])],
            vec![(3, 2, several), (4, 2, several)],
        ),
        (
            vec![
                w(1, (0.0, 0.0), o, left),
                from_below(2),
                w(3, o, (5000.0, 0.0), left),
            ],
            vec![],
            None,
            vec![(1, [0.0, 2500.0]), (2, [0.0, 3000.0]), (3, [0.0, 2500.0])],
            vec![(2, 3, None)],
        ),
        (
            vec![
                through.clone(),
                w(2, (0.0, 160.0), (5000.0, 160.0), left),
                w(3, (2500.0, 3000.0), (2500.0, 160.0), left),
            ],
            vec![],
            None,
            vec![(1, [0.0, 5000.0]), (3, [0.0, 2680.0])],
            vec![(3, 2, None)],
        ),
        (
            vec![
                w(1, (0.0, 0.0), (5000.0, 0.0), right),
                w(2, (0.0, 0.0), (0.0, 5000.0), left),
                w(3, (-160.0, -3000.0), (-160.0, -160.0), right),
            ],
            vec![],
            None,
            vec![
                (1, [-160.0, 5000.0]),
                (2, [0.0, 5000.0]),
                (3, [0.0, 2840.0]),
            ],
            vec![(2, 1, None), (3, 1, None)],
        ),
        (
            vec![through.clone(), from_below(2), from_above(3)],
            vec![],
            None,
            vec![(1, [0.0, 5000.0]), (2, [0.0, 3000.0]), (3, [0.0, 2840.0])],
            vec![(2, 1, None), (3, 1, None)],
        ),
        (
            vec![
                through.clone(),
                w(2, (0.0, 0.0), (0.0, 5000.0), right),
                partition,
            ],
            vec![],
            None,
            vec![(1, [0.0, 5000.0]), (2, [160.0, 5000.0]), (3, [0.0, 3000.0])],
            vec![(2, 1, None), (3, 1, None)],
        ),
        (
            crossed.clone(),
            vec![],
            None,
            vec![(1, [0.0, 2600.0]), (2, [60.0, 2900.0])],
            vec![(2, 1, Some(Doubt::EndInEachOther))],
        ),
        (
            crossed,
            vec![],
            Some(RunThrough {
                runs_through: W2,
                butts: W1,
            }),
            vec![(1, [0.0, 2500.0]), (2, [0.0, 2900.0])],
            vec![(1, 2, None)],
        ),
        (
            vec![through, from_below(2)],
            vec![window],
            None,
            vec![(2, [0.0, 3000.0])],
            vec![(2, 1, Some(Doubt::AtOpening(OpeningId(7))))],
        ),
    ];
    for (walls, openings, rule, plates, junctions) in cases {
        let set = WallSet {
            walls,
            openings,
            run_through: rule.into_iter().collect(),
            ..WallSet::default()
        };
        let out = build(&set).unwrap();
        for (wall, [from, to]) in plates {
            let key = format!("w{wall}/l0/bottom-plate0");
            assert_extent(&out, &key, [from, to, 0.0, 60.0]);
        }
        let found = out.junctions.iter();
        let found: Vec<_> = found
            .map(|j| (j.butts.0, j.runs_through.0, j.doubt))
            .collect();
        assert_eq!(found, junctions);
        assert_nothing_overlaps(&set, &out);
    }
}

// A sheet layer of 12.5 over the framing of a window wall (window 1500..2500 wide 1000, 900..2100
// high; jacks at 1440..1500 and 2500..2560, kings 1380..1440 and 2560..2620). Studs that carry a
// joint over the whole height: axes 30, 625, 1250, 1410, 2590, 3125, 3750, 4375, 4970 and the
// short studs at 1875 (above and below the window). Sheets 1250 wide: the joint at 1250 lies on
// a stud, the next nominal one at 2500 has no support (the stud at 2500 is only above the window),
// so the joint goes to 1875; from there 1875 + 1250 = 3125 is a stud, then 3750. Sheets:
// 0..1250, 1250..1875, 1875..3125, 3125..3750, 3750..5000. The window cuts a notch of
// 375 x 1200 from the second, 625 x 1200 from the third sheet.
// Areas: 3125000, 625*2500 - 450000 = 1112500, 3125000 - 750000 = 2375000, 1562500, 3125000;
// together 11300000 = 5000 * 2500 - 1000 * 1200.
#[test]
fn sheets_divide_around_a_window() {
    for side in [Side::Right, Side::Left] {
        let mut wall = framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), side);
        wall.layers = vec![
            Layer::framing(160.0),
            Layer::panel("Sheathing", 12.5, "OSB"),
        ];
        let window = Opening::window(OpeningId(1), W1, 1500.0, 1000.0, 1200.0, 900.0);
        let set = one(wall, vec![window]);
        let out = build(&set).unwrap();
        let sheets: Vec<&Panel> = out.panels_of(W1).collect();
        let starts: Vec<f64> = sheets.iter().map(|p| p.wall_min.x).collect();
        assert_eq!(starts, vec![0.0, 1250.0, 1875.0, 3125.0, 3750.0]);
        let areas: Vec<f64> = sheets.iter().map(|p| p.outline.area()).collect();
        let expected = [
            3_125_000.0,
            1_112_500.0,
            2_375_000.0,
            1_562_500.0,
            3_125_000.0,
        ];
        assert!(
            areas.iter().zip(expected).all(|(a, b)| close(*a, b)),
            "{areas:?}"
        );
        let notched = sheets[1];
        assert_eq!(notched.outline.outer().len(), 8);
        assert!(notched.outline.holes().is_empty());
        let sums = out.sums_of(W1).unwrap();
        assert!(close(sums.layers[1].panel_area, 11_300_000.0));
        assert!(close(
            sums.layers[1].panel_area + sums.opening_area,
            sums.gross_area
        ));
        // The layer lies at depth 160..172.5; Z of the frame grows through the thickness.
        let sheet = sheets[0];
        let z = sheet.frame.z();
        let y = [
            sheet.frame.origin().y,
            sheet.frame.origin().y + z.y * sheet.thickness,
        ];
        let (low, high) = (y[0].min(y[1]), y[0].max(y[1]));
        let expected = if side == Side::Right {
            (-172.5, -160.0)
        } else {
            (160.0, 172.5)
        };
        assert!(
            close(low, expected.0) && close(high, expected.1),
            "{low} {high}"
        );
        assert!(close(sheet.thickness, 12.5));
    }
}

// Rows and strips of a bare sheet layer (no framing, so joints can lie anywhere). Wall 5000 high
// 3000: rows 0..2500 and 2500..3000. Row 0 has joints at 1250, 2500, 3750; row 1 is shifted by 625:
// joints at 625, 1875, 3125, 4375. A wall 5050 long would end in a strip of 50 (joint at 5000);
// the smallest strip is 100, so the last joint moves to 4950, leaving 100.
// Without a smallest strip, on supports every 1250 and with joints wanted 600 after them, a row goes from support to support;
// the first one after a wanted joint is not taken twice. Under a shed roof so low that no stud stands at its end, where the
// layer goes on 15 past the wall, all sheets are 100 wide at least: without a stud there the joint lies free.
#[test]
fn sheet_rows_and_smallest_strip() {
    let sheet_starts = |length: f64, row: &str| -> Vec<f64> {
        let mut wall = framing_wall(W1, (0.0, 0.0), (length, 0.0), Side::Right);
        wall.height = 3000.0;
        wall.layers = vec![Layer::panel("Sheathing", 12.5, "OSB")];
        let out = build(&one(wall, vec![])).unwrap();
        out.panels
            .iter()
            .filter(|p| p.key.contains(row))
            .map(|p| p.wall_min.x)
            .collect()
    };
    assert_eq!(
        sheet_starts(5000.0, "-r0"),
        vec![0.0, 1250.0, 2500.0, 3750.0]
    );
    assert_eq!(
        sheet_starts(5000.0, "-r1"),
        vec![0.0, 625.0, 1875.0, 3125.0, 4375.0]
    );
    assert_eq!(
        sheet_starts(5050.0, "-r0"),
        vec![0.0, 1250.0, 2500.0, 3750.0, 4950.0]
    );

    let mut wall = framing_wall(W1, (0.0, 0.0), (8175.0, 0.0), Side::Right);
    wall.panels.smallest_strip = 0.0;
    let supports = [0.0, 1250.0, 2500.0, 3750.0, 5000.0];
    let joints = row_joints(&wall.panels, 5000.0, (0.0, 5000.0), 600.0, Some(&supports));
    assert_eq!(joints, [1250.0, 2500.0, 3750.0]);

    wall.panels.smallest_strip = 100.0;
    let line = [
        (-575.0, 1954.0),
        (8055.0, 120.0),
        (8055.0, 0.0),
        (8175.0, 0.0),
        (8175.0, 94.5),
        (8675.0, -11.8),
    ];
    wall.line = line.map(|(x, y)| DVec2::new(x, y)).to_vec();
    let mut sheets = Layer::panel("Sheathing", 15.0, "OSB");
    (sheets.bottom, sheets.end) = (-262.0, -15.0);
    wall.layers.push(sheets);
    let out = build(&one(wall, vec![])).unwrap();
    let widths = out.panels.iter().map(|p| p.wall_max.x - p.wall_min.x);
    let widths: Vec<f64> = widths.collect();
    let is_fine = |width: &f64| (100.0 - 1e-6..=1250.0 + 1e-6).contains(width);
    assert!(widths.iter().all(is_fine), "{widths:?}");
}

// Boards 160 wide and at most 5000 long. On the studs they lie: 2500 are 15 of them and one of 100, with joints
// on the studs at 5000 and 2500 in turn, and no blocking between the rows. On level battens they stand: 6000 are
// 37 of them and one of 80, with a membrane between or without.
#[test]
fn boards_run_across_what_carries_them() {
    let boards = Layer::new("", 24.0, "C24", LayerRole::Boards);
    let battens = Layer::new("", 30.0, "C24", LayerRole::BattensHorizontal);
    let membrane = Layer::new("", 1.0, "", LayerRole::Membrane);
    for (layers, count, first) in [
        (vec![boards.clone()], 16 * 2, (5000.0, 160.0)),
        (vec![battens.clone(), boards.clone()], 38, (160.0, 2500.0)),
        (vec![battens, membrane, boards], 38, (160.0, 2500.0)),
    ] {
        let mut wall = framing_wall(W1, (0.0, 0.0), (6000.0, 0.0), Side::Right);
        wall.layers.extend(layers);
        let out = build(&one(wall, vec![])).unwrap();
        assert_eq!(out.panels.len(), count);
        let size = out.panels[0].wall_max - out.panels[0].wall_min;
        assert!(close(size.x, first.0) && close(size.z, first.1), "{size}");
        let joints = out.panels.iter().map(|board| board.wall_min.x);
        let on_studs = |x: f64| close(x % 2500.0, 0.0);
        assert!(count == 38 || joints.clone().all(on_studs));
        assert!(out.members.iter().all(|m| m.role != MemberRole::Blocking));
    }
}

// Blocking: one row at 1200 (60 thick, so 1170..1230) between the 9 studs of the plain wall:
// 8 pieces. The pieces are 535 long at the ends and 565 between grid studs.
#[test]
fn blocking_fills_between_studs() {
    let mut wall = framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), Side::Right);
    wall.framing.blocking_heights = vec![1200.0];
    let out = build(&one(wall, vec![])).unwrap();
    let pieces: Vec<&Member> = out
        .members
        .iter()
        .filter(|m| m.role == MemberRole::Blocking)
        .collect();
    assert_eq!(pieces.len(), 8);
    assert!(close(pieces[0].length, 535.0) && close(pieces[3].length, 565.0));
    assert!(
        pieces
            .iter()
            .all(|m| close(m.wall_min.z, 1170.0) && close(m.wall_max.z, 1230.0))
    );
    // Each piece lies against two studs.
    let touching = out
        .connections
        .iter()
        .filter(|c| out.members[c.guest].role == MemberRole::Blocking)
        .count();
    assert_eq!(touching, 16);

    // A window from 150 to 1150 has its jacks at 90..150, only 30 beside the end stud, and at 1150..1210
    // with a king up to 1270. From its middle to the stud at 1875 it is 635, so another one stands 50
    // beside it, 1320..1380. No nogging fits into the 30 or the 50; the first one runs from there to the
    // stud at 1845, and 5 more follow up to the other end.
    let mut wall = framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), Side::Right);
    wall.framing.blocking_heights = vec![1200.0];
    let window = Opening::window(OpeningId(1), W1, 150.0, 1000.0, 1200.0, 900.0);
    let out = build(&one(wall, vec![window])).unwrap();
    let pieces = out.members.iter();
    let pieces: Vec<f64> = pieces
        .filter(|m| m.role == MemberRole::Blocking)
        .map(|m| m.wall_min.x)
        .collect();
    assert_eq!(pieces, [1380.0, 1905.0, 2530.0, 3155.0, 3780.0, 4405.0]);
}

// Lying sheets meet at 1250 and end at 2500. A window from 300 to 1220 would leave 30 above it: the joint
// goes down to 1220. The next row reaches 2470, which leaves less than the smallest strip at the top, so
// it ends at 2400. Over a sill at 1280 the 30 grow to 50 with the joint at 1230. A window that ends at 1150
// leaves 100 and changes nothing.
// Standing sheets meet at 1250, on the only stud beside a window that begins at 1280: 30 would be left,
// so the joint goes back to the stud at 625, and the next one lies a sheet further at 1875, on the short
// studs over and under the window.
#[test]
fn joints_of_sheets_leave_no_strips_beside_openings() {
    let starts = |standing: bool, window: (f64, f64, f64), of: fn(&Panel) -> f64| {
        let mut wall = framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), Side::Right);
        wall.layers.push(Layer::panel("Sheathing", 15.0, "OSB"));
        wall.panels.standing = standing;
        wall.framing.trimmer_studs = false;
        let (position, height, sill) = window;
        let window = Opening::window(OpeningId(1), W1, position, 1000.0, height, sill);
        let out = build(&one(wall, vec![window])).unwrap();
        let mut starts: Vec<f64> = out.panels.iter().map(of).collect();
        starts.sort_by(f64::total_cmp);
        starts.dedup();
        starts
    };
    let row = |p: &Panel| p.frame.origin().z;
    assert_eq!(
        starts(false, (2000.0, 920.0, 300.0), row),
        [0.0, 1220.0, 2400.0]
    );
    assert_eq!(
        starts(false, (2000.0, 900.0, 1280.0), row),
        [0.0, 1230.0, 2400.0]
    );
    assert_eq!(starts(false, (2000.0, 850.0, 300.0), row), [0.0, 1250.0]);
    let column = |p: &Panel| p.frame.origin().x;
    assert_eq!(
        starts(true, (1280.0, 1200.0, 900.0), column),
        [0.0, 625.0, 1875.0, 2500.0, 3750.0]
    );
}

// The usual lengths are 2500, 2800 and 3000. A layer of 2600 is covered by one of 2800; one that hangs down 262 as well
// is 2862 high and takes one of 3000. Over 3000 the sheets are 2500 long: 3200 leaves 700 at the top, 5200 would leave
// 200, so the upper joint goes down to 5200 - 400 = 4800. The row of blocking behind it lies on its middle, 4770 to 4830. Under a
// gable from 2500 up to 5200 the 200 in the point stay. Where there are only sheets of 2500, 2700 has its joint at 2300; where
// there are 2000 and 4000, 5000 takes the longer ones, with the joint at 4000. A length by hand stays, with a strip of 100.
#[test]
fn sheets_are_as_long_as_the_wall_needs() {
    let gable = vec![
        DVec2::new(0.0, 2500.0),
        DVec2::new(2500.0, 5200.0),
        DVec2::new(5000.0, 2500.0),
    ];
    let level = Vec::new;
    let wall_says = LengthBy::Wall;
    type Case = (LengthBy, f64, f64, Vec<DVec2>, Vec<f64>, Vec<f64>);
    let cases: [Case; 10] = [
        (wall_says, 2500.0, 0.0, level(), vec![], vec![0.0]),
        (wall_says, 2600.0, 0.0, level(), vec![], vec![0.0]),
        (wall_says, 2600.0, 262.0, level(), vec![], vec![-262.0]),
        (wall_says, 3200.0, 0.0, level(), vec![], vec![0.0, 2500.0]),
        (
            wall_says,
            5200.0,
            0.0,
            level(),
            vec![],
            vec![0.0, 2500.0, 4800.0],
        ),
        (
            wall_says,
            2500.0,
            0.0,
            gable,
            vec![],
            vec![0.0, 2500.0, 5000.0],
        ),
        (
            wall_says,
            2700.0,
            0.0,
            level(),
            vec![2500.0],
            vec![0.0, 2300.0],
        ),
        (
            wall_says,
            5000.0,
            0.0,
            level(),
            vec![2000.0, 4000.0],
            vec![0.0, 4000.0],
        ),
        (
            LengthBy::Hand,
            2600.0,
            0.0,
            level(),
            vec![],
            vec![0.0, 2500.0],
        ),
        (
            LengthBy::Unsaid,
            2600.0,
            0.0,
            level(),
            vec![],
            vec![0.0, 2500.0],
        ),
    ];
    for (by, height, below, line, lengths, expected) in cases {
        let case = format!("{by:?} {height} {below} {lengths:?}");
        let mut wall = framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), Side::Right);
        (wall.height, wall.line) = (height, line);
        wall.layers.push(Layer::panel("Sheathing", 15.0, "OSB"));
        wall.layers.last_mut().unwrap().bottom = -below;
        wall.panels.length_by = by;
        if !lengths.is_empty() {
            wall.panels.lengths.insert("OSB".to_owned(), lengths);
        }
        let out = build(&one(wall, vec![])).unwrap();
        let mut rows: Vec<f64> = out.panels.iter().map(|p| p.frame.origin().z).collect();
        rows.sort_by(f64::total_cmp);
        rows.dedup();
        assert_eq!(rows, expected, "{case}");
        if expected.last() == Some(&4800.0) {
            let behind = out
                .members
                .iter()
                .filter(|m| m.role == MemberRole::Blocking);
            let behind = behind.filter(|m| m.wall_min.z > 4000.0);
            let behind: Vec<[f64; 2]> = behind.map(|m| [m.wall_min.z, m.wall_max.z]).collect();
            assert!(!behind.is_empty() && behind.iter().all(|b| *b == [4770.0, 4830.0]));
        }
    }
}

// Sheets of 2500 in a higher wall meet at 2500. The plates begin 120 below the top. In a wall of
// 2600 they carry the joint; in one of 2640 they begin at 2520, so the row, 60 high, moves down from
// 2470 to 2460 and lies against them. A row at 2450 that is wanted anyway carries the joint.
#[test]
fn a_row_behind_a_joint_of_sheets_keeps_clear_of_the_plates() {
    let cases: [(f64, Vec<f64>, Vec<f64>); 5] = [
        (2500.0, vec![], vec![]),
        (2600.0, vec![], vec![]),
        (2640.0, vec![], vec![2460.0]),
        (2700.0, vec![], vec![2470.0]),
        (2700.0, vec![2450.0], vec![2420.0]),
    ];
    for (height, wanted, expected) in cases {
        let mut wall = framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), Side::Right);
        wall.height = height;
        wall.layers.push(Layer::panel("Sheathing", 15.0, "OSB"));
        wall.framing.blocking_heights = wanted;
        let out = build(&one(wall, vec![])).unwrap();
        let rows = out.members.iter();
        let mut rows: Vec<f64> = rows
            .filter(|m| m.role == MemberRole::Blocking)
            .map(|m| m.wall_min.z)
            .collect();
        rows.dedup();
        assert_eq!(rows, expected, "{height}");
    }
}

fn varied_walls() -> Vec<WallSet> {
    let o = OpeningId;
    let cases: Vec<(f64, Vec<Opening>)> = vec![
        (3000.0, vec![]),
        (
            4210.0,
            vec![Opening::window(o(1), W1, 700.0, 1000.0, 1200.0, 900.0)],
        ),
        (
            5000.0,
            vec![
                Opening::door(o(1), W1, 300.0, 900.0, 2100.0),
                Opening::window(o(2), W1, 2000.0, 1500.0, 1200.0, 900.0),
            ],
        ),
        (
            6375.0,
            vec![
                Opening::window(o(1), W1, 1010.0, 900.0, 1300.0, 850.0),
                Opening::window(o(2), W1, 2500.0, 600.0, 1000.0, 1000.0),
                Opening::door(o(3), W1, 4100.0, 1000.0, 2000.0),
            ],
        ),
        (
            7800.0,
            vec![
                Opening::door(o(1), W1, 1100.0, 1010.0, 2100.0),
                Opening::window(o(2), W1, 3000.0, 2000.0, 1250.0, 800.0),
                Opening::window(o(3), W1, 5900.0, 1250.0, 1250.0, 800.0),
            ],
        ),
    ];
    let mut sets = Vec::new();
    for (index, (length, openings)) in cases.into_iter().enumerate() {
        for edge in [StartEdge::WallStart, StartEdge::WallEnd] {
            let side = if index % 2 == 0 {
                Side::Left
            } else {
                Side::Right
            };
            let mut wall = framing_wall(W1, (100.0, 50.0), (100.0 + length, 50.0), side);
            wall.layers = vec![
                Layer::panel("Lining", 12.5, "GKF"),
                Layer::framing(160.0),
                Layer::panel("Sheathing", 15.0, "OSB"),
            ];
            wall.framing.start_edge = edge;
            wall.panels.start_edge = edge;
            sets.push(one(wall, openings.clone()));
        }
    }
    sets
}

// Properties that hold for every wall, whatever the openings.
#[test]
fn walls_are_buildable_for_any_opening() {
    for set in varied_walls() {
        let out = build(&set).unwrap();
        let wall = &set.walls[0];
        let length = wall.length();
        // No two members of a layer overlap.
        assert_nothing_overlaps(&set, &out);
        // Every stud stands between the plates.
        for m in out
            .members
            .iter()
            .filter(|m| m.layer == 1 && m.role.is_vertical())
        {
            assert!(
                m.wall_min.z >= 60.0 - 1e-6 && m.wall_max.z <= 2380.0 + 1e-6,
                "{}",
                m.key
            );
        }
        // No clear distance wider than the spacing, at the foot, below the top plates and in
        // the middle of each opening (where the opening itself is no gap). A lintel or a sill timber
        // that reaches the plate closes it as a stud does.
        let mut levels = vec![61.0, 2379.0];
        levels.extend(set.openings.iter().map(|o| o.sill + o.height / 2.0));
        for level in levels {
            let mut standing: Vec<(f64, f64)> = out
                .members
                .iter()
                .filter(|m| {
                    m.layer == 1
                        && (m.role.is_vertical()
                            || matches!(m.role, MemberRole::Lintel | MemberRole::Sill))
                        && m.wall_min.z <= level
                        && m.wall_max.z >= level
                })
                .map(|m| (m.wall_min.x, m.wall_max.x))
                .collect();
            standing.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut edges = vec![(f64::NEG_INFINITY, 0.0)];
            edges.extend(standing);
            edges.push((length, f64::INFINITY));
            for pair in edges.windows(2) {
                let (from, to) = (pair[0].1, pair[1].0);
                let in_opening = set.openings.iter().any(|o| {
                    level >= o.sill - 1e-6
                        && level <= o.sill + o.height + 1e-6
                        && from < o.position + o.width - 1e-6
                        && to > o.position + 1e-6
                });
                assert!(
                    in_opening || to - from <= 625.0 + 1e-6,
                    "gap {from}..{to} at {level} in a wall of {length}"
                );
            }
        }
        // Every vertical sheet joint lies on a stud, and a layer of sheets plus the openings
        // is the whole wall.
        for layer in [0, 2] {
            let sheets: Vec<&Panel> = out.panels_of(W1).filter(|p| p.layer == layer).collect();
            let first = sheets
                .iter()
                .map(|p| p.wall_min.x)
                .fold(f64::INFINITY, f64::min);
            let last = sheets
                .iter()
                .map(|p| p.wall_max.x)
                .fold(f64::NEG_INFINITY, f64::max);
            for joint in sheets
                .iter()
                // The sheet's frame starts at its cell; the wall starts at x = 100.
                .map(|p| p.frame.origin().x - 100.0)
                .filter(|&x| x > first + 1.0)
            {
                let on_stud = out.members.iter().any(|m| {
                    m.layer == 1
                        && m.role.is_vertical()
                        && m.wall_min.x + 1.0 <= joint
                        && joint <= m.wall_max.x - 1.0
                });
                assert!(
                    on_stud,
                    "joint at {joint} of layer {layer} in a wall of {length}"
                );
            }
            assert!(first >= -1e-6 && last <= length + 1e-6);
            let area: f64 = sheets.iter().map(|p| p.outline.area()).sum();
            assert!(close(
                area + out.sums_of(W1).unwrap().opening_area,
                length * 2500.0
            ));
            // No sheet is wider than the sheet or narrower than the smallest strip.
            for p in sheets.iter().filter(|p| p.outline.outer().len() == 4) {
                let width = p.wall_max.x - p.wall_min.x;
                assert!((100.0 - 1e-6..=1250.0 + 1e-6).contains(&width), "{width}");
            }
        }
    }
}

// The same input gives the same output. A part keeps its key and its place when the wall changes
// elsewhere: adding a window moves neither the first stud, the end stud nor the plates.
#[test]
fn parts_keep_their_keys() {
    let plain = one(
        framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), Side::Right),
        vec![],
    );
    let window = Opening::window(OpeningId(7), W1, 1000.0, 1500.0, 1200.0, 900.0);
    let with_window = one(
        framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), Side::Right),
        vec![window],
    );
    let (a, b) = (build(&plain).unwrap(), build(&with_window).unwrap());
    assert_eq!(a, build(&plain).unwrap());
    let mut keys: Vec<&str> = b.members.iter().map(|m| m.key.as_str()).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), b.members.len());
    for key in [
        "w1/l0/stud1",
        "w1/l0/stud7",
        "w1/l0/end-stud-end",
        "w1/l0/top-plate2",
    ] {
        assert_eq!(member(&a, key), member(&b, key), "{key}");
    }
    assert!(b.member("w1/l0/o7/sill").is_some());
}

// Input that cannot be built is refused, with the id of what is wrong.
#[test]
fn bad_input_is_refused() {
    let wall = || framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), Side::Right);
    let window = |id, position, width, height, sill| {
        Opening::window(OpeningId(id), W1, position, width, height, sill)
    };
    let mut no_thickness = wall();
    no_thickness
        .layers
        .push(Layer::panel("Sheathing", 0.0, "OSB"));
    let mut no_layers = wall();
    no_layers.layers.clear();
    // 100 m of wall with a stud every 160 and 20 rows of blocking: far more than 4000 parts.
    let mut crowded = wall();
    crowded.end = DVec2::new(100_000.0, 0.0);
    crowded.framing.spacing = 160.0;
    crowded.framing.blocking_heights = (0..20).map(|i| 100.0 + 100.0 * f64::from(i)).collect();
    // Sheets of 100 by 100 on 100 m by 2.5 m of wall: 25 000 of them.
    let mut tiny_sheets = wall();
    tiny_sheets.end = DVec2::new(100_000.0, 0.0);
    tiny_sheets.layers = vec![Layer::panel("Sheathing", 15.0, "OSB")];
    tiny_sheets.panels.sheet_width = 100.0;
    tiny_sheets.panels.sheet_length = 100.0;
    // Each opening makes the outline of its sheet longer to work out: 201 slots of 1 by 1.
    let mut many_holes = wall();
    many_holes.layers = vec![Layer::panel("Sheathing", 15.0, "OSB")];
    let slots = (0..201).map(|i| window(i, 10.0 + 2.0 * f64::from(i), 1.0, 1.0, 900.0));
    let slots = slots.collect();
    let short = framing_wall(W1, (0.0, 0.0), (100.0, 0.0), Side::Right);
    let under = |points: &[(f64, f64)]| Wall {
        line: line(points),
        ..wall()
    };
    let no_edge = |wall| WallError::BadRule {
        wall,
        what: "upper edge",
    };
    let on_slope = |rise: f64, gable_apart, layer| Wall {
        foot: Some((DVec2::ZERO, DVec2::new(1000.0, rise))),
        gable_apart,
        layers: vec![layer],
        ..wall()
    };
    let osb = || Layer::panel("Sheathing", 15.0, "OSB");
    let no_foot = WallError::BadRule {
        wall: W1,
        what: "lower edge",
    };
    let folded = vec![
        wall(),
        framing_wall(W2, (5000.0, 0.0), (0.0, 1000.0), Side::Right),
    ];
    let cases: Vec<(WallSet, WallError)> = vec![
        (
            one(wall(), vec![window(1, 4500.0, 1000.0, 1200.0, 900.0)]),
            WallError::OpeningBeyondWall {
                opening: OpeningId(1),
                wall: W1,
            },
        ),
        (
            one(
                wall(),
                vec![
                    window(1, 1000.0, 1000.0, 1200.0, 900.0),
                    window(2, 1900.0, 1000.0, 1200.0, 900.0),
                ],
            ),
            WallError::OpeningsOverlap {
                first: OpeningId(1),
                second: OpeningId(2),
            },
        ),
        (
            // Nothing of the opening would be left.
            one(
                wall(),
                vec![Opening {
                    reaches: vec![Reach {
                        start: 600.0,
                        end: 400.0,
                        ..Reach::default()
                    }],
                    ..window(1, 1000.0, 1000.0, 1200.0, 900.0)
                }],
            ),
            WallError::OutOfRange {
                what: "layer at an opening",
            },
        ),
        // An opening has 16 fields at most, and 15 of them are further ones.
        (
            one(
                wall(),
                vec![Opening {
                    further: vec![Vec::new(); 16],
                    ..window(1, 1000.0, 1000.0, 1200.0, 900.0)
                }],
            ),
            WallError::OutOfRange {
                what: "layer at an opening",
            },
        ),
        (
            one(no_thickness, vec![]),
            WallError::LayerWithoutThickness { wall: W1, layer: 1 },
        ),
        (one(no_layers, vec![]), WallError::NoLayers(W1)),
        // Start and end on one point; and a wall of 200 m, where 100 m is the most.
        (
            one(
                framing_wall(W1, (0.0, 0.0), (0.0, 0.0), Side::Right),
                vec![],
            ),
            WallError::NoLength {
                wall: W1,
                length: 0.0,
            },
        ),
        (
            one(
                framing_wall(W1, (0.0, 0.0), (200_000.0, 0.0), Side::Right),
                vec![],
            ),
            WallError::OutsideLimits {
                what: "length",
                value: 200_000.0,
                low: 1.0,
                high: 100_000.0,
            },
        ),
        (
            one(short, vec![]),
            WallError::WallTooShort {
                wall: W1,
                length: 100.0,
                needed: 120.0,
            },
        ),
        (
            one(crowded, vec![]),
            WallError::TooManyParts {
                wall: W1,
                limit: 4000,
            },
        ),
        (
            one(tiny_sheets, vec![]),
            WallError::TooManyParts {
                wall: W1,
                limit: 4000,
            },
        ),
        (
            one(many_holes, slots),
            WallError::TooMany { what: "openings" },
        ),
        (
            one(wall(), vec![window(1, 1000.0, 1000.0, 1200.0, 100.0)]),
            WallError::SillTooLow {
                opening: OpeningId(1),
            },
        ),
        (
            one(wall(), vec![window(1, 1000.0, 1000.0, 1500.0, 900.0)]),
            WallError::OpeningTooHigh {
                opening: OpeningId(1),
                sill: 900.0,
                height: 1500.0,
                lintel: 160.0,
                plates: 120.0,
                wall: 2500.0,
            },
        ),
        (
            one(wall(), vec![window(1, 100.0, 1000.0, 1200.0, 900.0)]),
            WallError::OpeningTooClose {
                opening: OpeningId(1),
                other: None,
            },
        ),
        (
            WallSet {
                walls: folded,
                ..WallSet::default()
            },
            WallError::SharpCorner {
                first: W1,
                second: W2,
            },
        ),
        // The same wall twice, and a wall of 2000 on the first 2000 of one of 5000: both lie on the other.
        (
            WallSet {
                walls: vec![
                    wall(),
                    framing_wall(W2, (0.0, 0.0), (5000.0, 0.0), Side::Right),
                ],
                ..WallSet::default()
            },
            WallError::LiesOn {
                lower: W1,
                upper: W2,
                overlap: 5000.0,
                equal: true,
            },
        ),
        (
            WallSet {
                walls: vec![
                    wall(),
                    framing_wall(W2, (2000.0, 0.0), (0.0, 0.0), Side::Right),
                ],
                ..WallSet::default()
            },
            WallError::LiesOn {
                lower: W1,
                upper: W2,
                overlap: 2000.0,
                equal: false,
            },
        ),
        (
            one(under(&[(0.0, 2500.0), (5000.0, f64::NAN)]), vec![]),
            no_edge(W1),
        ),
        (
            one(under(&[(5000.0, 2500.0), (0.0, 4000.0)]), vec![]),
            no_edge(W1),
        ),
        // At 1000 the edge is at 2100, and the window ends there. Its left stud under the lintel begins at
        // 940, where the edge is at 2094, and two plates of 60 are 120 * hypot(1, 0.1) = 120.6 high there.
        (
            one(
                under(&[(0.0, 2000.0), (5000.0, 2500.0)]),
                vec![window(1, 1000.0, 1000.0, 1200.0, 900.0)],
            ),
            WallError::OpeningTooHigh {
                opening: OpeningId(1),
                sill: 900.0,
                height: 1200.0,
                lintel: 160.0,
                plates: 120.6,
                wall: 2094.0,
            },
        ),
        // A slope of 86 degrees, and one under a gable apart.
        (
            one(on_slope(14_300.0, false, osb()), vec![]),
            no_foot.clone(),
        ),
        (one(on_slope(500.0, true, osb()), vec![]), no_foot),
        // At 2000 the slope is at 1000, and the window begins 100 lower.
        (
            one(
                on_slope(500.0, false, osb()),
                vec![window(1, 1000.0, 1000.0, 1000.0, 900.0)],
            ),
            WallError::OpeningBeyondWall {
                opening: OpeningId(1),
                wall: W1,
            },
        ),
        (
            one(under(&[(0.0, 260.0), (5000.0, 260.0)]), vec![]),
            WallError::WallTooLow { wall: W1 },
        ),
    ];
    for (set, expected) in cases {
        assert_eq!(build(&set).unwrap_err(), expected);
    }
}

// Vertical battens on a wall 3000 long and 2500 high, 60 wide every 625: a batten flush at each
// end (0..60 and 2940..3000) and grid axes 625, 1250, 1875 and 2500 (3125 lies beyond the wall),
// 6 in all. A window from 1000 to 1700, sill 900, top 2100, is in the way of the batten at 1250
// (1220..1280) only: it is cut into 0..900 and 2100..2500, 900 and 400 long. 7 members.
#[test]
fn battens_are_cut_by_openings() {
    let mut wall = framing_wall(W1, (0.0, 0.0), (3000.0, 0.0), Side::Right);
    wall.layers = vec![Layer::new(
        "Battens",
        24.0,
        "spruce",
        LayerRole::BattensVertical,
    )];
    let window = Opening::window(OpeningId(1), W1, 1000.0, 700.0, 1200.0, 900.0);
    let out = build(&one(wall, vec![window])).unwrap();
    assert_eq!(out.members.len(), 7);
    assert_extent(&out, "w1/l0/batten-2-0", [1220.0, 1280.0, 0.0, 900.0]);
    assert_extent(&out, "w1/l0/batten-2-1", [1220.0, 1280.0, 2100.0, 2500.0]);
    assert_extent(&out, "w1/l0/batten-end-0", [2940.0, 3000.0, 0.0, 2500.0]);
}

// Studs, sheets and battens with a window from 1000 to 2500, 900 to 2100. The sheets reach 25 into it at the start,
// 45 at the end, 10 below and 30 above: they leave 1430 x 1160 open. The battens stay 60 back, so the one at
// 1250 ends at 840 and goes on at 2160. The timbers are where they were.
#[test]
fn layers_end_apart_from_the_opening() {
    let mut wall = framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), Side::Left);
    wall.layers.extend([
        Layer::panel("Sheathing", 15.0, "OSB"),
        Layer::new("Battens", 40.0, "spruce", LayerRole::BattensVertical),
    ]);
    let mut window = Opening::window(OpeningId(1), W1, 1000.0, 1500.0, 1200.0, 900.0);
    let plain = build(&one(wall.clone(), vec![window.clone()])).unwrap();
    window.reaches = vec![
        Reach {
            start: 500.0,
            ..Reach::default()
        },
        Reach {
            start: 25.0,
            end: 45.0,
            bottom: 10.0,
            top: 30.0,
        },
        Reach {
            start: -60.0,
            end: -60.0,
            bottom: -60.0,
            top: -60.0,
        },
    ];
    let out = build(&one(wall.clone(), vec![window.clone()])).unwrap();
    let framing = |out: &WallOutput| -> Vec<Member> {
        let all = out.members.iter().filter(|m| m.layer == 0);
        all.cloned().collect()
    };
    assert_eq!(framing(&out), framing(&plain));
    let sheets = out.sums_of(W1).unwrap().layers[1].panel_area;
    assert!(close(sheets, 12.5e6 - 1430.0 * 1160.0), "{sheets}");
    assert_extent(&out, "w1/l2/batten-2-0", [1220.0, 1280.0, 0.0, 840.0]);
    assert_extent(&out, "w1/l2/batten-2-1", [1220.0, 1280.0, 2160.0, 2500.0]);

    // A French window goes down to the floor: no strip 10 high is left under it. 5000 x 2500 without 1430 x 2070.
    let set = one(wall, vec![window]);
    let sheets = |low: f64, high: f64| {
        let mut set = set.clone();
        (set.openings[0].sill, set.openings[0].height) = (0.0, 2100.0);
        set.openings[0].reaches[1].bottom = low;
        set.walls[0].layers[1].bottom = high;
        let out = build(&set).unwrap();
        out.sums_of(W1).unwrap().layers[1].panel_area
    };
    let open = sheets(10.0, 0.0);
    assert!(close(open, 12.5e6 - 1430.0 * 2070.0), "{open}");
    // Where the layer goes on 200 below the floor, or reaches 100 up into the opening, it is no strip.
    let below = sheets(10.0, -200.0);
    assert!(close(below, 13.5e6 - 1430.0 * 2060.0), "{below}");
    let high = sheets(100.0, 0.0);
    assert!(close(high, 12.5e6 - 1430.0 * 1970.0), "{high}");
}

// An inner corner of an L-shaped house: the bodies of the two walls lie towards each other's
// arms and overlap in the square 160 x 160 at the corner. Wall 1 (body north) runs through,
// wall 2 (body east) starts 160 later, where wall 1 ends in its body: its bottom plate is
// 4000 - 160 = 3840 long and its end stud lies at 160..220.
#[test]
fn inner_corner_shortens_the_butting_wall() {
    let wall1 = framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), Side::Left);
    let wall2 = framing_wall(W2, (0.0, 0.0), (0.0, 4000.0), Side::Right);
    let set = WallSet {
        walls: vec![wall1, wall2],
        ..WallSet::default()
    };
    let out = build(&set).unwrap();
    assert!(!out.junctions[0].room_corner);
    assert_extent(&out, "w1/l0/bottom-plate0", [0.0, 5000.0, 0.0, 60.0]);
    assert_extent(&out, "w2/l0/bottom-plate0", [160.0, 4000.0, 0.0, 60.0]);
    assert_extent(&out, "w2/l0/end-stud-start", [160.0, 220.0, 60.0, 2380.0]);
    assert_nothing_overlaps(&set, &out);
}

// The input of a command arrives as JSON: all of it, with the rules, survives a round trip.
#[test]
fn input_survives_json() {
    let mut set = one(
        framing_wall(W1, (0.0, 0.0), (5000.0, 0.0), Side::Left),
        vec![Opening::door(OpeningId(1), W1, 1000.0, 900.0, 2100.0)],
    );
    set.walls[0].framing.start_edge = StartEdge::Grid(312.5);
    set.run_through.push(RunThrough {
        runs_through: W1,
        butts: W2,
    });
    let text = serde_json::to_string(&set).unwrap();
    assert_eq!(serde_json::from_str::<WallSet>(&text).unwrap(), set);
}

fn line(points: &[(f64, f64)]) -> Vec<DVec2> {
    points.iter().map(|(x, y)| DVec2::new(*x, *y)).collect()
}

/// What two shapes that run anticlockwise have in common, both convex.
fn common_area(a: &[DVec2], b: &[DVec2]) -> f64 {
    let mut rest = a.to_vec();
    for (from, to) in b.iter().zip(b.iter().cycle().skip(1)) {
        rest = crate::edge::clip(&rest, *from, -(*to - *from).normalize().perp());
    }
    crate::edge::area(&rest)
}

// A gable of 45 degrees over 8000 of wall, from 2500 at both ends to 6500 in the middle. Upright the two
// top plates of 60 are 120 root 2 = 169.706 thick, so over a place u of the left half the studs end at
// 2500 - 169.706 + u, and begin at 60.
// Studs stand at 625 k for k = 1..12, at both ends, and one under the ridge at 3970..4030. A stud with its
// axis at u is 2270.294 + u long there and 30 longer at its upper side; the end stud has its axis at 30.
// The left half has the axes 30 and 625 to 3750, together 13 155; the right half, measured from the end, 30
// and 500 to 3625, together 12 405.
// The ridge stud is 6270.294 long in the middle, and 30 less at both sides: 6255.294 on average.
// A top plate is 4000 root 2 long along its upper edge. Cut plumb at both ends it reaches 60 further down
// than it does on that edge, so the blank is 5716.854 long; as solid wood it is as long as its middle line.
// Area: 8000 x 2500 + 8000 x 4000 / 2 = 36 m2.
// A window of 1200 by 1200 at 3400..4600, from 3400 to 4600 high, stands in the middle: the lintel, 160
// high, ends at 4760, and the stud under the ridge stands on it.
#[test]
fn studs_and_plates_run_up_to_a_gable_of_45_degrees() {
    let root2 = 2.0_f64.sqrt();
    let plates = 120.0 * root2;
    for side in [Side::Right, Side::Left] {
        let mut wall = framing_wall(W1, (0.0, 0.0), (8000.0, 0.0), side);
        wall.line = line(&[(0.0, 2500.0), (4000.0, 6500.0), (8000.0, 2500.0)]);
        let out = build(&one(wall.clone(), vec![])).unwrap();
        assert_eq!(count(&out, MemberRole::Stud), 13);
        assert_eq!(count(&out, MemberRole::EndStud), 2);
        assert_eq!(count(&out, MemberRole::TopPlate), 4);
        assert_eq!(out.members.len(), 13 + 2 + 4 + 1);
        // The seventh axis is 3625 from the end.
        for (key, axis, plate) in [
            ("end-stud-start", 30.0, "w1/l0/top-plate1"),
            ("stud1", 625.0, "w1/l0/top-plate1"),
            ("stud7", 3625.0, "w1/l0/top-plate1.1"),
        ] {
            let stud = member(&out, &format!("w1/l0/{key}"));
            let length = 2440.0 - plates + axis;
            assert!(close(stud.length, length + 30.0), "{key}: {}", stud.length);
            assert!(close(stud.volume(), length * 60.0 * 160.0), "{key}");
            assert_eq!(stud.cuts.len(), 1, "{key}");
            assert_eq!(stud.cuts[0].plate.as_deref(), Some(plate));
        }
        let ridge = member(&out, "w1/l0/ridge-stud0");
        assert_eq!(ridge.cuts.len(), 2);
        assert!(close(ridge.length, 6440.0 - plates));
        assert!(close(ridge.volume(), (6425.0 - plates) * 60.0 * 160.0));
        let plate = member(&out, "w1/l0/top-plate2.1");
        assert!(close(plate.length, 4000.0 * root2 + 60.0));
        assert!(close(plate.volume(), 4000.0 * root2 * 60.0 * 160.0));
        let sums = out.sums_of(W1).unwrap();
        assert!(close(sums.gross_area, 36.0e6));
        let studs = 14.0 * (2440.0 - plates) + 13_155.0 + 12_405.0 + 6425.0 - plates;
        let timber = studs + 8000.0 + 4.0 * 4000.0 * root2;
        assert!((sums.timber_volume - timber * 9600.0).abs() < 1.0);

        let window = Opening::window(OpeningId(1), W1, 3400.0, 1200.0, 1200.0, 3400.0);
        let out = build(&one(wall.clone(), vec![window])).unwrap();
        assert!(out.member("w1/l0/ridge-stud0").is_none());
        let ridge = member(&out, "w1/l0/o1/ridge-stud0");
        assert!(close(ridge.wall_min.z, 4760.0) && close(ridge.wall_max.z, 6500.0 - plates));
        // The king stud on the left stands at 3280..3340.
        let king = member(&out, "w1/l0/o1/king-left");
        assert!(close(king.length, 2440.0 - plates + 3340.0));

        // A window from 3150 to 4850 up to 5240, as high as it can be: the plates begin 20 above the
        // corner of the lintel, which stays 160 high. The stud on the axis at 3125 would be
        // 2500 + 3155 - plates - 5400 = 85 long and is left out; those at 3750 and 4375 are there. From the
        // king at 3060 to the one at 3750 the field would be 690 wide: that stud stands 50 beside the king,
        // 3140..3200, and is 130 long.
        let window = Opening::window(OpeningId(1), W1, 3150.0, 1700.0, 1200.0, 4040.0);
        let out = build(&one(wall, vec![window])).unwrap();
        assert_extent(&out, "w1/l0/o1/lintel1", [3090.0, 4910.0, 5240.0, 5400.0]);
        assert_eq!(count(&out, MemberRole::CrippleAbove), 3);
        let beside = member(&out, "w1/l0/o1/above5");
        assert!(close(beside.wall_min.x, 3140.0) && close(beside.wall_max.z, 5700.0 - plates));
    }
}

// Under an edge with a short stretch every row of plates still reaches from end to end, no plate is shorter than 50, and
// every stud ends under one of the lower row. Two rows of 60 with two plates each, but for the first two cases: ten metres
// between slopes of 0.17 degrees are no short stretch, however little they take off the tip. 60 between slopes of 45
// degrees have a plate in the upper row; in the lower one, 2 x 60 x tan 22.5 = 49.7 shorter, only 10.3 would be left.
#[test]
fn plates_reach_across_short_stretches() {
    type Case = (&'static str, usize, &'static [(f64, f64)]);
    let cases: [Case; 8] = [
        (
            "wide and nearly flat",
            6,
            &[
                (0.0, 2500.0),
                (3000.0, 2509.0),
                (13_000.0, 2509.0),
                (16_000.0, 2500.0),
            ],
        ),
        (
            "short in the lower row",
            5,
            &[
                (0.0, 2500.0),
                (1970.0, 4470.0),
                (2030.0, 4470.0),
                (4000.0, 2500.0),
            ],
        ),
        (
            "short in both rows",
            4,
            &[
                (0.0, 2500.0),
                (1980.0, 4480.0),
                (2020.0, 4480.0),
                (4000.0, 2500.0),
            ],
        ),
        (
            "between two steps up",
            4,
            &[
                (0.0, 2500.0),
                (3000.0, 2500.0),
                (3000.0, 2600.0),
                (3030.0, 2600.0),
                (3030.0, 3000.0),
                (6000.0, 3000.0),
            ],
        ),
        (
            "in a valley",
            4,
            &[
                (0.0, 4000.0),
                (1985.0, 3000.0),
                (2015.0, 3000.0),
                (4000.0, 4000.0),
            ],
        ),
        (
            "where a slope is flatter",
            4,
            &[
                (0.0, 2500.0),
                (1970.0, 3485.0),
                (2000.0, 3490.0),
                (4000.0, 4490.0),
            ],
        ),
        (
            "falling to the start",
            2,
            &[(0.0, 2480.0), (30.0, 2500.0), (4000.0, 2500.0)],
        ),
        (
            "rising to the end",
            2,
            &[(0.0, 2500.0), (3970.0, 2500.0), (4000.0, 2520.0)],
        ),
    ];
    for (name, plates, points) in cases {
        let length = points[points.len() - 1].0;
        let mut wall = framing_wall(W1, (0.0, 0.0), (length, 0.0), Side::Right);
        wall.line = line(points);
        let out = build(&one(wall, vec![])).unwrap();
        assert_eq!(count(&out, MemberRole::TopPlate), plates, "{name}");
        let row = |key: &str| -> Vec<&Member> {
            let own = out.members.iter().filter(|m| m.key.starts_with(key));
            own.collect()
        };
        for key in ["w1/l0/top-plate1", "w1/l0/top-plate2"] {
            let mut own = row(key);
            own.sort_by(|a, b| a.wall_min.x.total_cmp(&b.wall_min.x));
            let mut reach = 0.0;
            for plate in own {
                assert!(plate.length >= 50.0, "{name}: {}", plate.key);
                assert!(plate.wall_min.x <= reach + 1e-6, "{name}: {}", plate.key);
                reach = plate.wall_max.x;
            }
            assert!(close(reach, length), "{name}: {key} ends at {reach}");
        }
        // Moved up by 1 it is in the plate.
        for stud in out.members.iter().filter(|m| m.role.is_vertical()) {
            let up: Vec<DVec2> = stud.shape.iter().map(|at| *at + DVec2::Y).collect();
            let plates = row("w1/l0/top-plate1").into_iter();
            let both: f64 = plates.map(|plate| common_area(&up, &plate.shape)).sum();
            assert!(both > 0.5, "{name}: {} ends under nothing", stud.key);
        }
    }
}

// The right half of a house with purlins, as a roof of 30 degrees leaves it: the ridge purlin, 140 wide, has
// its underside at 4500 over 3930..4070, the wall plate 120 wide lies at 2500 on the wall beside it. The
// upper edge rises from 2660 beside the plate.
// Under the ridge purlin stands a post as wide as it, 4440 long, held between two studs that rise beside
// it. The top plates leave the purlins out. At the end, where the plate lies on the wall beside, the end
// stud goes up to it, and a stud stands where the slope begins.
#[test]
fn purlins_lie_in_pockets_of_the_wall() {
    let rise = 30.0_f64.to_radians().tan();
    let top = |u: f64| 2660.0 + rise * (u.min(8000.0 - u) - 120.0);
    let mut wall = framing_wall(W1, (0.0, 0.0), (8000.0, 0.0), Side::Right);
    wall.line = line(&[
        (0.0, 2500.0),
        (120.0, 2500.0),
        (120.0, 2660.0),
        (3930.0, top(3930.0)),
        (3930.0, 4500.0),
        (4070.0, 4500.0),
        (4070.0, top(3930.0)),
        (7880.0, 2660.0),
        (7880.0, 2500.0),
        (8000.0, 2500.0),
    ]);
    let out = build(&one(wall.clone(), vec![])).unwrap();
    assert_extent(&out, "w1/l0/post0", [3930.0, 4070.0, 60.0, 4500.0]);
    let post = member(&out, "w1/l0/post0");
    assert!(close(post.section.width, 140.0) && post.cuts.is_empty());
    let plates = 120.0 / 30.0_f64.to_radians().cos();
    let slope = |u: f64| top(u) - plates;
    assert_extent(
        &out,
        "w1/l0/post0-left",
        [3870.0, 3930.0, 60.0, slope(3930.0)],
    );
    assert_extent(
        &out,
        "w1/l0/post0-right",
        [4070.0, 4130.0, 60.0, slope(3930.0)],
    );
    assert_extent(&out, "w1/l0/end-stud-start", [0.0, 60.0, 60.0, 2500.0]);
    assert_extent(
        &out,
        "w1/l0/foot-start-right",
        [120.0, 180.0, 60.0, slope(180.0)],
    );
    let plate = member(&out, "w1/l0/top-plate2");
    assert!(close(plate.wall_min.x, 120.0) && close(plate.wall_max.x, 3930.0));

    // With sheets on it and a window of 1000 by 1200 at 5000. The sheets cover all but the window: 120 by
    // 2500 at both ends, 140 by 4500 under the ridge purlin, and twice 3810 between 2660 and
    // 2660 + 3810 tan 30 = 4859.705, together 0.6 + 0.63 + 28.650 m2, less 1.2. The right king stud,
    // behind a jack, begins at 6060, which is its higher side.
    let mut sheeted = wall.clone();
    sheeted.layers.push(Layer::panel("Sheathing", 15.0, "OSB"));
    let window = Opening::window(OpeningId(1), W1, 5000.0, 1000.0, 1200.0, 900.0);
    let out = build(&one(sheeted, vec![window])).unwrap();
    let sums = out.sums_of(W1).unwrap();
    let area = 28_680_074.2;
    assert!((sums.layers[1].panel_area - area).abs() < 1.0);
    assert!((sums.net_area - area).abs() < 1.0);
    let king = member(&out, "w1/l0/o1/king-right");
    assert!(close(king.length, slope(6060.0) - 60.0));

    // With a level plate at 2500 the gable is a part of its own: an ordinary wall below, and on it
    // another bottom plate from slope to slope with studs up to the roof.
    wall.gable_apart = true;
    let out = build(&one(wall.clone(), vec![])).unwrap();
    let level = build(&one(
        Wall {
            line: Vec::new(),
            ..wall.clone()
        },
        vec![],
    ))
    .unwrap();
    let below: Vec<&Member> = out.members.iter().filter(|m| !m.in_gable).collect();
    assert_eq!(below, level.members.iter().collect::<Vec<_>>());
    assert_extent(&out, "w1/g0/bottom-plate0", [120.0, 7880.0, 2500.0, 2560.0]);
    assert_extent(&out, "w1/g0/post0", [3930.0, 4070.0, 2560.0, 4500.0]);
    assert_extent(&out, "w1/g0/stud2", [1220.0, 1280.0, 2560.0, slope(1280.0)]);
    let window = Opening::window(OpeningId(1), W1, 5000.0, 600.0, 600.0, 2300.0);
    assert_eq!(
        build(&one(wall, vec![window])).unwrap_err(),
        WallError::OpeningAcrossPlate {
            opening: OpeningId(1),
            height: 2500.0
        }
    );
}

// A cheek: level at 1500, and its foot rises at 45 degrees from the start, so it ends in a tip at 1500. The
// bottom plate of 60 lies on the slope; upright it is 60 root 2 = 84.853 thick. Under two top plates the studs
// end at 1380. The end stud has its axis at 30, the only other one at 625: they are 1380 - 84.853 - axis long
// there and 30 longer on their longer side. On the axis at 1250 there would be 45, and at the tip nothing.
// The bottom plate is 1500 root 2 long below and 60 + 60 root 2 / root 2 = 120 less above: its end is cut level
// under the edge, its start plumb. The top plates end at it, 1500 - 84.853 - 30 and 60 more from the start.
// A row of blocking at 1000 runs from the stud at 655 to the plate, 1000 - 84.853 - 655 on its axis.
// Area: 1500 x 1500 / 2. A sheet that covers a rafter of 200 below the foot begins 200 root 2 lower and is
// a triangle of 1782.843 each way.
#[test]
fn a_cheek_stands_on_a_slope_of_45_degrees() {
    let root2 = 2.0_f64.sqrt();
    for side in [Side::Right, Side::Left] {
        let mut wall = framing_wall(W1, (0.0, 0.0), (2000.0, 0.0), side);
        wall.height = 1500.0;
        wall.foot = Some((DVec2::ZERO, DVec2::splat(1000.0)));
        let mut sheet = Layer::panel("Sheathing", 15.0, "OSB");
        sheet.bottom = -200.0 * root2;
        wall.layers.push(sheet);
        wall.framing.blocking_heights = vec![1000.0];
        let out = build(&one(wall.clone(), vec![])).unwrap();
        assert_eq!(out.members.len(), 7);
        let row = member(&out, "w1/l0/blocking0-1");
        assert!(close(row.volume(), (345.0 - 60.0 * root2) * 60.0 * 160.0));
        for (key, axis) in [("end-stud-start", 30.0), ("stud1", 625.0)] {
            let stud = member(&out, &format!("w1/l0/{key}"));
            let length = 1380.0 - 60.0 * root2 - axis;
            assert!(close(stud.length, length + 30.0), "{key}: {}", stud.length);
            assert!(close(stud.volume(), length * 60.0 * 160.0), "{key}");
            let [cut] = stud.cuts.as_slice() else {
                panic!("{key}: {:?}", stud.cuts);
            };
            assert_eq!(cut.end, MemberEnd::Start);
            assert_eq!(cut.plate.as_deref(), Some("w1/l0/bottom-plate0"));
        }
        let plate = member(&out, "w1/l0/bottom-plate0");
        assert!(close(plate.length, 1500.0 * root2), "{}", plate.length);
        let volume = (1500.0 * root2 - 60.0) * 60.0 * 160.0;
        assert!(close(plate.volume(), volume), "{}", plate.volume());
        for (key, middle) in [("top-plate1", 90.0), ("top-plate2", 30.0)] {
            let length = 1500.0 - middle - 60.0 * root2;
            let plate = member(&out, &format!("w1/l0/{key}"));
            assert!(close(plate.volume(), length * 60.0 * 160.0), "{key}");
        }
        let sums = out.sums_of(W1).unwrap();
        assert!(close(sums.gross_area, 1500.0 * 1500.0 / 2.0));
        let covers = 1500.0 + 200.0 * root2;
        let missing = covers * covers / 2.0 - sums.layers[1].panel_area;
        assert!((-1.0..200.0).contains(&missing), "{missing}");

        // A window needs its sill timber above the slope.
        let window = Opening::window(OpeningId(1), W1, 200.0, 300.0, 300.0, 600.0);
        let error = build(&one(wall, vec![window])).unwrap_err();
        assert_eq!(
            error,
            WallError::SillTooLow {
                opening: OpeningId(1)
            }
        );
    }
}

/// An upper edge, the lower one if it slopes, and openings between them.
type Shape = (
    &'static str,
    Vec<DVec2>,
    Option<(DVec2, DVec2)>,
    Vec<Opening>,
);

/// Walls of the same length on slopes.
fn varied_feet() -> Vec<Shape> {
    let foot = |from: f64, to: f64| Some((DVec2::new(0.0, from), DVec2::new(6000.0, to)));
    let window = |position, sill| Opening::window(OpeningId(1), W1, position, 700.0, 500.0, sill);
    vec![
        (
            "cheek",
            line(&[(0.0, 2500.0), (6000.0, 2500.0)]),
            foot(0.0, 3500.0),
            vec![window(500.0, 1000.0)],
        ),
        (
            "cheek under a shed roof",
            line(&[(0.0, 2600.0), (6000.0, 4100.0)]),
            foot(100.0, 4300.0),
            vec![],
        ),
        (
            "from a tip down below the foot, under a gable",
            line(&[(0.0, 2600.0), (2500.0, 5100.0), (6000.0, 2900.0)]),
            foot(3000.0, -600.0),
            vec![window(3700.0, 1300.0)],
        ),
        (
            "with a purlin on it",
            line(&[
                (0.0, 2500.0),
                (3000.0, 2500.0),
                (3000.0, 2300.0),
                (3140.0, 2300.0),
                (3140.0, 2500.0),
                (6000.0, 2500.0),
            ]),
            foot(600.0, 0.0),
            vec![],
        ),
    ]
}

/// Upper edges of all kinds on a wall 6000 long, with openings that fit under them.
fn varied_edges() -> Vec<(&'static str, Vec<DVec2>, Vec<Opening>)> {
    let window =
        |id, position, sill| Opening::window(OpeningId(id), W1, position, 1000.0, 1200.0, sill);
    let door = Opening::door(OpeningId(9), W1, 4200.0, 900.0, 2100.0);
    vec![
        (
            "shed",
            line(&[(0.0, 2600.0), (6000.0, 4100.0)]),
            vec![window(1, 700.0, 900.0), door.clone()],
        ),
        (
            "gable",
            line(&[(0.0, 2600.0), (2500.0, 5100.0), (6000.0, 2900.0)]),
            vec![
                window(1, 2000.0, 2700.0),
                window(2, 700.0, 900.0),
                door.clone(),
            ],
        ),
        (
            "to a tip",
            line(&[(0.0, 0.0), (3000.0, 2200.0), (6000.0, 0.0)]),
            vec![],
        ),
        (
            "step",
            line(&[
                (0.0, 2500.0),
                (2400.0, 2500.0),
                (2400.0, 3300.0),
                (6000.0, 3300.0),
            ]),
            vec![window(1, 700.0, 800.0)],
        ),
        (
            "mansard with purlins",
            line(&[
                (0.0, 2500.0),
                (120.0, 2500.0),
                (120.0, 2900.0),
                (900.0, 4600.0),
                (980.0, 4600.0),
                (980.0, 4780.0),
                (2930.0, 5500.0),
                (2930.0, 5350.0),
                (3070.0, 5350.0),
                (3070.0, 5500.0),
                (5020.0, 4780.0),
                (5020.0, 4600.0),
                (5100.0, 4600.0),
                (5880.0, 2900.0),
                (5880.0, 2500.0),
                (6000.0, 2500.0),
            ]),
            vec![window(1, 2450.0, 2900.0), door.clone()],
        ),
        (
            "sagging",
            line(&[(0.0, 4000.0), (3000.0, 2900.0), (6000.0, 4000.0)]),
            vec![window(1, 700.0, 900.0)],
        ),
        (
            // The flat underside of a hip rafter takes the tip off a gable: 11 deep, and 32 deep.
            "square under a hip",
            line(&[
                (0.0, 3000.0),
                (1984.3, 4403.1),
                (2015.7, 4403.1),
                (4000.0, 3000.0),
                (4955.0, 3668.5),
                (5045.0, 3668.5),
                (6000.0, 3000.0),
            ]),
            vec![window(1, 700.0, 900.0)],
        ),
        (
            // At an end, between steps, between two slopes, in a valley and where a slope is flatter.
            "short stretches",
            line(&[
                (0.0, 2480.0),
                (30.0, 2500.0),
                (900.0, 2500.0),
                (900.0, 2600.0),
                (930.0, 2600.0),
                (930.0, 3000.0),
                (1500.0, 3000.0),
                (2000.0, 3500.0),
                (2060.0, 3500.0),
                (2960.0, 2600.0),
                (2990.0, 2600.0),
                (3990.0, 3100.0),
                (4020.0, 3105.0),
                (5000.0, 3595.0),
                (6000.0, 3595.0),
            ]),
            vec![],
        ),
        (
            "nibs",
            line(&[
                (0.0, 2700.0),
                (55.0, 2750.0),
                (55.0, 2500.0),
                (175.0, 2500.0),
                (175.0, 2850.0),
                (6000.0, 3600.0),
            ]),
            vec![],
        ),
    ]
}

// Properties that hold under every upper edge, on both sides of the base line, as one part and with the
// gable apart.
#[test]
fn walls_are_buildable_under_any_edge() {
    let level = varied_edges().into_iter();
    let level = level.map(|(name, points, openings)| (name, points, None, openings));
    // With rules for everything that is in every wall.
    let frame = OpeningRules {
        kings: 2,
        jacks: 2,
        lintel_large: 120.0,
        plate_through: true,
        ..OpeningRules::default()
    };
    let plates = |pieces| PlateRules {
        pieces,
        thickness: 40.0,
        ..PlateRules::default()
    };
    let detailed = Details {
        end: Some(EndRules {
            studs: 2,
            gap: 20.0,
        }),
        window: Some(frame),
        door: Some(frame),
        foot: Some(plates(2)),
        head: Some(plates(3)),
        ..Details::default()
    };
    let plain = Details::default();
    for (name, points, foot, openings) in level.chain(varied_feet()) {
        for (side, apart, details) in [
            (Side::Left, false, &plain),
            (Side::Right, false, &plain),
            (Side::Right, true, &plain),
            (Side::Left, false, &detailed),
            (Side::Right, true, &detailed),
        ] {
            if apart && foot.is_some() {
                continue;
            }
            let mut wall = framing_wall(W1, (100.0, 50.0), (100.0, 6050.0), side);
            wall.foot = foot;
            let battens = |role| Layer::new("Battens", 40.0, "C24", role);
            wall.layers = vec![
                Layer::panel("Lining", 12.5, "GKF"),
                Layer::framing(160.0),
                Layer::panel("Sheathing", 15.0, "OSB"),
                battens(LayerRole::BattensVertical),
                battens(LayerRole::BattensHorizontal),
            ];
            wall.framing.blocking_heights = vec![1300.0];
            wall.line.clone_from(&points);
            wall.gable_apart = apart;
            wall.details.clone_from(details);
            let set = one(wall, openings.clone());
            let what = format!("{name}, {side:?}, {apart}, {}", !details.is_empty());
            let out = build(&set).unwrap_or_else(|error| panic!("{what}: {error}"));
            let edge = crate::edge::Edge::along(&points, 0.0, 0.0, 6000.0).unwrap();
            let foot = foot.map_or(Foot::level(0.0), |line| Foot::through(line, 0.0));
            let geo = crate::place::WallGeo::new(&set.walls[0]).unwrap();
            let mut keys: Vec<&str> = out.members.iter().map(|m| m.key.as_str()).collect();
            keys.extend(out.panels.iter().map(|p| p.key.as_str()));
            let all = keys.len();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), all, "{what}");

            for (index, m) in out.members.iter().enumerate() {
                // It lies between the edges, and no other one of its layer is in its way.
                for corner in &m.shape {
                    let top = edge.lowest((corner.x - 1e-3, corner.x + 1e-3));
                    let is_low = corner.y <= top + 5e-3
                        || edge.pieces().iter().any(|p| {
                            corner.x > p.from.x - 1e-3
                                && corner.x < p.to.x + 1e-3
                                && corner.y < p.at(corner.x) + 5e-3
                        });
                    let is_high = corner.y > foot.at(corner.x) - 1e-6;
                    assert!(is_low && is_high, "{what}: {} at {corner}", m.key);
                }
                for other in &out.members[index + 1..] {
                    let beside = m.layer != other.layer
                        || m.wall_min.y > other.wall_max.y - 1e-6
                        || other.wall_min.y > m.wall_max.y - 1e-6;
                    let both = common_area(&m.shape, &other.shape);
                    assert!(beside || both < 1e-3, "{what}: {} in {}", m.key, other.key);
                }
                // The blank with its cuts is the shape, and it is no longer than it has to be.
                let (low, high) = (m.wall_min.y, m.wall_max.y);
                let ends = m.shape.iter().flat_map(|corner| {
                    [low, high].map(|t| geo.world(DVec3::new(corner.x, t, corner.y)))
                });
                let mut least = [f64::INFINITY; 3];
                let mut most = [f64::NEG_INFINITY; 3];
                for point in ends {
                    let local = m.frame.point_to_local(point).to_array();
                    for axis in 0..3 {
                        least[axis] = least[axis].min(local[axis]);
                        most[axis] = most[axis].max(local[axis]);
                    }
                    let beyond = m.cuts.iter().map(|cut| cut.plane.signed_distance(point));
                    assert!(beyond.fold(0.0, f64::max) < 1e-6, "{what}: {}", m.key);
                }
                let size = [m.length, m.section.width, m.section.height];
                for axis in 0..3 {
                    let fits = least[axis].abs() < 1e-6 && close(most[axis], size[axis]);
                    assert!(fits, "{what}: {} {least:?} {most:?}", m.key);
                }
                let mut rest = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
                    .map(|(x, side)| {
                        let (y, z) = if m.role.is_vertical() {
                            (side * size[1], 0.0)
                        } else {
                            (0.0, side * size[2])
                        };
                        let world = m.frame.point_to_world(DVec3::new(x * size[0], y, z));
                        let from = world - geo.origin;
                        DVec2::new(from.dot(geo.d), from.z)
                    })
                    .to_vec();
                if crate::edge::area(&rest) < 0.0 {
                    rest.reverse();
                }
                for cut in &m.cuts {
                    let (on, normal) = (cut.plane.origin() - geo.origin, cut.plane.normal());
                    let normal = DVec2::new(normal.dot(geo.d), normal.z);
                    rest = crate::edge::clip(&rest, DVec2::new(on.dot(geo.d), on.z), normal);
                }
                let (cut, whole) = (crate::edge::area(&rest), crate::edge::area(&m.shape));
                assert!(
                    (cut - whole).abs() < 1e-2,
                    "{what}: {} {cut} {whole}",
                    m.key
                );
            }
            // Sheets and openings together are the wall, but for tips and nibs that nobody could cut.
            let openings: f64 = set.openings.iter().map(|o| o.width * o.height).sum();
            for layer in [0, 2] {
                let sheets = out.panels.iter().filter(|p| p.layer == layer);
                let area: f64 = sheets.map(|p| p.outline.area()).sum();
                let missing = edge.area(&foot, (0.0, 6000.0)) - openings - area;
                assert!(
                    (-1.0..2000.0).contains(&missing),
                    "{what}: {missing} in {layer}"
                );
            }
        }
    }
}
