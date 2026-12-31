//! Railings along an edge against values derived by hand.

#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use frato_geom::{DVec2, DVec3};
use frato_stair::{
    Body, Guard, GuardError, GuardNote, GuardOutput, GuardPart, GuardRole, GuardRules, Hand,
    Infill, LineEnd, clean_line, inner_hand,
};

fn guard(line: &[[f64; 2]]) -> Guard {
    Guard {
        line: line.iter().copied().map(DVec2::from).collect(),
        closed: false,
        bottom: 0.0,
        side: Hand::Left,
        gates: Vec::new(),
        ends: [LineEnd::Post; 2],
        rules: GuardRules::default(),
    }
}

fn part<'a>(built: &'a GuardOutput, key: &str) -> &'a GuardPart {
    let mut parts = built.parts.iter();
    parts.find(|part| part.key == key).unwrap_or_else(|| {
        let keys: Vec<&str> = built.parts.iter().map(|part| part.key.as_str()).collect();
        panic!("no {key} in {keys:?}")
    })
}

/// Length, the corner it begins at, and how many cuts it has.
fn is(built: &GuardOutput, key: &str) -> (f64, DVec3, usize) {
    let part = part(built, key);
    let Body::Timber { length, cuts, .. } = &part.body else {
        panic!("{key} is a board");
    };
    (*length, part.frame.origin(), cuts.len())
}

fn count(built: &GuardOutput, role: GuardRole) -> usize {
    built.parts.iter().filter(|part| part.role == role).count()
}

#[track_caller]
fn near(value: f64, wanted: f64) {
    assert!((value - wanted).abs() < 0.01, "{value} is not {wanted}");
}

/// 3000 along X. The posts are 80 thick and stand 20 behind the edge, so their middles are at y = 60, the outer ones at 40 and 2960.
/// 2920 between them are more than 1500, so one stands in the middle at 1500, and 1380 stay clear on both sides of it. Nine
/// balusters of 30 leave ten gaps of 111 (eight would leave 126.7). The lower rail ends at 80 + 60 = 140, the handrail begins at
/// 900 - 40 = 860: balusters are 720 long.
#[test]
fn a_straight_railing_has_posts_rails_and_even_balusters() {
    let built = guard(&[[0.0, 0.0], [3000.0, 0.0]]).build().unwrap();
    let origin = |x: f64, y: f64, z: f64| DVec3::new(x, y, z);
    let wanted = [
        ("first/post", 860.0, origin(0.0, 20.0, 0.0)),
        ("leg1/post1", 860.0, origin(1460.0, 20.0, 0.0)),
        ("last/post", 860.0, origin(2920.0, 20.0, 0.0)),
        ("leg1/rail1", 3000.0, origin(0.0, 20.0, 860.0)),
        ("leg1/field1/lower", 1380.0, origin(80.0, 40.0, 80.0)),
        ("leg1/field2/lower", 1380.0, origin(1540.0, 40.0, 80.0)),
        ("leg1/field1/baluster1", 720.0, origin(191.0, 45.0, 140.0)),
        ("leg1/field2/baluster9", 720.0, origin(2779.0, 45.0, 140.0)),
    ];
    for (key, length, place) in wanted {
        let (own, at, cuts) = is(&built, key);
        near(own, length);
        assert!(at.distance(place) < 0.01, "{key} is at {at}");
        assert_eq!(cuts, 0, "{key}");
    }
    assert_eq!(count(&built, GuardRole::Baluster), 18);
    assert_eq!(built.parts.len(), 3 + 1 + 2 + 18);
    near(built.measures.gap.unwrap(), 111.0);
    near(built.measures.spacing, 1460.0);
}

