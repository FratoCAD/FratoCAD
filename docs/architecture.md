# FratoCAD architecture

Accepted on 2026-12-22, with the rulings below. The analysis was written before anything was compiled. Source studied: SolidCraft at commit `58867c0a6d9f` (version 0.69.0) and CADCraft at
`88ddbb3adba8` (0.22.1). Marks: **[V]** read in code or measured, **[D]** stated by upstream's own
documents or comments, **[I]** inferred.

Paths starting with `ops/`, `tess/`, `step/`, `record/`, `convert/`, `kernel/` mean
`solidcore/crates/solidcore-<name>/src/` in the SolidCraft tree.

## 0. Rulings

- **MSVC, not GNU.** The Visual Studio Build Tools are installed. Development and releases both use
  `x86_64-pc-windows-msvc`, built locally.
- **`frato-geom` stands alone.** It has its own small types on `glam` and does not use `cad-values` or
  `cad-mesh`. Only `frato-kernel` names any crate from the SolidCore repository, so the rule
  about layers holds without exception and upstream changes stop at the adapter.
- **Shapes as data.** The timber model describes blanks and cuts with `Shape` and `Cut` from
  `frato-geom`; `frato-kernel` evaluates them. `frato-timber` therefore does not depend on the kernel.
- **Command contract:** `frato-command` (layer 0) holds command descriptions, errors and read-only views.
  `frato-session` implements its `CommandHost`; `frato-ui` and the command line use only this trait. The
  first command set is in `docs/specs/commands.md`.
- **Generic services:** `frato-doc` (undo history) and `frato-io-native` (file container) are generic
  over the document type, and `frato-lists` takes its own input rows. None of them needs `frato-timber`.
- **MCP for AI agents** is a goal of the project. Tools are generated from `CommandSpec`, so a new
  command is available to agents without extra work. The server runs locally only (stdio, or loopback
  with a token when it is attached to the running window) and is off until the user turns it on.
  Agents get the same undo steps and the same refusals as a person. The protocol comes from the
  official Rust SDK `rmcp` (Apache-2.0), which follows new protocol versions; its async runtime stays
  inside `frato-mcp`. SolidCraft's own `mcp-server` crate is smaller but would leave the protocol to us.
- **Pinned kernel revision:** `c78570db7790` of `tangency-labs/solidcore`.

## 1. Kernel

FratoCAD is its own application on the geometry kernel SolidCore, a git dependency pinned by revision. Everything about timber, the
document, commands and the interface belongs to FratoCAD. Update rule: at most monthly, in a pull request of its own, only when the
joint test set (section 6) gives the same volumes and topology counts. Never track `main`.

## 2. SolidCore API we need

Use `solidcore-ops` (modelling), `-record` (geometry as data), `-tess` (display meshes) and `-step`.
These are the crates SolidCraft itself is told to use. Enable the ops feature `all-fixes`, as
SolidCraft does. All rows [V].

