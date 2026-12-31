//! Every board and every batten beside a dormer lies on something along its length and near both ends, and what ends free
//! elsewhere is counted.

// The lints let tests do this; these helpers stand beside them.
#![allow(clippy::indexing_slicing, clippy::panic, clippy::unwrap_used)]

mod houses;

use frato_geom::{DVec2, DVec3, Frame};
use frato_roof::{
    Around, Bearing, Covering, Dormer, DormerKind, Framing, FramingRules, LONGEST_END, LaidOn,
    LayerPlace, Member, Note, Opening, OpeningKind, OpeningPart, OwnSection, Role, RoofError,
    RoofLayers, RoofPlan, What, bearings, cover, frame_around, solve,
};
use frato_wall::{Layer, LayerRole};
use houses::{eaves, gable, hipped, plan, rad, rectangle};

fn tiles() -> RoofLayers {
    let layer = |role, thickness| Layer::new("", thickness, "", role);
    RoofLayers {
        above: vec![
            layer(LayerRole::Boards, 24.0),
            layer(LayerRole::Membrane, 1.0),
            layer(LayerRole::BattensVertical, 30.0),
            layer(LayerRole::BattensHorizontal, 30.0),
        ],
        ..RoofLayers::default()
    }
}

/// Framing, covering and layers of a roof.
type Laid = (Framing, Covering, RoofLayers);

fn laid(
    plan: &RoofPlan,
    rules: &FramingRules,
    openings: &[Opening],
    dormers: &[Dormer],
) -> Result<Laid, RoofError> {
    let mut layers = tiles();
    // Every row is one piece, so that it counts once.
    layers.battens.length = 15_000.0;
    let dormers = dormers.iter().map(|own| Dormer {
        layers: 85.0,
        strip: layers.beside_cheeks(),
        ..*own
    });
    let dormers: Vec<Dormer> = dormers.collect();
    let around = Around {
        openings,
        dormers: &dormers,
        ..Around::default()
    };
    let roof = solve(plan)?;
    let framing = frame_around(&roof, rules, &around)?;
    let covering = cover(&roof, plan, &framing, rules, &layers, &around)?;
    Ok((framing, covering, layers))
}

/// What ends too far beyond its last support, and what has no support for longer than 900, on the front side of the main roof within
/// 700 of the cheeks of these dormers and not at a hip. Battens along valleys and cheeks lie on the boards and across the rafters.
/// `may_be_free`: boards may end free.
fn loose(
    (framing, covering, layers): &Laid,
    dormers: &[Dormer],
    (is_hipped, may_be_free): (bool, bool),
) -> Vec<String> {
    let all = bearings(framing, covering, layers).into_iter();
    let loose = all.filter(|own| {
        let mut near = dormers.iter();
        let near = near.any(|d| (own.place.x - d.place.x).abs() < d.width / 2.0 + 700.0);
        let is_board = own.layer == LayerPlace::Above(0);
        let ends = own.free() > LONGEST_END && !(is_board && may_be_free);
        let (x, y) = (own.place.x, own.place.y);
        let at_hip = is_hipped && ((x - y).abs() < 100.0 || (LONG - x - y).abs() < 100.0);
        let is_here = near && own.on == LaidOn::Side((0, 0)) && !at_hip && !own.is_along_edge();
        is_here && (ends || own.widest > 900.0)
    });
    let loose = loose.map(|own| {
        let Bearing {
            key,
            on,
            length,
            ends,
            widest,
            ..
        } = own;
        format!("{key} on {on:?}, {length:.0} long: {ends:.0?} free, {widest:.0} between")
    });
    loose.collect()
}

fn dormer(id: u32, kind: DormerKind, pitch: f64, width: f64, at: (f64, f64)) -> Dormer {
    Dormer {
        id,
        kind,
        place: DVec2::new(at.0, at.1),
        width,
        front: 1200.0,
        pitch: rad(pitch),
        overhang: 300.0,
        side_overhang: 300.0,
        studs: 120.0,
        lining: 0.0,
        cladding: 15.0,
        rafter: OwnSection::default(),
        double_trimmers: true,
        layers: 0.0,
        strip: 0.0,
        lined: false,
    }
}