/// Along X to a corner and on along Y, the railing 60 inside or outside of it.
/// Inside the post stands at 3000 - 60 = 2940. 2900 to the first post: one between, 1370 clear, nine balusters with 110. On the
/// other leg 60 to 1960: one between, 870 clear, five balusters with just 120. The mitre goes through the middle of
/// the post, so the outer edges of the handrails reach 40 further: 2980, and 2000 - 60 + 40 = 1980.
/// Outside it is 3060 and 3100, and 2000 + 60 + 40 = 2100.
#[test]
fn handrails_meet_in_a_mitre_over_the_post_at_a_right_angle() {
    let mut own = guard(&[[0.0, 0.0], [3000.0, 0.0], [3000.0, 2000.0]]);
    let built = own.build().unwrap();
    assert_eq!(built.measures.posts, 5);
    assert_eq!(count(&built, GuardRole::Baluster), 28);
    near(built.measures.gap.unwrap(), 120.0);
    // Square to both legs.
    let post = part(&built, "corner2/post").frame;
    let middle = post.origin() + (post.y() + post.z()) * 40.0;
    assert!(middle.distance(DVec3::new(2940.0, 60.0, 0.0)) < 0.01);
    near(post.y().x.abs().max(post.y().y.abs()), 1.0);
    let (length, _, cuts) = is(&built, "leg1/rail1");
    near(length, 2980.0);
    assert_eq!(cuts, 1);
    near(is(&built, "leg2/rail1").0, 1980.0);
    // The rails between the posts end square at them.
    assert_eq!(is(&built, "leg1/field2/lower").2, 0);

    own.side = Hand::Right;
    let built = own.build().unwrap();
    near(is(&built, "leg1/rail1").0, 3100.0);
    near(is(&built, "leg2/rail1").0, 2100.0);
}

/// Half a right angle: tan 22.5° = 0.41421. The post stands 60 x 0.41421 = 24.853 before the corner, at 1975.147, turned by 22.5° to
/// both legs. Its faces are 40 / cos 22.5° = 43.296 away on the axis, and 0.41421 nearer or further for each millimetre
/// beside it: 35.011 at the longer edge of the lower rail (20).
/// The post between stands at (40 + 1975.147) / 2 = 1007.574. Lower rail: 1975.147 - 35.011 - 1047.574 = 892.562. Clear on
/// the axis: 884.277 with six balusters and 100.611 between; in the first field 887.574 with six and 101.082.
#[test]
fn a_blunt_corner_has_its_post_askew_to_both_sides() {
    let far = 2000.0 * std::f64::consts::FRAC_1_SQRT_2;
    let own = guard(&[[0.0, 0.0], [2000.0, 0.0], [2000.0 + far, far]]);
    let built = own.build().unwrap();
    near(is(&built, "leg1/rail1").0, 1975.147 + 40.0 * 0.414_21);
    let (length, _, cuts) = is(&built, "leg1/field2/lower");
    near(length, 892.562);
    assert_eq!(cuts, 1);
    let first = is(&built, "leg1/field2/baluster1").1.x;
    near(first, 1047.574 + 100.611);
    assert_eq!(count(&built, GuardRole::Baluster), 24);
    near(built.measures.gap.unwrap(), 101.082);
}

/// The same on both legs of a line, wherever it lies and whichever way it turns.
#[test]
fn a_mirrored_line_has_the_same_timbers() {
    let sizes = |own: &Guard| {
        let built = own.build().unwrap();
        let parts = built.parts.iter();
        let mut sizes: Vec<String> = parts
            .map(|part| match &part.body {
                Body::Timber { length, .. } => format!("{:?} {length:.3}", part.role),
                Body::Board { .. } => panic!("a board"),
            })
            .collect();
        sizes.sort();
        sizes
    };
    let mut own = guard(&[
        [0.0, 0.0],
        [2500.0, 0.0],
        [3200.0, 1900.0],
        [1500.0, 4000.0],
    ]);
    let wanted = sizes(&own);
    own.line = own.line.iter().map(|at| DVec2::new(at.x, -at.y)).collect();
    own.side = Hand::Right;
    assert_eq!(sizes(&own), wanted);
    own.line.reverse();
    own.side = Hand::Left;
    assert_eq!(sizes(&own), wanted);
}

