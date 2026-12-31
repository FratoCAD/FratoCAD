//! Walls that are taken apart into elements. Framing of 60 x 160 at 625 from the start, 2500 high.

use std::collections::BTreeSet;

use super::*;

fn wall(length: f64) -> Wall {
    framing_wall(W1, (0.0, 0.0), (length, 0.0), Side::Right)
}

fn limits(longest: f64, heaviest: f64) -> JointRules {
    JointRules {
        longest,
        heaviest,
        ..JointRules::default()
    }
}

/// The joints by name and place.
fn joints(out: &WallOutput) -> Vec<(String, f64)> {
    let own = out.segments.iter().filter(|s| !s.in_gable).skip(1);
    own.map(|segment| (segment.joint.clone(), segment.from))
        .collect()
}

// A wall of 14 000 for elements of at most 6000 needs three; even ones would be joined at 4666.7 and
// 9333.3. The nearest studs of the grid are 4375 (7 x 625) and 9375 (15 x 625).
//
// - A window from 4000 to 5200 has a jack and a king on each side, so 3880 to 5320 are taken. A joint
//   needs 60 on each side: of the lines around 4666.7 the ones at 3750 (916.7 away) and 5625 (958.3) are
//   free.
// - One put at 4000 stays there. The rest of 10 000 is to be joined at 9000: 8750 is nearer than 9375.
// - One put at 4500 is in the window and goes to 3750. The rest of 10 250 is long enough for one more, at
//   8875: 8750.
// - A door from 500 to 13 500 leaves no place at all.
// - One from 4000 to 9000 takes 3880 to 9120, so 3750 to 9375 stays longer than 3000. The rest is halved by itself: at 1875,
//   and near 11 687.5 at 11 875.
// - Where another wall stands at 3000 to 3100, the lines at 2500 and 3750 are free, not that at 3125. If the studs
//   beside it stand out by 500, 2500 to 3600 are taken, and a joint wanted at 3050 goes to 3750.
// - In 10 000 there would be two elements of 5000. Sheets that lap 30 make the first one longer than that, so there
//   are three, and of the lines around 3333.3 and 6666.7 those at 3125 and 6875 are the nearest.
#[test]
fn joints_keep_to_the_limits_and_clear_of_what_is_in_the_way() {
    let window = || Opening::window(OpeningId(1), W1, 4000.0, 1200.0, 1200.0, 900.0);
    let door = Opening::door(OpeningId(1), W1, 500.0, 13_000.0, 2000.0);
    let cases = [
        (
            "even",
            vec![],
            None,
            6000.0,
            vec![("a1", 4375.0), ("a2", 9375.0)],
        ),
        (
            "window",
            vec![window()],
            None,
            6000.0,
            vec![("a1", 3750.0), ("a2", 9375.0)],
        ),
        ("by hand", vec![], Some(4000.0), 0.0, vec![("j7", 4000.0)]),
        (
            "both",
            vec![],
            Some(4000.0),
            6000.0,
            vec![("j7", 4000.0), ("a1", 8750.0)],
        ),
        (
            "moved",
            vec![window()],
            Some(4500.0),
            6000.0,
            vec![("j7", 3750.0), ("a1", 8750.0)],
        ),
        ("no place", vec![door], None, 6000.0, vec![]),
        (
            "wide door",
            vec![Opening::door(OpeningId(1), W1, 4000.0, 5000.0, 2000.0)],
            None,
            3000.0,
            vec![
                ("a1", 1875.0),
                ("a2", 3750.0),
                ("a3", 9375.0),
                ("a4", 11_875.0),
            ],
        ),
        ("short enough", vec![], None, 14_000.0, vec![]),
    ];
    for (name, openings, by_hand, longest, expected) in cases {
        let mut wall = wall(14_000.0);
        wall.details.joint = Some(limits(longest, 0.0));
        let by_hand = by_hand.map(|position| WallJoint { id: 7, position });
        wall.joints = by_hand.into_iter().collect();
        let set = one(wall, openings);
        let out = build(&set).unwrap();
        let expected: Vec<(String, f64)> = expected
            .into_iter()
            .map(|(name, at)| (name.to_owned(), at))
            .collect();
        assert_eq!(joints(&out), expected, "{name}");
        assert_nothing_overlaps(&set, &out);
        let note = match name {
            "moved" => Some(SegmentNote::NoRoom {
                wall: W1,
                joint: 7,
                from: 4500.0,
                to: Some(3750.0),
            }),
            "no place" => Some(SegmentNote::TooLarge {
                wall: W1,
                index: 0,
                length: 14_000.0,
                weight: out.notes.iter().find_map(weight).unwrap_or_default(),
                has_room: false,
            }),
            "wide door" => Some(SegmentNote::TooLarge {
                wall: W1,
                index: 2,
                length: 5625.0,
                weight: out.notes.iter().find_map(weight).unwrap_or_default(),
                has_room: false,
            }),
            _ => None,
        };
        assert_eq!(out.notes, Vec::from_iter(note), "{name}");
    }

    let mut host = wall(6000.0);
    host.joints = vec![WallJoint {
        id: 1,
        position: 3050.0,
    }];
    let mut guest = framing_wall(W2, (3000.0, 0.0), (3000.0, 3000.0), Side::Right);
    guest.layers = vec![Layer::framing(100.0)];
    for (reach, expected) in [(0.0, 2500.0), (500.0, 3750.0)] {
        let mut host = host.clone();
        host.details.tee = Some(TeeRules {
            reach,
            ..TeeRules::default()
        });
        let set = WallSet {
            walls: vec![host, guest.clone()],
            ..WallSet::default()
        };
        let out = build(&set).unwrap();
        assert_eq!(joints(&out), [("j1".to_owned(), expected)], "{reach}");
    }

    // Sheets inside count only where there are some.
    let sheet = Layer::panel("", 15.0, "OSB");
    let bare = vec![Layer::framing(160.0)];
    let lined = vec![sheet, Layer::framing(160.0)];
    let halves = vec![("a1".to_owned(), 5000.0)];
    let thirds = vec![("a1".to_owned(), 3125.0), ("a2".to_owned(), 6875.0)];
    let cases = [
        ([30.0, 0.0], bare.clone(), &thirds),
        ([0.0, 30.0], bare, &halves),
        ([0.0, 30.0], lined, &thirds),
    ];
    for ([sheet_lap, sheet_lap_inside], layers, expected) in cases {
        let mut lapped = wall(10_000.0);
        lapped.layers = layers;
        lapped.details.joint = Some(JointRules {
            sheet_lap,
            sheet_lap_inside,
            ..limits(5000.0, 0.0)
        });
        let out = build(&one(lapped, vec![])).unwrap();
        assert_eq!(&joints(&out), expected, "{sheet_lap} {sheet_lap_inside}");
    }
}

