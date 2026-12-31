//! Two roofs that meet, against values worked out by hand, and their timbers against each other.
#![allow(clippy::indexing_slicing, clippy::panic, clippy::unwrap_used)]

mod houses;
mod timbers;

use std::f64::consts::SQRT_2;

use frato_geom::{DVec2, DVec3};
use frato_roof::{
    Around, CollarTies, Connection, Covering, CutReason, EavesCut, End, Framing, FramingRules, Gap,
    LaidOn, LayerPlace, LineKind, Measure, Meeting, Member, Note, Opening, OpeningKind,
    PurlinPlace, RidgeTimber, Role, Roof, RoofError, RoofLayers, RoofPlan, Section, Side, Spacing,
    Surface, ValleyBoard, cover, frame_around, meet, solve,
};
use frato_wall::{Layer, LayerRole};
use houses::{broken, eaves, gable, hipped, plan, rectangle};
use timbers::{
    Wood, clashes, close, gaps, in_ring, in_wood, keys, layer_faults, of, thick_layers, wood,
};

/// 10000 x 8000 with the ridge along X, 500 over the eaves and 400 over the gables. The upper edge of the
/// rafters is 2500 high over the walls.
fn house(degrees: f64) -> RoofPlan {
    let sides = [eaves(2500.0, degrees, 500.0), gable(400.0)];
    let sides = [sides.clone(), sides].concat();
    plan(&rectangle(10_000.0, 8000.0), &sides)
}

/// Stands before the side at y = 0 from one place to another one, `out` far, with the ridge along Y.
fn wing((from, to): (f64, f64), out: f64, height: f64, degrees: f64) -> RoofPlan {
    let sides = [gable(400.0), eaves(height, degrees, 500.0)];
    let sides = [sides.clone(), sides].concat();
    plan(&[(from, -out), (to, -out), (to, 0.0), (from, 0.0)], &sides)
}

/// The same roof with its end towards the house drawn at another place.
fn drawn_to(mut wing: RoofPlan, end: f64) -> RoofPlan {
    for corner in &mut wing.outline.corners[2..] {
        corner.y = end;
    }
    wing
}

struct Joined {
    met: Meeting,
    /// The roof without the other one: the main roof, and the side roof that runs on.
    whole: [Roof; 2],
    /// What one sees.
    seen: [Roof; 2],
    framing: [Framing; 2],
    /// Thick layers on, between and below the rafters.
    laid: [Covering; 2],
}

fn join(main: &RoofPlan, wing: &RoofPlan, rules: &FramingRules, board: ValleyBoard) -> Joined {
    join_with(main, wing, rules, board, &RoofLayers::default())
}

fn join_with(
    main_plan: &RoofPlan,
    wing: &RoofPlan,
    rules: &FramingRules,
    board: ValleyBoard,
    layers: &RoofLayers,
) -> Joined {
    let main = solve(main_plan).unwrap();
    let mut met = meet(&main, wing, 2, board).unwrap();
    met.cover.rafters = rules.rafter.height;
    let (abutments, covers) = ([met.abutment.clone()], [met.cover.clone()]);
    let side = solve(&wing.running_on(&abutments).unwrap()).unwrap();
    let under = Around {
        covers: &covers,
        ..Around::default()
    };
    let over = Around {
        abutments: &abutments,
        ..Around::default()
    };
    let framing = [(&main, under), (&side, over)];
    let framing = framing.map(|(roof, around)| frame_around(roof, rules, &around).unwrap());
    let laid = [
        (&main, main_plan, &framing[0], under),
        (&side, wing, &framing[1], over),
    ];
    let laid = laid.map(|(roof, plan, framing, around)| {
        cover(roof, plan, framing, rules, layers, &around).unwrap()
    });
    let seen = [
        main.below(&covers).unwrap(),
        side.ending_at(&abutments).unwrap(),
    ];
    Joined {
        met,
        whole: [main, side],
        seen,
        framing,
        laid,
    }
}

fn plan_area(roof: &Roof, side: usize) -> f64 {
    let own = roof.surfaces.iter().filter(|s| s.sides.contains(&side));
    own.map(Surface::plan_area).sum()
}

