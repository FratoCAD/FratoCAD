//! How the things of a file belong together: storeys, wholes with their parts, types and materials.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::colours::Colours;
use crate::export::{ASSEMBLY_NUMBER, ASSEMBLY_PREFIX, JOINED, ONLY_STOREY, PSET_OWN, UNNAMED};
use crate::geometry::{Ctx, items, num};
use crate::model::{ImportedElement, ImportedKind, Layer, Purpose, Role, Storey, Whole};
use crate::p21::{Entity, Value};

/// Layers of one element beyond this number are left out.
const MOST_LAYERS: usize = 50;
/// Names of materials end after so many characters, and those of several together too.
const MOST_LETTERS: usize = 200;

/// The class of an element that is read; `None` for everything else.
pub(crate) fn kind_of(name: &str) -> Option<ImportedKind> {
    use ImportedKind as K;
    Some(match name {
        "IFCBEAM" | "IFCBEAMSTANDARDCASE" => K::Beam,
        "IFCCOLUMN" | "IFCCOLUMNSTANDARDCASE" => K::Column,
        "IFCMEMBER" | "IFCMEMBERSTANDARDCASE" => K::Member,
        "IFCPLATE" | "IFCPLATESTANDARDCASE" => K::Plate,
        "IFCBUILDINGELEMENTPROXY" => K::Proxy,
        "IFCSLAB" | "IFCSLABSTANDARDCASE" | "IFCSLABELEMENTEDCASE" => K::Slab,
        "IFCWALL" | "IFCWALLSTANDARDCASE" | "IFCWALLELEMENTEDCASE" => K::Wall,
        "IFCCOVERING" => K::Covering,
        "IFCBUILDINGELEMENTPART" => K::BuildingPart,
        "IFCROOF" => K::Roof,
        "IFCSTAIR" | "IFCSTAIRFLIGHT" => K::Stair,
        "IFCRAMP" | "IFCRAMPFLIGHT" => K::Ramp,
        "IFCRAILING" => K::Railing,
        "IFCFOOTING" => K::Footing,
        "IFCPILE" => K::Pile,
        "IFCCHIMNEY" => K::Chimney,
        "IFCSHADINGDEVICE" => K::Shading,
        "IFCCURTAINWALL" => K::CurtainWall,
        "IFCDOOR" | "IFCDOORSTANDARDCASE" => K::Door,
        "IFCWINDOW" | "IFCWINDOWSTANDARDCASE" => K::Window,
        "IFCELEMENTASSEMBLY" => K::Assembly,
        _ => return None,
    })
}

/// What the relations of a file say about its elements, by the numbers of the entities.
#[derive(Default)]
pub(crate) struct Relations {
    properties: BTreeMap<u64, Vec<u64>>,
    openings: BTreeMap<u64, Vec<u64>>,
    materials: BTreeMap<u64, u64>,
    types: BTreeMap<u64, u64>,
    /// What each thing is a part of.
    wholes: BTreeMap<u64, u64>,
    /// In which storey, building or room each thing stands.
    places: BTreeMap<u64, u64>,
    stuffs: RefCell<BTreeMap<u64, Rc<Stuff>>>,
    colours: Colours,
}

/// What an element is made of.
#[derive(Default)]
pub(crate) struct Stuff {
    pub name: String,
    pub layers: Vec<Layer>,
}

fn short(text: &str) -> String {
    text.trim().chars().take(MOST_LETTERS).collect()
}

pub(crate) fn reference(value: &Value) -> Option<u64> {
    match value {
        Value::Ref(id) => Some(*id),
        _ => None,
    }
}