/// A gap has a post on both sides, and the handrail stops there. 2000 to 2900 of 5000: posts at 1920 and 2900, handrails of
/// 2000 and 2100. A gap that begins at the face of the first post leaves that alone, up to the full height.
#[test]
fn a_gap_has_a_post_on_both_sides() {
    let mut own = guard(&[[0.0, 0.0], [5000.0, 0.0]]);
    own.gates = vec![[2000.0, 2900.0]];
    let built = own.build().unwrap();
    near(is(&built, "gate1/post1").1.x, 1920.0);
    near(is(&built, "gate1/post2").1.x, 2900.0);
    near(is(&built, "leg1/rail1").0, 2000.0);
    near(is(&built, "leg1/rail2").0, 2100.0);
    near(built.measures.length, 4100.0);

    own.gates = vec![[80.0, 1000.0], [1080.0, 2000.0], [4000.0, 5000.0]];
    let built = own.build().unwrap();
    near(is(&built, "first/post").0, 900.0);
    // One post is enough between two gaps, and where the line ends with a gap there is none.
    near(is(&built, "gate2/post1").0, 900.0);
    near(is(&built, "leg1/rail1").0, 2000.0);
    let ends = built.parts.iter().filter(|part| part.key == "last/post");
    assert_eq!(ends.count(), 0);

    // Beside a corner the handrail of the other side covers the whole post: 3000 + 20 - 40 is where it begins.
    let mut own = guard(&[[0.0, 0.0], [3000.0, 0.0], [3000.0, 2000.0]]);
    own.gates = vec![[2000.0, 2900.0]];
    let built = own.build().unwrap();
    let (length, _, cuts) = is(&built, "leg2/rail1");
    near(length, 1980.0);
    assert_eq!(cuts, 0);
}

/// At a post that is there already the railing has none of its own. The rails run beside it, and the balusters begin at it.
#[test]
fn the_railing_joins_a_post_that_is_there() {
    let mut own = guard(&[[0.0, 0.0], [3000.0, 0.0]]);
    own.ends = [LineEnd::Held { by: 100.0 }, LineEnd::Held { by: 0.0 }];
    let built = own.build().unwrap();
    near(is(&built, "leg1/rail1").0, 3000.0);
    near(is(&built, "leg1/field1/lower").1.x, 0.0);
    // 50 to 3000 has a post in the middle at 1525: 1385 clear, nine balusters, 111.5 between.
    assert_eq!(built.measures.posts, 1);
    near(is(&built, "leg1/field1/baluster1").1.x, 211.5);
}

#[test]
fn other_fillings_and_long_handrails() {
    let sorts = |line: f64, change: fn(&mut GuardRules)| {
        let mut own = guard(&[[0.0, 0.0], [line, 0.0]]);
        change(&mut own.rules);
        own.build().unwrap()
    };
    // 1380 clear: ten boards of 120 leave eleven gaps of 16.364.
    let built = sorts(3000.0, |rules| rules.infill = Infill::Boards);
    assert_eq!(count(&built, GuardRole::Board), 20);
    near(built.measures.gap.unwrap(), 16.364);
    // 340 clear: three boards of 120 do not fit, so they are sawn to (340 - 4 x 20) / 3 = 86.667.
    let built = sorts(500.0, |rules| rules.infill = Infill::Boards);
    let Body::Timber { width, .. } = part(&built, "leg1/field1/board2").body else {
        panic!("a board");
    };
    near(width, 86.667);
    // 720 between lower rail and handrail: four rails of 60 with 96 between.
    let built = sorts(3000.0, |rules| rules.infill = Infill::Rails);
    assert_eq!(count(&built, GuardRole::Rail), 8);
    near(is(&built, "leg1/field1/rail1").1.z, 236.0);
    // Without a lower rail balusters stand on the floor.
    let built = sorts(3000.0, |rules| rules.lower_rail = 0.0);
    near(is(&built, "leg1/field1/baluster1").0, 860.0);
    let built = sorts(3000.0, |rules| rules.infill = Infill::None);
    assert_eq!(built.parts.len(), 6);
    // Three posts between, 730 from middle to middle.
    let built = sorts(3000.0, |rules| rules.posts = Some(3));
    near(built.measures.spacing, 730.0);

    // Ten fields of 1392. Joints lie over the posts at 5608 and 11176, none at the others.
    let built = sorts(14_000.0, |rules| rules.longest = 6000.0);
    assert_eq!(count(&built, GuardRole::Handrail), 3);
    near(is(&built, "leg1/rail1").0, 5608.0);
    near(is(&built, "leg1/rail2").0, 5568.0);
    near(is(&built, "leg1/rail3").0, 2824.0);
    let built = sorts(3000.0, |rules| rules.longest = 1000.0);
    assert!(matches!(built.notes[0], GuardNote::LongRail { .. }));
}

