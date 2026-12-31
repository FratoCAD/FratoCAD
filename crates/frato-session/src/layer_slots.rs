//! Where the layers of a wall, a floor or a roof stand, and which one a part belongs to.

use frato_command::Language;
use frato_wall::{Layer, LayerRole};

use crate::recipe::Recipe;
use crate::specs::t;

/// Which build-up of a wall, a floor or a roof.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Slot {
    /// From the inside to the outside.
    Wall,
    /// From the joists or rafters upwards.
    Above,
    /// From the joists or rafters downwards.
    Below,
    /// The walls of the dormer with this number, from the inside to the outside.
    Dormer(u32),
}

/// One layer of a construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct LayerAt {
    /// The number of the wall, floor or roof.
    pub unit: u32,
    pub slot: Slot,
    /// Counted from 0.
    pub index: usize,
}

impl LayerAt {
    /// As it is typed: `2`, `above 1` or `dormer 3 2`.
    pub fn typed(&self, language: Language) -> String {
        let place = self.index + 1;
        let word = |en, de| t(en, de).get(language);
        match self.slot {
            Slot::Wall => place.to_string(),
            Slot::Above => format!("{} {place}", word("above", "oben")),
            Slot::Below => format!("{} {place}", word("below", "unten")),
            Slot::Dormer(id) => format!("{} {id} {place}", word("dormer", "gaube")),
        }
    }
}

/// The timbers that a sheet lies on, as its build-up says it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Behind {
    /// The battens, or none for the studs, joists or rafters.
    pub battens: Option<LayerAt>,
    /// The thickness of the layers between them and the sheet.
    pub between: f64,
}

fn numbered(step: Option<&str>, letter: char) -> Option<usize> {
    step?.strip_prefix(letter)?.parse().ok()
}

impl Recipe {
    /// The build-ups that sheets can be in, by the number of the wall, floor or roof.
    pub fn build_ups(&self) -> Vec<(u32, Slot, &[Layer])> {
        match self {
            Self::Walls(plan) => {
                let walls = plan.set.walls.iter();
                walls
                    .map(|wall| (wall.id.0, Slot::Wall, wall.layers.as_slice()))
                    .collect()
            }
            Self::Floor(plan) => vec![
                (plan.number, Slot::Above, plan.above.as_slice()),
                (plan.number, Slot::Below, plan.below.as_slice()),
            ],
            Self::Roof(plan) => {
                let slopes = [
                    (plan.number, Slot::Above, plan.layers.above.as_slice()),
                    (plan.number, Slot::Below, plan.layers.below.as_slice()),
                ];
                let dormers = plan.dormers.iter();
                let dormers =
                    dormers.map(|own| (plan.number, Slot::Dormer(own.id), own.layers.as_slice()));
                slopes.into_iter().chain(dormers).collect()
            }
            _ => Vec::new(),
        }
    }

    pub fn build_ups_mut(&mut self) -> Vec<(u32, Slot, &mut Vec<Layer>)> {
        match self {
            Self::Walls(plan) => {
                let walls = plan.set.walls.iter_mut();
                walls
                    .map(|wall| (wall.id.0, Slot::Wall, &mut wall.layers))
                    .collect()
            }
            Self::Floor(plan) => vec![
                (plan.number, Slot::Above, &mut plan.above),
                (plan.number, Slot::Below, &mut plan.below),
            ],
            Self::Roof(plan) => {
                let number = plan.number;
                let slopes = [
                    (number, Slot::Above, &mut plan.layers.above),
                    (number, Slot::Below, &mut plan.layers.below),
                ];
                let dormers = plan.dormers.iter_mut();
                let dormers = dormers.map(|own| (number, Slot::Dormer(own.id), &mut own.layers));
                slopes.into_iter().chain(dormers).collect()
            }
            _ => Vec::new(),
        }
    }

    pub fn layer(&self, at: LayerAt) -> Option<&Layer> {
        let mut all = self.build_ups().into_iter();
        let (_, _, layers) = all.find(|(unit, slot, _)| (*unit, *slot) == (at.unit, at.slot))?;
        layers.get(at.index)
    }