impl Relations {
    pub fn of(ctx: &Ctx<'_>) -> Self {
        let mut found = Self::default();
        for e in ctx.p.entities.values() {
            // One thing on one side and many on the other.
            let many = |place: usize| items(e.arg(place)).iter().filter_map(reference);
            let one = |place: usize| reference(e.arg(place));
            match e.name.as_str() {
                "IFCRELDEFINESBYPROPERTIES" => {
                    for (id, set) in many(4).filter_map(|id| Some((id, one(5)?))) {
                        found.properties.entry(id).or_default().push(set);
                    }
                }
                "IFCRELVOIDSELEMENT" => {
                    if let (Some(id), Some(opening)) = (one(4), one(5)) {
                        found.openings.entry(id).or_default().push(opening);
                    }
                }
                "IFCRELASSOCIATESMATERIAL" => {
                    for (id, material) in many(4).filter_map(|id| Some((id, one(5)?))) {
                        found.materials.entry(id).or_insert(material);
                    }
                }
                "IFCRELDEFINESBYTYPE" => {
                    for (id, kind) in many(4).filter_map(|id| Some((id, one(5)?))) {
                        found.types.entry(id).or_insert(kind);
                    }
                }
                "IFCRELAGGREGATES" | "IFCRELNESTS" => {
                    for (id, whole) in many(5).filter_map(|id| Some((id, one(4)?))) {
                        found.wholes.entry(id).or_insert(whole);
                    }
                }
                "IFCRELCONTAINEDINSPATIALSTRUCTURE" => {
                    for (id, place) in many(4).filter_map(|id| Some((id, one(5)?))) {
                        found.places.entry(id).or_insert(place);
                    }
                }
                _ => found.colours.take(ctx, e),
            }
        }
        found
    }

    /// The number of what an element or else its type is made of.
    fn material_of(&self, id: u64) -> Option<u64> {
        let of_type = || self.materials.get(self.types.get(&id)?);
        self.materials.get(&id).or_else(of_type).copied()
    }

    /// The colour of an element, if its file gives it one that is not just that of its material.
    pub fn colour(&self, ctx: &Ctx<'_>, id: u64, element: &Entity) -> Option<[u8; 3]> {
        let material = self.material_of(id).map(Value::Ref);
        let parts = ctx.parts_of(element).ok()?;
        self.colours.of_body(ctx, &parts, material.as_ref())
    }

    pub fn openings(&self, id: u64) -> &[u64] {
        self.openings.get(&id).map_or(&[], Vec::as_slice)
    }

