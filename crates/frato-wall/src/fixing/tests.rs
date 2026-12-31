use super::*;

const SLOPE: f64 = 0.75;

fn block(x: (f64, f64), z: (f64, f64), along: DVec2) -> Support {
    let corner = |x, z| DVec2::new(x, z);
    Support {
        outline: vec![
            corner(x.0, z.0),
            corner(x.1, z.0),
            corner(x.1, z.1),
            corner(x.0, z.1),
        ],
        along,
        stands: Stands::Here,
    }
}

fn stud(from: f64, to: f64, z: (f64, f64)) -> Support {
    block((from, to), z, DVec2::Y)
}

fn plate(x: (f64, f64), from: f64, to: f64) -> Support {
    block(x, (from, to), DVec2::X)
}

/// Sill and top plate 60 of a wall 2700 high, and studs between them.
fn wall(studs: &[(f64, f64)]) -> Vec<Support> {
    let mut all = vec![
        plate((-3000.0, 3000.0), 0.0, 60.0),
        plate((-3000.0, 3000.0), 2640.0, 2700.0),
    ];
    let studs = studs.iter().map(|own| stud(own.0, own.1, (60.0, 2640.0)));
    all.extend(studs);
    all
}

/// The end of an element at 625, so high, with its last stud, and the first one of the next element.
fn joint(high: f64) -> Vec<Support> {
    let mut all = Vec::new();
    for (stands, x) in [
        (Stands::Here, (-3000.0, 625.0)),
        (Stands::There, (625.0, 3000.0)),
    ] {
        let plates = [(0.0, 60.0), (high - 60.0, high)].map(|(a, b)| plate(x, a, b));
        all.extend(plates.map(|own| Support { stands, ..own }));
    }
    let upright = (60.0, high - 60.0);
    all.push(stud(-30.0, 30.0, upright));
    all.push(stud(565.0, 625.0, upright));
    all.push(Support {
        stands: Stands::There,
        ..stud(625.0, 685.0, upright)
    });
    all
}

fn sheet(corners: &[(f64, f64)]) -> Region {
    let corners = corners.iter().map(|own| DVec2::new(own.0, own.1));
    Region::new(corners.collect(), Vec::new()).unwrap()
}

fn whole(width: f64, height: f64) -> Region {
    Region::rectangle(width, height).unwrap()
}

/// The sheet cut away beside and round a window.
fn window() -> (Region, Vec<Support>) {
    let sheet = sheet(&[
        (0.0, 0.0),
        (1250.0, 0.0),
        (1250.0, 900.0),
        (655.0, 900.0),
        (655.0, 2100.0),
        (1250.0, 2100.0),
        (1250.0, 2700.0),
        (0.0, 2700.0),
    ]);
    let mut timbers = wall(&[(-30.0, 30.0), (595.0, 655.0), (1220.0, 1280.0)]);
    timbers.push(plate((655.0, 1220.0), 840.0, 900.0));
    timbers.push(plate((655.0, 1220.0), 2100.0, 2200.0));
    (sheet, timbers)
}

/// 1250 wide under a slope of 3 in 4, 1000 high at the left. The sloping plate is 60 thick, 75 upright.
fn gable() -> (Region, Vec<Support>) {
    let top = |x: f64| 1000.0 + SLOPE * x;
    let sheet = sheet(&[
        (0.0, 0.0),
        (1250.0, 0.0),
        (1250.0, top(1250.0)),
        (0.0, top(0.0)),
    ]);
    let upright = |from: f64| {
        let (a, b) = (from, from + 60.0);
        Support {
            outline: vec![
                DVec2::new(a, 60.0),
                DVec2::new(b, 60.0),
                DVec2::new(b, top(b) - 75.0),
                DVec2::new(a, top(a) - 75.0),
            ],
            along: DVec2::Y,
            stands: Stands::Here,
        }
    };
    let (a, b) = (-400.0, 1600.0);
    let sloping = Support {
        outline: vec![
            DVec2::new(a, top(a) - 75.0),
            DVec2::new(b, top(b) - 75.0),
            DVec2::new(b, top(b)),
            DVec2::new(a, top(a)),
        ],
        along: DVec2::new(1.0, SLOPE).normalize(),
        stands: Stands::Here,
    };
    let sill = plate((-400.0, 1600.0), 0.0, 60.0);
    let timbers = vec![
        sill,
        sloping,
        upright(-30.0),
        upright(595.0),
        upright(1220.0),
    ];
    (sheet, timbers)
}