/// All at 45 degrees, the wing 4000 wide and 3000 long: its ridge is 2000 above the walls and meets the main
/// roof 2000 behind them, at (5000, 2000). The surfaces rise by 1 in 1 along X and along Y, so in plan the
/// valleys run at 45 degrees.
#[test]
fn a_wing_at_a_house_by_hand() {
    let rules = FramingRules::default();
    let wing = wing((3000.0, 7000.0), 3000.0, 2500.0, 45.0);
    let board = ValleyBoard::default();
    let joined = join(&house(45.0), &wing, &rules, board);
    close(joined.met.abutment.reach, 2000.0, "reach");

    // From where the eaves of both are, 500 before the walls, up to the end of the ridge: 2500 along each of
    // X, Y and Z.
    let [main, side] = &joined.seen;
    let valleys: Vec<_> = side.lines.iter().collect();
    let mut valleys: Vec<_> = valleys
        .into_iter()
        .filter(|line| line.kind == LineKind::Valley)
        .collect();
    valleys.sort_by(|a, b| a.start.x.total_cmp(&b.start.x));
    assert_eq!(valleys.len(), 2);
    for (valley, x) in valleys.iter().zip([2500.0, 7500.0]) {
        let foot = DVec3::new(x, -500.0, 2000.0);
        let tip = DVec3::new(5000.0, 2000.0, 4500.0);
        close(valley.start.distance(foot), 0.0, "foot of a valley");
        close(valley.end.distance(tip), 0.0, "tip of a valley");
    }
    // The ridge from the verge at -3400 to the tip, the eaves from there to those of the main roof, and what
    // is left of the 10800 of the main eaves beside the 5000 of the wing.
    let lengths = [
        (side, LineKind::Ridge, 5400.0),
        (side, LineKind::Eaves, 5800.0),
        (main, LineKind::Eaves, 10_800.0 + 5800.0),
        (main, LineKind::Ridge, 10_800.0),
        (main, LineKind::Valley, 0.0),
    ];
    for (roof, kind, length) in lengths {
        close(
            roof.total_length(kind),
            length,
            &format!("length of {kind:?}"),
        );
    }
    // 2500 wide, 2900 long at the eaves and 5400 at the ridge. The main roof loses the triangle between the
    // valleys, 5000 wide and 2500 deep.
    for eaves in [1, 3] {
        let what = "surface of the wing";
        close(
            plan_area(side, eaves) / 1e3,
            2.5 * (2900.0 + 5400.0) / 2.0,
            what,
        );
    }
    let left = 10.8 * 4500.0 - 5.0 * 2500.0 / 2.0;
    close(plan_area(main, 0) / 1e3, left, "front of the main roof");
    close(
        plan_area(main, 2) / 1e3,
        10.8 * 4500.0,
        "back of the main roof",
    );

    let [main, side] = &joined.framing;
    let notes = [
        Note::PurlinOnRoof {
            ridge: 1,
            middle: 0,
        },
        Note::ShortRafters {
            count: 2,
            limit: 300.0,
        },
    ];
    assert_eq!((&main.notes[..], &side.notes[..]), (&[][..], &notes[..]));
    // The planes of the two roofs lie at 60 degrees to each other. Rafters 200 high are cut over a width of
    // 200 / sin 60 = 231, and boards come in steps of 20. The upper outer edge lies in the surface of the
    // wing, 40 / tan 60 = 23.09 from the valley. At a from the wall along the valley and b square to it on
    // the main roof one is a / √3 - b / √6 behind the wall, and a / √3 + b √(2/3) beside it. The plumb end at
    // the wall begins at 23.09 / √2 = 16.33, and the mitre at the tip, 2000 beside it, ends at
    // 2000 √3 - 23.09 √2 = 3431.44.
    let boards = of(side, Role::ValleyBoard);
    assert_eq!(boards.len(), 2);
    let near = 40.0 / 3.0_f64.sqrt();
    let length = 2000.0 * 3.0_f64.sqrt() - near * SQRT_2 - near / SQRT_2;
    for member in boards {
        let section = member.section;
        assert_eq!((section.width, section.height), (240.0, 40.0));
        close(member.length, length, "valley board");
        let up = member.frame.z();
        let expected = DVec3::new(0.0, -1.0, 1.0) / SQRT_2;
        close(up.distance(expected), 0.0, "a valley board lies flat");
    }

    let place = |member: &Member| {
        let middle = DVec3::new(0.0, member.section.width / 2.0, 0.0);
        member.frame.point_to_world(middle)
    };
    // Rafters of the wing. Before the overhang they are whole. Over it the rafters of the main roof would
    // take the bearing, so they end at the wall. Behind the wall they end on the boards, 40 √2 above the
    // main rafters: at y the surface of the wing has that height y + 40 √2 behind its wall. The side
    // towards the wall is 40 lower.
    let mut on_boards = 0;
    for rafter in of(side, Role::Rafter) {
        let y = place(rafter).y;
        let expected = if y + 40.0 < -500.0 {
            2500.0 * SQRT_2 + 200.0
        } else if y < 0.0 {
            2000.0 * SQRT_2 + 200.0
        } else {
            on_boards += 1;
            (2000.0 - (y - 40.0)) * SQRT_2 - 80.0
        };
        close(
            rafter.length,
            expected,
            &format!("rafter of the wing at {y}"),
        );
    }
    assert!(on_boards > 3, "{on_boards}");
    // Its plates begin with the verge and end plumb at the wall.
    for plate in of(side, Role::WallPlate) {
        close(plate.length, 3400.0, "plate of the wing");
    }
    // Rafters of the main roof run through; where the wing stands before the wall they have no tail. 40 of
    // width and 100 of cladding are left beside it.
    let mut cut = 0;
    for rafter in of(main, Role::Rafter) {
        let foot = place(rafter);
        let is_before = foot.y < 4000.0 && (2860.0..7140.0).contains(&foot.x);
        cut += usize::from(is_before);
        let run = if is_before { 4000.0 } else { 4500.0 };
        let what = format!("rafter of the house at {foot:.0}");
        close(rafter.length, run * SQRT_2 + 200.0, &what);
    }
    assert!(cut > 4, "{cut}");
}