    pub fn type_of<'a>(&self, ctx: &Ctx<'a>, id: u64) -> Option<&'a Entity> {
        ctx.p.entities.get(self.types.get(&id)?)
    }

    /// How large the net volume of an element is by its quantities, in mm3.
    pub fn stated_volume(&self, ctx: &Ctx<'_>, id: u64) -> Option<f64> {
        let sets = self.properties.get(&id)?.iter();
        let sets = sets.filter_map(|set| ctx.p.entities.get(set));
        let sets = sets.filter(|set| set.name == "IFCELEMENTQUANTITY");
        let mut all = sets
            .flat_map(|set| items(set.arg(5)))
            .filter_map(|quantity| ctx.ent_named(quantity, "IFCQUANTITYVOLUME").ok());
        let net = all.find(|e| matches!(e.arg(0), Value::Text(name) if name == "NetVolume"))?;
        let unit = match net.arg(2) {
            Value::Null => ctx.volume,
            unit => ctx.cubic_millimetres(ctx.ent(unit).ok()?),
        };
        let volume = num(net.arg(3)).ok()? * unit?;
        (volume.is_finite() && volume > 0.0).then_some(volume)
    }

    /// The property sets of an element, its own first and then those of its type.
    pub fn property_sets<'a>(&self, ctx: &Ctx<'a>, id: u64) -> impl Iterator<Item = &'a Entity> {
        let own = self.properties.get(&id).map_or(&[][..], Vec::as_slice);
        let shared = self.type_of(ctx, id).map_or(&[][..], |t| items(t.arg(5)));
        let all = own.iter().copied();
        let all: Vec<u64> = all.chain(shared.iter().filter_map(reference)).collect();
        let entities = &ctx.p.entities;
        let sets = all.into_iter().filter_map(move |set| entities.get(&set));
        sets.filter(|set| set.name == "IFCPROPERTYSET")
    }

    /// Whether FratoCAD wrote it as one of the elements of a drawing.
    pub fn is_ours(&self, ctx: &Ctx<'_>, id: u64) -> bool {
        self.own_property(ctx, id, "ElementId").is_some()
    }

    /// The value of a property that only FratoCAD writes.
    fn own_property<'a>(&self, ctx: &Ctx<'a>, id: u64, name: &str) -> Option<&'a Value> {
        let is = |value: &Value, name: &str| matches!(value, Value::Text(text) if text == name);
        self.property_sets(ctx, id)
            .filter(|set| is(set.arg(2), PSET_OWN))
            .flat_map(|set| items(set.arg(4)))
            .filter_map(|property| ctx.ent(property).ok())
            .find(|property| is(property.arg(0), name))
            .map(|property| property.arg(2))
    }

    /// The number of an assembly of ours, the text before it and the switch.
    fn assembly(&self, ctx: &Ctx<'_>, id: u64) -> (Option<u32>, String, Option<bool>) {
        let first = |name| match self.own_property(ctx, id, name) {
            Some(Value::Typed(_, values)) => values.first(),
            _ => None,
        };
        let number = match first(ASSEMBLY_NUMBER) {
            Some(Value::Int(number)) => u32::try_from(*number).ok().filter(|n| *n > 0),
            _ => None,
        };
        let is_joined = match first(JOINED) {
            Some(Value::Enum(word)) => Some(word == "T"),
            _ => None,
        };
        let prefix = first(ASSEMBLY_PREFIX).map(|text| ctx.words(text));
        (number, prefix.unwrap_or_default(), is_joined)
    }

    /// What an element or else its type is made of.
    pub fn stuff(&self, ctx: &Ctx<'_>, id: u64) -> Rc<Stuff> {
        let Some(material) = self.material_of(id) else {
            return Rc::default();
        };
        if let Some(known) = self.stuffs.borrow().get(&material) {
            return Rc::clone(known);
        }
        let mut parts = Vec::new();
        ctx.materials(material, 0, &mut parts);
        let mut names: Vec<&str> = Vec::new();
        for part in &parts {
            let name = part.material.as_str();
            if !name.is_empty() && !names.contains(&name) {
                names.push(name);
            }
        }
        let name = short(&names.join(" + "));
        let is_layered = parts.len() > 1 && parts.iter().all(|part| part.thickness > 0.0);
        let layers = if is_layered { parts } else { Vec::new() };
        let stuff = Rc::new(Stuff { name, layers });
        self.stuffs.borrow_mut().insert(material, Rc::clone(&stuff));
        stuff
    }

    /// The number of the storey in which something stands, by itself or with what it is a part of.
    fn storey_of(&self, ctx: &Ctx<'_>, id: u64) -> Option<u64> {
        let mut at = id;
        for _ in 0..=2 * ctx.limits.max_nesting {
            let entity = ctx.p.entities.get(&at)?;
            if entity.name == "IFCBUILDINGSTOREY" {
                return Some(at);
            }
            at = *self.places.get(&at).or_else(|| self.wholes.get(&at))?;
        }
        None
    }

    /// The element that something is a part of, however that is called.
    fn whole_of(&self, ctx: &Ctx<'_>, id: u64) -> Option<(u64, ImportedKind)> {
        let whole = *self.wholes.get(&id)?;
        let entity = ctx.p.entities.get(&whole)?;
        Some((whole, kind_of(&entity.name)?))
    }
}

