//! Heat through a build-up of layers with timbers in them: the combined method of ISO 6946, with its
//! upper and lower limit, and the sd values of the layers. The rules and their sources are in
//! `docs/specs/u-value.md`.

use crate::Materials;

/// Surface resistance outside, where wind reaches the surface, in m²K/W.
pub const OUTSIDE: f64 = 0.04;
/// Air layers thicker than this, in mm, have no value in the table.
pub const MAX_AIR: f64 = 300.0;
/// From this sd value on, in m, a layer counts as tight to vapour.
pub const TIGHT: f64 = 1500.0;
/// A foil without a thermal conductivity is too thin to count for heat up to this thickness, in mm.
pub const MAX_FOIL: f64 = 3.0;
/// Most layers of a build-up.
const MAX_STRATA: usize = 100;
/// Most sets of timbers that cross each other or lie at different spacings; a roof has three.
const MAX_GRIDS: usize = 4;
/// Timbers of one way whose spacings differ by less than this, in mm, lie behind each other.
const SAME: f64 = 0.05;
/// The method holds while the upper limit is at most so many times the lower one.
const MAX_SPREAD: f64 = 1.5;

/// The way that the heat takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Flow {
    Up,
    #[default]
    Level,
    Down,
}

impl Flow {
    /// The surface resistance in a room, in m²K/W. It counts behind a ventilated air gap too.
    pub const fn surface(self) -> f64 {
        match self {
            Self::Up => 0.10,
            Self::Level => 0.13,
            Self::Down => 0.17,
        }
    }
}

/// The resistance of a still air layer in m²K/W, by its thickness in mm.
pub fn still_air(thickness: f64, flow: Flow) -> Option<f64> {
    const TABLE: [(f64, [f64; 3]); 9] = [
        (0.0, [0.0, 0.0, 0.0]),
        (5.0, [0.11, 0.11, 0.11]),
        (7.0, [0.13, 0.13, 0.13]),
        (10.0, [0.15, 0.15, 0.15]),
        (15.0, [0.16, 0.17, 0.17]),
        (25.0, [0.16, 0.18, 0.19]),
        (50.0, [0.16, 0.18, 0.21]),
        (100.0, [0.16, 0.18, 0.22]),
        (MAX_AIR, [0.16, 0.18, 0.23]),
    ];
    let of = |[up, level, down]: [f64; 3]| match flow {
        Flow::Up => up,
        Flow::Level => level,
        Flow::Down => down,
    };
    let mut pairs = TABLE.iter().zip(TABLE.iter().skip(1));
    let ((from, low), (to, high)) =
        pairs.find(|((from, _), (to, _))| (*from..=*to).contains(&thickness))?;
    let (low, high) = (of(*low), of(*high));
    Some(low + (high - low) * (thickness - from) / (to - from))
}

/// What a layer is made of between its timbers, or as a whole.
#[derive(Debug, Clone, PartialEq)]
pub enum Fill {
    Of(String),
    StillAir,
    /// Nobody said.
    Unsaid,
}

/// Timbers that lie in a layer side by side.
#[derive(Debug, Clone, PartialEq)]
pub struct Timbers {
    pub material: String,
    pub width: f64,
    /// From middle to middle.
    pub spacing: f64,
    /// Which of the two ways they run. Timbers of one way and one spacing lie behind each other.
    pub is_across: bool,
}

impl Timbers {
    /// How much of the area they take.
    pub fn share(&self) -> f64 {
        if self.width > 0.0 && self.spacing > 0.0 {
            (self.width / self.spacing).min(1.0)
        } else {
            0.0
        }
    }

    fn is_behind(&self, other: &Self) -> bool {
        self.is_across == other.is_across && (self.spacing - other.spacing).abs() < SAME
    }
}

/// A layer of a build-up, with its thickness in mm.
#[derive(Debug, Clone, PartialEq)]
pub struct Stratum {
    pub thickness: f64,
    pub fill: Fill,
    pub timbers: Option<Timbers>,
}

/// What came out for one layer.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Slice {
    /// Of the fill, in W/(mK); none for air and foils.
    pub lambda: Option<f64>,
    pub timber_lambda: Option<f64>,
    /// In m²K/W, with the share of the timbers as in the lower limit.
    pub resistance: Option<f64>,
    /// In m, between the timbers: moist and dry.
    pub sd: Option<[f64; 2]>,
}

/// The two limits of the resistance from air to air, in m²K/W.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    pub upper: f64,
    pub lower: f64,
}

