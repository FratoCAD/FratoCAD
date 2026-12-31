//! Dormers with a gable or a hipped roof: against the values worked out by hand in `docs/specs/dormers.md`,
//! section 10, and with all their timbers and layers in many places.

// The lints let tests do this; these helpers stand beside them.
#![allow(clippy::indexing_slicing, clippy::panic, clippy::unwrap_used)]

mod houses;
mod timbers;

use std::f64::consts::SQRT_2;

use frato_geom::{DVec2, DVec3, Frame, Plane};
use frato_roof::{
    Connection, Covering, Dormer, DormerKind, Framing, FramingRules, Gap, LaidOn, LayerPlace,
    LayerSheet, LineKind, Member, Note, Opening, OpeningKind, OwnSection, Role, Roof, RoofError,
    RoofPlan, Surface, cover, dormer_roof, dormer_shape, frame_around, solve,
};
use houses::{eaves, gable, hipped, plan, rad, rectangle};
use timbers::{around, clashes, close, in_ring, keys, layer_faults, of, thick_layers, wood};

/// 10 000 by 8000 with its ridge along it, 500 over the eaves and 400 over the gables.
fn house(pitch: f64) -> RoofPlan {
    let e = eaves(2500.0, pitch, 500.0);
    let sides = [e.clone(), gable(400.0), e, gable(400.0)];
    plan(&rectangle(10_000.0, 8000.0), &sides)
}

/// 2400 wide, 1200 high at the front, 300 over the front and the cheeks, on studs of 120 with 15 on them.
fn dormer(id: u32, kind: DormerKind, pitch: f64, (x, y): (f64, f64)) -> Dormer {
    Dormer {
        id,
        kind,
        place: DVec2::new(x, y),
        width: 2400.0,
        front: 1200.0,
        pitch: rad(pitch),
        overhang: 300.0,
        side_overhang: 300.0,
        studs: 120.0,
        lining: 25.0,
        cladding: 15.0,
        rafter: OwnSection::default(),
        double_trimmers: true,
        layers: 0.0,
        strip: 0.0,
        lined: false,
    }
}