| Need | Call | Where |
|---|---|---|
| Box | `make_box(origin: [f64;3], size: [f64;3]) -> Result<Body>` | `ops/body.rs:1733` |
| Wedge, cylinder | `make_wedge(..)`, `make_cylinder(origin, radius, height)` | `ops/body.rs:1750`, `:1767` |
| Polygon with holes, extruded | `extrude_planar_regions(&Plane, &[Region2], start: f64, end: f64) -> Result<Body>` | `ops/prism.rs:872` |
| Profile types | `Region2 { outer, holes }`, `Loop2::polygon`, `Loop2::circle` | `cad-values/src/profile.rs:98`, `:60` |
| 2D boolean of profiles | `planar_regions_boolean(a, b, op, tolerance)` | `ops/prism.rs:669` |
| Boolean | `boolean(a: Body, b: Body, BooleanOp) -> Result<Option<Body>>` | `ops/boolean.rs:181` |
| Boolean with proof | `boolean_with(a, b, op, Contract)` | `ops/boolean.rs:190` |
| Union of many | `union_all(Vec<Body>) -> Result<Body>` | `ops/boolean.rs:549` |
| Cut by a plane | `split_body(&Body, &Tool) -> Result<Option<(Body, Body)>>` | `ops/split.rs:424` |
| Move, rotate | `Body::transform(&self, &[[f64;4];4])`; matrices from `translation`, `rotation`, `then` | `ops/body.rs:828`; `ops/affine.rs:75`, `:84`, `:233` |
| Volume, area | `Body::volume(accuracy)`, `Body::area(accuracy)` | `ops/body.rs:951`, `ops/measure.rs:1100` |
| Centroid, inertia | `Body::mass_properties(accuracy)` | `ops/measure.rs:1058` |
| Bounding box | `Body::bounds()` exact, `loose_bounds()` fast | `ops/measure.rs:1120`, `:1137` |
| Faces, edges, planes | `Body::to_record() -> Result<(Brep, Order)>`, then `faces[i].surface` as `Surface::Plane { origin, u_axis, v_axis }` | `ops/body.rs:1130`, `cad-values/src/brep.rs:87`, `:282` |
| Counts, validity | `Body::counts()`, `Body::check(CheckLevel)`, `is_manifold_solid()` | `ops/body.rs:926`, `ops/check.rs:133`, `ops/measure.rs:1378` |
| Display mesh | `plan(&Brep, &MeshTolerance, size) -> Result<(TessPlan, PlanStats)>`, then `TessPlan::evaluate()` | `tess/mesher/mod.rs:268`, `tess/plan.rs:386` |
| STEP export | `solidcore_bodies(&[(&str, &Body)], &Header) -> Result<String>` | `step/write/product.rs:776` |
| STEP import | `p21::parse(&str)`, `read_solids_with(&Exchange, &dyn Trims) -> Solids`, `Body::from_record(&Brep, trusted)`; without `Trims`, a round timber with a slanting end is refused | `record/step/p21.rs:953`, `step/topology.rs:262`, `ops/body.rs:1032` |
| Persistent face names | trait `Provenance`; `Body::attach`, `Body::carried` | `ops/provenance.rs:24`, `:273`, `:304` |
| Serialise a body | `native::encode` / `decode`, or serde on `Brep` | `record/native.rs:68`, `:78` |

Points that are easy to get wrong [V]:

- There is **no call that cuts one body with many tools**. Union the tools first, then subtract
  once, or cut in sequence. The spike compares both.
- `boolean` consumes its operands; use `Body::copy()` to keep one. `Ok(None)` means nothing is left.
- Matrices act on row vectors: the translation is in row 3. glam and most graphics code differ.
- Meshing works on the record, not on `Body`. A face that cannot be meshed is reported in
  `PlanStats` and in the second value of `evaluate()`; the adapter must turn both into errors.
- Provenance rules cover split, merge and coincident faces. Both halves of a split face get the same
  name, so we need a tie-break, for example the order along the beam axis.
- Imported solids come without their assembly placement, and faces whose trims have no closed form
  need a caller-supplied `Trims`. Planar timber parts should not need it [I].

**Adapter pattern.** `crates/kernel-solidcore` shows how to wrap the kernel: `ops.rs:22` (skip the
boolean when the exact boxes do not meet, honour cancellation, guard against panics),
`smlib_boolean.rs` (history tags carried through), `build.rs:79` and `:480` (validate input before
extruding), `body.rs:3817` and `:3921` (cached meshes, size passed to the planner), `par.rs:10`
(8 MiB stack for kernel threads). Read it as an example; do not import its 118 k lines.

```rust
// crates/frato-kernel, sketch only: not compiled.
use solidcore_ops::body::{make_box, Contract};
use solidcore_ops::boolean::{boolean_with, BooleanOp};
use solidcore_tess::{plan, MeshTolerance};

pub fn beam_minus_mortise() -> Result<(f64, cad_mesh::Mesh), KernelError> {
    // Beam 5000 x 120 x 240 mm along X; blind mortise 160 x 40 x 80 mm from the top face.
    let beam = make_box([0.0, 0.0, 0.0], [5000.0, 120.0, 240.0])?;
    let mortise = make_box([2400.0, 40.0, 160.0], [160.0, 40.0, 80.0])?;
    let part = boolean_with(beam, mortise, BooleanOp::Subtract, Contract::Proved)?
        .ok_or(KernelError::Empty)?;

    let volume = part.volume(1e-8)?; // by hand: 143_488_000 mm3

    let (lo, hi) = part.bounds()?;
    let size = lo.iter().zip(&hi).map(|(a, b)| (b - a).powi(2)).sum::<f64>().sqrt();
    let (record, _order) = part.to_record()?;
    let (tess, stats) = plan(&record, &MeshTolerance::display_of(size), size)?;
    let (mesh, refused) = tess.evaluate();
    if !refused.is_empty() || !stats.unmeshed.is_empty() {
        return Err(KernelError::Unmeshed);
    }
    Ok((volume, mesh))
}
```

