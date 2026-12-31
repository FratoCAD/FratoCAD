use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{BufWriter, Write};

use frato_geom::{DVec2, DVec3, Frame};

use crate::error::{IfcError, Result};
use crate::hardware;
use crate::model::{
    Attribute, AttributeValue, Body, Bore, Drill, ElementClass, ExportElement, ExportHardware,
    ExportKind, ExportWhole, IfcClass, Role, Section, Sliding, StairKind, Storey,
};
use crate::quantities;
use crate::text::{global_id, real, string, string_or_null, vec3};

/// Name of the property set that carries the blank and FratoCAD's own fields.
pub const PSET_OWN: &str = "FratoCAD";
/// Name of the property set with the user attributes.
pub const PSET_ATTRIBUTES: &str = "FratoCAD_UserAttributes";

/// The names of properties of an assembly in [`PSET_OWN`].
pub(crate) const ASSEMBLY_NUMBER: &str = "AssemblyNumber";
/// What stands before the number.
pub(crate) const ASSEMBLY_PREFIX: &str = "AssemblyPrefix";
pub(crate) const JOINED: &str = "Joined";

/// The name that a reader gives to a storey of ours which nobody named, whatever it is called in the file.
pub const ONLY_STOREY: &str = "Storey";

/// Stands as the kind of a storey (`ObjectType`) that nobody named.
pub(crate) const UNNAMED: &str = "FratoCAD.unnamed";

/// Settings of one export.
#[derive(Debug, Clone, PartialEq)]
pub struct ExportSettings {
    /// Identifies the document; with the element id it fixes every GlobalId.
    pub document_id: String,
    pub project_name: String,
    /// Where it is built, in one line; empty if nobody knows.
    pub address: String,
    pub site_name: String,
    pub building_name: String,
    /// The storeys, from the lowest one up, each with a name of its own. If there are none, all elements go
    /// into one that is called [`ONLY_STOREY`].
    pub storeys: Vec<Storey>,
    /// The caller made up the names of the storeys. The file says so, and they come back as [`ONLY_STOREY`].
    pub is_unnamed: bool,
    /// Time stamp for the file header, ISO 8601 (`2026-12-22T10:00:00`). Supplied by the caller
    /// so that the same input gives the same file.
    pub timestamp: String,
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            document_id: String::new(),
            project_name: "FratoCAD".into(),
            address: String::new(),
            site_name: "Site".into(),
            building_name: "Building".into(),
            storeys: Vec::new(),
            is_unnamed: false,
            timestamp: "1970-01-01T00:00:00".into(),
        }
    }
}

pub(crate) struct Out<'a, W: Write> {
    w: BufWriter<&'a mut W>,
    next: u64,
}

impl<W: Write> Out<'_, W> {
    pub(crate) fn add(&mut self, body: &str) -> Result<u64> {
        let id = self.next;
        self.next += 1;
        writeln!(self.w, "#{id}={body};")?;
        Ok(id)
    }
}

pub(crate) fn refs(ids: &[u64]) -> String {
    let list: Vec<String> = ids.iter().map(|id| format!("#{id}")).collect();
    format!("({})", list.join(","))
}

fn clean(value: f64) -> f64 {
    if value.abs() < 1e-12 { 0.0 } else { value }
}

fn dir(v: DVec3) -> String {
    vec3(clean(v.x), clean(v.y), clean(v.z))
}

fn is_sound(attribute: &Attribute) -> bool {
    !matches!(attribute.value, AttributeValue::Real(value) if !value.is_finite())
}

fn check(element: &ExportElement) -> Result<()> {
    let id = element.id;
    let bad = |what| Err(IfcError::BadValue { id, what });
    if i64::try_from(id).is_err() {
        return bad("id");
    }
    if !(element.length.is_finite() && element.length > 0.0) {
        return bad("length");
    }
    let positive = |v: f64| v.is_finite() && v > 0.0;
    let section_ok = match &element.section {
        Section::Rect { width, height } => positive(*width) && positive(*height),
        Section::Round { diameter } => positive(*diameter),
        Section::Outline(_) => true,
    };
    if !section_ok {
        return bad("section");
    }
    if ![element.sawn_length, element.cross_section]
        .into_iter()
        .flatten()
        .all(positive)
    {
        return bad("sawn size");
    }
    if let Some(volume) = element.net_volume
        && !(volume.is_finite() && volume >= 0.0)
    {
        return bad("net volume");
    }
    let is_sound_bore = |bore: &Bore| {
        let Drill {
            origin,
            direction,
            diameter,
            depth,
        } = bore.hole;
        origin.is_finite()
            && direction.is_normalized()
            && positive(diameter)
            && depth.is_none_or(positive)
    };
    if !element.bores.iter().all(is_sound_bore) {
        return bad("bore");
    }
    if element.density.is_some_and(|density| !positive(density)) {
        return bad("density");
    }
    if !element.attributes.iter().all(is_sound) {
        return bad("attribute");
    }
    if let Body::Mesh(mesh) = &element.body {
        let count = mesh.positions.len();
        let indices_ok = mesh.triangles.iter().all(|t| {
            t.iter()
                .all(|&i| usize::try_from(i).is_ok_and(|i| i < count))
        });
        if mesh.triangles.is_empty()
            || !indices_ok
            || !mesh.positions.iter().all(|p| p.is_finite())
            || crate::faces::build(mesh).faces.is_empty()
        {
            return bad("mesh");
        }
    }
    Ok(())
}

