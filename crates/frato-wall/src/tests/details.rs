//! Rules by situation. The walls are 2500 high with studs of 60 x 160; wall 1 runs from (0, 0) to
//! (6000, 0) with its body at y < 0, and the studs of the plain wall stand from 60 to 2380.

use super::*;

fn wall(id: WallId, from: (f64, f64), to: (f64, f64)) -> Wall {
    framing_wall(id, from, to, Side::Right)
}

/// Wall 1 with these rules, and other walls that meet it.
fn first(details: Details, others: Vec<Wall>) -> WallSet {
    let mut one = wall(W1, (0.0, 0.0), (6000.0, 0.0));
    one.details = details;
    WallSet {
        walls: [vec![one], others].concat(),
        ..WallSet::default()
    }
}

/// The corner of a room at (6000, 0).
fn corner() -> Vec<Wall> {
    vec![wall(W2, (6000.0, 0.0), (6000.0, 4000.0))]
}

/// A wall of studs 100 deep that ends at wall 1 with its framing at 3000 to 3100.
fn tee(outside: bool) -> Vec<Wall> {
    let mut guest = if outside {
        wall(W2, (3000.0, -3000.0), (3000.0, -160.0))
    } else {
        wall(W2, (3000.0, 0.0), (3000.0, 3000.0))
    };
    guest.layers = vec![Layer::framing(100.0)];
    vec![guest]
}