/// How long the house is.
const LONG: f64 = 14_000.0;

/// 14 000 by 9000 with gables, or hipped.
fn house(pitch: f64, is_hipped: bool) -> RoofPlan {
    let corners = rectangle(LONG, 9000.0);
    let e = eaves(2500.0, pitch, 500.0);
    if is_hipped {
        return hipped(&corners, pitch, 500.0);
    }
    plan(&corners, &[e.clone(), gable(400.0), e, gable(400.0)])
}

/// 10 000 by 8000 with hips of 45 degrees and 500 over the eaves. In a plan the hip is as far aside as up, so a row whose middle is
/// *u* up the slope ends (*u* - 55) / root 2 from the corner of the eaves: the undersides lie 55 above the rafters, and the
/// layers of both sides meet over the hip. The last counter batten before that lies on the last rafter that begins before it, 50 wide.
/// A house with gables has nothing that ends free.
#[test]
fn rows_that_end_free_at_a_hip_are_counted() {
    let gables = house(45.0, false);
    let rules = FramingRules::default();
    let hint = |laid: &Laid| {
        let mut notes = laid.1.notes.iter();
        notes.find_map(|note| match note {
            Note::LooseEnds { battens, .. } => Some(*battens),
            _ => None,
        })
    };
    assert_eq!(hint(&laid(&gables, &rules, &[], &[]).unwrap()), None);

    let hips = laid(
        &hipped(&rectangle(10_000.0, 8000.0), 45.0, 500.0),
        &rules,
        &[],
        &[],
    )
    .unwrap();
    let (framing, covering, _) = &hips;
    let mut free = 0;
    for (side, half) in [(0, 5500.0), (1, 4500.0), (2, 5500.0), (3, 4500.0)] {
        let rows = covering
            .rows
            .iter()
            .find(|own| own.on == LaidOn::Side((side, 0)));
        let rows = rows.unwrap();
        // How far the middles of its rafters lie from the middle of the side.
        let rafters = framing
            .members
            .iter()
            .filter(|own| own.surface == side && matches!(own.role, Role::Rafter | Role::HipJack));
        let aside = rafters.map(|own| {
            let middle = own.frame.point_to_world(DVec3::Y * own.section.width / 2.0);
            if side % 2 == 0 {
                middle.x - 5000.0
            } else {
                middle.y - 4000.0
            }
        });
        let aside: Vec<f64> = aside.collect();
        for row in 0..rows.count {
            let up = 300.0 + row as f64 * rows.gauge + 25.0;
            let end = half - (up - 55.0) / 2.0_f64.sqrt();
            let over = [1.0, -1.0].map(|way| {
                let before = aside.iter().map(|x| x * way + 25.0).filter(|x| *x < end);
                end - before.fold(f64::MIN, f64::max)
            });
            free += usize::from(over.iter().any(|over| *over > LONGEST_END));
        }
    }
    assert_eq!(hint(&hips), Some(free));
}

