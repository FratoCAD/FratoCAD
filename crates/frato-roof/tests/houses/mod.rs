//! Houses for the tests and for the example that draws them.
#![allow(dead_code, clippy::indexing_slicing, clippy::unwrap_used)]

use frato_geom::DVec2;
use frato_roof::{
    Break, CollarTies, Eaves, EavesCut, FramingRules, Loop, PurlinPlace, RidgeTimber, RoofPlan,
    Section, Side, Spacing, StartEdge,
};

pub fn rad(degrees: f64) -> f64 {
    degrees.to_radians()
}

pub fn eaves(height: f64, degrees: f64, overhang: f64) -> Side {
    broken(height, degrees, overhang, &[])
}

/// An eaves side with breaks, given as height and pitch in degrees.
pub fn broken(height: f64, degrees: f64, overhang: f64, breaks: &[(f64, f64)]) -> Side {
    let breaks = breaks.iter().map(|(height, degrees)| Break {
        height: *height,
        pitch: rad(*degrees),
    });
    Side::Eaves(Eaves {
        height,
        pitch: rad(degrees),
        overhang,
        breaks: breaks.collect(),
    })
}

pub fn gable(overhang: f64) -> Side {
    Side::Gable { overhang }
}

pub fn ring(points: &[(f64, f64)], sides: &[Side]) -> Loop {
    Loop {
        corners: points.iter().map(|(x, y)| DVec2::new(*x, *y)).collect(),
        sides: sides.to_vec(),
    }
}

pub fn plan(points: &[(f64, f64)], sides: &[Side]) -> RoofPlan {
    RoofPlan {
        outline: ring(points, sides),
        courtyards: Vec::new(),
    }
}

pub fn rectangle(x: f64, y: f64) -> [(f64, f64); 4] {
    [(0.0, 0.0), (x, 0.0), (x, y), (0.0, y)]
}

/// Every side gets the same eaves.
pub fn hipped(points: &[(f64, f64)], degrees: f64, overhang: f64) -> RoofPlan {
    plan(
        points,
        &vec![eaves(2500.0, degrees, overhang); points.len()],
    )
}

/// An L: the wing along X is `a` deep, the one along Y is `b` wide.
pub fn angle(a: f64, b: f64) -> [(f64, f64); 6] {
    [
        (0.0, 0.0),
        (12_000.0, 0.0),
        (12_000.0, a),
        (b, a),
        (b, 11_000.0),
        (0.0, 11_000.0),
    ]
}

