//! The acceptance cases 1 to 10 of `docs/specs/element-screws.md`, section 7, where every number is derived. Each case is
//! looked at as drawn, turned by 23 degrees and moved, and counted from the other end. The rows are read back from the
//! model, so what is checked is where the screws and the bores really are.

use super::*;
use crate::screw_rows::{Ask, Found, InTheWay, Lack, RowRule, ScrewRows, Whole};

/// A timber between two corners along one axis, or a sheet that lies flat.
#[derive(Clone, Copy)]
struct Block {
    low: [f64; 3],
    high: [f64; 3],
    along: DVec3,
    is_sheet: bool,
    /// Turned by this about the Z axis of the world, in degrees.
    turn: f64,
    /// What lies on the side of this normal is cut away, through the origin of the world.
    cut: Option<DVec3>,
}

fn block(along: DVec3, x: [f64; 2], y: [f64; 2], z: [f64; 2]) -> Block {
    Block {
        low: [x[0], y[0], z[0]],
        high: [x[1], y[1], z[1]],
        along,
        is_sheet: false,
        turn: 0.0,
        cut: None,
    }
}

fn stud(x: [f64; 2], y: [f64; 2], z: [f64; 2]) -> Block {
    block(DVec3::Z, x, y, z)
}

fn lying(x: [f64; 2], y: [f64; 2], z: [f64; 2]) -> Block {
    block(DVec3::X, x, y, z)
}

fn sheet(x: [f64; 2], y: [f64; 2], z: [f64; 2]) -> Block {
    Block {
        is_sheet: true,
        ..lying(x, y, z)
    }
}

impl Block {
    fn put(&self, model: &mut Model) -> ElementId {
        let (low, size) = (v(self.low), v(self.high) - v(self.low));
        let next = if self.along == DVec3::X {
            DVec3::Y
        } else if self.along == DVec3::Y {
            DVec3::Z
        } else {
            DVec3::X
        };
        let frame = Frame::new(low, self.along, next).unwrap();
        let frame = frame.rotated(DVec3::ZERO, DVec3::Z, self.turn.to_radians());
        let frame = frame.unwrap();
        let element = if self.is_sheet {
            let outline = Region::rectangle(size.x, size.y).unwrap();
            Element::panel(frame, outline, size.z)
        } else {
            let section = Section::Rect {
                width: size.dot(next),
                height: size.dot(self.along.cross(next)),
            };
            Element::beam(frame, section, size.dot(self.along))
        };
        let id = model.add_element(element.unwrap()).unwrap();
        if let Some(normal) = self.cut {
            let cut = PlaneCut {
                element: id,
                point: frame.point_to_local(DVec3::ZERO),
                normal: frame.vector_to_local(normal),
                keep: frame.point_to_local(-normal),
            };
            model.add_joint(JointParams::PlaneCut(cut)).unwrap();
        }
        id
    }
}

/// The first and the last head, how many, the length and what holds.
type Wanted = ([f64; 3], [f64; 3], u32, f64, f64);

/// What is asked for, with places in the list of blocks.
#[derive(Clone)]
struct Wish {
    direction: DVec3,
    along: DVec3,
    first: Vec<usize>,
    second: Vec<usize>,
    through: Vec<usize>,
    over: Vec<usize>,
    /// The sheets that lie between, if they do not do so all along.
    sheets: Vec<usize>,
    between: f64,
    is_free: bool,
    rule: RowRule,
    rows: Vec<Wanted>,
    lack: Option<Lack>,
    /// The timber that should lie on something all along, and how much of it does not.
    carried: Option<usize>,
    bare: Option<f64>,
    /// The longest stretch without a screw beside something in the way.
    parted: Option<f64>,
    whole: Option<Whole>,
    /// So many of how many have no timber behind the sheet.
    open: Option<(u32, u32)>,
    /// At so many of how many places there is not even a sheet, and so no screw.
    air: Option<(u32, u32)>,
    /// Which timbers have holes of the diameter of the screws after that, and how many.
    bored: Vec<(usize, usize)>,
}

fn rule(diameter: f64, spacing: f64) -> RowRule {
    RowRule {
        parts: FastenerParts {
            thread_hole: Some(0.0),
            ..FastenerParts::new(FastenerKind::Screw, diameter)
        },
        spacing,
        ends: 150.0,
        has_two_rows: false,
        is_staggered: true,
    }
}

fn wish(direction: DVec3, along: DVec3, first: usize, second: &[usize], rule: RowRule) -> Wish {
    Wish {
        direction,
        along,
        first: vec![first],
        second: second.to_vec(),
        through: Vec::new(),
        over: Vec::new(),
        sheets: Vec::new(),
        between: 0.0,
        is_free: false,
        rule,
        rows: Vec::new(),
        lack: None,
        carried: None,
        bare: None,
        parted: None,
        whole: None,
        open: None,
        air: None,
        bored: Vec::new(),
    }
}

struct Case {
    name: &'static str,
    blocks: Vec<Block>,
    /// Through all along X at this place, 30 wide.
    cable: Option<[f64; 3]>,
    wishes: Vec<Wish>,
}

fn case(name: &'static str, blocks: Vec<Block>, wishes: Vec<Wish>) -> Case {
    Case {
        name,
        blocks,
        cable: None,
        wishes,
    }
}