/// Widths, distances between two dormers, places in the grid of the rafters, pitches, one or two rafters under a cheek, thin
/// and thick cladding, on a roof with gables and a hipped one, beside a window. Every one that finds room has wood under all ends.
/// The pitches and the rafters under a cheek change from one place to the next, so that each meets all widths.
fn battens_have_wood_beside_dormers(kind: DormerKind) {
    let (mut faults, mut count) = (Vec::new(), 0);
    let widths = [(1600.0, 570.0), (2210.0, 1300.0), (1733.0, 900.0)];
    let places = [(0.0, 15.0), (137.0, 60.0), (411.0, 45.0), (533.0, 160.0)];
    let all =
        (0..widths.len()).flat_map(|width| (0..places.len()).map(move |place| (width, place)));
    for (index, place) in all {
        let ((width, apart), (shift, cladding)) = (widths[index], places[place]);
        let (pitch, own) = [(30.0, 12.0), (45.0, 15.0), (55.0, 35.0)][(index + place + 2) % 3];
        let double_trimmers = (index + place) % 2 == 0;
        let is_shed = kind == DormerKind::Shed;
        let first = 2900.0 + shift + width / 2.0;
        let next = first + width + apart;
        let one = |id, x| Dormer {
            // On the flat roof a higher shed would leave less than 300 of the rafters up to the ridge.
            front: if pitch < 40.0 { 1000.0 } else { 1200.0 },
            cladding,
            double_trimmers,
            ..dormer(
                id,
                kind,
                if is_shed { own } else { own + 15.0 },
                width,
                (x, 1000.0),
            )
        };
        let window = Opening {
            id: 9,
            kind: OpeningKind::Window,
            // Beside a shed once so close to the cheek that its headers end at the rafter under that.
            middle: DVec2::new(
                next + width / 2.0 + if is_shed && place == 2 { 640.0 } else { 1600.0 },
                2000.0,
            ),
            width: 780.0,
            length: 1180.0,
            clear: 20.0,
            u_value: None,
        };
        let (is_hipped, dormers) = (index == 1, [one(1, first), one(2, next)]);
        let rules = FramingRules::default();
        let Ok(all) = laid(&house(pitch, is_hipped), &rules, &[window], &dormers) else {
            continue;
        };
        count += 1;
        // Boards of the main roof end free at the valley of a dormer with a ridge, and over a thick cladding of a
        // shed; a note counts them.
        let has_free = !is_shed || cladding > LONGEST_END;
        let own = loose(&all, &dormers, (is_hipped, has_free));
        let name = format!("{pitch} {width} {apart} {shift} {cladding} {double_trimmers}");
        faults.extend(own.into_iter().map(|fault| format!("{name}: {fault}")));
    }
    let some = &faults[..faults.len().min(20)];
    let some = some.join("\n");
    assert!(
        faults.is_empty(),
        "{} on {count} roofs: {some}",
        faults.len()
    );
    assert!(count >= 5, "only {count}");
}

#[test]
fn battens_have_wood_beside_sheds() {
    battens_have_wood_beside_dormers(DormerKind::Shed);
}

#[test]
fn battens_have_wood_beside_gables() {
    battens_have_wood_beside_dormers(DormerKind::Gable);
}

#[test]
fn battens_have_wood_beside_hipped_dormers() {
    battens_have_wood_beside_dormers(DormerKind::Hip);
}

/// Dormers 1600 and 1800 wide, 600 apart over their studs of 120 with 15 on them: from 2500 to 4100 and from 4700 to 6500. Two
/// rafters of 80 from the inner faces end at 4140 and 4660, 25 beyond the cladding at 4115 and 4685. A counter batten of 50 needs 25 more:
/// packings of 30 up to 4170 and from 4630. Without the second rafter 105 are missing up to 4165, so 110 from 4060 on. With 200 of
/// cladding it is at 4300 and needs wood up to 4350: 210 more than two rafters, so there is a third one from 4270.
#[test]
fn a_counter_batten_runs_along_each_cheek() {
    let two = |double_trimmers, cladding| {
        let shed = |id, width, x| Dormer {
            front: 1000.0,
            double_trimmers,
            cladding,
            ..dormer(id, DormerKind::Shed, 15.0, width, (x, 1000.0))
        };
        [shed(1, 1600.0, 3300.0), shed(2, 1800.0, 5600.0)]
    };
    let house = house(40.0, false);
    let rules = FramingRules::default();
    // Along the eaves from the left edge of a part to the right one.
    let range = |frame: &Frame, width: f64| {
        let (x, other) = (frame.origin().x, frame.origin().x + frame.y().x * width);
        [x.min(other), x.max(other)].map(|at| at.round() as i32)
    };
    for (double, wood) in [
        (true, [[4140, 4170], [4630, 4660]]),
        (false, [[4060, 4170], [4630, 4740]]),
    ] {
        let (framing, covering, _) = laid(&house, &rules, &[], &two(double, 15.0)).unwrap();
        let packings = framing
            .members
            .iter()
            .filter(|own| own.role == Role::Packing);
        let mut packings: Vec<[i32; 2]> = packings
            .map(|own| range(&own.frame, own.section.width))
            .collect();
        packings.sort_unstable();
        assert_eq!(packings[1..3], wood, "{double}");
        let along = covering
            .battens
            .iter()
            .filter(|own| own.key.contains("edge"));
        let mut along: Vec<[i32; 2]> = along.map(|own| range(&own.frame, 50.0)).collect();
        along.sort_unstable();
        assert_eq!(along[1..3], [[4115, 4165], [4635, 4685]], "{double}");
    }
    let one = &two(true, 200.0)[..1];
    let (framing, ..) = laid(&house, &rules, &[], one).unwrap();
    let is_third = |own: &&Member| {
        matches!(
            own.key.what,
            What::Opening(_, OpeningPart::ThirdRight | OpeningPart::ThirdLeft)
        )
    };
    let third = framing.members.iter().filter(is_third);
    let mut third: Vec<[i32; 2]> = third.map(|own| range(&own.frame, 80.0)).collect();
    third.sort_unstable();
    assert_eq!(third, [[2250, 2330], [4270, 4350]]);
}