/// 2500 x 1250 on joists every 625, on request with noggings under the long edges.
fn floor(has_noggings: bool) -> (Region, Vec<Support>) {
    let mut timbers: Vec<Support> = (0..5)
        .map(|on| 625.0 * f64::from(on))
        .map(|x| stud(x - 30.0, x + 30.0, (-1000.0, 3000.0)))
        .collect();
    if has_noggings {
        for bay in 0..4 {
            let x = 625.0 * f64::from(bay);
            for z in [0.0, 1250.0] {
                timbers.push(plate((x + 30.0, x + 595.0), z - 30.0, z + 30.0));
            }
        }
    }
    (whole(2500.0, 1250.0), timbers)
}

fn moved(point: DVec2, angle: f64, is_mirrored: bool) -> DVec2 {
    let point = DVec2::new(if is_mirrored { -point.x } else { point.x }, point.y);
    DVec2::from_angle(angle).rotate(point)
}

struct Case {
    name: &'static str,
    sheet: (Region, Vec<Support>),
    rule: Fixing,
    count: u32,
    free: Vec<f64>,
    tight: usize,
    other: usize,
    on_site: u32,
}

/// The cases of section 8 of the specification, where the numbers are derived, and some more. Each one as
/// it is, turned by 1, 23 and 45 degrees and mirrored.
#[test]
fn every_sheet_gets_the_places_counted_by_hand() {
    let usual = Fixing::preset(FixingKind::Staple);
    let halves = [(-30.0, 30.0), (595.0, 655.0), (1220.0, 1280.0)];
    let wholes = [(0.0, 60.0), (595.0, 655.0), (1190.0, 1250.0)];
    let on = |width: f64| {
        let half = width / 2.0;
        wall(&[
            (-half, half),
            (595.0, 655.0),
            (1250.0 - half, 1250.0 + half),
        ])
    };
    let two = Fixing {
        rows: 2,
        ..usual.clone()
    };
    let at = |distance: f64| Fixing {
        distance: Some(distance),
        ..usual.clone()
    };
    let full = || whole(1250.0, 2700.0);
    let plain = |name, sheet, count| Case {
        name,
        sheet,
        rule: usual.clone(),
        count,
        free: Vec::new(),
        tight: 0,
        other: 0,
        on_site: 0,
    };
    // A round hole of 100 between the studs, in 24 pieces of 2 x 50 x sin 7.5° = 13.05.
    let ring = (0..24).map(|on| f64::from(on) * std::f64::consts::TAU / 24.0);
    let ring = ring.map(|angle| DVec2::new(300.0, 1200.0) + 50.0 * DVec2::from_angle(angle));
    let holed = Region::new(full().outer().to_vec(), vec![ring.collect()]).unwrap();
    // No sill from 400 to 900. Bottom row: 15 to 380 has 3 spacings, 920 to 1235 has 3, each without the
    // corner: 3 + 3. The stud in the middle starts at 60, so its row at 80: 2590 / 300 -> 9, 9 places.
    // 38 + 8 + 6 + 9 = 61.
    let mut door = wall(&halves);
    door.remove(0);
    door.push(plate((-400.0, 400.0), 0.0, 60.0));
    door.push(plate((900.0, 1600.0), 0.0, 60.0));
    // At the left a half stud up to 1400 and one 60 beside it all the way. The nearer one has 30 to 1380, 9 spacings;
    // the other from 1420 to the row of the plate at 2670, 9 as well, and below that a field row from 30 to 1420 with 5,
    // both ends of which are held. The plate has 90 to 1235, 8 spacings without the corners. 10 + 10 + 4, the other side
    // 19, below 8, above 7, in the middle 8.
    let mut beside = wall(&[(60.0, 120.0), (595.0, 655.0), (1220.0, 1280.0)]);
    beside.push(stud(-30.0, 30.0, (60.0, 1400.0)));
    // The last sheet of an element, 27 of it on the first stud of the next one. The sides have 30 to 2670, 2640 / 150 gives
    // 19 places at the left, below and above 15 to 638.5 in 5 spacings give 4 each, and the last stud of its own has 8.
    let lapped = || (whole(652.0, 2700.0), joint(2700.0));
    // The same joint 500 high, where the row on the next element is the short one: 440 / 150 gives 3 spacings, 4 places, and
    // it has the corners all the same. 5 are left for each row below and above, 2 at the left, 1 on the stud.
    let away = |stands, own: Support| Support { stands, ..own };
    let there = |own| away(Stands::There, own);
    // An upper top plate that is put on when the walls stand, 2640 to 2700, over that of the element. The workshop has the
    // row on the lower one at 2610 with its corners: sides 30 to 2610 in 18 spacings, 19 places each, below and above 8,
    // the stud in the middle 8. The upper one has 1220 / 150 -> 9 spacings, 10 places at 2670.
    let mut plates = vec![
        plate((-3000.0, 3000.0), 0.0, 60.0),
        plate((-3000.0, 3000.0), 2580.0, 2640.0),
        away(Stands::OnTop, plate((-3000.0, 3000.0), 2640.0, 2700.0)),
    ];
    plates.extend(halves.map(|(a, b)| stud(a, b, (60.0, 2580.0))));
    // A joint at 950 under a sheet of 1250, whose right edge is free. The plates of the element have 15 to 930, 7 spacings,
    // those of the next one 970 to 1230: 260 / 70 -> 4 spacings, 5 places. 19 at the left, 7 below and 7 above without its
    // corners, 8 on the stud at 920; on the site 5 below, 5 above and 8 on the first stud of the next element.
    let next = vec![
        plate((-3000.0, 950.0), 0.0, 60.0),
        plate((-3000.0, 950.0), 2640.0, 2700.0),
        stud(-30.0, 30.0, (60.0, 2640.0)),
        stud(890.0, 950.0, (60.0, 2640.0)),
        there(plate((950.0, 3000.0), 0.0, 60.0)),
        there(plate((950.0, 3000.0), 2640.0, 2700.0)),
        there(stud(950.0, 1010.0, (60.0, 2640.0))),
    ];
    // The joist at the right is that of the next element, the rims below and above it are not. 440 / 150 -> 3 spacings, so
    // 2 are left for the site; the corners are on the rims: 10 below, 10 above, 2 at the left.
    let rims = vec![
        plate((-3000.0, 1280.0), 0.0, 60.0),
        plate((-3000.0, 1280.0), 440.0, 500.0),
        stud(-30.0, 30.0, (60.0, 440.0)),
        there(stud(1220.0, 1280.0, (60.0, 440.0))),
    ];
    // A jack rafter of 80, half of it under the left edge, ends at a hip rafter whose side lies 80 square to the short edge
    // over the corner. That edge has no row, but the row at x = 20 goes on to 30 before it: 1180 + 20 - 30 √2 = 1157.6,
    // from 20 on 8 spacings of 142.2. The last place is on the hip rafter, 9.4 below the edge there, the one before on the
    // jack rafter. The hip rafter has a place of its own: 179 on its middle, crossed at 28, 131 to its end.
    let short = sheet(&[
        (0.0, 0.0),
        (1250.0, 0.0),
        (1250.0, 1250.0),
        (70.0, 1250.0),
        (0.0, 1180.0),
    ]);
    let (arris, side) = (1180.0, 1180.0 - 80.0 * 2.0_f64.sqrt());
    let sloping = |outline: &[(f64, f64)], along: DVec2| Support {
        outline: outline.iter().map(|own| DVec2::new(own.0, own.1)).collect(),
        along: along.normalize(),
        stands: Stands::Here,
    };
    let jack = [
        (-40.0, -100.0),
        (40.0, -100.0),
        (40.0, side + 40.0),
        (-40.0, side - 40.0),
    ];
    let hip = [
        (-500.0, side - 500.0),
        (500.0, side + 500.0),
        (500.0, arris + 500.0),
        (-500.0, arris - 500.0),
    ];
    let at_hip = vec![sloping(&jack, DVec2::Y), there(sloping(&hip, DVec2::ONE))];
    // Two rows in a corner of 7 : 24 : 25. The first rows lie 20 inside and meet at (140, 20), 1/7 being half the slope. The
    // lower one goes on for 137.1 to 20 before the free edge, 1 spacing, the other one for 157.1 · 25/24 - 20 = 143.7,
    // 2 spacings of 71.8. Its first place after the corner is (209.0, 40.1), the only one of the second row below is
    // (208.6, 40): it is left out. 2 + 3 - 1 in the first rows, 2 in the second one of the slope.
    let sharp = sheet(&[
        (0.0, 0.0),
        (140.0 + 157.14, 0.0),
        (140.0 + 157.14, 297.14 * 7.0 / 24.0),
    ]);
    let slope = |x: f64, down: f64| (x, x * 7.0 / 24.0 - down * 25.0 / 24.0);
    let slope = [
        slope(-200.0, 60.0),
        slope(500.0, 60.0),
        slope(500.0, 0.0),
        slope(-200.0, 0.0),
    ];
    let in_corner = vec![
        plate((-200.0, 500.0), 0.0, 60.0),
        sloping(&slope, DVec2::new(24.0, 7.0)),
    ];
    let site = |spacing| Fixing {
        site: Some(SiteFixing {
            spacing,
            fastener: Some(Fastener::on_site(FixingKind::Nail)),
        }),
        ..usual.clone()
    };
    let cases = [
        // 2640 / 150 -> 18.
        Case {
            on_site: 19,
            ..plain("lapped joint", lapped(), 54)
        },
        Case {
            on_site: 4,
            ..plain("low lapped joint", (whole(652.0, 500.0), joint(500.0)), 17)
        },
        // 2640 / 70 = 37.7 -> 38.
        Case {
            rule: site(70.0),
            on_site: 39,
            ..plain("lapped joint every 70", lapped(), 74)
        },
        // 623.5 / 12 -> 52 spaces. Of 51 inner places on each plate, x = 626.51
        // is on the next one and only 11.99 from the corner. 2 x 50 + 221 + 39 + 8.
        Case {
            rule: Fixing {
                edge: 12.0,
                ..site(70.0)
            },
            on_site: 39,
            ..plain("close staples at the joint", lapped(), 368)
        },
        // 2640 / 400 -> 7, and the corners still go with that row.
        Case {
            rule: site(400.0),
            on_site: 8,
            ..plain("lapped joint every 400", lapped(), 43)
        },
        Case {
            rule: site(70.0),
            on_site: 10,
            ..plain("plate put on top", (full(), plates), 72)
        },
        Case {
            rule: site(70.0),
            on_site: 18,
            free: vec![2700.0],
            ..plain("sheet far over the joint", (full(), next), 59)
        },
        Case {
            on_site: 2,
            ..plain(
                "rim under a joist of the next element",
                (whole(1250.0, 500.0), rims),
                24,
            )
        },
        Case {
            on_site: 2,
            free: vec![1180.0, 1250.0, 1250.0],
            ..plain("short edge at a hip", (short, at_hip), 10)
        },
        Case {
            rule: Fixing {
                edge: 140.0,
                ..two.clone()
            },
            free: vec![297.14 * 7.0 / 24.0],
            ..plain("two rows in a sharp corner", (sharp, in_corner), 6)
        },
        plain("one stud after the other", (full(), beside), 66),
        plain("whole sheet", (full(), wall(&halves)), 62),
        plain("window", window(), 68),
        plain("gable", gable(), 44),
        // The stud carries the right edge at x = 1220: y = 20 to 2680, 28 places at 100.
        // A nogging ends 100 mm before that row, up to rounding. Its field row runs from
        // x = 695 to x = 1220: 525 / 200 gives 3 places because the stud owns the last one.
        Case {
            rule: Fixing {
                edge: 100.0,
                field: 200.0,
                ..usual.clone()
            },
            free: vec![1250.0, 1250.0, 2700.0],
            ..plain(
                "field row reaches a crossing 100 mm away",
                (
                    full(),
                    vec![
                        stud(1120.0, 1250.0, (0.0, 2700.0)),
                        plate((675.0, 1120.0 - 1e-8), 1270.0, 1330.0),
                    ],
                ),
                31,
            )
        },
        // The slant crosses the joist centres at 150 and 750. The rows end 20 in from
        // each free edge: 1310 and 710, giving 15 and 9 nails at 100 mm maximum spacing.
        Case {
            rule: Fixing {
                edge: 100.0,
                field: 100.0,
                ..Fixing::preset(FixingKind::Nail)
            },
            free: vec![600.0, 1200.0, 1500.0, 1800.0_f64.hypot(900.0), 3000.0],
            ..plain(
                "joists on either side of a slant's middle",
                (
                    sheet(&[
                        (0.0, 0.0),
                        (1200.0, 0.0),
                        (3000.0, 900.0),
                        (3000.0, 1500.0),
                        (0.0, 1500.0),
                    ]),
                    vec![
                        stud(1470.0, 1530.0, (-100.0, 1600.0)),
                        stud(2670.0, 2730.0, (-100.0, 1600.0)),
                    ],
                ),
                24,
            )
        },
        plain(
            "150 wide",
            (whole(150.0, 2700.0), wall(&[(-30.0, 30.0), (90.0, 150.0)])),
            38,
        ),
        plain("50 wide", (whole(50.0, 2700.0), wall(&[(-5.0, 55.0)])), 19),
        plain("stud 45", (full(), on(45.0)), 62),
        Case {
            tight: 2,
            ..plain("stud 36", (full(), on(36.0)), 62)
        },
        Case {
            free: vec![2500.0, 2500.0],
            ..plain("floor", floor(false), 38)
        },
        plain("floor with noggings", floor(true), 64),
        Case {
            rule: two.clone(),
            ..plain("two rows", (full(), wall(&wholes)), 116)
        },
        // Sides 10 and 20 from the edge, bottom 1230 -> 9 spacings: the same numbers.
        Case {
            rule: two,
            ..plain("two rows on half studs", (full(), wall(&halves)), 116)
        },
        Case {
            free: vec![24.0 * 100.0 * 7.5_f64.to_radians().sin()],
            ..plain("round hole", (holed, wall(&halves)), 62)
        },
        Case {
            free: vec![500.0],
            ..plain("no sill in a door", (full(), door), 61)
        },
        // 2660 -> 18 and 9 spacings, 1210 -> 9.
        Case {
            rule: at(20.0),
            ..plain("distance 20", (full(), wall(&halves)), 62)
        },
        // What is exactly at a limit counts, however the sheet is turned. 100 of a rafter under the sheet: 20 to 80.
        Case {
            free: vec![625.0, 625.0, 1000.0, 1000.0],
            ..plain(
                "strip of 100",
                (
                    whole(625.0, 1000.0),
                    vec![stud(300.0, 360.0, (900.0, 2000.0))],
                ),
                2,
            )
        },
        // 150 from the edge a timber still holds it: 20 to 980 has 7 spacings.
        Case {
            free: vec![625.0, 625.0, 1000.0],
            ..plain(
                "timber at 150",
                (
                    whole(625.0, 1000.0),
                    vec![stud(150.0, 210.0, (-500.0, 2000.0))],
                ),
                8,
            )
        },
        // One row in the middle of a sheet of 100.
        Case {
            rule: Fixing {
                rows: 2,
                ..usual.clone()
            },
            ..plain(
                "100 wide",
                (whole(100.0, 2700.0), wall(&[(20.0, 80.0)])),
                19,
            )
        },
        // 25 leaves 5 on half a stud, so both sides keep 15; sill and plate have 25.
        Case {
            rule: at(25.0),
            other: 2,
            ..plain("distance 25", (full(), wall(&halves)), 62)
        },
    ];
    for case in cases {
        let (sheet, timbers) = &case.sheet;
        for (angle, is_mirrored) in [0.0, 1.0, 23.0, 45.0]
            .map(|own| [(own, false), (own, true)])
            .concat()
        {
            let name = format!("{}, {angle}, mirrored: {is_mirrored}", case.name);
            let way = |point: &DVec2| moved(*point, f64::to_radians(angle), is_mirrored);
            let ring = |ring: &Vec<DVec2>| ring.iter().map(way).collect::<Vec<_>>();
            let holes = sheet.holes().iter().map(ring).collect();
            let turned = Region::new(sheet.outer().iter().map(way).collect(), holes).unwrap();
            let timbers: Vec<Support> = timbers
                .iter()
                .map(|own| Support {
                    outline: ring(&own.outline),
                    along: way(&own.along),
                    stands: own.stands,
                })
                .collect();
            let told = fasten(&turned, &timbers, &case.rule).unwrap();
            assert_eq!(told.count(), case.count, "{name}: {:#?}", told.rows);
            let on_site = told.rows.iter().filter(|row| row.is_on_site);
            let on_site: u32 = on_site.map(|row| row.count).sum();
            assert_eq!(on_site, case.on_site, "{name}");
            assert_eq!(told.tight.len(), case.tight, "{name}");
            assert_eq!(told.other_distance, case.other, "{name}");
            assert_eq!(told.free.len(), case.free.len(), "{name}: {:?}", told.free);
            let mut free = told.free;
            free.sort_by(f64::total_cmp);
            for (own, wanted) in free.iter().zip(&case.free) {
                assert!((own - wanted).abs() < 0.01, "{name}: {own} {wanted}");
            }
            for row in &told.rows {
                let long = row.spacing * f64::from(row.count - 1);
                assert!((row.from.distance(row.to) - long).abs() < 0.001, "{name}");
            }
        }
    }
}