fn weight(note: &SegmentNote) -> Option<f64> {
    match note {
        SegmentNote::TooLarge { weight, .. } => Some(*weight),
        SegmentNote::NoRoom { .. }
        | SegmentNote::TooManyJoints { .. }
        | SegmentNote::LapBeside { .. } => None,
    }
}

// Only a sheet 100 thick of 500 kg per cubic metre: 6 x 2.5 x 0.1 x 500 = 750 kg, 125 kg per metre. In
// halves it would be joined at 3000, and the nearest line is 3125: 390.625 and 359.375 kg. That is too
// much for 360 kg, so three: 2000 and 4000 become 1875 and 3750, with 234.375, 234.375 and 281.25 kg.
#[test]
fn elements_keep_to_their_weight() {
    let cases = [
        (800.0, vec![]),
        (400.0, vec![390.625, 359.375]),
        (360.0, vec![234.375, 234.375, 281.25]),
    ];
    for (heaviest, expected) in cases {
        let mut wall = wall(6000.0);
        wall.layers = vec![Layer::new("", 100.0, "", LayerRole::Panel)];
        wall.details.joint = Some(limits(0.0, heaviest));
        let out = build_with(&one(wall, vec![]), &|_| 500.0).unwrap();
        let weights: Vec<f64> = out.segments.iter().map(|s| s.weight).collect();
        assert_eq!(weights.len(), expected.len(), "{heaviest}: {weights:?}");
        let mut both = weights.iter().zip(&expected);
        assert!(both.all(|(a, b)| close(*a, *b)), "{heaviest}: {weights:?}");
        assert!(out.notes.is_empty(), "{heaviest}: {:?}", out.notes);
    }

    // Two windows between timbers, 250 kg together, take the place of 50 kg of the sheet: 950 kg. The limit of 800 holds for the element with
    // the window in it, 390.625 + 200, or for the 700 kg without it.
    let cases = [(false, vec![590.625, 359.375]), (true, vec![])];
    for (windows_later, expected) in cases {
        let mut wall = wall(6000.0);
        wall.layers = vec![Layer::new("", 100.0, "", LayerRole::Panel)];
        wall.details.joint = Some(JointRules {
            windows_later,
            ..limits(0.0, 800.0)
        });
        let mut window = Opening::window(OpeningId(1), W1, 500.0, 1000.0, 1000.0, 900.0);
        window.filled = vec![100.0, 150.0];
        let out = build_with(&one(wall, vec![window]), &|_| 500.0).unwrap();
        let weights: Vec<f64> = out.segments.iter().map(|s| s.weight).collect();
        let mut both = weights.iter().zip(&expected);
        let is_like = both.all(|(a, b)| close(*a, *b));
        assert!(is_like && weights.len() == expected.len(), "{weights:?}");
    }
}