/// Eaves of the wing that are not as high as those of the house, all at 45 degrees.
#[test]
fn tails_go_where_the_other_roof_is_in_the_way() {
    // The rafters of the house stand at -360 + 765.714 k, from verge to verge. The fourth lies 97.1 beside the wall
    // of the wing at 2800, so its edge is within the 100 for the cladding; the fifth to the ninth lie before the
    // wing, up to 6531.4. These six end plumb at the wall. A level cut at the eaves, 250 before the wall and 2250 high,
    // would take off the lower corner there too, at 2500 - 200 root 2: it goes with the tail.
    let rules = FramingRules::default();
    let mut short = house(45.0);
    for side in &mut short.outline.sides {
        if let Side::Eaves(eaves) = side {
            eaves.overhang = 250.0;
        }
    }
    let level = FramingRules {
        eaves_cut: EavesCut::Level,
        ..rules.clone()
    };
    // The ninth stands 268.6 beside the other wall. 150 further in the lower wing is 2050 + 418.6 high, and the house at
    // its wall 2500: there nothing is over the walls.
    let bare = vec![Note::NoTails { count: 1 }];
    for (house, rules, height, notes) in [
        (house(45.0), &rules, 2050.0, bare),
        (short, &level, 2500.0, vec![]),
    ] {
        let wing = wing((2800.0, 6800.0), 3000.0, height, 45.0);
        let joined = join(&house, &wing, rules, ValleyBoard::default());
        let main = &joined.framing[0];
        assert_eq!(main.notes, notes);
        let at_wall = main
            .connections
            .iter()
            .filter_map(|connection| match connection {
                Connection::PlaneCut {
                    member,
                    reason: CutReason::Wall,
                    ..
                } => Some(&main.members[*member]),
                _ => None,
            });
        let mut cut: Vec<&Member> = at_wall.collect();
        cut.sort_by(|a, b| a.frame.origin().x.total_cmp(&b.frame.origin().x));
        assert_eq!(cut.len(), 6);
        for (rafter, k) in cut.iter().zip(4..) {
            let place = -360.0 + 10_720.0 / 14.0 * f64::from(k);
            close(rafter.axis(End::Start).x, place, "rafter without a tail");
            close(rafter.length, 4000.0 * SQRT_2 + 200.0, "its length");
        }
    }

    // 400 higher the rafters of the wing keep their bearing. They stand at -3360 + 635.556 k, the last one 182.2 before
    // the wall. Its tail reaches from 2400 down to 2400 - 200 root 2 = 2117.2, and the roof of the house under its
    // edge is 2500 - 182.2 - 40 high: only that much of the lower corner goes.
    let high = wing((3000.0, 7000.0), 3000.0, 2900.0, 45.0);
    let closer = FramingRules {
        spacing: Spacing::Even { largest: 700.0 },
        ..rules
    };
    let joined = join(&house(45.0), &high, &closer, ValleyBoard::default());
    let before = of(&joined.framing[1], Role::Rafter).into_iter();
    let before: Vec<&Member> = before
        .filter(|rafter| rafter.axis(End::Start).y < -40.0)
        .collect();
    assert_eq!(before.len(), 12);
    for rafter in before {
        let under = 2460.0 + rafter.axis(End::Start).y - (2400.0 - 200.0 * SQRT_2);
        let length = 2500.0 * SQRT_2 + 200.0 - under.max(0.0) / SQRT_2;
        close(rafter.length, length, "rafter of the wing with its tail");
    }
}