/// Where the rows of the whole sheet and of the one round a window lie, and who has the corners.
#[test]
fn rows_have_their_place_and_order() {
    let rule = Fixing::preset(FixingKind::Staple);
    let line = |told: &Fastened| -> Vec<(RowPlace, [i32; 5])> {
        let tenth = |value: f64| (value * 10.0).round() as i32;
        let row = |row: &FixingRow| {
            let ends = [row.from.x, row.from.y, row.to.x, row.to.y].map(tenth);
            (
                row.place,
                [ends[0], ends[1], ends[2], ends[3], row.count as i32],
            )
        };
        told.rows.iter().map(row).collect()
    };
    let edge = |edge| RowPlace::Edge {
        edge,
        is_second: false,
        piece: 0,
    };
    let field = |support, piece| RowPlace::Field { support, piece };
    let timbers = wall(&[(-30.0, 30.0), (595.0, 655.0), (1220.0, 1280.0)]);
    let told = fasten(&whole(1250.0, 2700.0), &timbers, &rule).unwrap();
    // 15 + 1220 / 9 = 150.6 and 30 + 2640 / 9 = 323.3.
    let wanted = [
        (edge(0), [1506, 300, 10994, 300, 8]),
        (edge(1), [12350, 300, 12350, 26700, 19]),
        (edge(2), [10994, 26700, 1506, 26700, 8]),
        (edge(3), [150, 26700, 150, 300, 19]),
        (field(3, 0), [6250, 3233, 6250, 23767, 8]),
    ];
    assert_eq!(line(&told), wanted);

    // The strip on the stud of the next element is 27 wide, and the row lies in its middle: 652 - 13.5.
    let every_70 = Fixing {
        site: Some(SiteFixing {
            spacing: 70.0,
            fastener: None,
        }),
        ..rule.clone()
    };
    let told = fasten(&whole(652.0, 2700.0), &joint(2700.0), &every_70).unwrap();
    let row = (edge(1), [6385, 300, 6385, 26700, 39]);
    assert!(line(&told).contains(&row), "{:?}", line(&told));

    let (sheet, timbers) = window();
    let told = fasten(&sheet, &timbers, &rule).unwrap();
    // The side of the window, 1260, is longer than the rows below and above it and has both corners. The
    // stud goes on below in 3 spacings of 280 and above in 2 of 270.
    let wanted = [
        (edge(3), [6250, 8700, 6250, 21300, 10]),
        (field(3, 0), [6250, 3100, 6250, 5900, 2]),
        (field(3, 1), [6250, 24000, 6250, 24000, 1]),
    ];
    let own = line(&told);
    for row in wanted {
        assert!(own.contains(&row), "{row:?} in {own:?}");
    }
}