// A wall of 10 000 with a joint at 5000, sheets of 15 on both sides, outer ones lapping 30, and the joint
// of the upper top plate 600 beside it. The outer sheets begin on the same lines as the inner ones, so
// the first of the second element is 30 narrower.
#[test]
fn what_stands_at_a_joint() {
    let mut wall = wall(10_000.0);
    let sheet = || Layer::new("", 15.0, "", LayerRole::Panel);
    wall.layers = vec![sheet(), Layer::framing(160.0), sheet()];
    wall.joints = vec![WallJoint {
        id: 3,
        position: 5000.0,
    }];
    wall.details.joint = Some(JointRules {
        sheet_lap: 30.0,
        plate_lap: 600.0,
        ..limits(0.0, 0.0)
    });
    let set = one(wall, vec![]);
    let out = build(&set).unwrap();
    let cases = [
        ("bottom-plate0", [0.0, 5000.0, 0.0, 60.0], Some(0)),
        ("j3/bottom-plate0", [5000.0, 10_000.0, 0.0, 60.0], Some(1)),
        ("top-plate1", [0.0, 5000.0, 2380.0, 2440.0], Some(0)),
        ("j3/top-plate1", [5000.0, 10_000.0, 2380.0, 2440.0], Some(1)),
        ("top-plate2", [0.0, 5600.0, 2440.0, 2500.0], None),
        ("j3/top-plate2", [5600.0, 10_000.0, 2440.0, 2500.0], None),
        ("joint-stud-end", [4940.0, 5000.0, 60.0, 2380.0], Some(0)),
        (
            "j3/joint-stud-start",
            [5000.0, 5060.0, 60.0, 2380.0],
            Some(1),
        ),
        ("end-stud-start", [0.0, 60.0, 60.0, 2380.0], Some(0)),
        ("end-stud-end", [9940.0, 10_000.0, 60.0, 2380.0], Some(1)),
        ("stud9", [5595.0, 5655.0, 60.0, 2380.0], Some(1)),
    ];
    for (key, expected, segment) in cases {
        let key = format!("w1/l1/{key}");
        assert_extent(&out, &key, expected);
        assert_eq!(member(&out, &key).segment, segment, "{key}");
    }
    assert!(out.member("w1/l1/stud8").is_none(), "a stud in the joint");
    for (layer, joint) in [(0, 5000.0), (2, 5030.0)] {
        let sheets = |segment: usize| {
            let own = out.panels.iter();
            own.filter(move |p| p.layer == layer && p.segment == Some(segment))
        };
        let end = sheets(0).map(|p| p.wall_max.x).fold(0.0, f64::max);
        let first = sheets(1).min_by(|a, b| a.wall_min.x.total_cmp(&b.wall_min.x));
        let first = first.map(|p| (p.wall_min.x, p.wall_max.x));
        assert!(close(end, joint), "{layer}: {end}");
        assert_eq!(first, Some((joint, 6250.0)), "{layer}");
    }
    assert_nothing_overlaps(&set, &out);
}