#[test]
fn dormers_with_a_ridge_by_hand() {
    use DormerKind::{Gable, Hip};
    use LineKind::{Eaves, Hip as HipLine, Ridge, Valley, Verge};
    let roof = solve(&house(45.0)).unwrap();
    let rules = FramingRules::default();
    let (tan, cos) = (rad(30.0).tan(), rad(30.0).cos());
    // Seen from above a surface is 1500 wide. At the eaves it is as long as from 300 before the front to the
    // valley there, at the ridge as long as to the tip.
    let flat_eaves = 1200.0 - 300.0 * tan;
    let flat_top = 1200.0 + 1200.0 * tan;
    let long = 3.0_f64.sqrt();
    let cases = [
        (
            Gable,
            45.0,
            2400.0,
            vec![
                (Eaves, 2.0 * 1200.0),
                (Verge, 2.0 * 1500.0 * SQRT_2),
                (Ridge, 2700.0),
                (Valley, 2.0 * 1500.0 * long),
            ],
            vec![1500.0 * (1200.0 + 2700.0) / 2.0; 2],
            240.0,
        ),
        (
            Gable,
            30.0,
            flat_top,
            vec![
                (Eaves, 2.0 * (300.0 + flat_eaves)),
                (Verge, 2.0 * 1500.0 / cos),
                (Ridge, 300.0 + flat_top),
                (Valley, 2.0 * 1500.0 * (1.0 + 2.0 * tan * tan).sqrt()),
            ],
            vec![1500.0 * (600.0 + flat_eaves + flat_top) / 2.0; 2],
            260.0,
        ),
        (
            Hip,
            45.0,
            2400.0,
            vec![
                (Eaves, 3000.0 + 2.0 * 1200.0),
                (Verge, 0.0),
                (Ridge, 1200.0),
                (HipLine, 2.0 * 1500.0 * long),
                (Valley, 2.0 * 1500.0 * long),
            ],
            // The triangle over the front takes half of 1500 by 1500 from each side.
            vec![2.25e6, 2.925e6 - 1.125e6, 2.925e6 - 1.125e6],
            240.0,
        ),
    ];
    for (kind, pitch, top, lengths, areas, board) in cases {
        let own = dormer(1, kind, pitch, (5000.0, 1000.0));
        let shape = dormer_shape(&roof, &rules, &own).unwrap();
        close(shape.depth, 1200.0, "depth");
        close(shape.top, top, "tip");
        // The notch of 40 is no longer than the purlin is wide, 120 sin 30 = 60.
        let seat = 1200.0 - 160.0 / rad(pitch).cos();
        close(shape.opening, seat, "end of the opening");
        close(shape.plate, seat - 60.0, "top of the cheeks");
        let small = dormer_roof(&roof, &rules, &own).unwrap().unwrap();
        let seen = small.seen().unwrap();
        for (line, length) in lengths {
            close(
                seen.total_length(line),
                length,
                &format!("{kind:?} {line:?}"),
            );
        }
        let mut found: Vec<f64> = seen.surfaces.iter().map(Surface::plan_area).collect();
        found.sort_by(|a, b| b.total_cmp(a));
        for (area, expected) in found.iter().zip(&areas) {
            close(*area / 1e6, expected / 1e6, "area seen from above");
        }
        assert_eq!(found.len(), areas.len());

        let framing = frame_around(&roof, &rules, &around(&[], &[own])).unwrap();
        let boards = of(&framing, Role::ValleyBoard);
        assert_eq!(boards.len(), 2);
        for member in &boards {
            close(member.section.width, board, "width of a valley board");
            if pitch == 45.0 {
                // From the header, 1200 - 973.73 further aside than the cheek, to the mitre at the tip.
                let length =
                    (2400.0 - seat) * long - 40.0 * (2.0_f64 / 3.0).sqrt() - 40.0 / 6.0_f64.sqrt();
                close(member.length, length, "valley board");
            }
        }
        // Between the hips and the main roof, or from the verge on.
        assert_eq!(of(&framing, Role::RidgeBoard).len(), 1);
        let hips = if kind == Hip { 2 } else { 0 };
        assert_eq!(of(&framing, Role::HipRafter).len(), hips);
        let plates = framing.members.iter();
        let plates = plates.filter(|m| m.key.dormer.is_some() && m.role == Role::WallPlate);
        assert_eq!(plates.count(), if kind == Hip { 3 } else { 2 });
        // The opening ends at the header. Between the cheeks the main rafters go on behind it, 80 further.
        let above = framing.members.iter().find(|member| {
            let text = member.key.text(|side| side as u32 + 1);
            text.ends_with("/d1") && text.starts_with("s1/rafter/")
        });
        let above = above.unwrap();
        close(
            above.length,
            (3000.0 - seat) * SQRT_2 - 80.0,
            "behind the opening",
        );
        assert_eq!(keys(&framing).contains("d1/s2/rafter/g1"), kind == Gable);
    }
}