const HIGH: [f64; 2] = [60.0, 2580.0];
const DEEP: [f64; 2] = [0.0, 160.0];

fn at_joint() -> Vec<Block> {
    vec![
        stud([-60.0, 0.0], DEEP, HIGH),
        stud([0.0, 60.0], DEEP, HIGH),
    ]
}

fn joint_wish() -> Wish {
    wish(DVec3::X, DVec3::Z, 0, &[1], rule(8.0, 500.0))
}

fn joints() -> Vec<Case> {
    let two = |is_staggered| RowRule {
        has_two_rows: true,
        is_staggered,
        ..rule(8.0, 500.0)
    };
    let along = |y: f64, z: [f64; 2], count, length, holds| {
        ([-60.0, y, z[0]], [-60.0, y, z[1]], count, length, holds)
    };
    let short = |high: f64| {
        vec![
            stud([-60.0, 0.0], DEEP, HIGH),
            stud([0.0, 60.0], DEEP, [60.0, 60.0 + high]),
        ]
    };
    let doubled = [-120.0, -60.0, 0.0, 60.0].map(|x| stud([x, x + 60.0], DEEP, HIGH));
    let apart = |gap: f64| {
        vec![
            stud([-60.0, 0.0], DEEP, HIGH),
            stud([gap, gap + 60.0], DEEP, HIGH),
        ]
    };
    let mut beside = at_joint();
    // Up to 780 and from 1420 on it is 20 away. 570 / 500 are 2 spacings of 285, 1010 / 500 are 3 of 336.7. No
    // number of places up to ten steps over 2220 leaps over 640.
    beside.push(lying([-200.0, -60.0], DEEP, [800.0, 1400.0]));
    let told = |blocks, lack| {
        let wish = Wish {
            lack: Some(lack),
            ..joint_wish()
        };
        (blocks, vec![wish])
    };
    let (thin_blocks, thin) = told(apart(6.0), Lack::Apart(6.0));
    let (low_blocks, low) = told(
        short(180.0),
        Lack::Short {
            is: 180.0,
            needed: 192.0,
        },
    );
    vec![
        case(
            "1: joint",
            at_joint(),
            vec![Wish {
                rows: vec![along(80.0, [210.0, 2430.0], 6, 110.0, 50.0)],
                bored: vec![(0, 6), (1, 0)],
                ..joint_wish()
            }],
        ),
        case(
            "2: two rows, staggered",
            at_joint(),
            vec![Wish {
                rule: two(true),
                rows: vec![
                    along(52.0, [210.0, 2430.0], 6, 110.0, 50.0),
                    along(108.0, [432.0, 2208.0], 5, 110.0, 50.0),
                ],
                bored: vec![(0, 11), (1, 0)],
                ..joint_wish()
            }],
        ),
        case(
            "2: two rows side by side",
            at_joint(),
            vec![Wish {
                rule: two(false),
                rows: vec![
                    along(52.0, [210.0, 2430.0], 6, 110.0, 50.0),
                    along(108.0, [210.0, 2430.0], 6, 110.0, 50.0),
                ],
                bored: vec![(0, 12), (1, 0)],
                ..joint_wish()
            }],
        ),
        Case {
            cable: Some([-100.0, 80.0, 650.0]),
            ..case(
                "3: cable bore",
                at_joint(),
                vec![Wish {
                    rows: vec![along(80.0, [210.0, 2430.0], 7, 110.0, 50.0)],
                    bored: vec![(0, 7), (1, 0)],
                    ..joint_wish()
                }],
            )
        },
        case(
            "parted by a timber beside the heads",
            beside,
            vec![Wish {
                rows: vec![
                    along(80.0, [210.0, 780.0], 3, 110.0, 50.0),
                    along(80.0, [1420.0, 2430.0], 4, 110.0, 50.0),
                ],
                // 1420 - 780, more than 500.
                parted: Some(640.0),
                bored: vec![(0, 7), (1, 0)],
                ..joint_wish()
            }],
        ),
        // 120 + 48 = 168, so 180, but the tip may go to 120 + 60 - 8 = 172 only. So 160, and 40 hold.
        case(
            "two studs on both sides",
            doubled.to_vec(),
            vec![Wish {
                first: vec![1],
                second: vec![2],
                through: vec![0, 3],
                rows: vec![(
                    [-120.0, 80.0, 210.0],
                    [-120.0, 80.0, 2430.0],
                    6,
                    160.0,
                    40.0,
                )],
                bored: vec![(0, 6), (1, 6), (2, 0), (3, 0)],
                ..joint_wish()
            }],
        ),
        // Less than twice 150, more than 24 d = 192: one in the middle.
        case(
            "one screw in a short stretch",
            short(250.0),
            vec![Wish {
                rows: vec![along(80.0, [185.0, 185.0], 1, 110.0, 50.0)],
                bored: vec![(0, 1), (1, 0)],
                ..joint_wish()
            }],
        ),
        // 48.2 in common and 48 needed: the only line is at 136.4, between the whole millimetres from the middle.
        case(
            "just wide enough",
            vec![
                stud([-60.0, 0.0], [0.0, 160.5], HIGH),
                stud([0.0, 60.0], [112.3, 272.3], HIGH),
            ],
            vec![Wish {
                rows: vec![along(136.4, [210.0, 2430.0], 6, 110.0, 50.0)],
                bored: vec![(0, 6), (1, 0)],
                ..joint_wish()
            }],
        ),
        case("too short", low_blocks, low),
        case("they do not touch", thin_blocks, thin),
    ]
}