// A wall of 8000 x 2700 with a joint at 4375 (7 x 625), sheets of 15 on both sides and an installation layer of 50 inside.
// The sheets of 1250 begin anew at the joint: with 27 the last one of the first element goes from 3750 to 4402 and the next
// one from there to 5625, without a lap they meet at 4375. A sheet that is 27 wider weighs 27 x 2700 x 15 x 500 kg/m³ = 0.547 kg more.
// The first stud of the second element lies from 4375 to 4435: 55 leaves 5 of it for the next sheet.
#[test]
fn sheets_lap_over_a_joint_on_each_side_for_itself() {
    let ways = [Side::Right, Side::Left].map(|side| [false, true].map(|is_back| (side, is_back)));
    let cases = [
        ([0.0, 0.0], [None, None]),
        ([27.0, 0.0], [None, None]),
        ([0.0, 27.0], [None, None]),
        ([27.0, 40.0], [None, None]),
        ([55.0, 0.0], [Some(55.0), None]),
        ([27.0, 55.0], [None, Some(55.0)]),
    ];
    for (side, is_back) in ways.into_iter().flatten() {
        let build_lapped = |[sheet_lap_inside, sheet_lap]: [f64; 2]| {
            let (from, to) = if is_back {
                (8000.0, 0.0)
            } else {
                (0.0, 8000.0)
            };
            let mut wall = framing_wall(W1, (from, 0.0), (to, 0.0), side);
            wall.height = 2700.0;
            wall.panels.sheet_length = 2800.0;
            wall.panels.length_by = LengthBy::Hand;
            let sheet = || Layer::panel("", 15.0, "OSB");
            let battens = Layer::new("", 50.0, "", LayerRole::BattensHorizontal);
            wall.layers = vec![battens, sheet(), Layer::framing(160.0), sheet()];
            wall.joints = vec![WallJoint {
                id: 1,
                position: 4375.0,
            }];
            wall.details.joint = Some(JointRules {
                sheet_lap,
                sheet_lap_inside,
                ..limits(0.0, 0.0)
            });
            let set = one(wall, vec![]);
            let weight = |own: &Layer| {
                if own.role == LayerRole::Panel {
                    500.0
                } else {
                    0.0
                }
            };
            let out = build_with(&set, &weight).unwrap();
            assert_nothing_overlaps(&set, &out);
            (set, out)
        };
        let (_, plain) = build_lapped([0.0, 0.0]);
        for (laps, beside) in cases {
            let name = format!("{side:?}, back: {is_back}, {laps:?}");
            let (set, out) = build_lapped(laps);
            let boxes = all_boxes(&set, &out);
            let joint = if is_back { 3625.0 } else { 4375.0 };
            for (layer, lap) in [(1, laps[0]), (3, laps[1])] {
                let sheets = out.panels.iter().filter(|own| own.layer == layer);
                let mut found: Vec<[f64; 2]> = sheets
                    .map(|own| boxes.iter().find(|(key, _)| *key == own.key).unwrap().1)
                    .map(|(low, high)| [low.x, high.x])
                    .filter(|x| x.iter().any(|x| (x - joint).abs() < 60.0))
                    .collect();
                found.sort_by(|a, b| a[0].total_cmp(&b[0]));
                let edge = 4375.0 + lap;
                let expected = if is_back {
                    [[2375.0, 8000.0 - edge], [8000.0 - edge, 4250.0]]
                } else {
                    [[3750.0, edge], [edge, 5625.0]]
                };
                assert_eq!(found, expected, "{name}, layer {layer}");
            }
            // The battens before the inner sheet end where it does.
            let battens = out.members.iter().filter(|own| own.layer == 0);
            let ends: BTreeSet<i64> = battens.map(|own| own.wall_max.x.round() as i64).collect();
            let edge = (4375.0 + laps[0]).round() as i64;
            assert_eq!(ends, BTreeSet::from([edge, 8000]), "{name}");
            let more = (laps[0] + laps[1]) * 2700.0 * 15.0 * 500e-9;
            let weights =
                [&plain, &out].map(|out| [out.segments[0].weight, out.segments[1].weight]);
            assert!(
                (weights[1][0] - weights[0][0] - more).abs() < 1e-6,
                "{name}: {weights:?}"
            );
            assert!(
                (weights[0][1] - weights[1][1] - more).abs() < 1e-6,
                "{name}: {weights:?}"
            );
            let notes = [true, false].into_iter().zip(beside);
            let notes = notes.filter_map(|(is_inside, lap)| {
                Some(SegmentNote::LapBeside {
                    wall: W1,
                    at: 4375.0,
                    is_inside,
                    lap: lap?,
                })
            });
            let mut told = out.notes.clone();
            told.retain(|note| matches!(note, SegmentNote::LapBeside { .. }));
            assert_eq!(told, notes.collect::<Vec<_>>(), "{name}");
        }
    }
}