impl Limits {
    pub fn resistance(self) -> f64 {
        f64::midpoint(self.upper, self.lower)
    }

    /// The U-value in W/(m²K).
    pub fn u_value(self) -> f64 {
        1.0 / self.resistance()
    }

    /// Whether timber and what is between them are so different that the method does not hold.
    pub fn are_far_apart(self) -> bool {
        self.upper > MAX_SPREAD * self.lower
    }
}

/// Why there is no value.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lacks {
    /// Materials without a thermal conductivity.
    pub materials: Vec<String>,
    /// Nobody said what is between the timbers of a layer.
    pub is_unsaid: bool,
    /// An air layer is thicker than [`MAX_AIR`].
    pub is_thick_air: bool,
    /// A size is not a number above zero, or there are more layers than a build-up can have.
    pub is_senseless: bool,
}

impl Lacks {
    pub fn is_none(&self) -> bool {
        self.materials.is_empty() && !self.is_unsaid && !self.is_thick_air && !self.is_senseless
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Heat {
    /// One for each layer, in their order.
    pub slices: Vec<Slice>,
    pub limits: Result<Limits, Lacks>,
    /// Of all layers together, between the timbers.
    pub sd: Option<[f64; 2]>,
    /// Materials without a resistance to vapour.
    pub without_sd: Vec<String>,
}

impl Materials {
    /// The resistance to heat and vapour of layers that lie behind each other, between two surfaces: that of the warm
    /// side and that of the cold one, which is 0 where it touches the ground.
    pub fn heat(&self, strata: &[Stratum], surfaces: [f64; 2], flow: Flow) -> Heat {
        if !make_sense(strata, surfaces) {
            return Heat {
                slices: vec![Slice::default(); strata.len()],
                limits: Err(Lacks {
                    is_senseless: true,
                    ..Lacks::default()
                }),
                sd: None,
                without_sd: Vec::new(),
            };
        }
        let mut lacks = Lacks::default();
        let mut without_sd: Vec<String> = Vec::new();
        let note = |list: &mut Vec<String>, name: &str| {
            if !list.iter().any(|known| known == name) {
                list.push(name.to_owned());
            }
        };
        let mut slices = Vec::with_capacity(strata.len());
        // Of each layer: the resistance beside the timbers, that of the timbers and the timbers.
        let mut parts: Vec<(f64, f64, Option<&Timbers>)> = Vec::with_capacity(strata.len());
        for stratum in strata {
            let metres = stratum.thickness / 1000.0;
            let mut slice = Slice::default();
            let beside = match &stratum.fill {
                Fill::Unsaid => {
                    lacks.is_unsaid = true;
                    None
                }
                Fill::StillAir => {
                    slice.sd = Some([metres; 2]);
                    let air = still_air(stratum.thickness, flow);
                    lacks.is_thick_air |= air.is_none();
                    air
                }
                Fill::Of(name) => {
                    let physics = self.physics(name);
                    let of_mu = physics.mu.map(|mu| mu.map(|mu| mu * metres));
                    slice.sd = physics.sd.or(of_mu);
                    if slice.sd.is_none() {
                        note(&mut without_sd, name);
                    }
                    slice.lambda = physics.lambda;
                    match physics.lambda {
                        Some(lambda) => Some(metres / lambda),
                        // Too thin to count.
                        None if physics.is_foil && stratum.thickness <= MAX_FOIL => Some(0.0),
                        None => {
                            note(&mut lacks.materials, name);
                            None
                        }
                    }
                }
            };
            let mut timber = None;
            if let Some(timbers) = &stratum.timbers {
                slice.timber_lambda = self.physics(&timbers.material).lambda;
                timber = slice.timber_lambda.map(|lambda| metres / lambda);
                if timber.is_none() {
                    note(&mut lacks.materials, &timbers.material);
                }
            }
            if let (Some(beside), true) = (beside, timber.is_some() || stratum.timbers.is_none()) {
                let timber = timber.unwrap_or(beside);
                let part = (beside, timber, stratum.timbers.as_ref());
                slice.resistance = Some(together(part));
                parts.push(part);
            }
            slices.push(slice);
        }
        let [inside, outside] = surfaces;
        let limits = Limits {
            upper: 1.0 / through(&parts, inside + outside),
            lower: parts.iter().copied().map(together).sum::<f64>() + inside + outside,
        };
        let sum = |all: [f64; 2], one: [f64; 2]| [all[0] + one[0], all[1] + one[1]];
        let sd = slices.iter().map(|slice| slice.sd);
        let sd = sd.collect::<Option<Vec<_>>>();
        Heat {
            limits: if lacks.is_none() {
                Ok(limits)
            } else {
                Err(lacks)
            },
            sd: sd.map(|all| all.into_iter().fold([0.0; 2], sum)),
            slices,
            without_sd,
        }
    }
}

/// Whether every size is a number above zero, and there are not too many of them.
fn make_sense(strata: &[Stratum], surfaces: [f64; 2]) -> bool {
    let is_size = |value: f64| value.is_finite() && value > 0.0;
    let mut grids: Vec<&Timbers> = Vec::new();
    for timbers in strata.iter().filter_map(|stratum| stratum.timbers.as_ref()) {
        if !is_size(timbers.width) || !is_size(timbers.spacing) {
            return false;
        }
        if !grids.iter().any(|grid| timbers.is_behind(grid)) {
            grids.push(timbers);
        }
    }
    strata.len() <= MAX_STRATA
        && grids.len() <= MAX_GRIDS
        && strata.iter().all(|stratum| is_size(stratum.thickness))
        && is_size(surfaces[0])
        // A face against the ground has none.
        && (surfaces[1] == 0.0 || is_size(surfaces[1]))
}

/// The resistance of one layer in which the heat spreads evenly.
fn together((beside, timber, timbers): (f64, f64, Option<&Timbers>)) -> f64 {
    let Some(share) = timbers.map(Timbers::share).filter(|share| *share > 0.0) else {
        return beside;
    };
    if share >= 1.0 {
        return timber;
    }
    if beside <= 0.0 || timber <= 0.0 {
        return 0.0;
    }
    1.0 / (share / timber + (1.0 - share) / beside)
}

/// What goes through all layers per area if the heat goes straight on and never aside, in W/(m²K).
fn through(parts: &[(f64, f64, Option<&Timbers>)], rest: f64) -> f64 {
    // Timbers of this grid lie behind each other, so a narrow one is wholly in front of a wide one.
    // Those of different grids cross each other or meet by chance.
    let next = parts.iter().find_map(|(_, _, timbers)| *timbers);
    let Some(grid) = next else {
        let sum: f64 = parts.iter().map(|(beside, _, _)| beside).sum();
        return 1.0 / (sum + rest);
    };
    let is_of_grid = |timbers: &Timbers| timbers.is_behind(grid);
    let shares = parts.iter().filter_map(|(_, _, timbers)| *timbers);
    let shares = shares.filter(|timbers| is_of_grid(timbers));
    let mut edges: Vec<f64> = shares.map(Timbers::share).chain([0.0, 1.0]).collect();
    edges.sort_by(f64::total_cmp);
    edges.dedup();
    let strips = edges.iter().zip(edges.iter().skip(1));
    let strips = strips.map(|(from, to)| {
        let strip = parts.iter().map(|part| match part {
            (beside, timber, Some(timbers)) if is_of_grid(timbers) => {
                let resistance = if timbers.share() > *from {
                    timber
                } else {
                    beside
                };
                (*resistance, 0.0, None)
            }
            part => *part,
        });
        (to - from) * through(&strip.collect::<Vec<_>>(), rest)
    });
    strips.sum()
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::Material;

    fn whole(thickness: f64, material: &str) -> Stratum {
        Stratum {
            thickness,
            fill: Fill::Of(material.to_owned()),
            timbers: None,
        }
    }

    fn framed(thickness: f64, fill: Fill, width: f64, spacing: f64, is_across: bool) -> Stratum {
        let timbers = Timbers {
            material: "C24".to_owned(),
            width,
            spacing,
            is_across,
        };
        Stratum {
            thickness,
            fill,
            timbers: Some(timbers),
        }
    }

    fn of(name: &str) -> Fill {
        Fill::Of(name.to_owned())
    }

    /// The build-ups of `docs/specs/u-value.md`, section 6. The first is a published example, whose layers
    /// have values of their own; the others are worked out there by hand.
    #[test]
    fn build_ups_have_the_limits_that_were_worked_out_by_hand() {
        let row = |name: &str, lambda| Material {
            name: name.to_owned(),
            density: 500.0,
            lambda: Some(lambda),
            ..Material::default()
        };
        let rows = [
            row("Example board", 0.21),
            row("Example wool", 0.04),
            row("Example wood wool", 0.093),
            row("Example render", 0.87),
        ];
        let materials = Materials::new(&rows, &[]);
        let level = Flow::Level.surface();
        let cases = [
            (
                "published wall",
                vec![
                    whole(12.5, "Example board"),
                    whole(16.0, "Chipboard"),
                    framed(140.0, of("Example wool"), 80.0, 800.0, false),
                    whole(35.0, "Example wood wool"),
                    whole(20.0, "Example render"),
                ],
                ([level, OUTSIDE], Flow::Level),
                [3.7545, 3.6090, 0.2716],
            ),
            (
                "outer wall 160",
                vec![
                    whole(15.0, "OSB/3"),
                    framed(160.0, of("Mineral wool 035"), 60.0, 625.0, false),
                    whole(15.0, "Gypsum fibre board"),
                ],
                ([level; 2], Flow::Level),
                [4.1823, 4.0487, 0.2430],
            ),
            (
                // Joists and battens cross each other: four paths.
                "floor",
                vec![
                    whole(12.5, "Gypsum board"),
                    framed(30.0, Fill::StillAir, 60.0, 500.0, true),
                    framed(100.0, of("Mineral wool"), 80.0, 625.0, false),
                    framed(100.0, Fill::StillAir, 80.0, 625.0, false),
                    whole(22.0, "OSB/3"),
                ],
                ([Flow::Up.surface(); 2], Flow::Up),
                [3.0421, 2.7044, 0.3480],
            ),
        ];
        for (name, strata, (surfaces, flow), [upper, lower, u]) in cases {
            let limits = materials.heat(&strata, surfaces, flow).limits.unwrap();
            for (got, wanted) in [
                (limits.upper, upper),
                (limits.lower, lower),
                (limits.u_value(), u),
            ] {
                assert!((got - wanted).abs() < 2e-4, "{name}: {got} for {wanted}");
            }
            assert!(!limits.are_far_apart(), "{name}");
        }
    }

    #[test]
    fn mass_and_heat_of_one_square_metre_of_stock() {
        let materials = Materials::default();
        for (a, b, flow, outside, mass, u) in [
            // 112 + 3.2 kg; R = .17 + .14/.25 + .08/.042
            (
                (140.0, "Leichtlehm"),
                (80.0, "Hanfmatte"),
                Flow::Level,
                OUTSIDE,
                115.2,
                0.37954,
            ),
            // 57.5 + 1.8 kg; R = .34 + .025/.75 + .006/.06
            (
                (25.0, "Gussasphalt"),
                (6.0, "Korkboden"),
                Flow::Down,
                0.17,
                59.3,
                2.11268,
            ),
            // 2.04 + 5.95 kg; the shingles are beyond the vent, R = .20 + .12/.032
            (
                (120.0, "EPS 032"),
                (10.0, "Lärchenschindeln"),
                Flow::Up,
                0.10,
                7.99,
                0.25316,
            ),
        ] {
            let kg = |(mm, name): (f64, &str)| mm * materials.weigh(name).unwrap() / 1000.0;
            assert!((kg(a) + kg(b) - mass).abs() < 1e-8, "{}", a.1);
            let mut layers = vec![whole(a.0, a.1)];
            if flow != Flow::Up {
                layers.push(whole(b.0, b.1));
            }
            let heat = materials.heat(&layers, [flow.surface(), outside], flow);
            assert!((heat.limits.unwrap().u_value() - u).abs() < 1e-5, "{}", a.1);
            if flow == Flow::Down {
                assert!(heat.sd.is_none());
            }
        }
    }

    #[test]
    fn what_is_missing_is_named_and_never_counts_as_zero() {
        let materials = Materials::default();
        let heat = |strata: &[Stratum]| materials.heat(strata, [0.13, 0.04], Flow::Level);
        let lacks = |strata: &[Stratum]| heat(strata).limits.unwrap_err();
        assert_eq!(
            lacks(&[whole(20.0, "Thermoesche")]).materials,
            ["Thermoesche"]
        );
        // A name that no row has, twice in the build-up and named once.
        let unknown = lacks(&[whole(20.0, "Unlisted fibre"), whole(9.0, "Unlisted fibre")]);
        assert_eq!(unknown.materials, ["Unlisted fibre"]);
        assert!(lacks(&[framed(160.0, Fill::Unsaid, 60.0, 625.0, false)]).is_unsaid);
        assert!(lacks(&[framed(301.0, Fill::StillAir, 60.0, 625.0, false)]).is_thick_air);
        // A foil that nobody knows is thin all the same, but how tight it is stays open.
        let foil = heat(&[whole(0.2, "Folie"), whole(130.0, "C24")]);
        // 0.13 m / 0.13 W/(mK) + 0.17 m²K/W.
        assert!((foil.limits.unwrap().resistance() - 1.17).abs() < 1e-9);
        assert_eq!((foil.sd, foil.without_sd), (None, vec!["Folie".to_owned()]));
        // Nor is one that is thicker than any foil.
        assert_eq!(lacks(&[whole(50.0, "Vlies")]).materials, ["Vlies"]);
        // Steel in wool: the method does not hold.
        let mut steel = framed(100.0, of("Mineral wool"), 6.0, 600.0, false);
        if let Some(timbers) = &mut steel.timbers {
            timbers.material = "S235".to_owned();
        }
        assert!(heat(&[steel]).limits.unwrap().are_far_apart());
    }

    #[test]
    fn sizes_that_are_none_are_refused_and_timber_alone_counts_as_timber() {
        let materials = Materials::default();
        let wool = |thickness, width, spacing| {
            vec![framed(thickness, of("Mineral wool"), width, spacing, false)]
        };
        let crossing = |count: u32| -> Vec<Stratum> {
            let spacing = |at| 500.0 + 10.0 * f64::from(at);
            let layer = |at| framed(20.0, of("Mineral wool"), 60.0, spacing(at), false);
            (0..count).map(layer).collect()
        };
        let mut cases = vec![(crossing(5), 0.13), (vec![whole(1.0, "C24"); 101], 0.13)];
        for bad in [f64::NAN, f64::INFINITY, 0.0, -60.0] {
            cases.push((wool(bad, 60.0, 625.0), 0.13));
            cases.push((wool(160.0, bad, 625.0), 0.13));
            cases.push((wool(160.0, 60.0, bad), 0.13));
            cases.push((wool(160.0, 60.0, 625.0), bad));
        }
        for (strata, inside) in cases {
            let heat = materials.heat(&strata, [inside, 0.04], Flow::Level);
            assert!(heat.limits.unwrap_err().is_senseless, "{strata:?}");
            assert_eq!((heat.slices.len(), heat.sd), (strata.len(), None));
        }
        let limits = |strata: &[Stratum]| materials.heat(strata, [0.13, 0.04], Flow::Level).limits;
        assert!(limits(&crossing(4)).is_ok());
        // Studs without a gap between them, though a foil is said to be there: 0.13 m / 0.13 W/(mK) + 0.17.
        let closed = limits(&[framed(130.0, of("Mineral wool"), 625.0, 625.0, false)]).unwrap();
        let foil = limits(&[framed(1.3, of("PE foil"), 625.0, 625.0, false)]).unwrap();
        for (limits, wanted) in [(closed, 1.17), (foil, 0.18)] {
            assert!((limits.lower - wanted).abs() < 1e-9, "{limits:?}");
            assert!((limits.upper - wanted).abs() < 1e-9, "{limits:?}");
        }
    }

    /// OSB, wool, loose glass gravel (not foam glass board), still air and a foil sold by sd.
    #[test]
    fn the_sd_value_is_the_sum_of_the_layers_between_the_timbers() {
        let strata = [
            whole(0.2, "PE foil sd 100"),
            whole(100.0, "Schaumglasschotter"),
            whole(15.0, "OSB/3"),
            framed(100.0, of("Mineral wool 035"), 60.0, 625.0, false),
            framed(40.0, Fill::StillAir, 60.0, 625.0, false),
        ];
        let heat = Materials::default().heat(&strata, [0.13, 0.04], Flow::Level);
        let [moist, dry] = heat.sd.unwrap();
        // Gravel adds 0.1 m × µ 1–5 to 100 + (0.45–0.75) + 0.1 + 0.04.
        assert!((moist - 100.69).abs() < 1e-9 && (dry - 101.39).abs() < 1e-9);
    }

    #[test]
    fn still_air_is_read_between_the_rows_of_the_table() {
        for (thickness, flow, wanted) in [
            (0.0, Flow::Up, Some(0.0)),
            (12.5, Flow::Level, Some(0.16)),
            (37.5, Flow::Down, Some(0.20)),
            (300.0, Flow::Down, Some(0.23)),
            (300.1, Flow::Down, None),
            (-1.0, Flow::Up, None),
            (f64::NAN, Flow::Up, None),
        ] {
            let got = still_air(thickness, flow);
            let is_same = match (got, wanted) {
                (Some(got), Some(wanted)) => (got - wanted).abs() < 1e-9,
                (got, wanted) => got.is_none() && wanted.is_none(),
            };
            assert!(is_same, "{thickness}: {got:?}");
        }
    }
}