/// Wall 1 runs along X and ends at 6160, wall 2 stands on it with its end stud.
fn corner(high: f64, others: &[Block]) -> Vec<Block> {
    let mut blocks = vec![
        stud([6000.0, 6160.0], [0.0, 60.0], [60.0, high]),
        stud([6100.0, 6160.0], [-160.0, 0.0], HIGH),
    ];
    blocks.extend(others);
    blocks
}

fn corners() -> Vec<Case> {
    let upright = [stud([5970.0, 6030.0], [-160.0, 0.0], HIGH)];
    let flat = [stud([5940.0, 6100.0], [-60.0, 0.0], HIGH)];
    let asked = || wish(-DVec3::Y, DVec3::Z, 0, &[2, 1], rule(10.0, 450.0));
    let row = |x: f64, top: f64, length, holds| {
        vec![([x, 60.0, 210.0], [x, 60.0, top], 6, length, holds)]
    };
    // The joint of two walls that turn by 60 degrees lies 60 degrees below the X axis, from the inner corner at the
    // origin outwards. 60 + 120 tan 30 = 129.28.
    let (sin, cos) = (30.0_f64).to_radians().sin_cos();
    let blank = 120.0 * 30.0_f64.to_radians().tan();
    let first = Block {
        cut: Some(DVec3::new(cos, sin, 0.0)),
        ..stud([-60.0, blank], [-120.0, 0.0], HIGH)
    };
    let second = Block {
        cut: Some(-DVec3::new(cos, sin, 0.0)),
        turn: 60.0,
        ..stud([-blank, 60.0], [-120.0, 0.0], HIGH)
    };
    let in_second = 90.0 - 40.5 * 30.0_f64.to_radians().tan();
    vec![
        case(
            "4: corner, upright",
            corner(2580.0, &upright),
            vec![Wish {
                rows: row(6130.0, 2430.0, 120.0, 60.0),
                bored: vec![(0, 6), (1, 0), (2, 0)],
                ..asked()
            }],
        ),
        case(
            "4: corner, flat",
            corner(2580.0, &flat),
            vec![Wish {
                rows: row(6050.0, 2430.0, 110.0, 50.0),
                bored: vec![(0, 6), (1, 0), (2, 0)],
                ..asked()
            }],
        ),
        case(
            "5: corner of 60 degrees",
            vec![first, second],
            vec![Wish {
                rows: vec![(
                    [-60.0, -40.5, 210.0],
                    [-60.0, -40.5, 2430.0],
                    6,
                    150.0,
                    in_second,
                )],
                bored: vec![(0, 6), (1, 0)],
                ..wish(DVec3::X, DVec3::Z, 0, &[1], rule(10.0, 450.0))
            }],
        ),
        case(
            "10: unlike heights",
            corner(2380.0, &upright),
            vec![Wish {
                rows: row(6130.0, 2230.0, 120.0, 60.0),
                bored: vec![(0, 6), (1, 0), (2, 0)],
                ..asked()
            }],
        ),
    ]
}

fn tees() -> Vec<Case> {
    let end = stud([0.0, 100.0], [0.0, 60.0], HIGH);
    let flat = |y: f64| stud([-30.0, 130.0], [y - 60.0, y], HIGH);
    let asked = |second: &[usize]| wish(-DVec3::Y, DVec3::Z, 0, second, rule(8.0, 500.0));
    let row = |z: [f64; 2], count, length, holds| {
        let at = |z| [50.0, 60.0, z];
        vec![(at(z[0]), at(z[1]), count, length, holds)]
    };
    let pair = [
        stud([-30.0, 30.0], [-160.0, 0.0], HIGH),
        stud([70.0, 130.0], [-160.0, 0.0], HIGH),
    ];
    let mut noggings = vec![end];
    let middles = [660.0, 1260.0, 1860.0, 2460.0];
    noggings.extend(middles.map(|z| lying([-300.0, 300.0], [-60.0, 0.0], [z - 80.0, z + 80.0])));
    vec![
        case(
            "6: tee at a stud",
            vec![end, flat(0.0)],
            vec![Wish {
                rows: row([210.0, 2430.0], 6, 110.0, 50.0),
                bored: vec![(0, 6), (1, 0)],
                ..asked(&[1])
            }],
        ),
        case(
            "6: tee through the lining",
            vec![end, flat(-67.5)],
            vec![Wish {
                between: 67.5,
                rows: row([210.0, 2430.0], 6, 160.0, 32.5),
                bored: vec![(0, 6), (1, 0)],
                ..asked(&[1])
            }],
        ),
        case(
            "6: tee at a pair of studs",
            vec![end, pair[0], pair[1]],
            vec![Wish {
                lack: Some(Lack::Narrow {
                    is: 30.0,
                    needed: 48.0,
                }),
                ..asked(&[1, 2])
            }],
        ),
        case(
            "7: tee at noggings",
            noggings,
            vec![Wish {
                rows: row([660.0, 2460.0], 4, 110.0, 50.0),
                bored: vec![(0, 4), (1, 0)],
                ..asked(&[1, 2, 3, 4])
            }],
        ),
        case(
            "7: tee without anything behind it",
            vec![end],
            vec![Wish {
                lack: Some(Lack::NoSecond),
                ..asked(&[])
            }],
        ),
    ]
}