// What stands where, as `[u0, u1, h0, h1]` and the depth `[t0, t1]`; no number means that there is no
// such part.
//
// - Two studs 60 apart at a free end: 0 to 60 and 120 to 180.
// - Corner, wall 1 runs through to 6000 + 160: end stud 6100 to 6160. A flat nailing base 160 wide that
//   reaches 40 into the room would lie from 5960 to 6120, in the end stud, so it lies against it: 5940 to
//   6100, 60 deep at the inner face. An upright one that reaches 40: 5960 to 6020, as deep as the wall.
// - Tee at 3000 to 3100. A pair reaching 30: 2970 to 3030 and 3070 to 3130. A flat one about the middle
//   3050: 2970 to 3130, at the face where the other wall is.
// - Noggings every 600 above the plate, 160 high with the wide side to the face: middles at 660, 1260 and
//   1860, the next one, 2460, is above the plates at 2380. The studs beside them are those at 2500 and
//   3125: 2530 to 3095.
// - Inner corner: wall 2 goes back from (6000, 0) over the body of wall 1. Its framing stands at 5840 to
//   6000 behind the outer face. The pair reaching 30: 5810 to 5870; the other one, 5970 to 6030, is where
//   the end stud is.
#[test]
fn ends_and_backing_by_rules() {
    let end = |studs, gap| Details {
        end: Some(EndRules { studs, gap }),
        ..Details::default()
    };
    let at_corner = |base, reach| Details {
        corner: Some(CornerRules {
            base,
            reach,
            ..CornerRules::default()
        }),
        ..Details::default()
    };
    let at_tee = |base, reach| Details {
        tee: Some(TeeRules {
            base,
            reach,
            every: 600.0,
        }),
        ..Details::default()
    };
    let inner = Details {
        inner_corner: Some(TeeRules {
            base: Backing::Pair,
            reach: 30.0,
            every: 600.0,
        }),
        ..Details::default()
    };
    let back = || vec![wall(W2, (6000.0, 0.0), (6000.0, -4000.0))];
    type Box = Option<([f64; 4], [f64; 2])>;
    let full = |u0, u1, t: [f64; 2]| Some(([u0, u1, 60.0, 2380.0], t));
    let whole = [0.0, 160.0];
    let nogging = |middle: f64| Some(([2530.0, 3095.0, middle - 80.0, middle + 80.0], [0.0, 60.0]));
    type Case = (&'static str, Details, Vec<Wall>, Vec<(&'static str, Box)>);
    let cases: Vec<Case> = vec![
        (
            "two studs at the end",
            end(2, 60.0),
            vec![],
            vec![
                ("end-stud-start", full(0.0, 60.0, whole)),
                ("end-stud-start2", full(120.0, 180.0, whole)),
                ("end-stud-end2", full(5820.0, 5880.0, whole)),
            ],
        ),
        (
            "none at the end",
            end(0, 0.0),
            vec![],
            vec![("end-stud-start", None)],
        ),
        (
            "flat in the corner",
            at_corner(Backing::Flat, 40.0),
            corner(),
            vec![
                ("end-stud-end", full(6100.0, 6160.0, whole)),
                ("corner-stud-end", full(5940.0, 6100.0, [0.0, 60.0])),
            ],
        ),
        (
            "upright in the corner",
            at_corner(Backing::Upright, 40.0),
            corner(),
            vec![("corner-stud-end", full(5960.0, 6020.0, whole))],
        ),
        (
            "nothing in the corner",
            at_corner(Backing::None, 0.0),
            corner(),
            vec![("corner-stud-end", None)],
        ),
        (
            "a pair behind a wall",
            at_tee(Backing::Pair, 30.0),
            tee(false),
            vec![
                ("junction-stud2-a", full(2970.0, 3030.0, whole)),
                ("junction-stud2-b", full(3070.0, 3130.0, whole)),
            ],
        ),
        (
            "flat behind a wall on the inside",
            at_tee(Backing::Flat, 0.0),
            tee(false),
            vec![("junction-stud2-a", full(2970.0, 3130.0, [0.0, 60.0]))],
        ),
        (
            "flat behind a wall on the outside",
            at_tee(Backing::Flat, 0.0),
            tee(true),
            vec![("junction-stud2-a", full(2970.0, 3130.0, [100.0, 160.0]))],
        ),
        (
            "noggings behind a wall",
            at_tee(Backing::Noggings, 0.0),
            tee(false),
            vec![
                ("junction-stud2-a", None),
                ("junction-nogging2-1", nogging(660.0)),
                ("junction-nogging2-2", nogging(1260.0)),
                ("junction-nogging2-3", nogging(1860.0)),
                ("junction-nogging2-4", None),
            ],
        ),
        (
            "a pair behind an inner corner",
            inner,
            back(),
            vec![
                ("junction-stud2-a", full(5810.0, 5870.0, whole)),
                ("junction-stud2-b", None),
            ],
        ),
    ];
    for (name, details, others, expected) in cases {
        let set = first(details, others);
        let out = build(&set).unwrap();
        for (key, wanted) in expected {
            let key = format!("w1/l0/{key}");
            let Some((place, depth)) = wanted else {
                assert!(out.member(&key).is_none(), "{name}: {key}");
                continue;
            };
            assert_extent(&out, &key, place);
            let m = member(&out, &key);
            let is = [m.wall_min.y, m.wall_max.y];
            assert!(
                close(is[0], depth[0]) && close(is[1], depth[1]),
                "{name}: {is:?}"
            );
            // A timber that lies flat is still 60 x 160 and fills the place that is said.
            let sides = (m.section.width, m.section.height);
            let across = !m.role.is_vertical();
            assert!(across || sides == (60.0, 160.0), "{name}: {sides:?}");
            let (low, high) = world_box(m);
            assert!(
                close(low.y, -depth[1]) && close(high.y, -depth[0]),
                "{name}"
            );
            assert!(close(low.x, place[0]) && close(high.x, place[1]), "{name}");
        }
        assert_nothing_overlaps(&set, &out);
    }
}