pub fn all() -> Vec<(&'static str, RoofPlan)> {
    let e = |degrees| eaves(2500.0, degrees, 500.0);
    let g = gable(400.0);
    let tee = [
        (0.0, 0.0),
        (4000.0, 0.0),
        (4000.0, -4000.0),
        (10_000.0, -4000.0),
        (10_000.0, 0.0),
        (15_000.0, 0.0),
        (15_000.0, 8000.0),
        (0.0, 8000.0),
    ];
    let cross = [
        (4000.0, 0.0),
        (10_000.0, 0.0),
        (10_000.0, 4000.0),
        (14_000.0, 4000.0),
        (14_000.0, 10_000.0),
        (10_000.0, 10_000.0),
        (10_000.0, 14_000.0),
        (4000.0, 14_000.0),
        (4000.0, 10_000.0),
        (0.0, 10_000.0),
        (0.0, 4000.0),
        (4000.0, 4000.0),
    ];
    let octagon: Vec<(f64, f64)> = (0..8)
        .map(|k| {
            let (sin, cos) = (f64::from(k) * std::f64::consts::FRAC_PI_4).sin_cos();
            (5000.0 * cos, 5000.0 * sin)
        })
        .collect();
    let villa = [
        (0.0, 0.0),
        (5200.0, -300.0),
        (5600.0, -2100.0),
        (9100.0, -1900.0),
        (9000.0, 200.0),
        (15_500.0, 900.0),
        (14_800.0, 9700.0),
        (9900.0, 9200.0),
        (9700.0, 12_400.0),
        (3300.0, 11_800.0),
        (3600.0, 7900.0),
        (-800.0, 7500.0),
    ];
    let half = [
        (0.0, 0.0),
        (6000.0, 0.0),
        (12_000.0, 0.0),
        (12_000.0, 8000.0),
        (6000.0, 8000.0),
        (0.0, 8000.0),
    ];
    let mut houses = vec![
        (
            "gable",
            plan(
                &rectangle(10_000.0, 6000.0),
                &[e(30.0), g.clone(), e(30.0), g.clone()],
            ),
        ),
        ("hipped", hipped(&rectangle(12_000.0, 8000.0), 35.0, 500.0)),
        ("pyramid", hipped(&rectangle(8000.0, 8000.0), 45.0, 400.0)),
        (
            "hipped, unequal pitches",
            plan(
                &rectangle(12_000.0, 8000.0),
                &[
                    eaves(2500.0, 35.0, 0.0),
                    eaves(2500.0, 55.0, 0.0),
                    eaves(2500.0, 35.0, 0.0),
                    eaves(2500.0, 45.0, 0.0),
                ],
            ),
        ),
        (
            "L with gables",
            plan(
                &angle(6000.0, 6000.0),
                &[e(40.0), g.clone(), e(40.0), e(40.0), g.clone(), e(40.0)],
            ),
        ),
        ("L hipped", hipped(&angle(5000.0, 7000.0), 38.0, 500.0)),
        (
            "T with gables",
            plan(
                &tee,
                &[
                    e(40.0),
                    e(40.0),
                    g.clone(),
                    e(40.0),
                    e(40.0),
                    g.clone(),
                    e(40.0),
                    g.clone(),
                ],
            ),
        ),
        (
            "cross",
            plan(
                &cross,
                &[
                    g.clone(),
                    e(45.0),
                    e(45.0),
                    g.clone(),
                    e(45.0),
                    e(45.0),
                    g.clone(),
                    e(45.0),
                    e(45.0),
                    g.clone(),
                    e(45.0),
                    e(45.0),
                ],
            ),
        ),
        (
            "mansard",
            plan(
                &rectangle(12_000.0, 9000.0),
                &vec![broken(2500.0, 70.0, 300.0, &[(5000.0, 25.0)]); 4],
            ),
        ),
        (
            "sprocket",
            plan(
                &rectangle(11_000.0, 8000.0),
                &[
                    broken(2500.0, 25.0, 600.0, &[(2900.0, 45.0)]),
                    g.clone(),
                    broken(2500.0, 25.0, 600.0, &[(2900.0, 45.0)]),
                    g.clone(),
                ],
            ),
        ),
        (
            "saltbox",
            plan(
                &rectangle(10_000.0, 8000.0),
                &[
                    eaves(2500.0, 30.0, 500.0),
                    g.clone(),
                    eaves(4000.0, 40.0, 500.0),
                    g.clone(),
                ],
            ),
        ),
        (
            "half hip",
            plan(
                &rectangle(11_000.0, 8000.0),
                &[
                    e(45.0),
                    eaves(4500.0, 55.0, 400.0),
                    e(45.0),
                    eaves(4500.0, 55.0, 400.0),
                ],
            ),
        ),
        (
            "lean-to",
            plan(
                &rectangle(9000.0, 5000.0),
                &[e(15.0), g.clone(), g.clone(), g.clone()],
            ),
        ),
        (
            "low wing",
            plan(
                &tee,
                &[
                    eaves(5500.0, 35.0, 0.0),
                    e(25.0),
                    g.clone(),
                    e(25.0),
                    eaves(5500.0, 35.0, 0.0),
                    g.clone(),
                    eaves(5500.0, 35.0, 500.0),
                    g.clone(),
                ],
            ),
        ),
        (
            "two halves",
            plan(
                &half,
                &[
                    eaves(2500.0, 35.0, 500.0),
                    eaves(3300.0, 35.0, 300.0),
                    g.clone(),
                    eaves(3300.0, 35.0, 300.0),
                    eaves(2500.0, 35.0, 500.0),
                    g.clone(),
                ],
            ),
        ),
        (
            "sloping ridge",
            plan(
                &[
                    (0.0, 0.0),
                    (11_000.0, 1500.0),
                    (11_000.0, 7000.0),
                    (0.0, 8000.0),
                ],
                &[e(35.0), g.clone(), e(35.0), g.clone()],
            ),
        ),
        ("octagon", hipped(&octagon, 40.0, 400.0)),
        ("villa", hipped(&villa, 42.0, 300.0)),
        (
            "villa, all different",
            plan(
                &villa,
                &(0..12)
                    .map(|k| {
                        let k = f64::from(k);
                        eaves(2500.0 + 130.0 * k, 25.0 + 2.5 * k, 20.0 * k)
                    })
                    .collect::<Vec<_>>(),
            ),
        ),
        (
            "slanting gable",
            plan(
                &[(0.0, 0.0), (12_000.0, 0.0), (9000.0, 7000.0), (0.0, 7000.0)],
                &[e(35.0), g.clone(), e(35.0), e(50.0)],
            ),
        ),
    ];
    let mut court = hipped(&rectangle(20_000.0, 18_000.0), 35.0, 500.0);
    court.courtyards.push(ring(
        &[
            (6500.0, 6500.0),
            (6500.0, 11_000.0),
            (13_000.0, 11_000.0),
            (13_000.0, 6500.0),
        ],
        &vec![eaves(2500.0, 35.0, 500.0); 4],
    ));
    houses.push(("courtyard", court));
    houses
}