fn check_wholes(wholes: &[ExportWhole]) -> Result<()> {
    let mut keys = BTreeSet::new();
    for (place, whole) in wholes.iter().enumerate() {
        let is_length = |value: f64| value.is_finite() && value > 0.0;
        let is_sized = match whole.kind {
            ExportKind::Flight { rise, going, .. } => is_length(rise) && is_length(going),
            ExportKind::Window { width, height, .. } | ExportKind::Door { width, height, .. } => {
                is_length(width) && is_length(height)
            }
            _ => true,
        } && whole.attributes.iter().all(is_sound);
        let wall_ok = match &whole.wall {
            Some(wall) => {
                matches!(whole.kind, ExportKind::SolidWall | ExportKind::FramedWall)
                    && !wall.courses.is_empty()
                    && !wall.layers.is_empty()
                    && wall.layers.iter().all(|(_, d)| is_length(*d))
                    && wall.openings.iter().all(|o| {
                        o.centre.is_finite()
                            && o.along.is_normalized()
                            && is_length(o.width)
                            && is_length(o.height)
                    })
            }
            None => whole.kind != ExportKind::SolidWall,
        };
        let is_later = wall_ok && whole.whole.is_none_or(|outer| outer < place);
        if !(is_sized && is_later && keys.insert(&whole.key)) {
            return Err(IfcError::BadWhole(whole.name.clone()));
        }
    }
    Ok(())
}

/// The IFC entity of an element: a bar that is upright is a column, one that is level a beam,
/// any other a member.
fn entity_name(element: &ExportElement) -> &'static str {
    match element.entity {
        Some(IfcClass::Beam) => return "IFCBEAM",
        Some(IfcClass::Column) => return "IFCCOLUMN",
        Some(IfcClass::Member) => return "IFCMEMBER",
        Some(IfcClass::Plate) => return "IFCPLATE",
        Some(IfcClass::Covering) => return "IFCCOVERING",
        Some(IfcClass::Accessory) => return "IFCDISCRETEACCESSORY",
        Some(IfcClass::Shutter) => return "IFCSHADINGDEVICE",
        None => {}
    }
    match element.class {
        ElementClass::Plate => "IFCPLATE",
        // What the joiner brings is no timber, also when it has left its window.
        ElementClass::Bar if element.role == Role::Bought => "IFCDISCRETEACCESSORY",
        ElementClass::Bar => {
            let slope = element.frame.x().z.abs();
            if slope >= 1f64.to_radians().cos() {
                "IFCCOLUMN"
            } else if slope <= 1f64.to_radians().sin() {
                "IFCBEAM"
            } else {
                "IFCMEMBER"
            }
        }
    }
}

fn label_or_text(text: &str) -> String {
    if text.chars().count() <= 255 {
        format!("IFCLABEL({})", string(text))
    } else {
        format!("IFCTEXT({})", string(text))
    }
}

fn nominal(value: &AttributeValue) -> String {
    match value {
        AttributeValue::Text(t) => label_or_text(t),
        AttributeValue::Integer(i) => format!("IFCINTEGER({i})"),
        AttributeValue::Real(r) => format!("IFCREAL({})", real(*r)),
        AttributeValue::Bool(b) => format!("IFCBOOLEAN(.{}.)", if *b { 'T' } else { 'F' }),
    }
}

fn outline_text(section: &Section) -> Option<String> {
    let Section::Outline(region) = section else {
        return None;
    };
    let loops = std::iter::once(region.outer()).chain(region.holes().iter().map(Vec::as_slice));
    let texts: Vec<String> = loops
        .map(|corners| {
            let points: Vec<String> = corners
                .iter()
                .map(|p| format!("{},{}", real(p.x), real(p.y)))
                .collect();
            points.join(";")
        })
        .collect();
    Some(texts.join("|"))
}

/// A point on the middle line, its direction, the diameter and where the hole ends: at a depth counted from the
/// point, `T` if it goes through, `-` if the body shows it.
fn bore_text(bore: &Bore) -> String {
    let Drill {
        origin,
        direction,
        diameter,
        depth,
    } = bore.hole;
    let end = match depth.filter(|_| bore.is_given) {
        Some(depth) => real(depth),
        None if bore.is_given => "T".to_owned(),
        None => "-".to_owned(),
    };
    let line = [origin, direction].map(|v| [real(v.x), real(v.y), real(v.z)].join(","));
    format!("{},{},{},{end}", line[0], line[1], real(diameter))
}

/// What elements stand in: the building or a storey.
pub(crate) struct Place {
    /// Makes its ids different from those of other places.
    key: String,
    entity: u64,
    pub placement: u64,
    pub elevation: f64,
}

pub(crate) struct Context<'a> {
    pub doc: &'a str,
    pub body_context: u64,
    axis_context: u64,
    /// The styles of the surfaces, one for each colour.
    styles: BTreeMap<[u8; 3], u64>,
}

/// A style for every colour that an element or its material has.
fn surface_styles<W: Write>(
    out: &mut Out<'_, W>,
    elements: &[ExportElement],
) -> Result<BTreeMap<[u8; 3], u64>> {
    let colours: BTreeSet<[u8; 3]> = elements
        .iter()
        .flat_map(|e| {
            [
                e.colour,
                e.material_colour.filter(|_| !e.material.is_empty()),
            ]
        })
        .flatten()
        .collect();
    let mut styles = BTreeMap::new();
    for colour in colours {
        let [red, green, blue] = colour.map(|part| real(f64::from(part) / 255.0));
        let rgb = out.add(&format!("IFCCOLOURRGB($,{red},{green},{blue})"))?;
        let shading = out.add(&format!("IFCSURFACESTYLESHADING(#{rgb},0.)"))?;
        let style = out.add(&format!("IFCSURFACESTYLE($,.BOTH.,(#{shading}))"))?;
        styles.insert(colour, style);
    }
    Ok(styles)
}

pub(crate) fn placement3d<W: Write>(out: &mut Out<'_, W>, frame: &Frame) -> Result<u64> {
    let o = frame.origin();
    let point = out.add(&format!("IFCCARTESIANPOINT({})", vec3(o.x, o.y, o.z)))?;
    let z = out.add(&format!("IFCDIRECTION({})", dir(frame.z())))?;
    let x = out.add(&format!("IFCDIRECTION({})", dir(frame.x())))?;
    out.add(&format!("IFCAXIS2PLACEMENT3D(#{point},#{z},#{x})"))
}