// A window 1200 x 1200 at 1500 on a sill of 900 and a door 900 x 2100 at 4000.
// - Two jacks: 1380 to 1440 and 1440 to 1500, the lintel lies on all four: 1380 to 2820. King 1320 to 1380.
// - No jacks, two kings: they stand at the opening, 1440 to 1500 and 1380 to 1440, and the lintel is as
//   long as it, 1500 to 2700.
// - A lintel of 80 x 200 lying flat, no wider than the studs: 80 high, 160 deep.
// - The plate that runs through a door is one of 6000, otherwise there are two, the first ending at 4000.
#[test]
fn openings_by_rules() {
    let rules = |kings, jacks| OpeningRules {
        kings,
        jacks,
        ..OpeningRules::default()
    };
    let through = OpeningRules {
        plate_through: true,
        ..OpeningRules::default()
    };
    let flat = OpeningRules {
        lintel_on_edge: false,
        lintel_small: 80.0,
        lintel_large: 200.0,
        lintel_pieces: 1,
        ..OpeningRules::default()
    };
    type Expected = Vec<(&'static str, [f64; 4])>;
    let cases: Vec<(&str, OpeningRules, Expected, usize)> = vec![
        (
            "two jacks",
            rules(1, 2),
            vec![
                ("o1/jack-left", [1440.0, 1500.0, 60.0, 2100.0]),
                ("o1/jack-left2", [1380.0, 1440.0, 60.0, 2100.0]),
                ("o1/jack-right2", [2760.0, 2820.0, 60.0, 2100.0]),
                ("o1/lintel1", [1380.0, 2820.0, 2100.0, 2260.0]),
                ("o1/king-left", [1320.0, 1380.0, 60.0, 2380.0]),
            ],
            2,
        ),
        (
            "two kings",
            rules(2, 0),
            vec![
                ("o1/king-left", [1440.0, 1500.0, 60.0, 2380.0]),
                ("o1/king-left2", [1380.0, 1440.0, 60.0, 2380.0]),
                ("o1/lintel1", [1500.0, 2700.0, 2100.0, 2260.0]),
            ],
            2,
        ),
        (
            "flat lintel",
            flat,
            vec![("o1/lintel1", [1440.0, 2760.0, 2100.0, 2180.0])],
            2,
        ),
        (
            "one of each",
            rules(1, 1),
            vec![("bottom-plate0", [0.0, 4000.0, 0.0, 60.0])],
            2,
        ),
        (
            "plate through",
            through,
            vec![("bottom-plate0", [0.0, 6000.0, 0.0, 60.0])],
            1,
        ),
    ];
    for (name, rules, expected, plates) in cases {
        let details = Details {
            window: Some(rules),
            door: Some(rules),
            ..Details::default()
        };
        let mut set = first(details, vec![]);
        set.openings = vec![
            Opening::window(OpeningId(1), W1, 1500.0, 1200.0, 1200.0, 900.0),
            Opening::door(OpeningId(2), W1, 4000.0, 900.0, 2100.0),
        ];
        let out = build(&set).unwrap();
        for (key, place) in expected {
            let key = format!("w1/l0/{key}");
            assert_extent(&out, &key, place);
        }
        assert_eq!(
            count(&out, MemberRole::BottomPlate),
            plates,
            "{name}: plates"
        );
        assert_nothing_overlaps(&set, &out);
    }
}

// Two sill plates of 40 in larch and one top plate of 80: the studs stand from 80 to 2420. The plate on
// which they stand has the usual key.
#[test]
fn plates_by_rules() {
    let details = Details {
        foot: Some(PlateRules {
            pieces: 2,
            thickness: 40.0,
            material: "Lärche".to_owned(),
        }),
        head: Some(PlateRules {
            pieces: 1,
            thickness: 80.0,
            material: String::new(),
        }),
        ..Details::default()
    };
    let out = build(&first(details, vec![])).unwrap();
    assert_extent(&out, "w1/l0/bottom-plate0", [0.0, 6000.0, 40.0, 80.0]);
    assert_extent(&out, "w1/l0/bottom-plate0.1", [0.0, 6000.0, 0.0, 40.0]);
    assert_extent(&out, "w1/l0/top-plate1", [0.0, 6000.0, 2420.0, 2500.0]);
    assert_extent(&out, "w1/l0/stud1", [595.0, 655.0, 80.0, 2420.0]);
    assert!(out.member("w1/l0/top-plate2").is_none());
    let material = |key: &str| member(&out, key).material.clone();
    assert_eq!(material("w1/l0/bottom-plate0.1"), "Lärche");
    assert_eq!(material("w1/l0/top-plate1"), "C24");
}

// Wall 1 is 6000 long and comes first, wall 2 is 4000 long. What was said of the two walls goes before
// the rules, and the rules of the first wall before those of the second.
#[test]
fn which_wall_runs_through() {
    use Runs::{First, Longer, Shorter};
    let said = |runs_through, butts| RunThrough {
        runs_through,
        butts,
    };
    let cases = [
        (None, None, None, W1),
        (Some(First), Some(Shorter), None, W1),
        (Some(Longer), None, None, W1),
        (Some(Shorter), None, None, W2),
        (None, Some(Shorter), None, W2),
        (Some(Shorter), None, Some(said(W1, W2)), W1),
        (Some(Longer), None, Some(said(W2, W1)), W2),
    ];
    for (of_first, of_second, said, expected) in cases {
        let rules = |runs: Option<Runs>| Details {
            corner: runs.map(|runs| CornerRules {
                runs,
                ..CornerRules::default()
            }),
            ..Details::default()
        };
        let mut set = first(rules(of_first), corner());
        set.walls[1].details = rules(of_second);
        set.run_through = said.into_iter().collect();
        let junctions = junctions(&set).unwrap();
        assert_eq!(
            junctions[0].runs_through, expected,
            "{of_first:?} {of_second:?} {said:?}"
        );
    }
}

// What was chosen for one place goes before the rules of the wall: two jacks at this window only, a pair
// behind the end of wall 2 although wall 1 has noggings, and an upright nailing base at a corner whose
// wall has a flat one, said at the end of the wall that butts.
#[test]
fn one_place_can_differ() {
    let own = |details| {
        Some(Chosen {
            name: "Anders".to_owned(),
            details,
        })
    };
    let tee_rules = |base| Details {
        tee: Some(TeeRules {
            base,
            ..TeeRules::default()
        }),
        ..Details::default()
    };
    let corner_rules = |base| Details {
        corner: Some(CornerRules {
            base,
            ..CornerRules::default()
        }),
        ..Details::default()
    };
    let mut set = first(tee_rules(Backing::Noggings), tee(false));
    set.walls[1].start_detail = own(tee_rules(Backing::Pair));
    set.openings = [(1, 800.0), (2, 4000.0)]
        .map(|(id, at)| Opening::window(OpeningId(id), W1, at, 1000.0, 1200.0, 900.0))
        .to_vec();
    set.openings[1].detail = own(Details {
        window: Some(OpeningRules {
            jacks: 2,
            ..OpeningRules::default()
        }),
        ..Details::default()
    });
    let out = build(&set).unwrap();
    assert!(out.member("w1/l0/junction-stud2-a").is_some());
    assert!(out.member("w1/l0/o1/jack-left2").is_none());
    assert!(out.member("w1/l0/o2/jack-left2").is_some());

    let mut set = first(corner_rules(Backing::Flat), corner());
    set.walls[1].start_detail = own(corner_rules(Backing::Upright));
    let out = build(&set).unwrap();
    assert_extent(
        &out,
        "w1/l0/corner-stud-end",
        [5970.0, 6030.0, 60.0, 2380.0],
    );
}

// Under a gable that rises from 2500 to 5500 in the middle, with rules for everything: nothing
// overlaps, and a stud that lies flat is cut under the slope like the others. That behind wall 2 stands at
// 1420 to 1580: the edge is at 2500 + 1420 = 3920 on its left, and the two plates, 120 square to a slope
// of 45 degrees, reach 120 * √2 down.
#[test]
fn a_flat_stud_follows_the_slope() {
    let details = Details {
        tee: Some(TeeRules {
            base: Backing::Flat,
            ..TeeRules::default()
        }),
        end: Some(EndRules { studs: 2, gap: 0.0 }),
        ..Details::default()
    };
    let mut guest = wall(W2, (1450.0, 0.0), (1450.0, 3000.0));
    guest.layers = vec![Layer::framing(100.0)];
    let mut set = first(details, vec![guest]);
    set.walls[0].line = line(&[(0.0, 2500.0), (3000.0, 5500.0), (6000.0, 2500.0)]);
    let out = build(&set).unwrap();
    let stud = member(&out, "w1/l0/junction-stud2-a");
    let low = 2500.0 + 1420.0 - 120.0 * 2.0_f64.sqrt();
    let heights: Vec<f64> = stud.shape.iter().map(|corner| corner.y).collect();
    assert!(heights.iter().any(|h| close(*h, low)), "{heights:?}");
    assert!(heights.iter().any(|h| close(*h, low + 160.0)));
    assert!(close(stud.length, low + 160.0 - 60.0));
    assert_eq!((stud.cuts.len(), stud.section.width), (1, 60.0));
    for m in out.members_of(W1).filter(|m| m.key != stud.key) {
        let beside = m.wall_min.y > stud.wall_max.y - 1e-6;
        let both = common_area(&m.shape, &stud.shape);
        assert!(beside || both < 1e-3, "{}", m.key);
    }
}

/// The other wall stands from 3000 to 3100, and the stud at its one edge wants 2970 to 3030. The jack of a window
/// beside it stands up to 2980: 10 of that place are filled, and the stud stands beside it. A jack up to 3010 fills 40,
/// which will do. Is the window right behind the other wall, there is no room, and that is said.
#[test]
fn a_stud_behind_a_wall_makes_room_for_a_window() {
    let cases = [
        (1920.0, 1000.0, Some([2980.0, 3040.0]), 0),
        (1950.0, 1000.0, None, 0),
        (2500.0, 1000.0, None, 1),
    ];
    for (from, wide, wanted, notes) in cases {
        let mut set = first(Details::default(), tee(false));
        set.openings = vec![Opening::window(OpeningId(1), W1, from, wide, 1200.0, 900.0)];
        let out = build(&set).unwrap();
        let stud = out.member("w1/l0/junction-stud2-a");
        let is = stud.map(|m| [m.wall_min.x, m.wall_max.x]);
        assert_eq!(is, wanted, "window from {from}");
        assert_eq!(out.edge_notes.len(), notes, "{:?}", out.edge_notes);
        assert_nothing_overlaps(&set, &out);
    }
}

/// A file may say anything about screws. What nobody can use is left out, the rest of the wall stays, and what is not
/// said comes from the common presets.
#[test]
fn rules_for_screws_are_read_as_far_as_they_can_be_used() {
    let read = |screws: &str| -> Details {
        serde_json::from_str(&format!(r#"{{"head":{{}},"screws":{screws}}}"#)).unwrap()
    };
    let mixed = read(
        r#"{"foot":{"diameter":10,"length":180},"corner":{"diameter":1e9},"tee":{"rows":3},
            "joint":{"spacing":"wide"},"window":{"diameter":8},"nowhere":{},"on_wall":{}}"#,
    );
    let foot = ScrewRule {
        diameter: 10.0,
        length: Some(180.0),
        ..ScrewRule::default()
    };
    let wanted = [
        (Situation::Foot, foot),
        (Situation::OnWall, ScrewRule::default()),
    ];
    assert_eq!(mixed.screws, wanted.into_iter().collect());
    let situations: Vec<Situation> = mixed.situations().collect();
    assert_eq!(
        situations,
        [Situation::Foot, Situation::OnWall, Situation::Head]
    );
    // Taken from another one, a rule comes and goes with its situation, and without any nothing is written.
    let mut other = mixed.clone();
    other.take(Situation::Foot, &Details::default());
    other.take(Situation::OnWall, &Details::default());
    let text = serde_json::to_string(&other).unwrap();
    assert!(
        other.screws.is_empty() && !text.contains("screws"),
        "{text}"
    );
}