/// The houses of `odd.txt` with their rules.
pub fn odd() -> Vec<(&'static str, RoofPlan, FramingRules)> {
    let lines = include_str!("odd.txt").lines();
    lines
        .filter(|line| !line.starts_with('#'))
        .map(|line| {
            let fields: Vec<&str> = line.split(" | ").collect();
            let mut corners = Vec::new();
            let mut sides = Vec::new();
            for side in fields[2].split(", ") {
                let words: Vec<&str> = side.split(' ').collect();
                corners.push((words[0].parse().unwrap(), words[1].parse().unwrap()));
                let profile = words.get(2).copied().unwrap_or("2500/40/500");
                sides.push(match profile.strip_prefix("g/") {
                    Some(overhang) => gable(overhang.parse().unwrap()),
                    None => {
                        let values = profile.split('/').map(|value| value.parse().unwrap());
                        let values: Vec<f64> = values.collect();
                        eaves(values[0], values[1], values[2])
                    }
                });
            }
            let rules = rule_set(fields[1].parse().unwrap());
            (fields[0], plan(&corners, &sides), rules)
        })
        .collect()
}

/// Four sets of rules that differ in all that shapes the junctions.
fn rule_set(number: usize) -> FramingRules {
    let usual = FramingRules::default();
    let fixed = |distance, from| Spacing::Fixed { distance, from };
    match number {
        0 => usual,
        1 => FramingRules {
            ridge: RidgeTimber::Board(Section {
                width: 40.0,
                height: 240.0,
            }),
            spacing: fixed(700.0, StartEdge::Left),
            eaves_cut: EavesCut::Square,
            backed_hips: false,
            ..usual
        },
        2 => FramingRules {
            ridge: RidgeTimber::None,
            spacing: fixed(830.0, StartEdge::Right),
            eaves_cut: EavesCut::Level,
            ..usual
        },
        _ => FramingRules {
            middle_purlins: vec![PurlinPlace::Share(0.5)],
            eaves_cut: EavesCut::PlumbLevel { face: 100.0 },
            spacing: Spacing::Even { largest: 650.0 },
            backed_hips: false,
            ..usual
        },
    }
}

/// The houses with rules for their timbers, so that every rule comes up.
pub fn framed() -> Vec<(&'static str, RoofPlan, FramingRules)> {
    let usual = FramingRules::default;
    let section = |width, height| Section { width, height };
    let fixed = |from| Spacing::Fixed {
        distance: 750.0,
        from,
    };
    let rules = |name: &str| match name {
        "gable" => FramingRules {
            collar_ties: Some(CollarTies {
                section: section(80.0, 160.0),
                height: frato_roof::TieHeight::Fixed(3500.0),
                layout: frato_roof::TieLayout::Legacy {},
            }),
            ..usual()
        },
        "hipped" => FramingRules {
            middle_purlins: vec![PurlinPlace::Share(0.5)],
            ..usual()
        },
        "pyramid" => FramingRules {
            eaves_cut: EavesCut::PlumbLevel { face: 120.0 },
            ..usual()
        },
        "hipped, unequal pitches" => FramingRules {
            ridge: RidgeTimber::Board(section(40.0, 240.0)),
            backed_hips: false,
            ..usual()
        },
        "L with gables" => FramingRules {
            ridge: RidgeTimber::Board(section(40.0, 240.0)),
            eaves_cut: EavesCut::Square,
            ..usual()
        },
        "L hipped" => FramingRules {
            spacing: fixed(StartEdge::Left),
            ..usual()
        },
        "T with gables" => FramingRules {
            ridge: RidgeTimber::None,
            spacing: fixed(StartEdge::Right),
            eaves_cut: EavesCut::Level,
            ..usual()
        },
        "courtyard" => FramingRules {
            middle_purlins: vec![PurlinPlace::Top(3500.0)],
            ..usual()
        },
        _ => usual(),
    };
    all()
        .into_iter()
        .map(|(name, plan)| (name, plan, rules(name)))
        .collect()
}