pub(crate) fn point2<W: Write>(out: &mut Out<'_, W>, p: DVec2) -> Result<u64> {
    out.add(&format!("IFCCARTESIANPOINT(({},{}))", real(p.x), real(p.y)))
}

pub(crate) fn polyline2<W: Write>(out: &mut Out<'_, W>, corners: &[DVec2]) -> Result<u64> {
    let mut ids = Vec::with_capacity(corners.len() + 1);
    for corner in corners.iter().chain(corners.first()) {
        ids.push(point2(out, *corner)?);
    }
    out.add(&format!("IFCPOLYLINE({})", refs(&ids)))
}

fn profile<W: Write>(out: &mut Out<'_, W>, section: &Section) -> Result<u64> {
    let (min, max) = section.bounds();
    let centre = (min + max) / 2.0;
    match section {
        Section::Rect { width, height } => {
            let c = point2(out, centre)?;
            let pos = out.add(&format!("IFCAXIS2PLACEMENT2D(#{c},$)"))?;
            out.add(&format!(
                "IFCRECTANGLEPROFILEDEF(.AREA.,$,#{pos},{},{})",
                real(*width),
                real(*height)
            ))
        }
        Section::Round { diameter } => {
            let c = point2(out, centre)?;
            let pos = out.add(&format!("IFCAXIS2PLACEMENT2D(#{c},$)"))?;
            out.add(&format!(
                "IFCCIRCLEPROFILEDEF(.AREA.,$,#{pos},{})",
                real(diameter / 2.0)
            ))
        }
        Section::Outline(region) => {
            let outer = polyline2(out, region.outer())?;
            if region.holes().is_empty() {
                out.add(&format!("IFCARBITRARYCLOSEDPROFILEDEF(.AREA.,$,#{outer})"))
            } else {
                let mut inner = Vec::new();
                for hole in region.holes() {
                    inner.push(polyline2(out, hole)?);
                }
                out.add(&format!(
                    "IFCARBITRARYPROFILEDEFWITHVOIDS(.AREA.,$,#{outer},{})",
                    refs(&inner)
                ))
            }
        }
    }
}

fn property<W: Write>(out: &mut Out<'_, W>, name: &str, value: &str) -> Result<u64> {
    out.add(&format!(
        "IFCPROPERTYSINGLEVALUE({},$,{value},$)",
        string(name)
    ))
}

fn define_properties<W: Write>(
    out: &mut Out<'_, W>,
    ctx: &Context<'_>,
    element: &ExportElement,
    element_step: u64,
    name: &str,
    properties: &[u64],
) -> Result<()> {
    let set = out.add(&format!(
        "IFCPROPERTYSET('{}',$,{},$,{})",
        global_id(ctx.doc, &format!("pset:{name}"), element.id),
        string(name),
        refs(properties)
    ))?;
    relate(out, ctx, element, element_step, name, set)
}

fn relate<W: Write>(
    out: &mut Out<'_, W>,
    ctx: &Context<'_>,
    element: &ExportElement,
    element_step: u64,
    name: &str,
    definition: u64,
) -> Result<()> {
    out.add(&format!(
        "IFCRELDEFINESBYPROPERTIES('{}',$,$,$,(#{element_step}),#{definition})",
        global_id(ctx.doc, &format!("rel:{name}"), element.id)
    ))?;
    Ok(())
}