/// Behind a lined dormer of 45 degrees on a roof of 45 degrees. The opening ends 1200 - 160 root 2 = 973.73 behind the front,
/// and over the edge of the header there the undersides of the rafters meet 1200 + 1200 - 200 root 2 - 973.73 = 1143.43 above
/// it. The header is 80 / root 2 = 56 wide seen from above, so the timbers are 50 thick and the sill 50 + 40 = 90 high. The rafters
/// come down to it 1143.43 - 90 = 1053.43 from the middle, but the valley boards end it before that: 40 thick, 240 wide and at the back
/// of the sill they begin 2400 - 973.73 - 50 - 40 root 2 - 240 root 1.5 = 1025.77 from the middle. The plates end plumb over its ends, for which
/// they are 60 longer. The middle stud ends under the plates, 60 root 2
/// below the rafters: 968.58. Those 625 beside it are 595 lower at their inner edge.
///
/// Under a hip the header stands 1200 - 973.73 = 226.27 before the ridge, where the rafters over the front are 917.16 above it.
/// The hip rafters are bevelled and 230 high, 230 root 1.5 = 281.69 in a plumb line. At the edge of the header their outer edge is
/// 40 / root 2 = 28.28 lower than their middle, so 1200 - 28.28 - 281.69 = 890.03 above it. There a level plate ends, and the
/// studs 60 lower, at 830.03.
#[test]
fn a_gable_over_the_header_carries_the_lining() {
    let (roof, rules) = (solve(&house(45.0)).unwrap(), FramingRules::default());
    let layers = thick_layers();
    // The lining is 60 thick under the rafters, so that it leaves 1143.43 - 60 root 2 = 1058.58, and 25 on the studs of
    // the cheeks, 2 times 1055 apart: the upper corners beside that are 3.58 wide. Under the hip it ends below that of the rafters
    // over the front, 60 before the header at 917.16 - 60 - 60 root 2 = 772.31, 286.27 below the tip.
    let gable = 1058.58_f64.powi(2) - 3.58_f64.powi(2);
    let short = [("stud", 373.58, 60.0, 50.0); 2];
    let plate = |length| ("top plate", length, 50.0, 60.0);
    let sill = ("bottom plate", 2.0 * 1025.77, 50.0, 90.0);
    for (kind, expected, lining) in [
        (
            DormerKind::Gable,
            [
                &[sill][..],
                &short,
                &[("stud", 968.58, 60.0, 50.0)],
                &[plate(1025.77 * SQRT_2 + 60.0); 2],
            ]
            .concat(),
            gable,
        ),
        (
            DormerKind::Hip,
            [
                &[sill][..],
                &short,
                &[("stud", 740.03, 60.0, 50.0)],
                &[plate(2.0 * (1143.43 - 830.03))],
                &[plate((740.03 - 27.66) * SQRT_2 + 120.0); 2],
            ]
            .concat(),
            gable - 286.27_f64.powi(2),
        ),
    ] {
        let dormers = [Dormer {
            lined: true,
            layers: 160.0,
            ..dormer(1, kind, 45.0, (5000.0, 1000.0))
        }];
        let around = around(&[], &dormers);
        let framing = frame_around(&roof, &rules, &around).unwrap();
        let back = framing.members.iter().filter(|own| own.role.is_back());
        let mut back: Vec<(&str, f64, f64, f64)> = back
            .map(|own| {
                let section = own.section;
                (own.role.name(), own.length, section.width, section.height)
            })
            .collect();
        back.sort_by(|a, b| (a.0, a.1).partial_cmp(&(b.0, b.1)).unwrap());
        assert_eq!(back.len(), expected.len(), "{back:?}");
        for (own, expected) in back.iter().zip(expected) {
            assert_eq!((own.0, own.2, own.3), (expected.0, expected.2, expected.3));
            assert!(
                (own.1 - expected.1).abs() < 0.03,
                "{own:?}, not {expected:?}"
            );
        }
        let covering = cover(&roof, &house(45.0), &framing, &rules, &layers, &around).unwrap();
        let upright = covering.sheets.iter();
        let upright = upright.filter(|sheet| sheet.frame.z().z.abs() < 1e-9);
        let area: f64 = upright.map(|sheet| sheet.outline.area()).sum();
        assert!(
            (area - lining).abs() < 100.0,
            "{kind:?}: {area}, not {lining}"
        );
        let mut keys = keys(&framing).into_iter();
        assert!(keys.any(|key| key.ends_with("rafter/header")), "to nail to");
    }
}

/// A hipped dormer that stands out by 700 in front and by 800 at the cheeks. On each side of both hip rafters one jack rafter meets it
/// outside of the plates, two beside the cheeks and two before the front: 4, said once. With 100 all around there is none.
#[test]
fn jack_rafters_without_a_plate_are_counted() {
    let (roof, rules) = (solve(&house(45.0)).unwrap(), FramingRules::default());
    for (overhang, side_overhang, expected) in [(700.0, 800.0, Some(4)), (100.0, 100.0, None)] {
        let own = Dormer {
            overhang,
            side_overhang,
            ..dormer(1, DormerKind::Hip, 45.0, (5000.0, 1000.0))
        };
        let framing = frame_around(&roof, &rules, &around(&[], &[own])).unwrap();
        let hints = framing.notes.iter().filter_map(|note| match note {
            Note::HangingJacks { dormer: 1, count } => Some(*count),
            _ => None,
        });
        assert_eq!(hints.collect::<Vec<_>>(), Vec::from_iter(expected));
    }
}