impl Ctx<'_> {
    /// The names of the materials behind an association, with the thickness if they are layers.
    fn materials(&self, id: u64, depth: usize, found: &mut Vec<Layer>) {
        let Some(e) = self.p.entities.get(&id).filter(|_| depth < 4) else {
            return;
        };
        let mut all = |list: &Value| {
            for part in items(list).iter().filter_map(reference).take(MOST_LAYERS) {
                if found.len() < MOST_LAYERS {
                    self.materials(part, depth + 1, found);
                }
            }
        };
        match e.name.as_str() {
            // There are no sets of sets.
            "IFCMATERIALLIST" | "IFCMATERIALLAYERSET" if depth < 2 => all(e.arg(0)),
            "IFCMATERIALCONSTITUENTSET" | "IFCMATERIALPROFILESET" if depth < 2 => all(e.arg(2)),
            "IFCMATERIALLAYERSETUSAGE" | "IFCMATERIALPROFILESETUSAGE" => {
                if let Some(set) = reference(e.arg(0)) {
                    self.materials(set, depth + 1, found);
                }
            }
            "IFCMATERIALCONSTITUENT" | "IFCMATERIALPROFILE" => {
                if let Some(material) = reference(e.arg(2)) {
                    self.materials(material, depth + 1, found);
                }
            }
            "IFCMATERIAL" => found.push(Layer {
                material: short(&self.words(e.arg(0))),
                thickness: 0.0,
            }),
            "IFCMATERIALLAYER" => {
                let material = reference(e.arg(0)).and_then(|id| self.p.entities.get(&id));
                let named = material.map(|material| self.words(material.arg(0)));
                found.push(Layer {
                    material: short(&named.unwrap_or_else(|| self.words(e.arg(3)))),
                    thickness: num(e.arg(1)).map_or(0.0, |thick| thick * self.unit),
                });
            }
            _ => {}
        }
    }
}

/// Sorts the elements that were read into storeys and wholes and finds out what each one is for.
pub(crate) fn arrange(
    ctx: &Ctx<'_>,
    relations: &Relations,
    elements: &mut [ImportedElement],
) -> (Vec<Storey>, Vec<Whole>, Vec<u64>) {
    let mut storeys: Vec<(u64, Storey)> = Vec::new();
    let mut place_of: BTreeMap<u64, usize> = BTreeMap::new();
    let mut wholes: Vec<Whole> = Vec::new();
    let mut numbers: BTreeMap<u64, usize> = BTreeMap::new();
    for element in elements.iter_mut() {
        if let Some(storey) = relations.storey_of(ctx, element.step_id) {
            let place = *place_of.entry(storey).or_insert_with(|| {
                storeys.push((storey, ctx.storey(storey)));
                storeys.len() - 1
            });
            element.storey = Some(place);
        }
        // All that it is a part of, from the inside outwards.
        let (mut at, mut inner) = (element.step_id, None);
        for _ in 0..ctx.limits.max_nesting {
            let Some((id, kind)) = relations.whole_of(ctx, at) else {
                break;
            };
            let known = numbers.get(&id).copied();
            let place = known.unwrap_or_else(|| {
                let entity = ctx.p.entities.get(&id);
                let words = |place| entity.map(|e| ctx.words(e.arg(place)));
                let (number, prefix, is_joined) = relations.assembly(ctx, id);
                wholes.push(Whole {
                    kind,
                    name: words(2).unwrap_or_default(),
                    comment: words(3).unwrap_or_default(),
                    number,
                    prefix,
                    is_joined,
                    whole: None,
                });
                wholes.len() - 1
            });
            numbers.insert(id, place);
            match inner {
                None => element.whole = Some(place),
                // A thing that is a part of itself is none.
                Some(inner) if inner == place || is_inside(ctx, &wholes, place, inner) => break,
                Some(inner) => {
                    if let Some(inner) = wholes.get_mut(inner) {
                        inner.whole = Some(place);
                    }
                }
            }
            if known.is_some() {
                break;
            }
            (at, inner) = (id, Some(place));
        }
    }
    purposes(&numbers, &wholes, elements);
    // The lowest storey first.
    let mut order: Vec<usize> = (0..storeys.len()).collect();
    let height = |place: &usize| {
        let storey = storeys.get(*place);
        storey.and_then(|(_, s)| s.elevation).unwrap_or(f64::MAX)
    };
    order.sort_by(|a, b| height(a).total_cmp(&height(b)));
    let mut now = vec![0; order.len()];
    for (new, old) in order.iter().enumerate() {
        if let Some(place) = now.get_mut(*old) {
            *place = new;
        }
    }
    for element in elements.iter_mut() {
        element.storey = element.storey.and_then(|place| now.get(place).copied());
    }
    let sorted = order.iter().filter_map(|at| storeys.get(*at));
    let sorted = sorted.map(|(_, storey)| storey.clone()).collect();
    (sorted, wholes, numbers.into_keys().collect())
}