/// Something without a shape of its own, and what is to say of it. `at`: its placement.
fn write_whole<W: Write>(
    out: &mut Out<'_, W>,
    doc: &str,
    whole: &ExportWhole,
    at: u64,
    shape: &str,
) -> Result<u64> {
    let (entity, kind) = match whole.kind {
        // Where it is put together is not known.
        ExportKind::Assembly { .. } => ("IFCELEMENTASSEMBLY", "$,.NOTDEFINED.".to_owned()),
        ExportKind::Roof => ("IFCROOF", ".NOTDEFINED.".to_owned()),
        ExportKind::SolidWall => ("IFCWALL", ".SOLIDWALL.".to_owned()),
        ExportKind::FramedWall => ("IFCWALL", ".ELEMENTEDWALL.".to_owned()),
        ExportKind::Stair(kind) => (
            "IFCSTAIR",
            match kind {
                StairKind::Straight => ".STRAIGHT_RUN_STAIR.",
                StairKind::QuarterTurn => ".QUARTER_TURN_STAIR.",
                StairKind::HalfTurn => ".HALF_TURN_STAIR.",
                StairKind::QuarterWinding => ".QUARTER_WINDING_STAIR.",
                StairKind::TwoQuarterWinding => ".TWO_QUARTER_WINDING_STAIR.",
            }
            .to_owned(),
        ),
        // IFC4 wants the four numbers in the property set only.
        ExportKind::Flight { is_winding, .. } => {
            let kind = if is_winding { "WINDER" } else { "STRAIGHT" };
            ("IFCSTAIRFLIGHT", format!("$,$,$,$,.{kind}."))
        }
        ExportKind::Landing => ("IFCSLAB", ".LANDING.".to_owned()),
        ExportKind::Railing => ("IFCRAILING", ".GUARDRAIL.".to_owned()),
        ExportKind::Window {
            width,
            height,
            leaves,
            ..
        } => {
            // Two casements beside each other. The schema has no word for whether a post is between them.
            let panels = if leaves > 1 {
                "DOUBLE_PANEL_VERTICAL"
            } else {
                "SINGLE_PANEL"
            };
            let sizes = format!("{},{}", real(height), real(width));
            ("IFCWINDOW", format!("{sizes},.WINDOW.,.{panels}.,$"))
        }
        // The way it swings counts from the axes of its placement, which is that of the storey.
        ExportKind::Door {
            width,
            height,
            slides,
        } => {
            let sizes = format!("{},{}", real(height), real(width));
            let way = match slides {
                None => "$,$",
                // The left leaf goes to the right.
                Some(Sliding::Left) => ".SLIDING_TO_RIGHT.,$",
                Some(Sliding::Right) => ".SLIDING_TO_LEFT.,$",
                Some(Sliding::Beside) => ".USERDEFINED.,'SLIDING'",
            };
            ("IFCDOOR", format!("{sizes},.DOOR.,{way}"))
        }
    };
    let key = whole.key.as_str();
    let step = out.add(&format!(
        "{entity}('{}',$,{},{},$,#{at},{shape},{},{kind})",
        global_id(doc, &format!("whole:{key}"), 0),
        string_or_null(&whole.name),
        string_or_null(&whole.comment),
        string_or_null(
            &whole
                .number
                .map(|number| format!("{}{number}", whole.prefix))
                .unwrap_or_default()
        ),
    ))?;
    if let ExportKind::Window {
        slides: Some(slides),
        width,
        height,
        ..
    } = whole.kind
    {
        // The schema asks for a name of every type.
        let name = format!("Sliding window {width:.0} x {height:.0}");
        write_sliding_type(out, doc, (key, &name), (step, slides))?;
    }
    if let ExportKind::Flight {
        rises,
        treads,
        rise,
        going,
        ..
    } = whole.kind
    {
        let mut values = Vec::new();
        for (name, value) in [
            ("NumberOfRiser", format!("IFCCOUNTMEASURE({rises})")),
            ("NumberOfTreads", format!("IFCCOUNTMEASURE({treads})")),
            (
                "RiserHeight",
                format!("IFCPOSITIVELENGTHMEASURE({})", real(rise)),
            ),
            (
                "TreadLength",
                format!("IFCPOSITIVELENGTHMEASURE({})", real(going)),
            ),
        ] {
            values.push(property(out, name, &value)?);
        }
        let set = out.add(&format!(
            "IFCPROPERTYSET('{}',$,'Pset_StairFlightCommon',$,{})",
            global_id(doc, &format!("whole-pset:{key}"), 0),
            refs(&values)
        ))?;
        out.add(&format!(
            "IFCRELDEFINESBYPROPERTIES('{}',$,$,$,(#{step}),#{set})",
            global_id(doc, &format!("whole-rel:{key}"), 0)
        ))?;
    }
    let mut values = Vec::with_capacity(whole.attributes.len());
    if let Some(number) = whole.number {
        let number = format!("IFCINTEGER({number})");
        values.push(property(out, ASSEMBLY_NUMBER, &number)?);
    }
    if !whole.prefix.is_empty() {
        let prefix = format!("IFCLABEL({})", string(&whole.prefix));
        values.push(property(out, ASSEMBLY_PREFIX, &prefix)?);
    }
    if let ExportKind::Assembly { is_joined } = whole.kind {
        // Also says that the assembly is one of ours.
        let is_joined = if is_joined {
            "IFCBOOLEAN(.T.)"
        } else {
            "IFCBOOLEAN(.F.)"
        };
        values.push(property(out, JOINED, is_joined)?);
    }
    if !(whole.attributes.is_empty() && values.is_empty()) {
        for Attribute { name, value } in &whole.attributes {
            values.push(property(out, name, &nominal(value))?);
        }
        let set = out.add(&format!(
            "IFCPROPERTYSET('{}',$,{},$,{})",
            global_id(doc, &format!("whole-own:{key}"), 0),
            string(PSET_OWN),
            refs(&values)
        ))?;
        out.add(&format!(
            "IFCRELDEFINESBYPROPERTIES('{}',$,$,$,(#{step}),#{set})",
            global_id(doc, &format!("whole-own-rel:{key}"), 0)
        ))?;
    }
    Ok(step)
}

/// The schema says only at the type of a window how its panels open.
fn write_sliding_type<W: Write>(
    out: &mut Out<'_, W>,
    doc: &str,
    (key, name): (&str, &str),
    (window, slides): (u64, Sliding),
) -> Result<()> {
    let mut panels = Vec::new();
    for (own, place) in [(Sliding::Left, "LEFT"), (Sliding::Right, "RIGHT")] {
        // Without a left and a right the first one is the one that moves.
        let moves = own == slides || slides == Sliding::Beside && own == Sliding::Left;
        let way = if moves {
            "SLIDINGHORIZONTAL"
        } else {
            "FIXEDCASEMENT"
        };
        let place = if slides == Sliding::Beside {
            "NOTDEFINED"
        } else {
            place
        };
        panels.push(out.add(&format!(
            "IFCWINDOWPANELPROPERTIES('{}',$,$,$,.{way}.,.{place}.,$,$,$)",
            global_id(doc, &format!("whole-panel-{own:?}:{key}"), 0)
        ))?);
    }
    let kind = out.add(&format!(
        "IFCWINDOWTYPE('{}',$,{},$,$,{},$,$,$,.WINDOW.,.DOUBLE_PANEL_VERTICAL.,$,$)",
        global_id(doc, &format!("whole-type:{key}"), 0),
        string(name),
        refs(&panels)
    ))?;
    out.add(&format!(
        "IFCRELDEFINESBYTYPE('{}',$,$,$,(#{window}),#{kind})",
        global_id(doc, &format!("whole-type-rel:{key}"), 0)
    ))?;
    Ok(())
}