/// With other pitches and heights the tip and the feet of the valleys lie elsewhere. At the end of each case:
/// what the front of the main roof loses in plan, in square metres, and how long the wing ends in the air at
/// the edge of the main roof.
#[test]
fn valleys_follow_pitch_and_height() {
    let tan = |degrees: f64| degrees.to_radians().tan();
    let t = tan(30.0);
    let cases = [
        // The ridge of the wing lies 2000 tan 30 above the walls. The valley starts where both eaves are
        // as high: the main one is 500 lower at its edge, the wing 500 tan 30 = 288.68 at its own.
        (
            "flatter wing",
            house(45.0),
            wing((3000.0, 7000.0), 3000.0, 2500.0, 30.0),
            2000.0 * t,
            [(2500.0, -500.0 * t), (5000.0, 2000.0 * t)],
            // 5 wide from the edge to the foot of the valleys, then a triangle.
            5.0 * (0.5 - 0.5 * t) + 5.0 * 2.5 * t / 2.0,
            0.0,
        ),
        // Here the edge of the main roof is the higher one. The valley starts on it, where the wing is as
        // high: 500 tan 30 / tan 45 before its own wall.
        (
            "flatter house",
            house(30.0),
            wing((3000.0, 7000.0), 3000.0, 2500.0, 45.0),
            2000.0 / t,
            [(3000.0 - 500.0 * t, -500.0), (5000.0, 2000.0 / t)],
            // A triangle. Beside it the eaves of the wing, 2500 before its ridge, lie below that edge.
            (2.0 + 0.5 * t) * (2.0 / t + 0.5),
            2.0 * (500.0 - 500.0 * t) * SQRT_2,
        ),
        // Eaves 1000 higher meet the main roof 1000 further in, and 500 before the own wall again 500
        // lower.
        (
            "higher eaves",
            house(45.0),
            wing((3000.0, 7000.0), 1000.0, 3500.0, 45.0),
            3000.0,
            [(2500.0, 500.0), (5000.0, 3000.0)],
            // The main roof goes on under the eaves, which lie 1000 above its own, up to the walls: 4 wide and
            // between 1.5 and 3.5 deep.
            4.0 * 2.5,
            0.0,
        ),
    ];
    for (name, main, wing, reach, ends, lost, wall) in cases {
        let joined = join(
            &main,
            &wing,
            &FramingRules::default(),
            ValleyBoard::default(),
        );
        close(joined.met.abutment.reach, reach, name);
        let lines = &joined.seen[1].lines;
        let valleys = lines.iter().filter(|line| line.kind == LineKind::Valley);
        let left = valleys.min_by(|a, b| a.start.x.total_cmp(&b.start.x));
        let left = left.unwrap();
        for (end, (x, y)) in [left.start, left.end].iter().zip(ends) {
            close(end.truncate().distance(DVec2::new(x, y)), 0.0, name);
        }
        let [main, side] = &joined.seen;
        let left = plan_area(&joined.whole[0], 0) - plan_area(main, 0);
        close(left / 1e6, lost, &format!("{name}: area"));
        close(side.total_length(LineKind::Wall), wall, name);
    }
}