/// Whether `inner` lies in `outer`, however far down, or `inner` lies too deep to be sure.
fn is_inside(ctx: &Ctx<'_>, wholes: &[Whole], inner: usize, outer: usize) -> bool {
    let mut at = inner;
    for _ in 0..ctx.limits.max_nesting {
        match wholes.get(at).and_then(|whole| whole.whole) {
            Some(next) if next == outer => return true,
            Some(next) => at = next,
            None => return false,
        }
    }
    true
}

/// An architect's walls and slabs, windows and stairs are the building around. Bars, plates and what
/// has no class are timber, unless they are part of a window front or a stair. What FratoCAD wrote itself is
/// always timber, or bought if it is part of a window or a door. Slabs, coverings and layers are timber too if they lie in a whole together with bars or
/// plates: then they are its sheets.
fn purposes(numbers: &BTreeMap<u64, usize>, wholes: &[Whole], elements: &mut [ImportedElement]) {
    use ImportedKind as K;
    let is_bar = |kind| matches!(kind, K::Beam | K::Column | K::Member | K::Plate | K::Proxy);
    // What each whole lies in at last, and whether something around it belongs to the building, or is even
    // a window or a door.
    let outermost = |whole: usize| {
        let (mut at, mut around, mut bought) = (whole, false, false);
        for _ in 0..=wholes.len() {
            let Some(whole) = wholes.get(at) else { break };
            around |= matches!(
                whole.kind,
                K::Stair | K::Ramp | K::Railing | K::CurtainWall | K::Door | K::Window
            );
            bought |= matches!(whole.kind, K::Door | K::Window);
            let Some(next) = whole.whole else { break };
            at = next;
        }
        (at, around, bought)
    };
    let outermost: Vec<(usize, bool, bool)> = (0..wholes.len()).map(outermost).collect();
    let around = |element: &ImportedElement| outermost.get(element.whole?).copied();
    let mut has_timber = vec![false; wholes.len()];
    for element in elements.iter_mut() {
        let around = around(element);
        let in_building = around.is_some_and(|(_, is_building, _)| is_building);
        let is_bought = around.is_some_and(|(_, _, is_bought)| is_bought);
        if element.element_id.is_some() && is_bought && element.role.is_none() {
            element.role = Some(Role::Bought);
        }
        if element.element_id.is_some() || is_bar(element.kind) && !in_building {
            element.purpose = Purpose::Part;
            if let Some(there) = around.and_then(|(outermost, _, _)| has_timber.get_mut(outermost))
            {
                *there = true;
            }
        }
    }
    for element in elements {
        let is_sheet = matches!(element.kind, K::Slab | K::Covering | K::BuildingPart);
        if let Some(own) = numbers.get(&element.step_id) {
            element.purpose = Purpose::Envelope;
            element.whole = Some(*own);
        } else if is_sheet
            && let Some((outermost, false, _)) = around(element)
            && has_timber.get(outermost) == Some(&true)
        {
            element.purpose = Purpose::Part;
        }
    }
}

impl Ctx<'_> {
    fn storey(&self, id: u64) -> Storey {
        let entity = self.p.entities.get(&id);
        let name = entity.map(|e| self.words(e.arg(2))).unwrap_or_default();
        let is_unnamed = entity.is_some_and(|e| self.words(e.arg(4)) == UNNAMED);
        let name = if is_unnamed {
            ONLY_STOREY.to_owned()
        } else {
            name
        };
        let long = || entity.map(|e| self.words(e.arg(7))).unwrap_or_default();
        Storey {
            name: if name.trim().is_empty() { long() } else { name },
            elevation: entity
                .and_then(|e| num(e.arg(9)).ok())
                .map(|height| height * self.unit),
        }
    }
}