fn faults_of(
    plan: &RoofPlan,
    rules: &FramingRules,
    openings: &[Opening],
    dormers: &[Dormer],
) -> (Framing, Vec<String>) {
    let roof: Roof = solve(plan).unwrap();
    let layers = thick_layers();
    let high: f64 = layers.above.iter().map(|layer| layer.thickness).sum();
    let dormers = dormers.iter().map(|own| Dormer {
        layers: high,
        strip: layers.beside_cheeks(),
        lined: true,
        ..*own
    });
    let dormers: Vec<Dormer> = dormers.collect();
    let around = around(openings, &dormers);
    let framing = frame_around(&roof, rules, &around).unwrap();
    assert_eq!(keys(&framing).len(), framing.members.len());
    let all = wood(&framing, "dormers");
    let mut faults = clashes(&roof, &framing, &all);
    let covering = cover(&roof, plan, &framing, rules, &layers, &around).unwrap();
    faults.extend(layer_faults(&[(&covering, &framing, &all)]));
    for dormer in &dormers {
        faults.extend(open_places(&roof, rules, dormer, (&framing, &covering)));
        faults.extend(slots(&roof, rules, dormer, (&framing, &covering)));
        faults.extend(cut_before(&roof, rules, dormer, &covering));
    }
    (framing, faults)
}

/// Where one looks from under the eaves of a dormer into the house: beside its cheeks the first layer of the roof, a
/// valley board or the tail of a rafter closes it, up to where the first layer meets the small roof.
fn open_places(
    roof: &Roof,
    rules: &FramingRules,
    dormer: &Dormer,
    (framing, covering): (&Framing, &Covering),
) -> Vec<String> {
    let Some(small) = dormer_roof(roof, rules, dormer).unwrap() else {
        return Vec::new();
    };
    let shape = dormer_shape(roof, rules, dormer).unwrap();
    let seen = small.seen().unwrap();
    let thick = thick_layers().above[0].thickness;
    let first = thick / shape.slope.cos();
    // A sheet is cut square, and the sides of a rafter are plumb.
    let beside = thick * shape.slope.sin() + 1.0;
    let sheets = covering.sheets.iter();
    let sheets = sheets.filter(|s| matches!(s.on, LaidOn::Side(_)));
    let sheets: Vec<_> = sheets.filter(|s| s.layer == LayerPlace::Above(0)).collect();
    let is_sheet = |at: DVec3| {
        sheets.iter().any(|sheet| {
            let at = sheet.frame.point_to_local(at);
            let rings = std::iter::once(sheet.outline.outer());
            let rings = rings.chain(sheet.outline.holes().iter().map(Vec::as_slice));
            let around = rings.map(|ring| winding(ring, at.truncate())).sum::<f64>();
            at.z.abs() < 1.0 && around.abs() > 1.0
        })
    };
    let own = framing
        .members
        .iter()
        .filter(|m| m.key.dormer == Some(dormer.id));
    let own: Vec<_> = own.collect();
    let is_timber = |low: DVec3, high: DVec3, is_behind: bool| {
        own.iter().any(|member| {
            let is_board = member.role == Role::ValleyBoard;
            // The boards begin behind the opening.
            if is_board && !is_behind {
                return false;
            }
            let at = member
                .frame
                .point_to_local(if is_board { low } else { high });
            let is_beside = (-beside..member.section.width + beside).contains(&at.y);
            is_beside && (0.0..member.length).contains(&at.x)
        })
    };
    let mut open = Vec::new();
    let from = dormer.width / 2.0 + dormer.cladding;
    let steps = ((dormer.side_overhang - dormer.cladding) / 40.0) as u32;
    for (step, side) in (0..steps).flat_map(|step| [(step, 1.0), (step, -1.0)]) {
        let aside = side * (from + 20.3 + 40.0 * f64::from(step));
        for up in (0..200).map(|n| 0.7 + 20.0 * f64::from(n)) {
            let at = dormer.place + shape.right * aside + shape.uphill * up;
            let low = at.extend(shape.foot.z + up * shape.slope.tan());
            let over = seen.surfaces.iter().map(|s| s.height_at(at));
            let high = at.extend(over.fold(f64::MAX, f64::min));
            if high.z < low.z + first + 3.0 {
                break;
            }
            if !is_sheet(low) && !is_timber(low, high, up > shape.opening) {
                open.push(format!("open {aside:.0} beside and {up:.0} behind"));
            }
        }
    }
    open
}

/// A sheet or a timber: a prism over some outlines, less what lies beyond some planes.
struct Block {
    frame: Frame,
    rings: Vec<Vec<DVec2>>,
    height: f64,
    beyond: Vec<Plane>,
}