/// Boards of 24 on the roofs of [`a_wing_at_a_house_by_hand`]. Between two surfaces of 45 degrees the plane in
/// which layers meet is plumb over the valley, and boards 24 above end 24 / √2 before it along the eaves.
#[test]
fn layers_end_at_the_valley() {
    let layers = RoofLayers {
        above: vec![Layer::new("", 24.0, "", LayerRole::Boards)],
        between: vec![Layer::new("", 200.0, "", LayerRole::Membrane)],
        below: vec![Layer::new("", 12.5, "", LayerRole::Panel)],
        // What is known of the third side of the wing does not count while it ends at the house.
        inside: vec![160.0, 160.0, 500.0, 160.0],
        ..RoofLayers::default()
    };
    let rules = FramingRules::default();
    let joined = |out: f64, height: f64, end: f64| {
        let wing = drawn_to(wing((3000.0, 7000.0), out, height, 45.0), end);
        join_with(&house(45.0), &wing, &rules, ValleyBoard::default(), &layers)
    };
    let sum = |joined: &Joined, roof: usize, layer: LayerPlace, side: usize| -> f64 {
        let sums = joined.laid[roof].sums.iter();
        let own = |on: LaidOn| matches!(on, LaidOn::Side((own, _)) if own == side);
        let sums = sums.filter(|sum| sum.layer == layer && own(sum.on));
        sums.map(|sum| sum.area / 1e6).sum()
    };
    let boards = LayerPlace::Above(0);
    let short = 24.0 / SQRT_2;
    let whole = 10_800.0 * 4500.0 * SQRT_2;
    // What the main roof loses on each side of the ridge of the wing, seen from above.
    let losses = [
        // A triangle that is wider by that, and goes further up by as much.
        (3000.0, 2500.0, (2500.0 + short) * (2500.0 + short) / 2.0),
        // The valley begins 500 behind the wall, at the eaves of the wing, 500 before its own wall. Up to 100
        // before that nothing lies under the wing. Under the rest of its eaves the boards end where they
        // would reach its rafters, 224 √2 below its surface; and beside the eaves they make room for what lies on
        // the wing, square to it: twice as much as in the valley.
        (
            1000.0,
            3500.0,
            2100.0 * ((1400.0 + 3500.0) / 2.0 + short)
                + (224.0 * SQRT_2 + short) * (400.0 + 2.0 * short),
        ),
        // Eaves 450 lower: the valley begins 50 beside the wall of the wing, and reaches the wall of the house
        // 450 behind it. Between these the main roof lies over the wing, but has no rafters before the wall.
        (
            3000.0,
            2050.0,
            (50.0 + short).powi(2) / 2.0
                + 450.0 * (500.0 + short)
                + 1550.0 * (500.0 + short + 1550.0 / 2.0),
        ),
    ];
    for (out, height, lost) in losses {
        let boards = sum(&joined(out, height, 0.0), 0, boards, 0);
        let left = (whole - 2.0 * lost * SQRT_2) / 1e6;
        close(
            boards,
            left,
            &format!("front of the house, wing {height} high"),
        );
    }
    let whole_wing = joined(3000.0, 2500.0, 0.0);
    let area = |roof, layer, side| sum(&whole_wing, roof, layer, side);
    close(area(0, boards, 2), whole / 1e6, "back of the house");
    // Each surface of the wing is 2900 long at the eaves and 5400 at the ridge.
    let own = 2500.0 * SQRT_2 * ((2900.0 + 5400.0) / 2.0 - short);
    for side in [1, 3] {
        close(area(1, boards, side), own / 1e6, "side of the wing");
    }
    // Under the rafters the main roof goes on, from the wall at 160 to where the undersides meet; and the wing
    // ends at the wall of the house: 2840 long, from the wall at 160 to the ridge.
    let between = LayerPlace::Between(0);
    let up = |from: f64, to: f64| (to - from) * SQRT_2 - 200.0;
    close(
        area(0, between, 0),
        9680.0 * up(160.0, 4000.0) / 1e6,
        "house, inside",
    );
    close(
        area(1, between, 1),
        2840.0 * up(160.0, 2000.0) / 1e6,
        "wing, inside",
    );
    // The lining lies 200 to 212.5 deep and ends at the ridge purlins, which are 140 wide. The valley boards begin
    // at the wall, so they take nothing from that of the wing, though their blanks reach before it.
    // It is the same wherever the end of the wing was drawn.
    let below = |from: f64, to: f64| (to - from) * SQRT_2 - 12.5;
    let lining = LayerPlace::Below(0);
    let sheets = 9680.0 * below(160.0, 3930.0) / 1e6;
    close(area(0, lining, 0), sheets, "lining of the house");
    for end in [-500.0, 0.0, 1000.0] {
        let sheets = 2840.0 * below(160.0, 1930.0) / 1e6;
        let own = sum(&joined(3000.0, 2500.0, end), 1, lining, 1);
        close(own, sheets, &format!("lining of the wing, drawn to {end}"));
    }
    // Its front over the wall of the house, and eaves 1000 higher: now it ends on the main roof. At t behind
    // its own wall, seen from above, the underside of its rafters reaches that 1000 + t - 100 √2 behind the wall.
    let far = 1000.0 - 100.0 * SQRT_2;
    let (from, to) = (160.0, 2000.0 - 100.0 * SQRT_2);
    let own = ((far - 160.0) * (to - from) + (to * to - from * from) / 2.0) * SQRT_2;
    let on_roof = sum(&joined(0.0, 3500.0, 2000.0), 1, between, 1);
    close(on_roof, own / 1e6, "over the rafters of the house");
}