/// A wall of 4000 with a door of 1000 at 1500 that stands at this height: two pieces of its plate, then its studs.
fn wall_with_door(base: f64) -> Vec<Block> {
    let plate = |x| lying(x, DEEP, [base, base + 60.0]);
    let mut blocks = vec![plate([0.0, 1500.0]), plate([2500.0, 4000.0])];
    let starts = [
        0.0, 595.0, 1220.0, 1380.0, 1440.0, 2500.0, 2560.0, 3095.0, 3720.0, 3940.0,
    ];
    blocks.extend(starts.map(|x| stud([x, x + 60.0], DEEP, [base + 60.0, base + 2580.0])));
    blocks
}

fn on_floors() -> Vec<Case> {
    let given = |length| RowRule {
        parts: FastenerParts {
            length,
            screw_head: Some(ScrewHead::Flange),
            ..rule(8.0, 350.0).parts
        },
        ..rule(8.0, 350.0)
    };
    let foot = |second: usize, between, length| Wish {
        first: vec![0, 1],
        between,
        ..wish(-DVec3::Z, DVec3::X, 0, &[second], given(length))
    };
    let two = |top: f64, x: [f64; 4], length, holds| {
        let at = |x| [x, 40.0, top];
        vec![
            (at(x[0]), at(x[1]), 5, length, holds),
            (at(x[2]), at(x[3]), 5, length, holds),
        ]
    };
    let usual = [150.0, 1350.0, 2650.0, 3850.0];
    // The rim is block 12.
    let on_rim = |thick: f64| {
        let mut blocks = wall_with_door(0.0);
        blocks.push(lying([0.0, 4000.0], [0.0, 80.0], [-thick - 240.0, -thick]));
        blocks
    };
    // Joists right below the studs, across the wall.
    let mut on_joists = wall_with_door(0.0);
    on_joists.push(block(
        DVec3::Y,
        [585.0, 665.0],
        [0.0, 3000.0],
        [-262.0, -22.0],
    ));
    // The same floor on a wall: 12 rim, 13 upper plate, 14 lower plate, 15 sheet. The upper wall stands on the sheet.
    let mut on_wall = wall_with_door(262.0);
    on_wall.extend([
        lying([0.0, 4000.0], [0.0, 80.0], [0.0, 240.0]),
        lying([0.0, 4000.0], DEEP, [-60.0, 0.0]),
        lying([0.0, 4000.0], DEEP, [-120.0, -60.0]),
        sheet([0.0, 4000.0], [0.0, 1000.0], [240.0, 262.0]),
    ]);
    let head = Wish {
        over: vec![15],
        is_free: true,
        rows: vec![([150.0, 40.0, 262.0], [3850.0, 40.0, 262.0], 9, 300.0, 38.0)],
        bored: vec![(12, 9), (13, 0), (15, 9)],
        ..wish(-DVec3::Z, DVec3::X, 12, &[13], rule(8.0, 500.0))
    };
    // Joists of 80 across a plate of 160, which begin so far behind its front. 12 d = 96 to their ends and 24 to the back
    // of the plate: from 20 on it is 116 to 136, and from 60 on 156 would be too far.
    let across = |from: f64| {
        let joist = |x| block(DVec3::Y, [x, x + 80.0], [from, 3000.0], [-240.0, 0.0]);
        let mut blocks = vec![lying([0.0, 1080.0], DEEP, [0.0, 60.0])];
        blocks.extend([100.0, 500.0, 900.0].map(joist));
        blocks
    };
    let on_ends = || wish(-DVec3::Z, DVec3::X, 0, &[1, 2, 3], rule(8.0, 500.0));
    vec![
        case(
            "off the ends of joists",
            across(20.0),
            vec![Wish {
                rows: vec![([140.0, 126.0, 60.0], [940.0, 126.0, 60.0], 3, 110.0, 50.0)],
                bored: vec![(0, 3), (1, 0)],
                ..on_ends()
            }],
        ),
        case(
            "too near the ends of joists",
            across(60.0),
            vec![Wish {
                lack: Some(Lack::Narrow {
                    is: 100.0,
                    needed: 120.0,
                }),
                ..on_ends()
            }],
        ),
        // The joist reaches from the end of the plate to 80, less 24 to its edge.
        case(
            "too near the end of the plate",
            vec![
                lying([0.0, 1080.0], DEEP, [0.0, 60.0]),
                block(DVec3::Y, [0.0, 80.0], [0.0, 3000.0], [-240.0, 0.0]),
            ],
            vec![Wish {
                lack: Some(Lack::AtEnd {
                    of: ElementId(0),
                    is: 56.0,
                    needed: 96.0,
                }),
                ..wish(-DVec3::Z, DVec3::X, 0, &[1], rule(8.0, 500.0))
            }],
        ),
        // 150 to 2350 = 2200; / 350 = 6.29, so 7 spacings. The plate goes on for 1500.
        case(
            "plate longer than the rim",
            vec![
                lying([0.0, 4000.0], DEEP, [0.0, 60.0]),
                lying([0.0, 2500.0], [0.0, 80.0], [-240.0, 0.0]),
            ],
            vec![Wish {
                carried: Some(0),
                bare: Some(1500.0),
                rows: vec![([150.0, 40.0, 60.0], [2350.0, 40.0, 60.0], 8, 110.0, 50.0)],
                bored: vec![(0, 8), (1, 0)],
                ..wish(-DVec3::Z, DVec3::X, 0, &[1], rule(8.0, 350.0))
            }],
        ),
        case(
            "8: wall on a floor",
            on_rim(22.0),
            vec![Wish {
                rows: two(60.0, usual, 120.0, 38.0),
                bored: vec![(0, 5), (1, 5), (12, 0)],
                ..foot(12, 22.0, Some(120.0))
            }],
        ),
        case(
            "8: the length that follows",
            on_rim(22.0),
            vec![Wish {
                rows: two(60.0, usual, 130.0, 48.0),
                bored: vec![(0, 5), (1, 5), (12, 0)],
                ..foot(12, 22.0, None)
            }],
        ),
        case(
            "8: a sheet too thick for the given length",
            on_rim(30.0),
            vec![Wish {
                lack: Some(Lack::Thin {
                    holds: 30.0,
                    needed: 32.0,
                }),
                ..foot(12, 30.0, Some(120.0))
            }],
        ),
        case(
            "8: joists below the studs, no rim",
            on_joists,
            vec![Wish {
                // The stud stands on the plate, and 120 + 150 are wanted.
                lack: Some(Lack::Blocked(Some(InTheWay::Timber {
                    id: ElementId(3),
                    is: 0.0,
                    needed: 270.0,
                }))),
                ..foot(12, 22.0, Some(120.0))
            }],
        ),
        case(
            "9: floor on a wall, then the wall above",
            on_wall,
            vec![
                head,
                Wish {
                    rows: two(322.0, [166.0, 1350.0, 2650.0, 3834.0], 120.0, 38.0),
                    bored: vec![(0, 5), (1, 5), (12, 9)],
                    ..foot(12, 22.0, Some(120.0))
                },
            ],
        ),
    ]
}