impl Block {
    fn sheet(sheet: &LayerSheet) -> Self {
        Self {
            frame: sheet.frame,
            rings: std::iter::once(sheet.outline.outer().to_vec())
                .chain(sheet.outline.holes().iter().map(|hole| hole.to_vec()))
                .collect(),
            height: sheet.thickness,
            beyond: sheet.cuts.clone(),
        }
    }

    fn timber(framing: &Framing, index: usize) -> Self {
        let Member {
            frame,
            section,
            length,
            ..
        } = framing.members[index];
        let cuts = framing.connections.iter().filter_map(|cut| match cut {
            Connection::PlaneCut { member, plane, .. } => (*member == index).then_some(*plane),
            _ => None,
        });
        Self {
            frame,
            rings: vec![rectangle(length, section.width).map(DVec2::from).to_vec()],
            height: section.height,
            beyond: cuts.collect(),
        }
    }

    fn is_near(&self, place: DVec3, far: f64) -> bool {
        let at = self.frame.point_to_local(place);
        let outer = &self.rings[0];
        let low = outer.iter().copied().fold(DVec2::MAX, DVec2::min) - far;
        let high = outer.iter().copied().fold(DVec2::MIN, DVec2::max) + far;
        at.truncate().cmpge(low).all()
            && at.truncate().cmple(high).all()
            && (-far..self.height + far).contains(&at.z)
    }

    /// Whether a ray meets it.
    fn stops(&self, from: DVec3, way: DVec3) -> bool {
        let mut range = (0.0_f64, 1.0e4_f64);
        let mut behind = |before: f64, grows: f64| {
            // Where `before + t * grows` is not positive.
            if grows.abs() < 1e-12 {
                if before > 0.0 {
                    range.1 = -1.0;
                }
            } else if grows > 0.0 {
                range.1 = range.1.min(-before / grows);
            } else {
                range.0 = range.0.max(-before / grows);
            }
        };
        let (at, along) = (
            self.frame.point_to_local(from),
            self.frame.vector_to_local(way),
        );
        behind(-at.z, -along.z);
        behind(at.z - self.height, along.z);
        for plane in &self.beyond {
            behind(plane.signed_distance(from), plane.normal().dot(way));
        }
        if range.0 >= range.1 {
            return false;
        }
        let [a, b] = [range.0, range.1].map(|t| (at + along * t).truncate());
        let inside = self.rings.iter().filter(|ring| in_ring(ring, a)).count() % 2 == 1;
        inside
            || self.rings.iter().any(|ring| {
                let next = ring.iter().cycle().skip(1);
                ring.iter().zip(next).any(|(c, d)| {
                    let (own, side) = (b - a, *d - *c);
                    own.perp_dot(*c - a) * own.perp_dot(*d - a) < 0.0
                        && side.perp_dot(a - *c) * side.perp_dot(b - *c) < 0.0
                })
            })
    }
}