/// The valleys of a dormer of 29 degrees on a roof of 33 meet at 2 atan(tan 29 / sin 33) = 91 degrees seen from below the tip, so
/// that the end of one batten is 0.9 out of square to the side of the other: it ends clear of it all the same.
#[test]
fn counter_battens_that_meet_at_the_tip_keep_apart() {
    // Slants of less than 1 are not cut.
    for pitch in [28.2, 28.5, 29.0] {
        let own = dormer(1, DormerKind::Gable, pitch, 2500.0, (6460.0, 1000.0));
        let rules = FramingRules::default();
        let (_, covering, _) = laid(&house(33.0, false), &rules, &[], &[own]).unwrap();
        // Short ones lie at the lower corners of its eaves.
        let long = covering.battens.iter();
        let long = long.filter(|b| b.on == LaidOn::Side((0, 0)) && b.key.contains("edge"));
        let long = long.filter(|b| b.frame.x().x.abs() > 0.1 && b.length > 1000.0);
        let long: Vec<_> = long.collect();
        let &[left, right] = long.as_slice() else {
            panic!("{pitch}: {} along valleys", long.len());
        };
        for (own, other) in [(left, right), (right, left)] {
            for (x, y) in [(0.0, 0.0), (0.0, 1.0), (1.0, 0.0), (1.0, 1.0)] {
                let corner = DVec3::new(x * own.length, y * own.section.width, 0.0);
                let at = other.frame.point_to_local(own.frame.point_to_world(corner));
                let is_in = (0.0..=other.length).contains(&at.x)
                    && (0.0..=other.section.width).contains(&at.y);
                assert!(!is_in, "{pitch}: a corner lies at {at:.2} in the other");
            }
        }
    }
}

/// The boards of the dormer reach (690 + 150) / cos 50 = 1307 up the slope, and 24 tan 50 = 28 further at the ridge as thick as they
/// are: eight of 160 and a strip of 55, which stands over the ends of the rafters. The hint names the longest end of the others.
#[test]
fn a_narrow_strip_at_the_ridge_is_not_counted() {
    let own = Dormer {
        front: 900.0,
        side_overhang: 150.0,
        ..dormer(1, DormerKind::Gable, 50.0, 1380.0, (4700.0, 900.0))
    };
    let all = laid(&house(50.0, false), &FramingRules::default(), &[], &[own]).unwrap();
    let is_free = |own: &&Bearing| own.free() > LONGEST_END + 1.0 && !own.is_along_edge();
    let lying = bearings(&all.0, &all.1, &all.2);
    let (narrow, wide): (Vec<&Bearing>, _) = lying
        .iter()
        .filter(is_free)
        .partition(|own| own.layer == LayerPlace::Above(0) && own.width < 60.0);
    let far = |of: &[&Bearing]| of.iter().map(|own| own.free()).fold(0.0, f64::max);
    let mut notes = all.1.notes.iter();
    let named = notes.find_map(|note| match note {
        Note::LooseEnds { longest, .. } => Some(*longest),
        _ => None,
    });
    assert!(far(&narrow) > far(&wide), "{narrow:.0?}");
    assert_eq!(named, Some(far(&wide)));
}