    pub fn layer_mut(&mut self, at: LayerAt) -> Option<&mut Layer> {
        let mut all = self.build_ups_mut().into_iter();
        let (_, _, layers) = all.find(|(unit, slot, _)| (*unit, *slot) == (at.unit, at.slot))?;
        layers.get_mut(at.index)
    }

    /// The layer that a part with this key belongs to, such as `w1/l0/r1c2`, `w1/g0/r1c2`, `f1/a0/r1c1`,
    /// `r1/s1/u1/r1c1`, `r1/d2/s1/a0/r1c1` or `r1/d2/w1/l0/r1c1`.
    pub fn layer_at(&self, key: &str) -> Option<LayerAt> {
        let mut steps = key.split('/');
        let unit = self.unit_of(key)?;
        steps.next()?;
        let sloped = |step: Option<&str>| {
            let above = numbered(step, 'a').map(|index| (Slot::Above, index));
            above.or_else(|| Some((Slot::Below, numbered(step, 'u')?)))
        };
        let (slot, index) = match self {
            Self::Walls(_) => {
                let step = steps.next();
                let index = numbered(step, 'l').or_else(|| numbered(step, 'g'))?;
                (Slot::Wall, index)
            }
            Self::Floor(_) => sloped(steps.next())?,
            Self::Roof(_) => {
                let mut on = steps.next()?;
                let dormer = numbered(Some(on), 'd').and_then(|id| u32::try_from(id).ok());
                if dormer.is_some() {
                    on = steps.next()?;
                }
                match dormer {
                    Some(id) if numbered(Some(on), 'w').is_some() => {
                        (Slot::Dormer(id), numbered(steps.next(), 'l')?)
                    }
                    _ if on.starts_with('s') || on == "ceiling" => sloped(steps.next())?,
                    _ => return None,
                }
            }
            _ => return None,
        };
        Some(LayerAt { unit, slot, index })
    }

    /// What a layer lies on: from there towards the core of the construction the first timbers.
    pub fn behind(&self, at: LayerAt) -> Option<Behind> {
        let mut all = self.build_ups().into_iter();
        let (_, _, layers) = all.find(|(unit, slot, _)| (*unit, *slot) == (at.unit, at.slot))?;
        let framing = layers
            .iter()
            .position(|layer| layer.role == LayerRole::Framing);
        let inwards: Vec<usize> = match (at.slot, framing) {
            (Slot::Above | Slot::Below, _) => (0..at.index).rev().collect(),
            (_, Some(framing)) if framing > at.index => (at.index + 1..=framing).collect(),
            (_, Some(framing)) => (framing..at.index).rev().collect(),
            (_, None) => return None,
        };
        let mut between = 0.0;
        for index in inwards {
            let layer = layers.get(index)?;
            match layer.role {
                LayerRole::Framing => break,
                LayerRole::BattensHorizontal | LayerRole::BattensVertical => {
                    let battens = Some(LayerAt { index, ..at });
                    return Some(Behind { battens, between });
                }
                _ => between += layer.thickness,
            }
        }
        Some(Behind {
            battens: None,
            between,
        })
    }

    /// Whether the layer is the framing of a wall.
    pub fn is_framing(&self, at: LayerAt) -> bool {
        at.slot == Slot::Wall && self.layer(at).map(|own| own.role) == Some(LayerRole::Framing)
    }

    /// Whether the layer lies inside of the framing of a wall.
    pub fn is_inside(&self, at: LayerAt) -> bool {
        let Self::Walls(plan) = self else {
            return false;
        };
        let mut layers = plan.wall(at.unit).into_iter().flat_map(|own| &own.layers);
        let framing = layers.position(|own| own.role == LayerRole::Framing);
        at.slot == Slot::Wall && framing.is_some_and(|framing| at.index < framing)
    }

    /// Whether the part with this key is one of the timbers that [`Self::behind`] means for this layer.
    pub fn is_behind(&self, key: &str, at: LayerAt, behind: Behind) -> bool {
        let own = self.layer_at(key);
        match (behind.battens, own) {
            (Some(battens), own) => own == Some(battens),
            (None, None) => self.unit_of(key) == Some(at.unit),
            (None, Some(own)) => {
                let is_framing =
                    |own| self.layer(own).map(|own| own.role) == Some(LayerRole::Framing);
                (own.unit, own.slot) == (at.unit, at.slot) && is_framing(own)
            }
        }
    }
}