/// The timbers of both roofs do not get in each other's way, those of the side roof lie on the main roof and
/// end at it, and nothing of the main roof hangs in the house of the side roof.
#[test]
fn timbers_of_joined_roofs_fit_together() {
    let usual = FramingRules::default;
    let section = |width, height| Section { width, height };
    let board = ValleyBoard::default;
    let purlins = FramingRules {
        middle_purlins: vec![PurlinPlace::Share(0.5)],
        ..usual()
    };
    let ties = FramingRules {
        collar_ties: Some(CollarTies {
            section: section(80.0, 160.0),
            height: frato_roof::TieHeight::Fixed(3300.0),
            layout: frato_roof::TieLayout::Legacy {},
        }),
        ridge: RidgeTimber::Board(section(40.0, 240.0)),
        ..usual()
    };
    let bare = FramingRules {
        plate: None,
        ridge: RidgeTimber::None,
        ..usual()
    };
    let middle = (3000.0, 7000.0);
    // Purlins that end on the main roof, and jack rafters that are left out before the tip.
    let told = |purlins: usize, short| {
        let on_roof = (purlins > 0).then_some(Note::PurlinOnRoof {
            ridge: 1,
            middle: purlins.saturating_sub(1),
        });
        let limit = 300.0;
        let short = Note::ShortRafters {
            count: short,
            limit,
        };
        on_roof.into_iter().chain([short]).collect::<Vec<Note>>()
    };
    let shed = {
        let sides = [gable(400.0), gable(300.0), gable(400.0)];
        let mut sides = sides.to_vec();
        sides.push(eaves(2500.0, 20.0, 500.0));
        let corners = [
            (3000.0, -3000.0),
            (7000.0, -3000.0),
            (7000.0, 0.0),
            (3000.0, 0.0),
        ];
        plan(&corners, &sides)
    };
    let slanting = {
        let mut slanting = wing(middle, 3000.0, 2500.0, 45.0);
        let outline = &mut slanting.outline.corners;
        outline[0].x -= 800.0;
        outline[1].x -= 800.0;
        slanting
    };
    let cases = [
        (
            "steeper wing",
            house(38.0),
            wing(middle, 3000.0, 2500.0, 52.0),
            usual(),
            board(),
            told(1, 2),
        ),
        (
            "high eaves",
            house(45.0),
            wing(middle, 1000.0, 3800.0, 35.0),
            usual(),
            board(),
            told(1, 2),
        ),
        (
            "drawn into the house",
            house(45.0),
            drawn_to(wing(middle, 3000.0, 2500.0, 45.0), 1000.0),
            usual(),
            board(),
            told(1, 2),
        ),
        (
            "with its front over the wall",
            house(45.0),
            drawn_to(wing(middle, 0.0, 3500.0, 45.0), 2000.0),
            usual(),
            board(),
            told(1, 2),
        ),
        (
            "eaves below those of the house",
            house(45.0),
            wing(middle, 3000.0, 2050.0, 45.0),
            usual(),
            board(),
            told(1, 2),
        ),
        (
            "ridges as high as each other",
            house(45.0),
            wing((1000.0, 9000.0), 3000.0, 2500.0, 45.0),
            usual(),
            board(),
            told(1, 2),
        ),
        (
            "at the corner",
            house(45.0),
            wing((6000.0, 10_000.0), 3000.0, 2500.0, 45.0),
            usual(),
            board(),
            told(1, 2),
        ),
        (
            "hipped house",
            hipped(&rectangle(12_000.0, 8000.0), 45.0, 500.0),
            wing((4000.0, 7000.0), 3000.0, 2500.0, 45.0),
            usual(),
            board(),
            told(1, 2),
        ),
        ("shed roof", house(45.0), shed, usual(), board(), told(1, 1)),
        (
            "not square to the house",
            house(45.0),
            slanting,
            usual(),
            board(),
            told(1, 2),
        ),
        (
            "purlins",
            house(45.0),
            wing((2000.0, 8000.0), 3000.0, 2500.0, 45.0),
            purlins,
            board(),
            told(3, 2),
        ),
        (
            "collar ties and ridge boards",
            house(45.0),
            wing(middle, 3000.0, 2500.0, 45.0),
            ties,
            board(),
            told(0, 2),
        ),
        (
            "neither plates nor ridge, and thick narrow boards",
            house(45.0),
            wing(middle, 3000.0, 2500.0, 45.0),
            bare,
            ValleyBoard {
                thickness: 60.0,
                width: Some(160.0),
            },
            vec![],
        ),
        (
            "without boards",
            house(45.0),
            wing(middle, 3000.0, 2500.0, 45.0),
            usual(),
            ValleyBoard {
                thickness: 0.0,
                width: None,
            },
            told(1, 2),
        ),
    ];
    let mut all_faults = Vec::new();
    for (name, main, wing, rules, board, notes) in cases {
        let joined = join_with(&main, &wing, &rules, board, &thick_layers());
        let [main_wood, side_wood] = [0, 1].map(|at| wood(&joined.framing[at], name));
        let [main_laid, side_laid] = &joined.laid;
        let [main_framing, side_framing] = &joined.framing;
        let mut faults = layer_faults(&[
            (main_laid, main_framing, &main_wood),
            (side_laid, side_framing, &side_wood),
        ]);
        for (at, all) in [&main_wood, &side_wood].into_iter().enumerate() {
            let framing = &joined.framing[at];
            assert_eq!(keys(framing).len(), framing.members.len(), "{name}: keys");
            faults.extend(clashes(&joined.whole[at], framing, all));
        }
        faults.extend(gaps(&joined.seen[1], &joined.framing[1], &side_wood));
        let own = &joined.framing[1].members;
        for (member, side) in own.iter().zip(&side_wood) {
            let role = member.role;
            for (other, main) in joined.framing[0].members.iter().zip(&main_wood) {
                let count = shared(side, main);
                if count > 0 {
                    faults.push(format!(
                        "{role:?} in {:?} of the house, {count}",
                        other.role
                    ));
                }
            }
            faults.extend(under(&joined, member, side));
        }
        let ground: Vec<DVec2> = wing.outline.corners.clone();
        for (member, wood) in joined.framing[0].members.iter().zip(&main_wood) {
            let mut hanging = wood.points.iter();
            let hanging = hanging.find(|p| p.y < -1.0 && in_ring(&ground, p.truncate()));
            if let Some(place) = hanging {
                faults.push(format!(
                    "{:?} of the house in the wing at {place:.0}",
                    member.role
                ));
            }
        }
        if joined.framing[1].notes != notes || !joined.framing[0].notes.is_empty() {
            let told = [&joined.framing[0].notes, &joined.framing[1].notes];
            faults.push(format!("{told:?}"));
        }
        all_faults.extend(faults.iter().map(|fault| format!("{name}: {fault}")));
    }
    assert!(all_faults.is_empty(), "{all_faults:#?}");
}

