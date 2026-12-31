//! What the layers of a wall, a roof or a floor weigh and how much heat they store. The rules and their sources are in
//! `docs/specs/building-envelope.md`, section 3.

use frato_materials::Materials;
use frato_materials::heat::{Fill, MAX_FOIL, Stratum, Timbers};

use crate::u_value::{Course, Unit};

/// So much of a part counts from the room, in mm.
const DEPTH: f64 = 100.0;
/// A layer that conducts less, in W/(mK), keeps the heat of the room from what lies behind it.
const INSULATES: f64 = 0.10;

/// Of a square metre.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Stored {
    /// In kg/m².
    pub mass: Option<f64>,
    /// In Wh/(m²K).
    pub whole: Option<f64>,
}

/// kg/m² and J/(m²K) of a material that lies in this thickness, in mm. `None` for each that nobody knows.
fn of_material(name: &str, thickness: f64, materials: &Materials) -> [Option<f64>; 2] {
    let physics = materials.physics(name);
    let mass = materials.weigh(name).map(|own| own * thickness / 1000.0);
    // As with the U-value, a foil is too thin to count.
    if physics.is_foil && thickness <= MAX_FOIL {
        return [mass.or(Some(0.0)), Some(0.0)];
    }
    let capacity = mass.zip(physics.capacity).map(|(mass, own)| mass * own);
    [mass, capacity]
}

/// The same of a layer, whose timbers take this share.
fn of_layer(stratum: &Stratum, share: f64, materials: &Materials) -> [Option<f64>; 2] {
    let thickness = stratum.thickness;
    let fill = match &stratum.fill {
        Fill::Of(name) => of_material(name, thickness, materials),
        Fill::StillAir => [Some(0.0); 2],
        Fill::Unsaid => [None; 2],
    };
    let Some(timbers) = &stratum.timbers else {
        return fill;
    };
    let timber = of_material(&timbers.material, thickness, materials);
    // Without any room between the timbers nobody has to say what is in it.
    let fill = if share >= 1.0 { [Some(0.0); 2] } else { fill };
    let [mass, capacity] = [0, 1].map(|at| {
        let (fill, timber): (Option<f64>, Option<f64>) = (
            fill.get(at).copied().flatten(),
            timber.get(at).copied().flatten(),
        );
        Some(fill? * (1.0 - share) + timber? * share)
    });
    [mass, capacity]
}

fn share_of(course: &Course, built: Option<f64>) -> f64 {
    let usual = course.stratum.timbers.as_ref().map_or(0.0, Timbers::share);
    built.filter(|_| course.is_framing).unwrap_or(usual)
}

/// Whether what a layer is made of, or what lies between its timbers, insulates; none if nobody knows.
fn insulates(stratum: &Stratum, materials: &Materials) -> Option<bool> {
    let name = match &stratum.fill {
        Fill::Of(name) => name,
        Fill::StillAir => return Some(false),
        Fill::Unsaid => return None,
    };
    let physics = materials.physics(name);
    if physics.is_foil && stratum.thickness <= MAX_FOIL {
        return Some(false);
    }
    physics.lambda.map(|lambda| lambda < INSULATES)
}

impl Unit {
    /// What all layers weigh and store. `built` is the share of timber in the framing, if all of it is known.
    pub fn stored(&self, built: Option<f64>, materials: &Materials) -> Stored {
        let layers = self.courses.iter();
        let layers = layers.map(|own| of_layer(&own.stratum, share_of(own, built), materials));
        let layers: Vec<[Option<f64>; 2]> = layers.collect();
        if layers.is_empty() {
            return Stored::default();
        }
        Stored {
            mass: layers.iter().map(|[mass, _]| *mass).sum(),
            whole: layers
                .iter()
                .map(|[_, own]| *own)
                .sum::<Option<f64>>()
                .map(|own| own / 3600.0),
        }
    }

    /// How much heat it stores for the room on its warm side, or for that on the other side, in Wh/(m²K). Half of the thickness
    /// is the most if there is a heated room on both sides.
    pub fn stored_inside(
        &self,
        built: Option<f64>,
        materials: &Materials,
        is_from_behind: bool,
        is_shared: bool,
    ) -> Option<f64> {
        // Timbers that are open to the room do not count, as with the U-value.
        let is_open = |own: &&Course| self.is_open && own.is_framing;
        let mut layers: Vec<&Course> = self.courses.iter().filter(|own| !is_open(own)).collect();
        if layers.is_empty() {
            return None;
        }
        if is_from_behind {
            layers.reverse();
        }
        let whole: f64 = layers.iter().map(|own| own.stratum.thickness).sum();
        let mut left = if is_shared {
            DEPTH.min(whole / 2.0)
        } else {
            DEPTH
        };
        let mut sum = 0.0;
        for own in layers {
            let stratum = &own.stratum;
            if left <= 0.0 || own.is_apart || insulates(stratum, materials)? {
                break;
            }
            let [_, capacity] = of_layer(stratum, share_of(own, built), materials);
            let part = (left / stratum.thickness).min(1.0);
            sum += capacity? * part;
            left -= stratum.thickness;
        }
        Some(sum / 3600.0)
    }
}