// However a wall is taken apart, its sheets cover the same area, each part has a key of its own and lies
// in its element, and a stud that stays keeps its key and its place.
#[test]
fn nothing_gets_lost_between_elements() {
    let sheet = || Layer::new("", 15.0, "", LayerRole::Panel);
    let long = |wall: &mut Wall| {
        wall.layers = vec![
            sheet(),
            Layer::framing(160.0),
            sheet(),
            Layer::new("", 40.0, "", LayerRole::BattensVertical),
        ];
    };
    let mut plain = wall(12_000.0);
    long(&mut plain);
    let mut corner = framing_wall(W2, (12_000.0, 0.0), (12_000.0, 4000.0), Side::Right);
    long(&mut corner);
    let tee = framing_wall(WallId(3), (3000.0, 0.0), (3000.0, 3000.0), Side::Right);
    let meeting = WallSet {
        walls: vec![plain.clone(), corner, tee],
        openings: vec![
            Opening::window(OpeningId(1), W1, 6000.0, 1200.0, 1200.0, 900.0),
            Opening::door(OpeningId(2), W1, 8500.0, 1000.0, 2100.0),
        ],
        ..WallSet::default()
    };
    let ridge = [(0.0, 2500.0), (6000.0, 5000.0), (12_000.0, 2500.0)];
    let ridge: Vec<DVec2> = ridge.map(|(u, h)| DVec2::new(u, h)).to_vec();
    let mut gable = plain.clone();
    gable.line.clone_from(&ridge);
    let mut apart = gable.clone();
    apart.gable_apart = true;
    let mut on_slope = plain;
    on_slope.foot = Some((DVec2::new(0.0, 0.0), DVec2::new(12_000.0, 1000.0)));
    on_slope.line = vec![DVec2::new(0.0, 3000.0), DVec2::new(12_000.0, 4000.0)];
    let cases = [
        ("meeting", meeting),
        ("gable", one(gable, vec![])),
        ("gable apart", one(apart, vec![])),
        ("on a slope", one(on_slope, vec![])),
    ];
    for (name, set) in cases {
        let whole = build(&set).unwrap();
        let mut set = set;
        set.walls[0].details.joint = Some(JointRules {
            sheet_lap: 30.0,
            sheet_lap_inside: 27.0,
            plate_lap: 600.0,
            ..limits(4000.0, 0.0)
        });
        let out = build(&set).unwrap();
        assert!(joints(&out).len() >= 2, "{name}: {:?}", joints(&out));
        for layer in [0, 2] {
            let area = |out: &WallOutput| out.sums[0].layers[layer].panel_area;
            let (a, b) = (area(&whole), area(&out));
            assert!((a - b).abs() < 1e-3 * a, "{name}, layer {layer}: {a} {b}");
        }
        let members = out.members.iter().map(|m| m.key.as_str());
        let keys: Vec<&str> = members
            .chain(out.panels.iter().map(|p| p.key.as_str()))
            .collect();
        let several: BTreeSet<&str> = keys.iter().copied().collect();
        assert_eq!(several.len(), keys.len(), "{name}: a key twice");
        for member in out.members.iter().filter(|m| m.wall == W1) {
            let Some(own) = member.segment else {
                continue;
            };
            let segment = &out.segments[own];
            let (from, to) = (segment.from - 60.0, segment.to + 60.0);
            let is_inside = member.wall_min.x > from && member.wall_max.x < to;
            assert!(is_inside, "{name}: {} is beyond its element", member.key);
            let before = whole.member(&member.key);
            if member.key.contains("/stud") {
                let place = |m: &Member| (m.wall_min.x, m.wall_max.x);
                assert_eq!(
                    before.map(place),
                    Some(place(member)),
                    "{name}: {}",
                    member.key
                );
            }
        }
    }
}