/// Where light comes from inside past the first layer, at the corners of the eaves and at the tip, through a square of 5.
/// The rays go out beside the dormer and up the roof; the front, which is not there, would close the other way.
fn slots(
    roof: &Roof,
    rules: &FramingRules,
    dormer: &Dormer,
    (framing, covering): (&Framing, &Covering),
) -> Vec<String> {
    const STEP: f64 = 2.5;
    const REACH: f64 = 120.0;
    let shape = dormer_shape(roof, rules, dormer).unwrap();
    if dormer.kind == DormerKind::Shed {
        return Vec::new();
    }
    let (steep, flat) = (shape.slope.tan(), dormer.pitch.tan());
    // Where the eaves meet the main roof, or the verge if that comes first.
    let out = (dormer.front + dormer.overhang * steep) / flat;
    let out = out.min(dormer.side_overhang);
    let corner = (
        dormer.width / 2.0 + out,
        (dormer.front - out * flat) / steep,
    );
    let (right, up) = (
        shape.right.extend(0.0),
        shape.uphill.extend(shape.slope.tan()),
    );
    let up = up.normalize();
    let normal = right.cross(up);
    let sheets = covering.sheets.iter();
    let sheets = sheets.filter(|sheet| sheet.layer == LayerPlace::Above(0));
    let blocks: Vec<Block> = sheets
        .map(Block::sheet)
        .chain((0..framing.members.len()).map(|index| Block::timber(framing, index)))
        .collect();
    let mut open = Vec::new();
    for (name, (aside, behind), outwards) in [
        ("right corner", corner, right),
        ("left corner", (-corner.0, corner.1), -right),
        ("tip", (0.0, shape.top), up),
    ] {
        // Close beside the cheeks their boards close it, which are made elsewhere.
        if name != "tip" && out < 2.0 * REACH {
            continue;
        }
        let at = shape.foot + right * aside + (shape.uphill * behind).extend(behind * steep);
        let near: Vec<&Block> = blocks.iter().filter(|b| b.is_near(at, 800.0)).collect();
        let across = normal.cross(outwards);
        for (turn, lean) in [
            (0.0, 0.0),
            (-90.0, 30.0),
            (-45.0, 30.0),
            (0.0, 30.0),
            (45.0, 30.0),
            (90.0, 30.0),
            (-90.0, 55.0),
            (0.0, 55.0),
            (90.0, 55.0),
        ] {
            let level = outwards * rad(turn).cos() + across * rad(turn).sin();
            let way = normal * rad(lean).cos() + level * rad(lean).sin();
            let count = (2.0 * REACH / STEP) as usize;
            let is_open = |x: usize, y: usize| {
                let [x, y] = [x, y].map(|n| (n as f64 + 0.37) * STEP - REACH);
                let from = at + right * x + up * y;
                !near.iter().any(|block| block.stops(from, way))
            };
            // Every such square holds one of these places.
            let mut some = (0..count).step_by(2);
            if !some.any(|x| (0..count).step_by(2).any(|y| is_open(x, y))) {
                continue;
            }
            let light: Vec<Vec<bool>> = (0..count)
                .map(|x| (0..count).map(|y| is_open(x, y)).collect())
                .collect();
            let squares = (2..count).flat_map(|x| (2..count).map(move |y| (x, y)));
            let squares = squares.filter(|(x, y)| {
                light[x - 2..=*x]
                    .iter()
                    .all(|row| row[y - 2..=*y].iter().all(|open| *open))
            });
            let count = squares.count();
            if count > 0 {
                open.push(format!(
                    "a slot at the {name} of dormer {}, seen at {turn} and {lean}: {count}",
                    dormer.id
                ));
            }
        }
    }
    open
}

/// Where a layer of the main roof is cut in front of the roof of a dormer, where nothing of that is.
fn cut_before(
    roof: &Roof,
    rules: &FramingRules,
    dormer: &Dormer,
    covering: &Covering,
) -> Vec<String> {
    let shape = dormer_shape(roof, rules, dormer).unwrap();
    let slope = &roof
        .surfaces
        .iter()
        .find(|s| s.uphill.distance(shape.uphill) < 1e-9 && s.sides.first() == Some(&0));
    let slope = slope.unwrap();
    let edge = slope.polygon.iter().map(|c| shape.uphill.dot(c.truncate()));
    let edge = edge.fold(f64::MAX, f64::min) - shape.uphill.dot(dormer.place);
    let mut cut = Vec::new();
    for layer in [0, 1] {
        let sheets = covering.sheets.iter();
        let sheets = sheets
            .filter(|s| matches!(s.on, LaidOn::Side(_)) && s.layer == LayerPlace::Above(layer));
        let sheets: Vec<&LayerSheet> = sheets.collect();
        let wide = (dormer.width / 2.0 + dormer.side_overhang + 100.0) / 10.0;
        let lows = (1..20).map(|n| -dormer.overhang - 3.0 - 10.0 * f64::from(n));
        for up in lows.filter(|up| *up > edge + 5.0) {
            for aside in (-wide as i32..wide as i32).map(|n| 10.0 * f64::from(n) + 0.3) {
                let at = dormer.place + shape.right * aside + shape.uphill * up;
                let at = at.extend(shape.foot.z + up * shape.slope.tan());
                let is_there = sheets.iter().any(|sheet| {
                    let at = sheet.frame.point_to_local(at).truncate();
                    // Two of them may meet there.
                    let near = [DVec2::ZERO, DVec2::X, DVec2::Y, -DVec2::X, -DVec2::Y];
                    near.iter()
                        .any(|by| in_ring(sheet.outline.outer(), at + *by))
                });
                if !is_there {
                    cut.push(format!(
                        "layer {layer} is cut {aside:.0} beside, {up:.0} before"
                    ));
                }
            }
        }
    }
    let count = cut.len();
    cut.into_iter()
        .take(1)
        .map(|first| format!("{first} ({count})"))
        .collect()
}