/// The outline of a timber from above and how high it reaches from where, off its frame, its size and its cuts.
fn seen(part: &GuardPart) -> (Vec<DVec2>, [f64; 2]) {
    let Body::Timber {
        length,
        width,
        height,
        cuts,
    } = &part.body
    else {
        panic!("a board");
    };
    let at = |x: f64, y: f64, z: f64| part.frame.point_to_world(DVec3::new(x, y, z));
    let (low, high) = (at(0.0, 0.0, 0.0).z, at(*length, *width, *height).z);
    let corners = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    if part.frame.x().z > 0.5 {
        let ring = corners.map(|[y, z]| at(0.0, y * width, z * height).truncate());
        return (ring.to_vec(), [low, high]);
    }
    let mut ring = corners
        .map(|[x, y]| DVec2::new(x * length, y * width))
        .to_vec();
    for cut in cuts {
        let off = |at: DVec2| (at - cut.point.truncate()).dot(cut.normal.truncate());
        let mut kept = Vec::new();
        for (n, from) in ring.iter().enumerate() {
            let to = ring[(n + 1) % ring.len()];
            let (a, b) = (off(*from), off(to));
            if a <= 0.0 {
                kept.push(*from);
            }
            if a * b < 0.0 {
                kept.push(*from + (to - *from) * (a / (a - b)));
            }
        }
        ring = kept;
    }
    let ring = ring.iter().map(|p| at(p.x, p.y, 0.0).truncate());
    (ring.collect(), [low, high])
}

/// How deep two timbers stand in each other: the least depth over the sides of both and over their heights.
fn depth(one: &(Vec<DVec2>, [f64; 2]), other: &(Vec<DVec2>, [f64; 2])) -> f64 {
    let sides = [&one.0, &other.0].into_iter().flat_map(|ring| {
        let next = |n: usize| ring[(n + 1) % ring.len()];
        (0..ring.len()).map(move |n| (next(n) - ring[n]).perp())
    });
    let sides = sides.filter(|side| side.length() > 1e-6);
    let common = sides.map(|side| {
        let reach = |ring: &[DVec2]| {
            let places = ring.iter().map(|at| at.dot(side.normalize()));
            places.fold([f64::MAX, f64::MIN], |[a, b], at| [a.min(at), b.max(at)])
        };
        let ([a, b], [c, d]) = (reach(&one.0), reach(&other.0));
        b.min(d) - a.max(c)
    });
    let high = one.1[1].min(other.1[1]) - one.1[0].max(other.1[0]);
    common.fold(high, f64::min)
}

/// The widest room between what stands along a straight line.
fn widest_opening(standing: &[Vec<DVec2>], from: DVec2, way: DVec2) -> f64 {
    let mut covered: Vec<[f64; 2]> = Vec::new();
    for ring in standing {
        let off = |at: DVec2| way.perp_dot(at - from);
        let mut places = Vec::new();
        for (n, a) in ring.iter().enumerate() {
            let b = ring[(n + 1) % ring.len()];
            if off(*a) * off(b) < 0.0 {
                let at = *a + (b - *a) * (off(*a) / (off(*a) - off(b)));
                places.push((at - from).dot(way));
            }
        }
        if let [a, b] = places[..] {
            covered.push([a.min(b), a.max(b)]);
        }
    }
    covered.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let rooms = covered.windows(2).map(|pair| pair[1][0] - pair[0][1]);
    rooms.fold(0.0, f64::max)
}