const LONG: [f64; 2] = [0.0, 2000.0];
const WIDE: [f64; 2] = [-100.0, 300.0];
/// Its six places down in one row.
const ALL: [(f64, f64, u32); 1] = [(150.0, 1850.0, 6)];

/// The screws of a fixing batten: 8 x 120 with a wide flange, at most 350 apart.
fn batten_screws() -> RowRule {
    RowRule {
        parts: FastenerParts {
            length: Some(120.0),
            screw_head: Some(ScrewHead::Flange),
            ..rule(8.0, 350.0).parts
        },
        ..rule(8.0, 350.0)
    }
}

/// The timber over joists from 110 to 190 and from 1810 to 1890, and over sheets of 22 that lie from where to where along it
/// and across it. The rows with their ends and how many there are, and at how many places there is only a sheet and nothing
/// at all.
fn over_sheets(
    name: &'static str,
    sheets: &[([f64; 2], [f64; 2])],
    rows: &[(f64, f64, u32)],
    (open, air): (u32, u32),
) -> Case {
    let mut blocks = vec![
        lying(LONG, [0.0, 60.0], [22.0, 82.0]),
        block(DVec3::Y, [110.0, 190.0], [-200.0, 3000.0], [-240.0, 0.0]),
        block(DVec3::Y, [1810.0, 1890.0], [-200.0, 3000.0], [-240.0, 0.0]),
    ];
    blocks.extend(sheets.iter().map(|(x, y)| lying(*x, *y, [0.0, 22.0])));
    let row = |(from, to, count): &(f64, f64, u32)| {
        let ends = [*from, *to].map(|x| [x, 30.0, 82.0]);
        (ends[0], ends[1], *count, 120.0, 38.0)
    };
    let wish = Wish {
        sheets: (3..blocks.len()).collect(),
        between: 22.0,
        whole: Some(Whole::Open),
        rows: rows.iter().map(row).collect(),
        open: (open > 0).then_some((open, 6 - air)),
        air: (air > 0).then_some((air, 6)),
        ..wish(-DVec3::Z, DVec3::X, 0, &[1, 2], batten_screws())
    };
    case(name, blocks, vec![wish])
}