/// What fills a layer lies between its edges and the openings, in every element for itself. The window takes
/// 1200 x 1200 of the second one.
#[test]
fn a_filling_has_the_room_of_its_element() {
    let mut wall = wall(6000.0);
    wall.joints = vec![WallJoint {
        id: 1,
        position: 3125.0,
    }];
    wall.layers[0].fill = "Mineral wool".to_owned();
    let window = Opening::window(OpeningId(1), W1, 4000.0, 1200.0, 1200.0, 900.0);
    let out = build(&one(wall, vec![window])).unwrap();
    let rooms = out.fillings.iter().map(|own| {
        assert_eq!(
            (own.thickness, own.material.as_str()),
            (160.0, "Mineral wool")
        );
        (own.segment, own.outline.area().round())
    });
    let expected = [
        (Some(0), 3125.0 * 2500.0),
        (Some(1), 2875.0 * 2500.0 - 1200.0 * 1200.0),
    ];
    assert_eq!(rooms.collect::<Vec<_>>(), expected);
}

/// Lines every 400 over 100 000: 249 joints would keep to the limit, and that is more than there may be. Half as long takes
/// 124, one on each line.
#[test]
fn there_are_no_more_joints_than_there_may_be() {
    for (length, count, are_too_many) in [(100_000.0, MAX_BY_LIMIT, true), (50_000.0, 124, false)] {
        let cutting = Cutting {
            ends: (0.0, length),
            lines: (1..250).map(|line| f64::from(line) * 400.0).collect(),
            limits: Limits {
                longest: 400.0,
                ..Limits::default()
            },
            ..Cutting::default()
        };
        let found = cutting.joints(Vec::new());
        assert_eq!(
            (found.cuts.len(), found.are_too_many),
            (count, are_too_many)
        );
        let places: Vec<f64> = found.cuts.iter().map(|cut| cut.at).collect();
        assert!(places.is_sorted_by(|a, b| b - a >= SHORTEST_ELEMENT));
        assert_eq!(places.last(), Some(&(length - 400.0)));
    }
}