/// Teeth of about 200 along the top, whose lengths differ by less than counts, in no order: which edge is the longer one
/// has to stay clear. The places are those of teeth of 200 sharp.
#[test]
fn edges_almost_as_long_as_each_other_are_kept_in_order() {
    let count = |step: f64| {
        let mut top = Vec::new();
        let mut x = 0.0;
        for on in 0..100_u32 {
            let z = if on % 2 == 0 { 1000.0 } else { 800.0 };
            top.push((x, z));
            x += 200.0 + step * f64::from((on * on * 37 + on * 11) % 97);
            top.push((x, z));
        }
        let mut corners = vec![(0.0, 0.0), (x, 0.0)];
        corners.extend(top.into_iter().rev());
        let across = (-10.0, x + 10.0);
        let timbers = [
            plate(across, 0.0, 60.0),
            plate(across, 740.0, 800.0),
            plate(across, 940.0, 1000.0),
        ];
        let rule = Fixing::preset(FixingKind::Staple);
        fasten(&sheet(&corners), &timbers, &rule).unwrap().count()
    };
    assert_eq!(count(0.001), count(0.0));
}

/// More places than a sheet may have, and an outline of a file with thousands of corners, end at once.
#[test]
fn too_much_is_refused() {
    let rule = Fixing {
        edge: 10.0,
        ..Fixing::preset(FixingKind::Nail)
    };
    let timbers = [plate((-1.0, 200_000.0), 0.0, 60.0)];
    let long = fasten(&whole(150_000.0, 1000.0), &timbers, &rule);
    assert_eq!(long, Err(Beyond::Places));
    let ring = (0..1200).map(|on| f64::from(on) * std::f64::consts::TAU / 1200.0);
    let round = ring
        .map(|angle| 1000.0 * DVec2::from_angle(angle))
        .collect();
    let round = Region::new(round, Vec::new()).unwrap();
    assert_eq!(fasten(&round, &timbers, &rule), Err(Beyond::Corners));
}