## 3. Kernel weaknesses that matter for timber

1. **Coincident faces.** For planes the coincidence test is exact, and near-coincident planar strips
   have a rule of their own (`solidcore/docs/booleans.md` section 5) [D]. That suits timber, which is
   almost all planar. For curved faces the test samples points; the documents call a proof open work.
2. **Almost coplanar faces.** With face tolerance 1e-5 mm, planes up to 5e-9 mm apart merge and
   planes further apart stay two faces, still valid (`solidcore/tests/boolean_coplanar_merge.rs`)
   [V]. Rounding can therefore leave split faces that disturb lists and picking.
3. **Small angles.** At a shared edge, faces within 10 degrees need special treatment and 0.5
   degrees counts as coincident [D]. Shallow tapers and nearly flat roof cuts need their own tests.
4. **Tolerances.** The kernel default is 1e-5 mm. A size table names 1e-4 mm for models of 500 to
   50,000 mm (`kernel/geom/tol.rs:333`) [V]; whether a 5 m beam made through ops gets it is not
   verified. Grooves 1e-5 to 2e-5 mm deep can be lost [D], which is irrelevant for wood.
5. **Many cuts.** Upstream has benchmarks for a plate with 400 holes, ignored in normal runs, and a
   test that work grows with the number of holes [V]. We have no timing for a beam with 50 notches.
6. **Refusals.** Boolean errors are often a bare status without a place [D]. The adapter must add
   the element and joint that failed and keep the previous valid body.
7. **Known failing cases.** Three boolean cases are listed as failing: two slivers of 1e-4 mm between
   filleted boxes and one screw groove [V]. None looks like a timber joint. Of 189 `#[ignore]`
   markers, those I read are mostly slow runs, generators and blend or shell problems.
8. **Maturity.** Upstream calls the API experimental. Expect signature changes at every update.

Design rules that follow:

- Model each element in its **own local frame** with the beam axis on X, cut there, place it last.
- Every joint is a **subtraction from the blank**. A tenon is what remains of a longer blank, so an
  element never needs a union.
- Tools overshoot open faces by a fixed length; only faces that must be flush are flush.
- End cuts use `split_body`; rectangular and polygonal tools are extruded prisms.
- Run `Body::check` after each evaluated element in tests, and on import in the application.

## 5. Crates and layers

A crate may depend only on lower layers. No tool checks this yet; looked
through with `cargo metadata` on 2026-12-22, all crates keep to it.