/// The angle a ring goes around a place.
fn winding(ring: &[DVec2], at: DVec2) -> f64 {
    let next = ring.iter().cycle().skip(1);
    let sides = ring.iter().zip(next);
    sides.map(|(a, b)| (*a - at).angle_to(*b - at)).sum()
}

/// Nothing is in the same place twice, no layer lies in another one or in a timber, and all is covered.
fn dormers_with_a_ridge_fit(pitch: f64, y: f64) {
    use DormerKind::{Gable, Hip};
    let usual = FramingRules::default();
    let double = FramingRules {
        double_headers: true,
        ..usual.clone()
    };
    let mut bad = Vec::new();
    for (kind, pitches) in [(Gable, [15.0_f64, 60.0]), (Hip, [30.0, 45.0])] {
        for own in pitches {
            let front = if pitch < 30.0 { 800.0 } else { 1500.0 };
            let own = own.min(if pitch < 30.0 { 30.0 } else { 60.0 });
            let single = Dormer {
                front,
                double_trimmers: false,
                width: 1800.0,
                ..dormer(1, kind, own, (3000.0, y))
            };
            let second = Dormer {
                id: 2,
                place: DVec2::new(6500.0, y + 130.0),
                double_trimmers: true,
                side_overhang: 0.0,
                overhang: 100.0,
                ..single
            };
            if kind == Hip && dormer_shape(&solve(&house(pitch)).unwrap(), &usual, &single).is_err()
            {
                continue;
            }
            let rules = if own < 40.0 { &usual } else { &double };
            let (_, faults) = faults_of(&house(pitch), rules, &[], &[single, second]);
            let name = format!("{kind:?} of {own} on {pitch}");
            bad.extend(faults.into_iter().map(|fault| format!("{name}: {fault}")));
        }
    }
    for fault in &bad {
        println!("{fault}");
    }
    assert!(bad.is_empty(), "{} faults", bad.len());
}

#[test]
fn dormers_with_a_ridge_fit_into_a_flat_roof() {
    dormers_with_a_ridge_fit(25.0, 100.0);
}

#[test]
fn dormers_with_a_ridge_fit_into_a_usual_roof() {
    dormers_with_a_ridge_fit(45.0, 700.0);
}

#[test]
fn dormers_with_a_ridge_fit_into_a_steep_roof() {
    dormers_with_a_ridge_fit(60.0, 1000.0);
}

/// One of each kind beside each other, a window behind the tip, and another board thickness of the header.
#[test]
fn dormers_with_a_ridge_fit_beside_each_other() {
    use DormerKind::{Gable, Hip, Shed};
    let usual = FramingRules::default();
    let mut bad = Vec::new();
    let three = [
        dormer(1, Shed, 15.0, (1700.0, 600.0)),
        dormer(2, Gable, 45.0, (5000.0, 500.0)),
        dormer(3, Hip, 45.0, (8300.0, 400.0)),
    ];
    let window = Opening {
        id: 1,
        kind: OpeningKind::Window,
        middle: DVec2::new(5000.0, 3350.0),
        width: 700.0,
        length: 500.0,
        clear: 0.0,
        u_value: None,
    };
    let hip = hipped(&rectangle(12_000.0, 8000.0), 45.0, 500.0);
    let narrow = Dormer {
        width: 1000.0,
        front: 900.0,
        ..dormer(1, Hip, 45.0, (6000.0, 1000.0))
    };
    // Its side eaves would meet the main roof only before the verge.
    let deep = Dormer {
        width: 2000.0,
        front: 1000.0,
        overhang: 100.0,
        side_overhang: 700.0,
        ..dormer(1, Gable, 60.0, (5000.0, 1200.0))
    };
    // The header stands 24 behind the hips, so the lining under the front comes down before the one over the header.
    let near = Dormer {
        width: 1900.0,
        ..dormer(1, Hip, 45.0, (5000.0, 1000.0))
    };
    // One rafter under each cheek, up to 40 inside of the studs; the packing of 80 beside it would run through the headers of a window
    // 250 to the right and of a chimney 300 to the left.
    let single = Dormer {
        width: 1600.0,
        double_trimmers: false,
        ..dormer(1, Shed, 15.0, (5000.0, 900.0))
    };
    let close = [
        (1, OpeningKind::Window, 6440.0, 780.0),
        (2, OpeningKind::Chimney, 3650.0, 500.0),
    ];
    let close = close.map(|(id, kind, x, width)| Opening {
        id,
        kind,
        middle: DVec2::new(x, 1900.0),
        width,
        length: 1.5 * width,
        clear: 0.0,
        u_value: None,
    });
    for (plan, openings, dormers) in [
        (house(45.0), close.to_vec(), vec![single]),
        (house(45.0), vec![], vec![near]),
        (house(45.0), vec![window], three.to_vec()),
        (house(45.0), vec![], vec![deep]),
        (hip, vec![], vec![narrow]),
    ] {
        let (_, faults) = faults_of(&plan, &usual, &openings, &dormers);
        bad.extend(faults);
    }
    for fault in &bad {
        println!("{fault}");
    }
    assert!(bad.is_empty(), "{} faults", bad.len());
}