/// `around`: the placement of the whole or the storey that it is a part of.
fn mesh_item<W: Write>(
    out: &mut Out<'_, W>,
    mesh: &frato_geom::Mesh,
    place: impl Fn(DVec3) -> DVec3,
) -> Result<u64> {
    let set = crate::faces::build(mesh);
    let coords: Vec<String> = set
        .points
        .iter()
        .map(|p| {
            let p = place(*p);
            vec3(p.x, p.y, p.z)
        })
        .collect();
    let list = out.add(&format!("IFCCARTESIANPOINTLIST3D(({}))", coords.join(",")))?;
    let indices = |ring: &[u32]| {
        let texts: Vec<String> = ring
            .iter()
            .map(|i| (u64::from(*i) + 1).to_string())
            .collect();
        format!("({})", texts.join(","))
    };
    let mut faces = Vec::with_capacity(set.faces.len());
    for face in &set.faces {
        faces.push(if face.holes.is_empty() {
            out.add(&format!(
                "IFCINDEXEDPOLYGONALFACE({})",
                indices(&face.outer)
            ))?
        } else {
            let holes: Vec<String> = face.holes.iter().map(|h| indices(h)).collect();
            out.add(&format!(
                "IFCINDEXEDPOLYGONALFACEWITHVOIDS({},({}))",
                indices(&face.outer),
                holes.join(",")
            ))?
        });
    }
    let set = out.add(&format!(
        "IFCPOLYGONALFACESET(#{list},.{}.,{},$)",
        if set.closed { 'T' } else { 'F' },
        refs(&faces)
    ))?;

    Ok(set)
}

// The wall placement shares the axes of its storey. Move each finished course
// there once; do not write IFCPLATE copies of the same volume.
fn wall_shape<W: Write>(
    out: &mut Out<'_, W>,
    ctx: &Context<'_>,
    whole: &ExportWhole,
    rows: &HashMap<u64, &ExportElement>,
    elevation: f64,
) -> Result<String> {
    let Some(wall) = &whole.wall else {
        return Ok("$".to_owned());
    };
    let mut items = Vec::new();
    for id in &wall.courses {
        let row = rows
            .get(id)
            .ok_or_else(|| IfcError::BadWhole(whole.name.clone()))?;
        let Body::Mesh(mesh) = &row.body else {
            return Err(IfcError::BadWhole(whole.name.clone()));
        };
        let item = mesh_item(out, mesh, |p| {
            row.frame.point_to_world(p) - DVec3::Z * elevation
        })?;
        if let Some(style) = row.colour.and_then(|rgb| ctx.styles.get(&rgb)) {
            out.add(&format!("IFCSTYLEDITEM(#{item},(#{style}),$)"))?;
        }
        items.push(item);
    }
    let body = out.add(&format!(
        "IFCSHAPEREPRESENTATION(#{},'Body','Tessellation',{})",
        ctx.body_context,
        refs(&items)
    ))?;
    let shape = out.add(&format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{body}))"))?;
    Ok(format!("#{shape}"))
}

fn wall_details<W: Write>(
    out: &mut Out<'_, W>,
    ctx: &Context<'_>,
    whole: &ExportWhole,
    step: u64,
    at: u64,
    elevation: f64,
) -> Result<()> {
    let Some(wall) = &whole.wall else {
        return Ok(());
    };
    let key = &whole.key;
    let mut layers = Vec::new();
    let mut depth = 0.0;
    for (name, d) in &wall.layers {
        let material = out.add(&format!("IFCMATERIAL({},$,$)", string(name)))?;
        layers.push(out.add(&format!(
            "IFCMATERIALLAYER(#{material},{},$,$,$,$,$)",
            real(*d)
        ))?);
        depth += d;
    }
    let set = out.add(&format!("IFCMATERIALLAYERSET({},$,$)", refs(&layers)))?;
    out.add(&format!(
        "IFCRELASSOCIATESMATERIAL('{}',$,$,$,(#{step}),#{set})",
        global_id(ctx.doc, &format!("layers:{key}"), 0)
    ))?;
    for opening in &wall.openings {
        let id = u64::from(opening.number);
        let point = opening.centre - DVec3::Z * elevation;
        let along = opening.along.extend(0.0);
        let frame = Frame::new(point, along, DVec3::Z.cross(along))
            .map_err(|_| IfcError::BadWhole(whole.name.clone()))?;
        let axis = placement3d(out, &frame)?;
        let place = out.add(&format!("IFCLOCALPLACEMENT(#{at},#{axis})"))?;
        let rectangle = out.add(&format!(
            "IFCRECTANGLEPROFILEDEF(.AREA.,$,$,{},{})",
            real(opening.width),
            real(depth)
        ))?;
        let up = out.add("IFCDIRECTION((0.,0.,1.))")?;
        let cut = out.add(&format!(
            "IFCEXTRUDEDAREASOLID(#{rectangle},$,#{up},{})",
            real(opening.height)
        ))?;
        // Reference, not Body: the wall shape already contains the void and reveals.
        let rep = out.add(&format!(
            "IFCSHAPEREPRESENTATION(#{},'Reference','SweptSolid',(#{cut}))",
            ctx.body_context
        ))?;
        let shape = out.add(&format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{rep}))"))?;
        let hole = out.add(&format!(
            "IFCOPENINGELEMENT('{}',$,$,$,$,#{place},#{shape},$,.OPENING.)",
            global_id(ctx.doc, &format!("hole:{key}"), id)
        ))?;
        out.add(&format!(
            "IFCRELVOIDSELEMENT('{}',$,$,$,#{step},#{hole})",
            global_id(ctx.doc, &format!("void:{key}"), id)
        ))?;
    }
    Ok(())
}