| Layer | Crate | Purpose | May use |
|---|---|---|---|
| 0 | `frato-geom` | Vectors, frames, planes, 2D profiles, shape and cut descriptions, mesh type | `glam` |
| 0 | `frato-materials` | The list of materials: densities, usual sizes, prices, and what the 3D view and the sheets show for a material | none |
| 0 | `frato-command` | Command descriptions, errors, texts and read-only views (`CommandHost`) | none |
| 1 | `frato-kernel` | The only crate that names `solidcore-*`: solids, cuts, measures, meshes, STEP, face names | 0 |
| 1 | `frato-timber` | Elements, sections, materials, attributes, joints as editable features, evaluated to blanks and cuts | 0 |
| 2 | `frato-wall` | Layered walls with openings, framing, sheets and battens, from an outline and a construction | 0 |
| 2 | `frato-roof` | Roof surfaces from a plan with pitches, with rafters, hips, valleys and purlins, and the layers on and below them | 0, the laying of sheets and battens of `frato-floor`, layers of `frato-wall` |
| 2 | `frato-floor` | Joist floors on an outline, with trimmed openings and sheets | 0, layers and sheet joints of `frato-wall` |
| 2 | `frato-stair` | Timber stairs: rises and goings, closed and cut strings, treads and risers, landings, winding steps, railings, also along the edge of a floor | 0 |
| 2 | `frato-window` | How a bought window or house door is built into a wall: gaps, place, ends of the layers, reveal boards, sills, supports. Its rules are one value that a wall detail may hold | 0 |
| 3 | `frato-doc` | Document, stable ids, layers and groups, undo, evaluation cache | 0-2 |
| 4 | `frato-io-native` | The `.frato` format and its version upgrades | 0-3 |
| 4 | `frato-io-btlx` | BTLx export and import | 0-3 |
| 4 | `frato-io-ifc` | IFC export and import of timber elements | 0-3 |
| 4 | `frato-io-mesh` | GLB and STL files of the triangles that are seen | 0 |
| 4 | `frato-io-dxf` | DXF plans as an underlay, own reader (see `docs/dependencies.md`) | 0-3 |
| 4 | `frato-io-cadwork` | cadwork file reader, written only from the spec in `docs/specs/` | 0-3 |
| 4 | `frato-io-cadwork2d` | cadwork 2D plans as an underlay, written only from the spec in `docs/specs/` | 0-3, the plan types of `frato-io-dxf`, the archive of `frato-io-cadwork` |
| 4 | `frato-io-acis` | ACIS streams, as cadwork files hold their solids, to `frato_geom::Brep` | 0-1 |
| 4 | `frato-lists` | Part, material and cutting lists, positions, CSV export | 0-3 |
| 4 | `frato-drawing` | Views, dimensions, sheets, PDF and SVG | 0-3 |
| 5 | `frato-session` | `Session::execute(id, params)`, command registry, selection, transactions | 0-4 |
| 6 | `frato-viewport` | Camera, scene and picking; wraps the copied viewport crates | 0, 5 |
| 6 | `frato-ui` | egui panels, own icons, German and English texts | 0, 5, viewport |
| 6 | `frato-mcp` | MCP server for AI agents over `CommandHost`: tools generated from `CommandSpec`, read-only model queries, viewport pictures; shares checked paths with `frato-io-native` | 0, 4, 5 |
| 7 | `frato-cli` | Headless commands, conversion, tests on files | 0-5 |
| 7 | `fratocad` | Windows application: window, workers, installer resources | all |

Notes:

- **Joints** are entities of their own. They reference the elements, hold the parameters and give
  each element a list of cutters. Moving an element re-evaluates only its joints.
- **Undo** keeps immutable snapshots of the model data with shared parts. Solids and meshes are a
  cache keyed by a hash of their inputs and never enter the undo history.
- CADCraft's `io` crate (71 k lines) is tied to its own drawing document, so it is not reusable as
  it stands.
- `mcp-server` (3 k lines, only `serde_json`) is a good later candidate for agent access.

### Native file format

`.frato` is a zip archive. The loader also accepts the same files as an unpacked folder, which is
the form for Git.

| Entry | Content |
|---|---|
| `model.json` | `format`, `version`, `unit: "mm"`, then elements, joints, groups, materials, attributes, and the ids of what is hidden. `shapes` holds each shape of an imported body once, as exact faces, edges and points (`frato_geom::Brep`); several bodies can share it |
| `plans/<id>.bin` | The points of a plan under the model |
| `attachments/` | Files the user attaches |
| `cache/` | Optional meshes and solids; may be deleted at any time |

- UTF-8, keys in fixed order, objects sorted by id, one element or joint per line, numbers in the
  shortest form that reads back exactly. The same model always gives the same bytes.
- `version` is one integer. Older files are upgraded step by step; a newer file is refused with a
  message that names the version needed. Unknown attributes are kept and written back.
- SolidCore's own binary record is used only inside `cache/`, because its schema belongs to
  upstream and changes. A shape in `shapes` is our own form of a boundary, so it reads back to the last
  bit and needs no kernel. Files with shapes have version 2, those
  with a notch of its own (`joint.recess`) version 3, one with a joint at several pieces of a split timber (`pieces`) version 4, one with joist hangers or angle brackets version 5, one with a bridle joint, a profiled head or edge, tenons that have round edges, slotted holes, a slanting splice that has a hook, a splice that has `step`, `wedge` or `face_clearance`, a half lap that has a back cut or its own clearance at the sides, or a mitre with a gap, and one with a dimension in the model, a text before the number of an assembly or a field of its own that fills itself version 6, one with plans that are kept in it or a tenon whose mortise is level (`flat`) version 7, one with values that an energy adviser typed (`heated`, `u_value`, `mass`, `neighbour`, see `building-envelope.md`) version 8, which is open for what else comes after 0.7.0;
  without any of them a drawing stays at version 1.
  STEP is for other programs only: it is written on request and never read back into a drawing.