/// A timber of 60 x 60 and 2000 on a sheet of 22, beside a plate with a sheet of 15 on it. Section 11.4: 1700 / 350 = 4.86,
/// so 5 spacings of 340 from 150 on down, and 5 level screws in the middle between these.
fn beside_plates() -> Vec<Case> {
    let given = batten_screws();
    let timber = || lying([0.0, 2000.0], [0.0, 60.0], [22.0, 82.0]);
    let joist = |x: f64| block(DVec3::Y, [x, x + 80.0], [-200.0, 3000.0], [-240.0, 0.0]);
    let plate = |x| lying(x, [-175.0, -15.0], [22.0, 82.0]);
    let down = |joists: &[usize]| Wish {
        between: 22.0,
        whole: Some(Whole::Open),
        rows: vec![([150.0, 30.0, 82.0], [1850.0, 30.0, 82.0], 6, 120.0, 38.0)],
        ..wish(-DVec3::Z, DVec3::X, 0, joists, given.clone())
    };
    let level = |plates: &[usize], [from, to]: [f64; 2], count| Wish {
        between: 15.0,
        whole: Some(Whole::Between),
        rows: vec![([from, 60.0, 52.0], [to, 60.0, 52.0], count, 120.0, 45.0)],
        ..wish(-DVec3::Y, DVec3::X, 0, plates, given.clone())
    };
    let beside_axis = |from: f64, open| {
        let joist = lying([0.0, 2000.0], [from, from + 80.0], [-240.0, 0.0]);
        let wish = Wish { open, ..down(&[1]) };
        case("along a joist", vec![timber(), joist], vec![wish])
    };
    // From the origin to the middle of a joist at 45 degrees that goes through 830, 30.
    let aside = 800.0 * std::f64::consts::FRAC_1_SQRT_2;
    vec![
        // The places are 150, 490, 830, 1170, 1510 and 1850. Of the joists only two are 24 or more below one.
        case(
            "beside a plate",
            vec![
                timber(),
                joist(450.0),
                joist(1075.0),
                joist(1810.0),
                plate([0.0, 2000.0]),
            ],
            vec![
                Wish {
                    open: Some((4, 6)),
                    ..down(&[1, 2, 3])
                },
                Wish {
                    bored: vec![(0, 11), (1, 0), (4, 0)],
                    ..level(&[4], [320.0, 1680.0], 5)
                },
            ],
        ),
        // 1000 is where the plates meet, and 96 to both sides are their ends: 6 spacings of 283.33, their middles are 291.67,
        // 575, 858.33, 1141.67, 1425 and 1708.33. Along a rim each one holds.
        case(
            "beside a plate in two pieces",
            vec![
                timber(),
                lying([0.0, 2000.0], [0.0, 80.0], [-240.0, 0.0]),
                plate([0.0, 1000.0]),
                plate([1000.0, 2000.0]),
            ],
            vec![
                Wish {
                    whole: Some(Whole::Open),
                    ..down(&[1])
                },
                Wish {
                    bored: vec![(0, 12)],
                    ..level(&[2, 3], [150.0 + 850.0 / 6.0, 1850.0 - 850.0 / 6.0], 6)
                },
            ],
        ),
        // Between the joists it holds in the sheet alone, and without a sheet not at all. The plate is higher than the timber.
        case(
            "nothing behind it",
            vec![
                timber(),
                joist(600.0),
                lying([0.0, 2000.0], [-175.0, -15.0], [112.0, 172.0]),
                lying([0.0, 2000.0], [1500.0, 1560.0], [0.0, 60.0]),
            ],
            vec![
                Wish {
                    open: Some((6, 6)),
                    ..down(&[1])
                },
                Wish {
                    between: 0.0,
                    whole: Some(Whole::Open),
                    rows: Vec::new(),
                    lack: Some(Lack::NoSecond),
                    ..wish(-DVec3::Z, DVec3::X, 3, &[1], given.clone())
                },
                Wish {
                    rows: Vec::new(),
                    lack: Some(Lack::NoSecond),
                    ..level(&[2], [0.0; 2], 0)
                },
            ],
        ),
        // The same places over joists without a sheet, or with one from 0 to 1000 that has a seam at 495. Where there is neither,
        // there is no screw, and the others stay where they are.
        case(
            "over bare joists",
            vec![
                timber(),
                joist(450.0),
                joist(1075.0),
                joist(1810.0),
                lying([0.0, 485.0], [-100.0, 300.0], [0.0, 22.0]),
                lying([495.0, 1000.0], [-100.0, 300.0], [0.0, 22.0]),
            ],
            vec![Wish {
                sheets: vec![4, 5],
                rows: vec![
                    ([150.0, 30.0, 82.0], [830.0, 30.0, 82.0], 3, 120.0, 38.0),
                    ([1850.0, 30.0, 82.0], [1850.0, 30.0, 82.0], 1, 120.0, 38.0),
                ],
                open: Some((2, 4)),
                air: Some((2, 6)),
                ..down(&[1, 2, 3])
            }],
        ),
        // The axis is at y = 30, and the first and the last place, 150 and 1850, are above joists. Up to 20 between two sheets
        // the screws hold, wherever in the gap they are. A wider gap and the edge of a single sheet hold none.
        over_sheets(
            "along a seam of 20, beside its middle",
            &[(LONG, [-100.0, 25.0]), (LONG, [45.0, 300.0])],
            &ALL,
            (4, 0),
        ),
        over_sheets(
            "along a gap of 25, beside its middle",
            &[(LONG, [-100.0, 25.0]), (LONG, [50.0, 300.0])],
            &[(150.0, 150.0, 1), (1850.0, 1850.0, 1)],
            (0, 4),
        ),
        over_sheets(
            "along a single edge",
            &[
                ([0.0, 480.0], [-100.0, 25.0]),
                ([500.0, 2000.0], [-100.0, 25.0]),
            ],
            &[(150.0, 150.0, 1), (1850.0, 1850.0, 1)],
            (0, 4),
        ),
        // The place at 490 is 5 behind the first sheet.
        over_sheets(
            "across a seam of 20, beside its middle",
            &[([0.0, 485.0], WIDE), ([505.0, 2000.0], WIDE)],
            &ALL,
            (4, 0),
        ),
        over_sheets(
            "across a gap of 25, beside its middle",
            &[([0.0, 485.0], WIDE), ([510.0, 2000.0], WIDE)],
            &[(150.0, 150.0, 1), (830.0, 1850.0, 4)],
            (3, 1),
        ),
        over_sheets(
            "across a single edge",
            &[([0.0, 485.0], WIDE)],
            &[(150.0, 150.0, 1), (1850.0, 1850.0, 1)],
            (0, 4),
        ),
        over_sheets(
            "where two seams of 20 cross",
            &[
                ([0.0, 480.0], [-100.0, 20.0]),
                ([500.0, 2000.0], [-100.0, 20.0]),
                ([0.0, 480.0], [40.0, 300.0]),
                ([500.0, 2000.0], [40.0, 300.0]),
            ],
            &ALL,
            (4, 0),
        ),
        case(
            "over joists without a sheet",
            vec![
                lying([0.0, 2000.0], [0.0, 60.0], [0.0, 60.0]),
                joist(450.0),
                joist(1075.0),
                joist(1810.0),
            ],
            vec![Wish {
                between: 0.0,
                rows: [490.0, 1850.0]
                    .map(|x| ([x, 30.0, 60.0], [x, 30.0, 60.0], 1, 120.0, 60.0))
                    .to_vec(),
                air: Some((4, 6)),
                bored: vec![(0, 2)],
                ..down(&[1, 2, 3])
            }],
        ),
        // A joist ends under the timber, 30 from the screws and not the 96 that they need there.
        case(
            "over the end of a joist",
            vec![
                timber(),
                block(DVec3::Y, [450.0, 530.0], [0.0, 3000.0], [-240.0, 0.0]),
            ],
            vec![Wish {
                open: Some((6, 6)),
                ..down(&[1])
            }],
        ),
        // Along a joist that begins beside the axis at 30: by 24 it holds, and by less it goes into the sheet, or into nothing
        // but the sheet.
        beside_axis(6.0, None),
        beside_axis(7.0, Some((6, 6))),
        beside_axis(31.0, Some((6, 6))),
        beside_axis(59.0, Some((6, 6))),
        beside_axis(61.0, Some((6, 6))),
        // At 45 degrees a joist of 80 is 113.14 wide along the timber, and 67.88 without the 24 at each side. The middle of
        // this one is below the third screw, at 830; those beside it are 340 away.
        case(
            "over a slanting joist",
            vec![
                // However wide the timber is.
                lying([0.0, 2000.0], [-30.0, 90.0], [22.0, 82.0]),
                Block {
                    turn: 45.0,
                    ..lying(
                        [-2000.0, 4000.0],
                        [-aside - 40.0, -aside + 40.0],
                        [-240.0, 0.0],
                    )
                },
            ],
            vec![Wish {
                open: Some((5, 6)),
                ..down(&[1])
            }],
        ),
    ]
}