#[test]
fn dormers_with_a_ridge_that_do_not_fit_are_refused() {
    use DormerKind::{Gable, Hip};
    let result = |pitch: f64, dormers: &[Dormer], openings: &[Opening]| {
        let roof = solve(&house(pitch)).unwrap();
        let framing = frame_around(&roof, &FramingRules::default(), &around(openings, dormers));
        framing.map(|framing| framing.notes)
    };
    let one = |kind, pitch, at| dormer(1, kind, pitch, at);
    // The tip lies 2400 behind the front, the ridge of the house at 4000.
    let Err(RoofError::DormerRoofOverRidge { dormer: 1, by }) =
        result(45.0, &[one(Gable, 45.0, (5000.0, 1700.0))], &[])
    else {
        panic!("over the ridge");
    };
    close(by, 100.0, "over the ridge");
    // (1200 + 100) tan 60 - 1200 tan 45.
    let Err(RoofError::DormerNoRidge { dormer: 1, least }) = result(
        60.0,
        &[Dormer {
            front: 1000.0,
            ..one(Hip, 45.0, (5000.0, 1000.0))
        }],
        &[],
    ) else {
        panic!("no ridge");
    };
    close(least, 1051.666, "least height");
    // 300 beside the cheek count, so the middle needs 1500 to the verge at -400.
    let Err(RoofError::DormerAtVerge { dormer: 1, least }) =
        result(45.0, &[one(Gable, 45.0, (1050.0, 700.0))], &[])
    else {
        panic!("at the verge");
    };
    close(least, 1500.0, "from the verge");
    let window = Opening {
        id: 1,
        kind: OpeningKind::Window,
        middle: DVec2::new(5000.0, 2700.0),
        width: 600.0,
        length: 500.0,
        clear: 0.0,
        u_value: None,
    };
    for (dormers, openings, error) in [
        (
            vec![one(Gable, 80.0, (5000.0, 700.0))],
            vec![],
            RoofError::DormerRoofPitch { dormer: 1 },
        ),
        // The window lies behind the header and under the small roof.
        (
            vec![one(Gable, 45.0, (5000.0, 700.0))],
            vec![window],
            RoofError::OpeningsMeet {
                first: Gap::Opening(1),
                second: Gap::Dormer(1),
            },
        ),
        // Their overhangs need 3000 from middle to middle.
        (
            vec![
                one(Gable, 45.0, (3500.0, 700.0)),
                dormer(2, Hip, 45.0, (6450.0, 700.0)),
            ],
            vec![],
            RoofError::DormersMeet {
                first: 1,
                second: 2,
                least: 3000.0,
            },
        ),
    ] {
        assert_eq!(result(45.0, &dormers, &openings), Err(error.clone()));
        assert_ne!(error.to_string(), error.german());
    }
    // Said, and told once for the whole roof.
    let notes = result(45.0, &[one(Gable, 45.0, (5000.0, 700.0))], &[]).unwrap();
    let is_short = |note: &Note| matches!(note, Note::ShortRafters { .. });
    assert!(notes.iter().all(is_short) && notes.len() <= 1, "{notes:?}");
}