- Size, count and nesting limits apply before anything is allocated. Saving writes a temporary file
  and then replaces the old one.

## 6. Work package: kernel spike

**Goal.** Prove that SolidCore builds on this machine and gets timber joints exactly right.
**Needs first:** nothing; the workspace, the pinned revision and `frato-geom` exist.

**Files:** `crates/frato-kernel`
(`lib.rs`, `error.rs`, `solid.rs`, `mesh.rs`, `step.rs`), `crates/frato-kernel/tests/joints.rs`,
`docs/dependencies.md`. No user interface and no other crate.

**Steps**

1. Workspace with git dependencies on `solidcore-ops`, `-record`, `-tess`, `-step`, `cad-values` and
   `cad-mesh`, all at one revision. Build for `x86_64-pc-windows-msvc`; note time, peak memory, size.
2. Adapter type `Solid` with `block`, `prism`, `subtract_all`, `cut_by_plane`, `placed`, `volume`,
   `area`, `bounds`, `faces`, `mesh`, `to_step`, `from_step`. No SolidCore type in the public API.
3. Run every kernel call on a thread with an 8 MiB stack.
4. The cases below, then a report of all numbers in the pull request.

**Acceptance.** Beam: 5000 x 120 x 240 mm on X, Y, Z, corner at the origin. Volume and area within a
relative 1e-7, counts exact, `check(All)` valid.

| # | Case | Volume mm3 | Area mm2 | Faces / edges / vertices |
|---|---|---|---|---|
| 1 | Plain beam | 144,000,000 | 3,657,600 | 6 / 12 / 8 |
| 2 | Blind mortise 160 x 40 x 80 from the top | 143,488,000 | 3,689,600 | 11 / 24 / 16 |
| 3 | Through mortise 160 x 40 | 142,464,000 | 3,740,800 | 10 / 24 / 16 |
| 4 | End half lap 120 x 120 x 120, full width | 142,272,000 | 3,628,800 | 8 / 18 / 12 |
| 5 | 45 degree end cut, plane x = z through the lower edge | 140,544,000 | - | 6 / 12 / 8 |
| 6 | 50 notches 40 x 40 x 30, first at x = 100, pitch 90, y 40 to 80 | 141,600,000 | 3,897,600 | 256 / 612 / 408 |
| 7 | Two beams 1000 long joined end to end | 57,600,000 | - | 6 / 12 / 8 |
| 8 | Plate 200 x 100 x 50, hole 60 x 40 and hole of radius 10 | 864,292.0367 | - | 11 faces |

How the values arise: case 2 removes 160·40·80 = 512,000 and adds walls of 2·(160 + 40)·80 = 32,000.
Case 5 removes 240·240/2·120 = 3,456,000. Case 6 removes 50·48,000. Case 8 is
(20,000 - 2,400 - 100·pi)·50.

Further checks:

- Cases 2 to 4 with tools **flush** with the beam faces and again **overshooting** by 10 mm: same
  results.
- Case 2 with beam and tool turned 30 degrees about Z, then 40 degrees about X, then moved by
  (10,000, 5,000, 3,000): same volume and counts.
- Case 6 with the tools united first and with 50 single cuts: same result; report both times.
- Case 2 mesh: closed, no refused face, at least 28 triangles, and its enclosed volume equals the
  exact volume within 1e-6.
- Case 2 through STEP and back: same volume and counts.
- Case 2 face names: five faces carry the mortise's name, the top face keeps the beam's.
- `Body::tolerance()` of the 5 m beam is printed, which settles the open point in section 3.
- Zero, negative, infinite and NaN sizes return an error and never panic.

**Stop and report** if the build fails to link, if a case from 1 to 7 is wrong, or if case 6
takes more than 2 seconds in a release build.
