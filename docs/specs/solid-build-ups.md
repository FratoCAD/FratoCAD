# Solid walls, slabs and roofs without rafters

Delivery: A walls (1–2 and their plans, net quantities, production exclusions and IFC);
B slabs (3–4 including the same outputs); C roofs (5, after the attic ceiling);
D remaining saved plan options and summaries (6–7). Each stands alone.

### Draw and change

- **Wall:** draw its inside finished line, side and height as in [walls](wall.md). In `wall.create` or `wall.edit`
  choose `build_up=masonry_plastered`, or type
  `layers="solid 15 Lime-cement plaster; solid 240 Brick masonry; solid 15 Lime-cement plaster"`. `solid` /
  `massiv` means unbroken, not solid timber. For new layers the picker and `auto THICKNESS MATERIAL` make masonry,
  concrete, plaster and screed solid (including old mineral or gypsum rows matching those shipped names); an explicit role wins. Add those material kinds to the shipped table; keep saved
  `mineral` and `gypsum` rows as they are. `core=N` (German kern) selects the raw bearing layer, counted from 1 inside out:
  default to the main frame, else first masonry or concrete solid layer. Finishes alone do not bear. Legacy walls
  keep their existing fallback; `wall.frame` applies only to actual framing. On a change of layers, follow a stored core by unique role and material, even if its thickness changes. If lost or ambiguous, use the only eligible frame, masonry or concrete layer with a note; otherwise name the layers and require `core=`.
- **Slab:** pick walls or draw an outline. `floor.create kind=slab slab="200 Concrete"`; `above` and `below` list
  layers outward from the slab (e.g. `above="solid 50 Cement screed"`). `measure=bottom|top` means raw faces.
  `edge=outside` and `rest` use the wall core; `edge=inside` uses finished inner faces, defaulting to raw top at
  wall head. `ground=yes` needs a drawn outline and explicit `height` (zero allowed, default measure top); do not
  inherit upper-storey height. `floor.edit floor=N` also takes `slab`, `above`, `below`, `ground`, and the usual
  placement options. `along` orients holes and sheets, not beams. Explicit values override a preset; joist floors
  remain the default. Both commands take the slab presets as build_up; these imply kind=slab.
  Refuse between and a change of kind. German: platte, erdreich. A basement beside, not under, is fine.