/// How a case is looked at.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Seen {
    AsDrawn,
    Turned,
    FromTheOtherEnd,
}

fn check(case: &Case, seen: Seen) {
    let name = format!("{}, {seen:?}", case.name);
    let mut model = Model::new();
    let ids: Vec<ElementId> = case.blocks.iter().map(|own| own.put(&mut model)).collect();
    let angle = 23.0_f64.to_radians();
    let away = DVec3::new(1234.5, -678.25, 87.0);
    let is_turned = seen == Seen::Turned;
    if is_turned {
        let turned = model.rotate_elements(&ids, DVec3::ZERO, DVec3::Z, angle);
        turned.unwrap();
        model.move_elements(&ids, away).unwrap();
    }
    let turned = |at: DVec3| match is_turned {
        true => crate::model::turned(at, DVec3::Z, angle),
        false => at,
    };
    let moved = |at: DVec3| turned(at) + if is_turned { away } else { DVec3::ZERO };
    if let Some(at) = case.cable {
        let bore = Drilling {
            elements: ids.iter().take(2).copied().collect(),
            origin: moved(v(at)),
            direction: turned(DVec3::X),
            diameter: 30.0,
            depth: None,
            anchor: None,
        };
        model.add_joint(JointParams::Drilling(bore)).unwrap();
    }
    let named = |all: &[usize]| all.iter().map(|index| ids[*index]).collect::<Vec<_>>();
    let mut rows = ScrewRows::new(&model, &BTreeSet::new());
    let found: Vec<Found> = case
        .wishes
        .iter()
        .map(|wish| {
            let along = match seen {
                Seen::FromTheOtherEnd => -wish.along,
                _ => wish.along,
            };
            let ask = Ask {
                direction: turned(wish.direction),
                along: turned(along),
                first: named(&wish.first),
                second: named(&wish.second),
                through: named(&wish.through),
                over: named(&wish.over),
                sheets: named(&wish.sheets),
                between: wish.between,
                without: Vec::new(),
                ignored: Vec::new(),
                is_free: wish.is_free,
                carried: wish.carried.map(|index| ids[index]),
                whole: wish.whole,
            };
            rows.find(&ask, &wish.rule)
        })
        .collect();
    drop(rows);
    for (wish, found) in case.wishes.iter().zip(found) {
        assert_eq!(
            !found.lacks.is_empty(),
            wish.lack.is_some(),
            "{name}: {found:?}"
        );
        if let (Some(is), Some(wanted)) = (found.lacks.first(), wish.lack) {
            assert_eq!(rounded(is, &ids), rounded(&wanted, &[]), "{name}");
        }
        for lack in &found.lacks {
            // What is there and what is needed are the same measure, so the first is always less.
            let (is, needed) = match *lack {
                Lack::Narrow { is, needed }
                | Lack::Short { is, needed }
                | Lack::AtEnd { is, needed, .. }
                | Lack::Thin { holds: is, needed }
                | Lack::Blocked(Some(
                    InTheWay::Timber { is, needed, .. } | InTheWay::Round { is, needed, .. },
                )) => (is, needed),
                _ => continue,
            };
            assert!(is < needed && is >= 0.0, "{name}: {lack:?}");
        }
        let long = |own: Option<f64>| own.map(|own| (own * 1e3).round() / 1e3);
        let told = (long(found.is_bare), long(found.is_parted));
        assert_eq!(told, (wish.bare, wish.parted), "{name}");
        assert_eq!(
            (found.is_open, found.is_air),
            (wish.open, wish.air),
            "{name}"
        );
        assert_eq!(found.rows.len(), wish.rows.len(), "{name}: {found:?}");
        let mut left = wish.rows.clone();
        for row in found.rows {
            let params = JointParams::Fastener(Box::new(row.fastener.clone()));
            let joint = model.add_joint(params).unwrap();
            let shafts = model.fastener_group(joint).unwrap().shafts;
            assert_eq!(shafts.len(), row.count() as usize, "{name}");
            let is_like = |want: &Wanted| {
                let ends = [moved(v(want.0)), moved(v(want.1))];
                let heads = [shafts.first(), shafts.last()].map(|own| own.unwrap().frame.origin());
                let near = |a: DVec3, b: DVec3| a.distance(b) < 1e-3;
                let is_there = (near(ends[0], heads[0]) && near(ends[1], heads[1]))
                    || (near(ends[0], heads[1]) && near(ends[1], heads[0]));
                // Of staggered rows the longer one is the first from either end, so they change their lines.
                let is_there =
                    is_there || (wish.rule.has_two_rows && seen == Seen::FromTheOtherEnd);
                let is_long = shafts.iter().all(|own| (own.length - want.3).abs() < 1e-6);
                is_there && is_long && row.count() == want.2 && (row.holds - want.4).abs() < 1e-3
            };
            let place = left.iter().position(is_like);
            let heads: Vec<DVec3> = shafts.iter().map(|own| own.frame.origin()).collect();
            let place =
                place.unwrap_or_else(|| panic!("{name}: {row:?} at {heads:?}, wanted {left:?}"));
            left.remove(place);
        }
        for (index, count) in &wish.bored {
            let cuts = model.part(ids[*index]).unwrap().cuts;
            let holes = cuts.iter().filter(|cut| {
                matches!(cut.cut, Cut::Remove(Shape::Cylinder { radius, .. })
                    if (2.0 * radius - wish.rule.parts.diameter).abs() < 1e-9)
            });
            assert_eq!(holes.count(), *count, "{name}: holes in timber {index}");
        }
    }
    // The check says of itself where less than 6 d hold, and has nothing else to say.
    let is_thin = |wish: &Wish| {
        let wanted = 6.0 * wish.rule.parts.diameter - 1e-6;
        let has_wood = wish.open.is_none_or(|(open, of)| open < of);
        let thin = wish.rows.iter().filter(|row| row.4 < wanted);
        thin.filter(|_| has_wood).count()
    };
    let (thin, issues) = (
        case.wishes.iter().map(is_thin).sum::<usize>(),
        model.issues(),
    );
    let of_thread = |issue: &&JointIssue| matches!(issue.kind, IssueKind::ThreadTooShort { .. });
    let told = issues.iter().filter(of_thread).count();
    assert_eq!((told, issues.len()), (thin, thin), "{name}: {issues:?}");
}