fn write_element<W: Write>(
    out: &mut Out<'_, W>,
    ctx: &Context<'_>,
    element: &ExportElement,
    around: u64,
    elevation: f64,
) -> Result<u64> {
    let entity = entity_name(element);
    let (min, max) = element.section.bounds();
    let centre = (min + max) / 2.0;

    // Body.
    let (item, kind) = match &element.body {
        Body::Blank => {
            let profile = profile(out, &element.section)?;
            let origin = out.add(&format!("IFCCARTESIANPOINT({})", vec3(0.0, 0.0, 0.0)))?;
            let axis = out.add(&format!("IFCDIRECTION({})", vec3(1.0, 0.0, 0.0)))?;
            let reference = out.add(&format!("IFCDIRECTION({})", vec3(0.0, 1.0, 0.0)))?;
            let position = out.add(&format!(
                "IFCAXIS2PLACEMENT3D(#{origin},#{axis},#{reference})"
            ))?;
            let extrusion = out.add(&format!("IFCDIRECTION({})", vec3(0.0, 0.0, 1.0)))?;
            let solid = out.add(&format!(
                "IFCEXTRUDEDAREASOLID(#{profile},#{position},#{extrusion},{})",
                real(element.length)
            ))?;
            (solid, "SweptSolid")
        }
        Body::Mesh(mesh) => {
            let set = mesh_item(out, mesh, |p| p)?;
            (set, "Tessellation")
        }
    };
    let body = out.add(&format!(
        "IFCSHAPEREPRESENTATION(#{},'Body','{kind}',(#{item}))",
        ctx.body_context
    ))?;
    let style = element.colour.and_then(|colour| ctx.styles.get(&colour));
    if let Some(style) = style {
        out.add(&format!("IFCSTYLEDITEM(#{item},(#{style}),$)"))?;
    }
    // Axis through the centre of the section.
    let start = out.add(&format!(
        "IFCCARTESIANPOINT({})",
        vec3(0.0, centre.x, centre.y)
    ))?;
    let end = out.add(&format!(
        "IFCCARTESIANPOINT({})",
        vec3(element.length, centre.x, centre.y)
    ))?;
    let line = out.add(&format!("IFCPOLYLINE((#{start},#{end}))"))?;
    let axis = out.add(&format!(
        "IFCSHAPEREPRESENTATION(#{},'Axis','Curve3D',(#{line}))",
        ctx.axis_context
    ))?;
    let shape = out.add(&format!("IFCPRODUCTDEFINITIONSHAPE($,$,(#{body},#{axis}))"))?;

    let frame = element.frame.moved(DVec3::Z * -elevation);
    let frame = frame.map_err(|_| IfcError::BadValue {
        id: element.id,
        what: "place",
    })?;
    let axis_placement = placement3d(out, &frame)?;
    let placement = out.add(&format!("IFCLOCALPLACEMENT(#{around},#{axis_placement})"))?;
    let of_kind = match element.entity {
        Some(IfcClass::Shutter) => "SHUTTER",
        _ => "NOTDEFINED",
    };
    let step = out.add(&format!(
        "{entity}('{}',$,{},{},$,#{placement},#{shape},{},.{of_kind}.)",
        global_id(ctx.doc, "element", element.id),
        string_or_null(&element.name),
        string_or_null(&element.comment),
        string_or_null(&element.part_number),
    ))?;

    // Property set with everything FratoCAD needs to get the blank back.
    let mut props = Vec::new();
    props.push(property(
        out,
        "ElementId",
        &format!("IFCINTEGER({})", element.id),
    )?);
    for (name, text) in [
        ("Group", &element.group),
        ("Subgroup", &element.subgroup),
        ("Comment", &element.comment),
    ] {
        if !text.is_empty() {
            props.push(property(out, name, &label_or_text(text))?);
        }
    }
    // Always there: a part without it is one of an older version.
    let role = match element.role {
        Role::Made => "IFCLABEL('MADE')",
        Role::Auxiliary => "IFCLABEL('AUXILIARY')",
        Role::Bought => "IFCLABEL('BOUGHT')",
    };
    props.push(property(out, "Role", role)?);
    if !element.bores.is_empty() {
        let bores: Vec<String> = element.bores.iter().map(bore_text).collect();
        let bores = format!("IFCTEXT({})", string(&bores.join("|")));
        props.push(property(out, "Bores", &bores)?);
    }
    props.push(property(
        out,
        "BlankLength",
        &format!("IFCLENGTHMEASURE({})", real(element.length)),
    )?);
    let (kind, dims): (&str, Vec<(&str, f64)>) = match &element.section {
        Section::Rect { width, height } => (
            "RECT",
            vec![("SectionWidth", *width), ("SectionHeight", *height)],
        ),
        Section::Round { diameter } => ("ROUND", vec![("SectionDiameter", *diameter)]),
        Section::Outline(_) => ("OUTLINE", Vec::new()),
    };
    props.push(property(
        out,
        "SectionKind",
        &format!("IFCLABEL('{kind}')"),
    )?);
    for (name, value) in dims {
        props.push(property(
            out,
            name,
            &format!("IFCLENGTHMEASURE({})", real(value)),
        )?);
    }
    if let Some(text) = outline_text(&element.section) {
        props.push(property(
            out,
            "SectionOutline",
            &format!("IFCTEXT({})", string(&text)),
        )?);
    }
    if let Some(own) = &element.fastening {
        let text = label_or_text(&own.text);
        props.push(property(out, "SheathingFastening", &text)?);
        let count = format!("IFCINTEGER({})", own.count);
        props.push(property(out, "SheathingFastenerCount", &count)?);
    }
    if !element.source.is_empty() {
        let source = label_or_text(&element.source);
        props.push(property(out, "ShapeSource", &source)?);
    } else if matches!(element.body, Body::Mesh(_)) {
        props.push(property(out, "Cut", "IFCBOOLEAN(.T.)")?);
    }
    define_properties(out, ctx, element, step, PSET_OWN, &props)?;

    if !element.attributes.is_empty() {
        let mut attrs = Vec::new();
        for Attribute { name, value } in &element.attributes {
            attrs.push(property(out, name, &nominal(value))?);
        }
        define_properties(out, ctx, element, step, PSET_ATTRIBUTES, &attrs)?;
    }

    for (name, quantities) in quantities::write(out, entity, element)? {
        let set = out.add(&format!(
            "IFCELEMENTQUANTITY('{}',$,{},$,$,{quantities})",
            global_id(ctx.doc, &format!("qto:{name}"), element.id),
            string(name),
        ))?;
        relate(out, ctx, element, step, name, set)?;
    }
    Ok(step)
}