/// Points of one timber inside another one.
fn shared(a: &Wood, b: &Wood) -> usize {
    if a.low.cmpgt(b.high).any() || b.low.cmpgt(a.high).any() {
        return 0;
    }
    let points = a.points.iter();
    let points = points.filter(|p| in_wood(&b.part, b.frame.point_to_local(**p), 1.0));
    points.count()
}

/// Wood of the side roof below the main surface, behind the wall there; and a jack rafter whose foot does not
/// reach the boards.
fn under(joined: &Joined, member: &Member, wood: &Wood) -> Vec<String> {
    let abutment = &joined.met.abutment;
    let main = &joined.whole[0].surfaces;
    let main = main
        .iter()
        .find(|s| s.uphill.distance(abutment.uphill) < 1e-9);
    let main = main.unwrap();
    let above = |point: &DVec3| {
        let height = main.height_at(point.truncate());
        (point.z - height) * abutment.pitch.cos()
    };
    let behind = |point: &DVec3| (point.truncate() - abutment.foot.truncate()).dot(main.uphill);
    let ring: Vec<DVec2> = main.polygon.iter().map(|p| p.truncate()).collect();
    let over = |point: &&DVec3| behind(point) > 1.0 && in_ring(&ring, point.truncate());
    let role = member.role;
    let mut faults = Vec::new();
    let low = wood.points.iter().filter(over).map(above);
    let low = low.fold(f64::MAX, f64::min);
    if low < -1.0 {
        faults.push(format!("{role:?} lies {:.0} deep in the main roof", -low));
    }
    // Its points lie up to 40 apart.
    let thick = abutment.board.thickness;
    let foot = member.frame.point_to_world(DVec3::ZERO);
    if role == Role::Rafter && behind(&foot) > 60.0 && !(thick - 1.0..thick + 40.0).contains(&low) {
        faults.push(format!(
            "{role:?} at {foot:.0} stands {low:.0} above the main roof"
        ));
    }
    faults
}