/// To a thousandth, and with the places of the timbers in the list instead of their numbers, so that two can be compared.
fn rounded(lack: &Lack, ids: &[ElementId]) -> Lack {
    let round = |value: f64| (value * 1e3).round() / 1e3;
    let index = |id: ElementId| {
        let place = ids.iter().position(|own| *own == id);
        place.map_or(id, |place| ElementId(place as u64))
    };
    match *lack {
        Lack::Apart(gap) => Lack::Apart(round(gap)),
        Lack::Narrow { is, needed } => Lack::Narrow {
            is: round(is),
            needed: round(needed),
        },
        Lack::Thin { holds, needed } => Lack::Thin {
            holds: round(holds),
            needed: round(needed),
        },
        Lack::Short { is, needed } => Lack::Short {
            is: round(is),
            needed: round(needed),
        },
        Lack::AtEnd { of, is, needed } => Lack::AtEnd {
            of: index(of),
            is: round(is),
            needed: round(needed),
        },
        Lack::Blocked(Some(InTheWay::Timber { id, is, needed })) => {
            Lack::Blocked(Some(InTheWay::Timber {
                id: index(id),
                is: round(is),
                needed: round(needed),
            }))
        }
        other => other,
    }
}

#[test]
fn rows_lie_where_they_are_reckoned() {
    for case in [joints(), corners(), tees(), on_floors(), beside_plates()]
        .iter()
        .flatten()
    {
        for seen in [Seen::AsDrawn, Seen::Turned, Seen::FromTheOtherEnd] {
            check(case, seen);
        }
    }
}