/// Two sides of a corner, the second one in steps of 10 from where it is refused on. Whatever is built has no opening wider than the rule
/// on the axis of either side, says how wide the widest is, and no timber stands in another one. Whatever is refused says a
/// length that works.
#[test]
fn a_short_side_beside_a_corner_is_closed_or_refused() {
    type Change = fn(&mut GuardRules);
    let kinds: [(&str, Change); 5] = [
        ("usual", |_| {}),
        ("thick balusters", |rules| rules.baluster = 60.0),
        ("as thick as the posts", |rules| rules.baluster = 80.0),
        ("boards", |rules| rules.infill = Infill::Boards),
        ("a wide lower rail", |rules| {
            (rules.lower_width, rules.lower_gap) = (80.0, 0.0);
        }),
    ];
    let mut built_at = Vec::new();
    for (kind, change) in kinds {
        for angle in [30.0_f64, 45.0, 60.0, 90.0, 135.0] {
            let turn = (180.0 - angle).to_radians();
            let way = DVec2::new(turn.cos(), turn.sin());
            let with = |length: f64| {
                let mut own = guard(&[[0.0, 0.0], [2000.0, 0.0]]);
                own.line.push(DVec2::new(2000.0, 0.0) + way * length);
                change(&mut own.rules);
                own
            };
            let mut shortest = None;
            for length in (100..=900).step_by(10).map(f64::from) {
                let name = format!("{kind}, {angle} degrees, {length}");
                let own = with(length);
                let built = match own.build() {
                    Ok(built) => built,
                    Err(GuardError::Short { least, .. } | GuardError::Open { least, .. }) => {
                        assert!(least > length, "{name}: {least}");
                        let again = with(least).build();
                        assert!(again.is_ok(), "{name}: {least} {again:?}");
                        // None in between works.
                        let nearly = with(least - 1.5);
                        assert!(least - 1.5 <= length || nearly.build().is_err(), "{name}");
                        continue;
                    }
                    Err(error) => panic!("{name}: {error}"),
                };
                shortest.get_or_insert(length);
                let all: Vec<_> = built.parts.iter().map(seen).collect();
                for (n, one) in all.iter().enumerate() {
                    for (other, part) in all.iter().zip(&built.parts).skip(n + 1) {
                        let deep = depth(one, other);
                        let key = &built.parts[n].key;
                        assert!(deep < 0.02, "{name}: {key} {deep:.2} in {}", part.key);
                    }
                }
                // On each side the posts at its ends and what is its own; the axis lies 60 behind the edge.
                let axis = |leg: usize, way: DVec2| {
                    let key = format!("leg{leg}/");
                    let end = ["first/post", "last/post"][leg - 1];
                    let standing = built.parts.iter().zip(&all).filter(|(part, _)| {
                        let is_own = part.key.starts_with(&key) || part.key == end;
                        (is_own || part.key == "corner2/post") && part.frame.x().z > 0.5
                    });
                    let standing: Vec<Vec<DVec2>> =
                        standing.map(|(_, seen)| seen.0.clone()).collect();
                    widest_opening(&standing, own.line[leg - 1] + way.perp() * 60.0, way)
                };
                let open = axis(1, DVec2::X).max(axis(2, way));
                let rules = own.rules;
                let most = match rules.infill {
                    Infill::Boards => rules.board_gap,
                    _ => rules.baluster_gap,
                };
                assert!(open <= most + 0.01, "{name}: {open}");
                assert!(
                    (built.measures.gap.unwrap() - open).abs() < 0.01,
                    "{name}: {open}"
                );
            }
            built_at.push((kind, angle, shortest.unwrap()));
        }
    }
    println!("{built_at:?}");
    // At a right angle the end post has to stand beside the corner post: 20 + 80 + 80.
    assert!(built_at.contains(&("usual", 90.0, 180.0)), "{built_at:?}");
}