- **Roof:** draw the usual surfaces. `roof.frame roof=N timbers=no` then
  `roof.layers roof=N between="solid 100 Mineral wool"`. The drawn face stays the top datum: `above` grows
  outward, `between` fits below in inside-to-outside order, then `below` grows farther inward. No dummy rafters or
  leftover air. No rafter-depth cap here. Refuse solid between live rafters. Keep eaves, hip, ridge and valley cuts. Cut roof windows square to the slope and chimneys plumb,
  using their clear openings. Continuous courses stay whole per face; sheets without backing use stock sizes. Refuse rafter
  backing, timber division or linked collar ties; numeric ceiling height follows
  [the ceiling at the collar ties](roof.md#11-ceiling-at-the-collar-ties). On an old roof with disabled timbers, previously
  hidden layers stay hidden until explicitly edited with `roof.layers`.
- **Presets (mm):** “Mauerwerk verputzt” / “Plastered masonry” is the 15/240/15 wall above; “Stahlbetondecke mit
  Estrich” / “Concrete floor with screed” (`build_up=concrete_screed`) is concrete 200, impact sound insulation 30
  and screed 50 above, gypsum plaster 10 below; “Boden gegen Erdreich” / “Ground slab” (`build_up=ground_slab`)
  is concrete 200, screed 50 above, XPS 035 at 100 below, `ground=yes`. Use continuous layers and the
  [existing materials](materials.md). Editable starting values, not verified designs. Public examples:
  [masonry](https://www.baunetzwissen.de/mauerwerk/fachwissen/wand/einschalige-aussenwaende-162708),
  [concrete and screed](https://www.ms-ausbauinfo.de/estriche-und-d%C3%A4mmschichtaufbau/),
  [ground insulation](https://www.baunetzwissen.de/daemmstoffe/fachwissen/boden-decke/unter--und-oberseitig-gedaemmte-bodenplatten-1590221).

### Geometry and file

One exact body per solid layer per wall or slab; holes may leave disconnected pieces in that layer. At corners
match courses from the cores outwards by resolved material and order. Mitre each pair along the vertical plane
through its inner and outer face intersections; keep both wall shares. At a tee keep the host core whole; the
guest reaches its near face and interrupts sheets, insulation, battens and plaster only in the contact patch, from its actual foot to its fitted head. Where the tee is oblique,
the guest must cross the full height of the finish and leave a common opening through its depth; otherwise refuse. Unmatched courses butt at a real
face (existing run-through choice, else older wall); no filler or overlap. Stop a solid branch at the face of a
timber host, not at an invented stud.

`wall.opening` keeps `wall`, `position|at`, `kind`, `width`, `height`, `sill` and `opening/remove`: cut the rough
opening and per-layer reveals, no automatic timber lintels. `wall.edit top=roof roof=N` cuts every layer across
its thickness against the actual roof underside; without timbers use the inner face of `between` or the datum if
empty. A crossing ridge cuts both pitches. A touching ridge does not. Leave seats under roof timbers as for panel masonry. Lining ends at the wall. A roof plate rests on the local raw wall head or raw slab top. Walls on slabs bear
at raw top. Finishes above and below stop at the adjacent finished wall faces; insulation below a ground slab
reaches the slab edge. `floor.opening` keeps `floor`, `kind`, `from/to` or `at/length/width`, `clear` and
`opening/remove`. Cut through every layer without trimmers.

Save resolved `role: "solid"`, chosen `core` (zero-based optional index on Wall), optional floor `slab: {thickness, material}` and `ground: true`,
existing roof layer slots and `on_surface: true` on RoofPlan for active layers with `timbers: false`, placements, links and
opening IDs. Use stable keys like `w1/l2/solid`, `f1/slab`; rebuild neighbours in one undo step. Header **9** for
any new stored role, recipe, material kind or persistent solid-body marker, or a new loft or trimmer field; otherwise write the old
minimum version. Readers through 8 refuse at the header and ask to update. No skipped recipes or conversion on
open. Write `on_surface` only when explicitly activating layers or disabling timbers on a layered roof; missing
means the old behaviour. Use the single Doc::format / needs_ninth gate. Element.is_solid (omit false)
survives dissolve, mirror and partial copy. Use this flag, not material, in one predicate: built (checks,
mesh, STEP, IFC and plans), not production (including numbering, board lists, part sheets and BTLx all=yes).

| Wall field (version 9) | Meaning |
|---|---|
| Layer.role = solid | One continuous course, without board joints |
| Wall.core | Optional zero-based structural layer |
| Layer.cross_slope | Solid only, omit zero. A number is the rise per mm towards the far face above the lower profile. At hips, ridges or timber seats a list of up to 32 local roof planes [a,b,c] limits the profiled blank: z = a × distance along + b × depth from the near layer face + c. Finite, transverse slope at most 10 in magnitude. Refit on layer changes. |
| Element.is_solid | True only for a building course, including loose copies |

### Results and refusals

Show material hatching on cuts, real edges and holes, no part seams on plans or elevations. `sheet.ground_plan`
and `sheet.permit`, also their `drawing.*` forms, take `faces=finished|raw` for dimension chains (default finished for solid walls). Rooms use
finished faces and levels: deduct stair and other holes, drawn chimney or, if absent, its hole without clearance; storeys and the envelope can read raw levels separately.
Stair headroom uses underside finish. Parts list (`list.export solid=summary|omit`, default summary): one row per
wall/slab, exact net solid volume and net mid-core area (side/plan respectively; first solid course for a framed
core). Only included courses contribute materials and volumes; without the core, leave its area blank. Loose solid bodies get individual volume rows without a core area. `list.roof` still gives surface and layer totals with no rafters. German: massiv=summe|ohne. Solid courses never enter cutting,
crane-element weight or BTLx, even when dissolved.

`list.u_value`: full resistance per solid course, no timber share there; keep [existing heat rules](u-value.md).
`towards=ground` defaults on marked slabs, refuse flow=up; downward Rsi .17, Rse 0: “Slab only; soil not included” / “Nur
Bodenplatte; Erdreich nicht eingerechnet”. Missing conductivity means no U.
Solid cores default outside even with symmetric plaster, except inner group, explicit room or named
rooms on both sides. Timber keeps its rule. Marked slabs always face ground; otherwise use the existing
shared ground test. Use one editable masonry preset also for sand-lime brick. Quantities are net survey
figures, not contractual deductions. `file.export_ifc`: one `IfcWall` (SOLIDWALL for a solid core, ELEMENTEDWALL for a frame with veneer), or
`IfcSlab.FLOOR` / `IfcSlab.BASESLAB`, with cut shape, hosted openings and storey, and ordered
[material layers](https://standards.buildingsmart.org/IFC/RELEASE/IFC4/ADD2_TC1/HTML/schema/ifcsharedbldgelements/lexical/ifcslab.htm).
No duplicate plates; keep true mixed-wall timbers under their wall in detailed export. Frameless courses go under
`IfcRoof`; envelope export is separate.

Keep existing limits (walls 100 m × 20 m, 16 layers, 200 holes each; slabs 100 m across, 200 sides, 100 holes,
thickness ≤ 1000 mm; slabs/roofs eight layers per group). Refuse invalid sizes/outlines, overlapping or impossible
cuts, a ground slab above another floor in its footprint, and timber-only commands on solids. Name object and
reason in EN/DE, e.g. “Slab 2: at most 100 openings” / “Platte 2: höchstens 100 Öffnungen”; “Opening 3 does not
fit below the roof” / “Öffnung 3 passt nicht unter das Dach”; “Floor 2 has no joists; use Floor data” / “Decke
2 hat keine Balken; Deckendaten verwenden”. An impossible automatic roof link warns instead. No part changes on
refusal; no curves, reinforcement, soil model or in-place conversion of joist floors.

### Acceptance by hand

Metres except where noted. Use exact solids; play through GUI and typed edits, turn, stretch, delete, undo and
save/open on these fixtures.

| Case | Expected |
|---|---|
| Two 2 m inside legs, outer 90° corner, 240 mm core; separate tee (4 m host, 2 m guest to its face) | Corner plan `2 × 2 × .24 + .24² = 1.0176 m²` without seam. Tee at 2.5 high: `(4+2) × .24 × 2.5 = 3.60 m³`, no double count or gap. |
| 4 m wall, 240 mm core, roof rises 2 to 3 along it; 1 × 1.2 opening | Top length √17 = 4.1231 m; net side `4 × 2.5 − 1.2 = 8.8 m²`, volume 2.112 m³. Lower roof .2: 8.0 m² and 1.920 m³. Refuse a cut crossing the opening; undo restores 2.112 m³. |
| 6 × 4 slab, 200 mm concrete, 2 × 1 stair and .4 × .4 chimney | `24 − 2 − .16 = 21.84 m²`, `× .2 = 4.368 m³`; no joists or hangers. Ground raw top 0, finished +50, bottom −300 (mm). IFC BASESLAB; U `1/(.17 + .20/2 + .05/1.4 + .10/.035) = .316` for concrete/screed/XPS. |
| Unframed shed, run 4, rise 3, width 3; λ=.04, 100 mm coat and 1 m² slope hole | Slope length 5, net `5 × 3 − 1 = 14 m²`, 1.40 m³ and U `1/(.10 + .10/.04 + .04) = .379 W/(m²K)`; no rafters. |
| House turned 23° about origin: inside 6 × 4, walls 15/240/15 mm and 2.5 high, floor +.05, ceiling +2.5, 1 × 1.2 window | Raw outer size 6.51 × 4.51; core volume `(6.51 × 4.51 − 6.03 × 4.03) × 2.5 − 1.2 × .24 = 12.36 m³`. Clear area 24 m² and volume `24 × 2.45 = 58.8 m³`. Raw corner (6.255,−.255) maps to (5.857394, 2.209294); raw jamb (1,−.015) to (.926366,.376924). Wall foot stays at 0, not +.05. |
| Legacy and rejection | Old panels, joists and roofs with hidden layers keep shapes, keys and minimum version. V9 reopens with holes and raw references; v8 refuses. A 101st slab hole or `floor.frame` leaves it unchanged. Summary/omit only changes list rows; BTLx omits solids. |

### Implementation order (each at most one night)

1. Wall recipe, materials, isolated bodies and openings; v9 gate. Check old saves; leave framing alone.
2. Wall corners, tees and per-layer roof cuts. Check mitre, tee and sloped wall; no new roof layers here.
3. Slab recipes, presets, cutouts, ground flag and levels. Check the slab; leave joist joinery alone.
4. Bearing, following, windows and rooms. Check the rotated house, raw dimensions and move/undo.
5. Rafters-off layers, ground U and the ceiling at the collar ties coexistence. Check the shed and old bare roofs.
6. Plans, lists and production exclusions. Compare old/new output and rebuild saved plans.
7. IFC shapes, materials and holes. Read back geometry and types, verify no duplicates; no the envelope.

### Consumer audit

Paths below are relative to `crates/`; line numbers refer to the branch before this spec. Distinguish **bearing
geometry**, **finished geometry**, and **actual timber** even where today's code gets all three from the same
field.

| Where it reads framing, joists or their results | Required change |
|---|---|
| `frato-wall/src/model.rs:482,501`; `junction.rs:71,102,455,682,761,792`; `oblique.rs:62`; `drawn.rs:554` | Select core and match solid courses; draw raw/finished closed profiles. Stud offsets, pockets and nailing stay timber-only. |
| `frato-wall/src/build.rs:120,327,492,589,702,826,869,936,958,1007,1027,1243,1439,1488`; `output.rs:287,381` | Generate exact solid output, separate area/volume and stable keys. No blank size, stud-width minimum, or fallback sheet grid for a solid course. |
| `frato-wall/src/detail.rs:544,673,679,714,758`; `segment.rs:100,176`; `fitting.rs:97,122,154,198`; `frame.rs:174,850`; `fields.rs:314` | Preserve timber detail/element/stud-fit rules only on actual frames; do not infer framing from a solid core. |
| `frato-session/src/walls.rs:598,736,837,880,912,1512`; `wall_layers.rs:49,107,153,195`; `wall_plan.rs:196,206,487,601` | Resolve roles at entry, label/swap solid layers by role, preserve openings and expose the raw core. Timber-only command and numbers remain separate. |
| `frato-session/src/detail_groups.rs:276,318,496,668`; `detail_use.rs:612`; `details.rs:892`; `usual_buildings.rs:122,136,143,199,246,282,317,657` | Save/read solid selections and presets without applying stud or joist defaults to them. |
| `frato-session/src/wall_outline.rs:283,363`; `gables.rs:177,237,253,892,917`; `roof_walls.rs:411,442`; `roof_joins.rs:336` | Replace duplicate stud-face answers with raw faces in the caller's coordinates; clip to real roof and solid wall geometry. |
| `frato-session/src/floor_walls.rs:38,69,105,182,193,214,249`; `floors.rs:263,311,371,516,573,589`; `stacking.rs:68,74,85,122,133,145,169,199` | Bearing, wall-derived outline and roof raising use raw faces/top; slab wall contacts do not generate joist spans or rebates. |
| `frato-session/src/floor_edge.rs:135,174,182,234,264,362`; `storeys.rs:87,126,136,169,248,277,321`; `storey_lap.rs:71,90,103,234`; `along.rs:161,315,351,358` | Follow raw levels/edges when changing storeys; find corners correctly and stop finishes at the right faces. Keep timber lap rules separate. |
| `frato-session/src/lifting.rs:186,223,293,319,406,411,558,601,653`; `storey_names.rs:162`; `walls.rs:1291`; `constructions/copying.rs:237` | Move/copy/storey lifting uses physical or raw slab datums as appropriate; leave finished storey labels intact. This is not crane lifting. |
| `frato-floor/src/plan.rs:382,413,450,492,571,647`; `build.rs:29,70,113,134`; `layers.rs:53,85,151,272,337,372,384,416,549` | Keep outline/holes checks, bypass joist layout, use exact clipped regions and no joist-dependent sheet joints for slabs. |
| `frato-floor/src/joists.rs:187,708,857,979`; `walls.rs:235,264,379`; `girders.rs:355`, `sides.rs:105,200`, `rim.rs:66`, `fringe.rs:223,549`, `division.rs:390,440` | Joist subdivisions, grid, splices, short bearings and wood-only trim run only on a joist floor. |
| `frato-session/src/floor_plan.rs:387,495,519,635,643,648,669,677,700,1181,1286`; `floor_rules.rs:256,271,336,366,423,451`; `floor_elements.rs:144,258,292,476,693,714`; `floor_girders.rs:142,372,540,815` | Read/build/list slabs without joist sizes or hanger calls; refuse joist frame, girder, division and joint edits on a slab. |
| `frato-session/src/floor_openings.rs:158,186`; `stair_room.rs:193,209,357,469`; `stairs.rs:510`; `railing_edge.rs:169,258,554`; `timberwalls.rs:854` | Reuse openings and geometric landings; choose floor by finish, calculate headroom to underside finish, cut in the floor's own orientation. |
| `frato-session/src/window_plan.rs:79`; `window_follow.rs:31,264,398`; `window_sheet.rs:61`; `frato-window/src/model.rs:399,416`; `sizes.rs:91` (same crate); `build.rs:149,270` | Window origin stays at the finished line; core gives rough reveal, sill and installation depth. No stud fixings in masonry. |
| `frato-session/src/closed.rs:25,110,122,161,259`; `rooms.rs:244,529,568,638,925,984`; `attics.rs:313`; `loads.rs:319` | Use actual wall/ceiling/floor boundaries, keep openings and finished levels for surveying; do not imply a new structural calculation. |
| `frato-session/src/dormers.rs:232,406,1038`; `detail_drawing.rs:265`; `detail_pictures.rs:185`; `drawings/on_wall.rs:156,177`; `drawings/views.rs:65` | Use a real core for shape, distinguish backing from structure, preserve timber-only dormer framing in the first scope. |
| `frato-session/src/ground_plan.rs:57,114`; `permit.rs:128`; `ground_plan/input.rs:265,280,551,587`; `ground_plan/measures.rs:26,66`; `permit/house.rs:172,295,331`; `permit/views.rs:594`; `plan_sheets/input.rs:117,164,301,702,766`; `plan_sheets/coverage.rs:138,319,512`; `frato-drawing/src/plan/filling.rs:201,245` | Hatches/continuity, distinct raw/finished chains, true holes and levels. Mark saved plans stale when the cut geometry changes; no fabrication sheets. |
| `frato-session/src/elements.rs:463,517,538,674,688,893`; `former_elements.rs:364,375`; `layer_slots.rs:167,194,203`; `recipe.rs:400,523,1025,1071`; `screw_wants.rs:141,320,394,417`; `element_screws.rs:392,670,701` | Follow and classify solid courses without adding them to timber elements, backing or automatic screw patterns; preserve legacy recovery. |
| `frato-session/src/u_value.rs:289,313,443,468,487,612`; `insulation_rooms.rs:94,327,420`; `insulation_list.rs:462` | No timber fraction on solid layers; use exact patches for insulation, separate ground and loft results, do not double count solid or fill volume. |
| `frato-session/src/lists.rs:601,826,1355,1420,1481`; `lifting_points.rs:1365,1769`; `exchange.rs:527,669,1121`; `frato-io-ifc/src/export.rs:412,429,802` | Summarize measured solid bodies, exclude from cutting/BTLx/crane, export whole walls/slabs and materials. |
| `frato-session/src/roofs.rs:628,930`; `roof_plan.rs:337,381,414`; `roof_layers.rs:181,227,314,487`; `roof_elements.rs:465,918,984,1781`; `roof_list.rs:224`; `frato-roof/src/layers.rs:363,432,605,989,1133`; `bearing.rs:67` (same crate) | Run cover and U-value without inventing framing; no member probes or coverage hints based on absent rafters. Keep the ceiling at the collar ties bends and roof openings. |
| `frato-session/src/doc.rs:295,376,379`; `frato-io-native/src/lib.rs:192`; `error.rs:195` (same crate); `frato-materials/src/lib.rs:55,80,122,829`; `frato-materials/src/own.rs:284,330,347,676,693`; `frato-session/src/materials.rs:59` | One v9 limit/read gate with the ceiling at the collar ties, preserve older saves; resolve material kinds and matching hatches. |
| `frato-ui/src/walls.rs:639,654,723`; `lists/walls.rs:14,710` (same crate); `frato-command/src/names.rs:79`; `frato-mcp/src/catalog.rs:184` | Expose the same choices as typed commands; slab opening labels use floor direction, not “joists.” No compulsory dialog or new key. |
| `frato-materials/src/heat.rs`, `pattern.rs`, `csv.rs`; `frato-session/src/gables.rs` | Ground Rse zero and downward flow already supported. Respect explicit lambda; old mineral rows retain their pattern. Mineral hatch family, not soft fill. |
| `frato-session/src/foot_battens.rs`, `constructions.rs`, `constructions/copying.rs`, `doc.rs`, `frato-timber/src/element.rs` | Raw slab top; no foot battens without frame. Preserve solid flag. |
| `frato-session/src/sheets.rs`, `boards.rs`, `element_list.rs`, `ifc_wholes.rs`, `frato-io-ifc/src/model.rs` | Filter before production and all-parts options; classify wall and slab wholes. |
| `frato-session/src/drawings/specs.rs`, `permit/asked.rs`, `frato-ui/src/texts.rs`, `input/words.rs` | Save only non-default faces in GroundAsk and Asked (German: Bezug fertig/roh); review floor terms. |
