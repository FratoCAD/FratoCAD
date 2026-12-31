//! The colours that a file gives to bodies and to materials.

use std::cell::Cell;
use std::collections::BTreeMap;

use crate::geometry::{Ctx, items, num};
use crate::p21::{Entity, Value};
use crate::structure::reference;

/// So many styles of one body are looked at.
const MOST_STYLES: usize = 50;
/// So many steps from bodies to their parts are taken in one file.
const MOST_STEPS: usize = 5_000_000;

type Rgb = [u8; 3];

#[derive(Default)]
pub(crate) struct Colours {
    /// By the number of what is drawn: a body, or a part of one.
    drawn: BTreeMap<u64, Rgb>,
    materials: BTreeMap<u64, Rgb>,
    steps: Cell<usize>,
}

impl Colours {
    /// Takes the colour from an entity that gives one.
    pub fn take(&mut self, ctx: &Ctx<'_>, e: &Entity) {
        match e.name.as_str() {
            "IFCSTYLEDITEM" => {
                if let Some((item, colour)) = reference(e.arg(0)).zip(styled(ctx, e)) {
                    self.drawn.entry(item).or_insert(colour);
                }
            }
            "IFCMATERIALDEFINITIONREPRESENTATION" => {
                let Some(material) = reference(e.arg(3)) else {
                    return;
                };
                let looks = items(e.arg(2)).iter().take(MOST_STYLES);
                let looks = looks.filter_map(|look| ctx.ent(look).ok());
                let mut all = looks.flat_map(|look| items(look.arg(3)).iter().take(MOST_STYLES));
                let colour = all.find_map(|item| styled(ctx, ctx.ent(item).ok()?));
                if let Some(colour) = colour {
                    self.materials.entry(material).or_insert(colour);
                }
            }
            _ => {}
        }
    }

    /// The one colour of a body with these parts; none if they differ, or if it is only that of its material.
    pub fn of_body(
        &self,
        ctx: &Ctx<'_>,
        parts: &[&Value],
        material: Option<&Value>,
    ) -> Option<Rgb> {
        if self.drawn.is_empty() {
            return None;
        }
        let mut found = None;
        for part in parts {
            if !self.agree(ctx, part, 0, &mut found) {
                return None;
            }
        }
        let of_material = material.and_then(|material| ctx.only_material(material));
        let of_material = of_material.and_then(|material| self.materials.get(&material));
        found.filter(|colour| Some(colour) != of_material)
    }

    /// Whether a part has the colour found so far, or none.
    fn agree(&self, ctx: &Ctx<'_>, part: &Value, depth: usize, found: &mut Option<Rgb>) -> bool {
        let steps = self.steps.get();
        if depth > ctx.limits.max_nesting || steps >= MOST_STEPS {
            return false;
        }
        self.steps.set(steps + 1);
        let Some(id) = reference(part) else {
            return true;
        };
        if let Some(colour) = self.drawn.get(&id) {
            return *found.get_or_insert(*colour) == *colour;
        }
        let Ok(e) = ctx.ent(part) else {
            return true;
        };
        match e.name.as_str() {
            "IFCMAPPEDITEM" => {
                let map = ctx.ent(e.arg(0));
                let Ok(drawn) = map.and_then(|map| ctx.ent(map.arg(1))) else {
                    return true;
                };
                let mut parts = items(drawn.arg(3)).iter();
                parts.all(|part| self.agree(ctx, part, depth + 1, found))
            }
            // What is cut has the colour, not what cuts it.
            "IFCBOOLEANRESULT" | "IFCBOOLEANCLIPPINGRESULT" => {
                self.agree(ctx, e.arg(1), depth + 1, found)
            }
            "IFCCSGSOLID" => self.agree(ctx, e.arg(0), depth + 1, found),
            _ => true,
        }
    }
}

/// The colour of a styled item, whose styles IFC2x3 wraps once more.
fn styled(ctx: &Ctx<'_>, item: &Entity) -> Option<Rgb> {
    let of_style = |style: &Entity| {
        let mut looks = items(style.arg(2)).iter().take(MOST_STYLES);
        let is_surface = style.name == "IFCSURFACESTYLE";
        let colour = is_surface.then(|| looks.find_map(|look| shaded(ctx, ctx.ent(look).ok()?)));
        colour.flatten()
    };
    let mut styles = items(item.arg(1)).iter().take(MOST_STYLES);
    styles.find_map(|style| {
        let style = ctx.ent(style).ok()?;
        if style.name == "IFCPRESENTATIONSTYLEASSIGNMENT" {
            let mut styles = items(style.arg(0)).iter().take(MOST_STYLES);
            return styles.find_map(|style| of_style(ctx.ent(style).ok()?));
        }
        of_style(style)
    })
}

fn shaded(ctx: &Ctx<'_>, look: &Entity) -> Option<Rgb> {
    const LOOKS: [&str; 2] = ["IFCSURFACESTYLESHADING", "IFCSURFACESTYLERENDERING"];
    if !LOOKS.contains(&look.name.as_str()) {
        return None;
    }
    let rgb = ctx.ent_named(look.arg(0), "IFCCOLOURRGB").ok()?;
    let part = |place: usize| {
        let share = num(rgb.arg(place)).ok()?;
        // It lies between 0 and 255 then.
        let is_share = (0.0..=1.0).contains(&share);
        is_share.then(|| (share * 255.0).round() as u8)
    };
    Some([part(1)?, part(2)?, part(3)?])
}

impl Ctx<'_> {
    /// The material behind an association if it is only one.
    fn only_material(&self, association: &Value) -> Option<u64> {
        fn only(list: &Value) -> Option<&Value> {
            match items(list) {
                [one] => Some(one),
                _ => None,
            }
        }
        let mut at = association;
        for _ in 0..5 {
            let e = self.ent(at).ok()?;
            at = match e.name.as_str() {
                "IFCMATERIAL" => return reference(at),
                "IFCMATERIALLIST" | "IFCMATERIALLAYERSET" => only(e.arg(0))?,
                "IFCMATERIALCONSTITUENTSET" | "IFCMATERIALPROFILESET" => only(e.arg(2))?,
                "IFCMATERIALLAYERSETUSAGE" | "IFCMATERIALPROFILESETUSAGE" | "IFCMATERIALLAYER" => {
                    e.arg(0)
                }
                "IFCMATERIALCONSTITUENT" | "IFCMATERIALPROFILE" => e.arg(2),
                _ => return None,
            };
        }
        None
    }
}