/// Writes the elements and their hardware as an IFC4 file in millimetres, the elements that are part of a whole in
/// it and everything else in its storey. The output depends only on the arguments:
/// the same input gives the same bytes. Wrap slow writers in your own buffer if you like; the
/// function buffers internally and flushes at the end.
///
/// Nothing is written when something is invalid (the check runs first). An id among
/// [`ExportHardware::elements`] that no element has is passed over.
pub fn export_ifc<W: Write>(
    settings: &ExportSettings,
    wholes: &[ExportWhole],
    elements: &[ExportElement],
    hardware: &[ExportHardware],
    writer: &mut W,
) -> Result<()> {
    check_wholes(wholes)?;
    let mut by_id = HashMap::with_capacity(elements.len());
    for element in elements {
        if by_id.insert(element.id, 0).is_some() {
            return Err(IfcError::DuplicateId(element.id));
        }
        check(element)?;
        if element.whole.is_some_and(|whole| whole >= wholes.len()) {
            return Err(IfcError::BadValue {
                id: element.id,
                what: "whole",
            });
        }
    }
    hardware.iter().try_for_each(hardware::check)?;
    let doc = settings.document_id.as_str();
    let mut out = Out {
        w: BufWriter::new(writer),
        next: 1,
    };
    writeln!(
        out.w,
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('ViewDefinition [ReferenceView_V1.2]'),'2;1');\n\
         FILE_NAME({},{},(''),(''),'FratoCAD','FratoCAD','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;",
        string("model.ifc"),
        string(&settings.timestamp)
    )?;

    // Units: millimetre, square and cubic metre, radian, kilogram.
    let length = out.add("IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.)")?;
    let area = out.add("IFCSIUNIT(*,.AREAUNIT.,$,.SQUARE_METRE.)")?;
    let volume = out.add("IFCSIUNIT(*,.VOLUMEUNIT.,$,.CUBIC_METRE.)")?;
    let angle = out.add("IFCSIUNIT(*,.PLANEANGLEUNIT.,$,.RADIAN.)")?;
    let mass = out.add("IFCSIUNIT(*,.MASSUNIT.,.KILO.,.GRAM.)")?;
    let units = out.add(&format!(
        "IFCUNITASSIGNMENT({})",
        refs(&[length, area, volume, angle, mass])
    ))?;
    let origin = out.add(&format!("IFCCARTESIANPOINT({})", vec3(0.0, 0.0, 0.0)))?;
    let world = out.add(&format!("IFCAXIS2PLACEMENT3D(#{origin},$,$)"))?;
    let model = out.add(&format!(
        "IFCGEOMETRICREPRESENTATIONCONTEXT($,'Model',3,1.E-5,#{world},$)"
    ))?;
    let body_context = out.add(&format!(
        "IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Body','Model',*,*,*,*,#{model},$,.MODEL_VIEW.,$)"
    ))?;
    let axis_context = out.add(&format!(
        "IFCGEOMETRICREPRESENTATIONSUBCONTEXT('Axis','Model',*,*,*,*,#{model},$,.GRAPH_VIEW.,$)"
    ))?;
    let project = out.add(&format!(
        "IFCPROJECT('{}',$,{},$,$,$,$,(#{model}),#{units})",
        global_id(doc, "project", 0),
        string(&settings.project_name)
    ))?;
    let address = match settings.address.trim() {
        "" => "$".to_owned(),
        text => {
            let address = format!("IFCPOSTALADDRESS($,$,$,$,({}),$,$,$,$,$)", string(text));
            format!("#{}", out.add(&address)?)
        }
    };
    let site_placement = out.add(&format!("IFCLOCALPLACEMENT($,#{world})"))?;
    let site = out.add(&format!(
        "IFCSITE('{}',$,{},$,$,#{site_placement},$,$,.ELEMENT.,$,$,$,$,{address})",
        global_id(doc, "site", 0),
        string(&settings.site_name)
    ))?;
    let building_placement = out.add(&format!("IFCLOCALPLACEMENT(#{site_placement},#{world})"))?;
    let building = out.add(&format!(
        "IFCBUILDING('{}',$,{},$,$,#{building_placement},$,$,.ELEMENT.,$,$,{address})",
        global_id(doc, "building", 0),
        string(&settings.building_name)
    ))?;
    let only = [Storey {
        name: ONLY_STOREY.to_owned(),
        elevation: None,
    }];
    let storeys = match settings.storeys.as_slice() {
        [] => only.as_slice(),
        storeys => storeys,
    };
    let mut places = Vec::with_capacity(storeys.len());
    let is_unnamed = settings.is_unnamed || settings.storeys.is_empty();
    let of_kind = match is_unnamed {
        true => string(UNNAMED),
        false => "$".to_owned(),
    };
    for (index, storey) in storeys.iter().enumerate() {
        let elevation = clean(storey.elevation.filter(|z| z.is_finite()).unwrap_or(0.0));
        let foot = Frame::WORLD.moved(DVec3::Z * elevation);
        let foot = match foot.ok().filter(|_| elevation != 0.0) {
            Some(foot) => placement3d(&mut out, &foot)?,
            None => world,
        };
        // Another language is no other storey.
        let key = match (is_unnamed, index) {
            (true, 0) => String::new(),
            (true, _) => format!(":{index}"),
            (false, _) => format!(":{}", storey.name),
        };
        let placement = out.add(&format!("IFCLOCALPLACEMENT(#{building_placement},#{foot})"))?;
        let entity = out.add(&format!(
            "IFCBUILDINGSTOREY('{}',$,{},$,{of_kind},#{placement},$,$,.ELEMENT.,{})",
            global_id(doc, &format!("storey{key}"), 0),
            string(&storey.name),
            real(elevation)
        ))?;
        places.push(Place {
            key,
            entity,
            placement,
            elevation,
        });
    }
    let storeys: Vec<u64> = places.iter().map(|place| place.entity).collect();
    let in_building = Place {
        key: " building".to_owned(),
        entity: building,
        placement: building_placement,
        elevation: 0.0,
    };
    out.add(&format!(
        "IFCRELAGGREGATES('{}',$,$,$,#{project},(#{site}))",
        global_id(doc, "agg-site", 0)
    ))?;
    out.add(&format!(
        "IFCRELAGGREGATES('{}',$,$,$,#{site},(#{building}))",
        global_id(doc, "agg-building", 0)
    ))?;
    out.add(&format!(
        "IFCRELAGGREGATES('{}',$,$,$,#{building},{})",
        global_id(doc, "agg-storey", 0),
        refs(&storeys)
    ))?;

    let styles = surface_styles(&mut out, elements)?;
    let ctx = Context {
        doc,
        body_context,
        axis_context,
        styles,
    };
    let place_of = |storey: Option<usize>| {
        let place = match settings.storeys.is_empty() {
            true => places.first(),
            false => storey.and_then(|storey| places.get(storey)),
        };
        place.unwrap_or(&in_building)
    };
    // What stands in each place by itself, and the wholes: their placements and places, their numbers and
    // their parts.
    let mut contained: BTreeMap<u64, (&str, Vec<u64>)> = BTreeMap::new();
    let mut spots: Vec<(u64, &Place)> = Vec::with_capacity(wholes.len());
    let mut groups: Vec<(u64, Vec<u64>)> = Vec::with_capacity(wholes.len());
    let around = |whole: Option<(u64, _)>, storey: Option<usize>| {
        whole.unwrap_or_else(|| {
            let place = place_of(storey);
            (place.placement, place)
        })
    };
    let rows: HashMap<_, _> = elements.iter().map(|e| (e.id, e)).collect();
    let mut wall_ids = HashMap::new();
    for whole in wholes {
        let outer = whole.whole.and_then(|outer| spots.get(outer)).copied();
        let (outer, place) = around(outer, whole.storey);
        let at = out.add(&format!("IFCLOCALPLACEMENT(#{outer},#{world})"))?;
        let shape = wall_shape(&mut out, &ctx, whole, &rows, place.elevation)?;
        let step = write_whole(&mut out, doc, whole, at, &shape)?;
        wall_details(&mut out, &ctx, whole, step, at, place.elevation)?;
        if let Some(wall) = &whole.wall {
            for id in &wall.courses {
                if wall_ids.insert(*id, step).is_some() {
                    return Err(IfcError::BadWhole(whole.name.clone()));
                }
            }
        }
        let parts = match whole.whole.and_then(|outer| groups.get_mut(outer)) {
            Some((_, parts)) => parts,
            None => {
                &mut contained
                    .entry(place.entity)
                    .or_insert((&place.key, Vec::new()))
                    .1
            }
        };
        parts.push(step);
        spots.push((at, place));
        groups.push((step, Vec::new()));
    }
    let mut by_material: BTreeMap<&str, (Option<[u8; 3]>, Vec<u64>)> = BTreeMap::new();
    let mut stands: HashMap<u64, &Place> = HashMap::with_capacity(elements.len());
    for element in elements {
        let outer = element.whole.and_then(|whole| spots.get(whole)).copied();
        let (outer, place) = around(outer, element.storey);
        if let Some(&wall) = wall_ids.get(&element.id) {
            by_id.insert(element.id, wall);
            stands.insert(element.id, place);
            continue;
        }
        let step = write_element(&mut out, &ctx, element, outer, place.elevation)?;
        let parts = match element.whole.and_then(|whole| groups.get_mut(whole)) {
            Some((_, parts)) => parts,
            None => {
                &mut contained
                    .entry(place.entity)
                    .or_insert((&place.key, Vec::new()))
                    .1
            }
        };
        parts.push(step);
        by_id.insert(element.id, step);
        stands.insert(element.id, place);
        if !element.material.is_empty() {
            let (colour, members) = by_material.entry(element.material.as_str()).or_default();
            *colour = colour.or(element.material_colour);
            members.push(step);
        }
    }
    for (whole, (step, parts)) in wholes.iter().zip(&groups) {
        if !parts.is_empty() {
            out.add(&format!(
                "IFCRELAGGREGATES('{}',$,$,$,#{step},{})",
                global_id(doc, &format!("whole-parts:{}", whole.key), 0),
                refs(parts)
            ))?;
        }
    }
    // Hardware is where the first timber is that it goes through.
    let place = |item: &ExportHardware| {
        let mut timbers = item.elements.iter().filter_map(|id| stands.get(id));
        timbers.next().copied().unwrap_or_else(|| place_of(None))
    };
    let written = hardware::write(&mut out, &ctx, hardware, &by_id, &place)?;
    for (item, step) in hardware.iter().zip(written) {
        let place = place(item);
        let own = contained.entry(place.entity);
        own.or_insert((&place.key, Vec::new())).1.push(step);
    }
    for (place, (key, steps)) in &contained {
        out.add(&format!(
            "IFCRELCONTAINEDINSPATIALSTRUCTURE('{}',$,$,$,{},#{place})",
            global_id(doc, &format!("contained{key}"), 0),
            refs(steps)
        ))?;
    }
    for (name, (colour, members)) in &by_material {
        let material = out.add(&format!("IFCMATERIAL({},$,$)", string(name)))?;
        if let Some(style) = colour.and_then(|colour| ctx.styles.get(&colour)) {
            let look = out.add(&format!("IFCSTYLEDITEM($,(#{style}),$)"))?;
            let look = out.add(&format!(
                "IFCSTYLEDREPRESENTATION(#{model},'Style','Material',(#{look}))"
            ))?;
            out.add(&format!(
                "IFCMATERIALDEFINITIONREPRESENTATION($,$,(#{look}),#{material})"
            ))?;
        }
        out.add(&format!(
            "IFCRELASSOCIATESMATERIAL('{}',$,$,$,{},#{material})",
            global_id(doc, &format!("material:{name}"), 0),
            refs(members)
        ))?;
    }
    writeln!(out.w, "ENDSEC;\nEND-ISO-10303-21;")?;
    out.w.flush()?;
    Ok(())
}