/// What does not go is refused, and says what is wrong.
#[test]
fn roofs_that_cannot_meet_are_refused() {
    let middle = (3000.0, 7000.0);
    let usual = || wing(middle, 3000.0, 2500.0, 45.0);
    let mansard = {
        let side = broken(2500.0, 70.0, 300.0, &[(4000.0, 25.0)]);
        plan(&rectangle(12_000.0, 9000.0), &vec![side; 4])
    };
    // The house with a wing of its own from x = 4000 on, as one roof.
    let tee = {
        let corners = [
            (0.0, 0.0),
            (4000.0, 0.0),
            (4000.0, -4000.0),
            (10_000.0, -4000.0),
            (10_000.0, 0.0),
            (15_000.0, 0.0),
            (15_000.0, 8000.0),
            (0.0, 8000.0),
        ];
        let gables = [2, 5, 7];
        let sides = (0..8).map(|side| match gables.contains(&side) {
            true => gable(400.0),
            false => eaves(2500.0, 45.0, 500.0),
        });
        plan(&corners, &sides.collect::<Vec<Side>>())
    };
    let cases = [
        // Its ridge lies 4000 above the walls, that of the house 4000 tan 30 = 2309.4.
        (
            house(30.0),
            wing((1000.0, 9000.0), 3000.0, 2500.0, 45.0),
            2,
            RoofError::SideRoofHigher {
                by: 4000.0 - 4000.0 * 30.0_f64.to_radians().tan(),
            },
        ),
        // The edge of the main roof is 2000 high.
        (
            house(45.0),
            wing(middle, 3000.0, 1900.0, 45.0),
            2,
            RoofError::SideRoofLower { by: 100.0 },
        ),
        (
            house(45.0),
            wing((7000.0, 10_500.0), 3000.0, 2500.0, 45.0),
            2,
            RoofError::SideRoofBeside,
        ),
        // The break is 1500 / tan 70 behind the wall, the tip at least 2000 above.
        (
            mansard,
            usual(),
            2,
            RoofError::ValleyOver {
                kind: LineKind::Break,
            },
        ),
        // The valleys of both wings cross before the wall.
        (
            tee,
            wing((0.0, 3900.0), 3000.0, 2500.0, 45.0),
            2,
            RoofError::ValleyOver {
                kind: LineKind::Valley,
            },
        ),
        // The sides beside this one are gables.
        (
            house(45.0),
            usual(),
            1,
            RoofError::NoStraightEnd { side: 1 },
        ),
        // This end looks away from the house.
        (house(45.0), usual(), 0, RoofError::RoofsApart),
        (
            house(45.0),
            wing((20_000.0, 24_000.0), 3000.0, 2500.0, 45.0),
            2,
            RoofError::RoofsApart,
        ),
    ];
    for (main, wing, side, expected) in cases {
        let main = solve(&main).unwrap();
        let error = meet(&main, &wing, side, ValleyBoard::default()).unwrap_err();
        let by = |error: &RoofError| match error {
            RoofError::SideRoofHigher { by } | RoofError::SideRoofLower { by } => *by,
            _ => 0.0,
        };
        assert_eq!(
            std::mem::discriminant(&error),
            std::mem::discriminant(&expected),
            "{error} instead of {expected}"
        );
        close(by(&error), by(&expected), &expected.to_string());
        if by(&expected) == 0.0 {
            assert_eq!(error, expected);
        }
    }
    let main = solve(&house(45.0)).unwrap();
    let thick = ValleyBoard {
        thickness: 400.0,
        width: None,
    };
    let error = meet(&main, &usual(), 2, thick).unwrap_err();
    assert_eq!(error, RoofError::Measure(Measure::ValleyBoard));

    // Openings in the main roof under the wing, and in the wing over a valley. Beside both they may be.
    let met = meet(&main, &usual(), 2, ValleyBoard::default()).unwrap();
    let (abutments, covers) = ([met.abutment], [met.cover]);
    let side = solve(&usual().running_on(&abutments).unwrap()).unwrap();
    let window = |x: f64, y: f64| {
        [Opening {
            id: 1,
            kind: OpeningKind::Window,
            middle: DVec2::new(x, y),
            width: 500.0,
            length: 500.0,
            clear: 0.0,
            u_value: None,
        }]
    };
    let opening = Gap::Opening(1);
    let of_main = [
        (
            5000.0,
            1000.0,
            Some(RoofError::OpeningUnderRoof { opening }),
        ),
        (1000.0, 1000.0, None),
    ];
    let of_side = [
        (4000.0, 1000.0, Some(RoofError::OpeningAtValley { opening })),
        (4000.0, -1500.0, None),
    ];
    let of_main = of_main.map(|case| (&main, case));
    let of_side = of_side.map(|case| (&side, case));
    for (at, (roof, (x, y, expected))) in of_main.into_iter().chain(of_side).enumerate() {
        let openings = window(x, y);
        let around = Around {
            openings: &openings,
            abutments: if at < 2 { &[] } else { &abutments },
            covers: if at < 2 { &covers } else { &[] },
            ..Around::default()
        };
        let framing = frame_around(roof, &FramingRules::default(), &around);
        assert_eq!(framing.err(), expected, "at {x}, {y}");
    }
}