/// 200 are enough for two posts, and the 40 between them for nothing else.
#[test]
fn odd_lines_and_values() {
    let built = guard(&[[0.0, 0.0], [200.0, 0.0]]).build().unwrap();
    assert_eq!(built.parts.len(), 3);

    let points = |line: &[[f64; 2]]| line.iter().copied().map(DVec2::from).collect::<Vec<_>>();
    // A point that is there twice and one on the way count for nothing. Back at the beginning the line is closed.
    let ring = points(&[
        [500.0, 0.0],
        [500.0, 0.0],
        [3000.0, 0.0],
        [3000.0, 2000.0],
        [0.0, 2000.0],
        [0.0, 0.0],
        [500.0, 0.0],
    ]);
    let (line, is_closed) = clean_line(&ring, false).unwrap();
    assert_eq!((line.len(), is_closed), (4, true));
    assert_eq!(inner_hand(&line, true), Hand::Left);
    let back: Vec<DVec2> = line.into_iter().rev().collect();
    assert_eq!(inner_hand(&back, true), Hand::Right);

    type Change = fn(&mut Guard);
    let refused: [(&str, &[[f64; 2]], Change); 14] = [
        ("one place", &[[0.0, 0.0], [0.4, 0.0]], |_| {}),
        ("two posts do not fit", &[[0.0, 0.0], [150.0, 0.0]], |_| {}),
        (
            "it goes back",
            &[[0.0, 0.0], [3000.0, 0.0], [100.0, 200.0]],
            |_| {},
        ),
        (
            "it crosses itself",
            &[
                [0.0, 0.0],
                [3000.0, 0.0],
                [3000.0, 2000.0],
                [1000.0, -1500.0],
            ],
            |_| {},
        ),
        (
            "it comes back beside itself",
            &[[0.0, 0.0], [3000.0, 0.0], [3000.0, 200.0], [0.0, 200.0]],
            |_| {},
        ),
        ("height 0", &[[0.0, 0.0], [3000.0, 0.0]], |own| {
            own.rules.height = 0.0
        }),
        ("no number", &[[0.0, 0.0], [3000.0, 0.0]], |own| {
            own.rules.post = f64::NAN;
        }),
        (
            "the lower rail in the handrail",
            &[[0.0, 0.0], [3000.0, 0.0]],
            |own| {
                own.rules.lower_gap = 780.0;
            },
        ),
        ("too many posts", &[[0.0, 0.0], [3000.0, 0.0]], |own| {
            own.rules.posts = Some(u32::MAX);
        }),
        ("too many balusters", &[[0.0, 0.0], [9.0e6, 0.0]], |_| {}),
        ("a gap the wrong way", &[[0.0, 0.0], [3000.0, 0.0]], |own| {
            own.gates = vec![[900.0, 100.0]];
        }),
        (
            "a gap round a corner",
            &[[0.0, 0.0], [3000.0, 0.0], [3000.0, 2000.0]],
            |own| {
                own.gates = vec![[2500.0, 3500.0]];
            },
        ),
        // 30 degrees: the gate begins at the face of the corner post, and the post behind it stands in the other side.
        (
            "a post beside a gate in the other side",
            &[[0.0, 0.0], [2000.0, 0.0], [700.96, 750.0]],
            |own| own.gates = vec![[2278.564, 2300.0]],
        ),
        ("its post in another", &[[0.0, 0.0], [3000.0, 0.0]], |own| {
            own.gates = vec![[100.0, 1000.0]];
        }),
    ];
    for (name, line, change) in refused {
        let mut own = guard(line);
        change(&mut own);
        assert!(own.build().is_err(), "{name}");
    }
    let mut own = guard(&[[0.0, 0.0], [3000.0, 0.0]]);
    own.gates = vec![[100.0, 1000.0]];
    let Err(GuardError::GateNearPost { nearest, next, .. }) = own.build() else {
        panic!("a post in another one");
    };
    near(nearest, 80.0);
    near(next, 160.0);
}
