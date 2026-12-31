# Plans under the model

Status: first version (2026-12-22). Reader: `dxf-import.md`. Code: `frato-session` (`plans.rs`, `plan_data.rs`), the aid colour
`AidColor::Layer` in `frato-viewport`, the wiring in `fratocad/src/scene.rs`.

## What it is for

A carpenter gets the architect's plan as DXF, lays it under the model, snaps to its lines and draws beams, plates and panels
on it. The plan is a drawing aid: it is never in a part list, an export or a check.

## Public sources

Only what `dxf-import.md` names. The placement (a plane, a shift and a turn in it) is ordinary plane geometry. Nothing was
taken from another product.

## Commands

| Command | Does |
|---|---|
| `file.import_dxf` | Reads the file with `frato-io-dxf` and adds a plan. `path`; `unit` (`auto`, `mm`, `cm`, `dm`, `m`, `in`, `ft`); `origin` (`auto`, `keep`, see "Where it lies"); `layers` (names with `;`, none: all that are switched on); `hidden` (also switched-off layers); `texts` (default on); `height` (Z of the plan, default 0, any sign); `plane` (`ground`, `wall`); `plane_origin`, `plane_x`, `plane_y` (for `wall`: the plan's x and y axes in the plane, made unit vectors at right angles, y keeps its side); `name` (default the file name); `encoding`; `curve_tolerance` (mm, default 0.5). `height` is read for the ground only, the `plane_*` keys for a wall only. Answers `plan`, `unit`, `width` (mm), `layers`, `chains`, `points`, `texts`, `offset`, `place`, `shift`. |
| `file.import_cadwork` with a `.2d` | Adds a cadwork 2D plan (`cadwork-2d-file.md`) on the ground at height 0. Each view is a layer; only the first with lines is switched on, passing over one that is larger than 1 km in true size (a logo or picture with an odd scale). Answers as `file.import_dxf`. |
| `file.open` with a `.dxf` or `.2d` | A new drawing with the plan on the ground at height 0, all as the file proposes. Unsaved changes are refused as for any opening; the drawing has no file name. |
| `plan.move` | `from`, `to` (world points), `turn` (radians, default 0): the plan's point under `from` goes to `to` and the plan turns about `to`. Only inside the plan's plane: the part of `to` along the normal is dropped, the height stays. |
| `plan.edit` | `visible`, `layers` (names shown, `*` all; the others are switched off), `height` (Z of the plan's origin), `name`. At least one. |
| `plan.delete` | Takes the plan out. |
| `plan.outline` | A panel from a closed outline: `layer` (none: all shown layers), `at` (a point inside; the smallest closed outline around it, else the largest of those that lie in no other), `thickness` (18), `join_tolerance` (mm, 1; lines whose ends lie that close are joined), `name`, `material`. The outlines that lie directly inside it are its holes. The panel is made by `panel.outline`, so the points are checked as there. Answers `element`, `plan`, `holes`, `area` (net, mm2). |

`plan` is optional when there is one plan, and must be given when there are several. All commands are one undo step.
`CommandHost::plans()` lists the plans: id, name, plane, shift, turn, extent (in the plane, shift and turn included),
layers with colour, shown mark and number of chains.

## What is kept of the file

Per layer and colour (the colour of an element after "by layer" and "by block" are resolved): chains of points, each open or
closed, and texts with position, height, rotation and content. Curves are cut into chords at the given accuracy (0.5 mm),
so snapping to the centre of a circle is not possible; ends and corners are. Hatches give their boundary loops, dimensions
their lines and text, as the reader delivers them. Points, solids and everything the reader leaves out are not there.
Z is dropped: a plan is flat in its own plane. Coordinates are rounded to 0.01 mm and must lie within 21 km of the plan's
origin, further points are left out and counted. Every note of the reader is given back, with one added about the unit.

Limits: 12 million points in a plan, 24 million in a drawing, 16 plans, 100 000 texts of at most 500 characters, 65 535
groups (more colours are drawn in the last group).

### Where it lies

The coordinates of a plan often have nothing to do with those of the drawing: a survey plan lies thousands of kilometres out,
and the views of a cadwork plan are where their sheet has room for them, times their scale. So a plan on the ground goes, unless
`origin` is `keep`:

1. where its file has it (`place`: `file`), if it is a DXF plan that lies no further than 10 m from the visible parts, or that
   lies within 100 m of the origin in a drawing without parts;
2. a DXF plan from far out: moved like an earlier plan from far out, if it then lies no further than 10 m from the parts, or
   from that plan if there are no parts (`plan`). So the storeys of one survey fit together, also if the first was moved;
3. in a drawing with parts: to the right of them (`beside`), 2 m away, its lower edge at theirs;
4. otherwise to the origin (`origin`), its corner within the first metre.

The box of the plan is that of its shown layers without the one point in two hundred furthest out on each side, because many
plans have a stray stroke kilometres away. When a plan was moved, the first note says so in one sentence, with how far off it was
and that `plan.move` brings it to its place and undoing takes it out. A plan in a wall plane lies where the plane says; it and
one with `origin` `keep` have the `place` `given`.

The old place is not lost. `offset` in the answer is what was taken off the coordinates of the file, `shift` what was added in the
plane: a point of the file lies at `file - offset + shift` until the plan is moved or turned. The drawing keeps both for each
plan, the offset for each layer, as the views of a cadwork plan have offsets of their own.

### The unit

If the reader is not sure of the unit (the file says none, or something that cannot be believed, or the chosen unit gives
an unusual size), one note says what was taken and what the other choices give: "Unit taken: metres, the plan is 12.0 m
wide. With another unit it would be millimetres: 12 mm wide; centimetres: 120 mm wide. If that is wrong, read the file again
with the unit given." Nothing is asked: a command never opens a dialog.

## In the document and in the file

`Doc.plans` holds a list of `Arc<PlanItem>`; a `PlanItem` has the placement, name, visible mark, layers switched off and an
`Arc<PlanData>` with the points. An edit makes a new item with the same data: moving a plan of 20 MB costs as much as moving a
beam, and an undo step stores nothing but the pointers. Two plans compare equal if their data have the same content hash.

`model.json` has `plans`: a list with `id`, `name`, `visible`, `origin`, `x`, `y`, `shift`, `turn`, `hidden` (layer
numbers) and, if anything was taken off the coordinates of the file, `offsets` (x and y in millimetres for each layer). The points are the archive entry `plans/<id>.bin`, deflated with the archive's own method:

```
"FRPL" version(2; version 1, without the anchor of a text, is still read)
layers:  count, then name (length, UTF-8), colour (3 bytes)
groups:  count, then layer, colour (3 bytes), chains; a chain: (points << 1 | closed), then x and y of each
         point as the zigzag varint of the difference to the previous point of the group (units of 0.01 mm)
texts:   count, then layer, x, y (zigzag), height (units), rotation (f64 little endian), anchor (1 byte, 0 to 11: row * 3 +
         column, rows baseline, bottom, middle, top; columns left, centre, right), content
```

On reading, every count is checked against the bytes that are left and against the limits, the whole entry must be used up,
and a damaged entry costs only its plan: the drawing opens and a note says which plan is missing. Entries of plans that
`model.json` does not name are dropped; other unknown entries are kept as before. The encoded bytes are made once per plan.

## Shown and snapped

`Scene::plans` has, for each plan that is switched on, one `ScenePlanGroup` per layer and colour (layers that are switched off
left out): the chains in world coordinates, behind an `Arc` that is made once for a placement and is the same object in
every scene until the plan changes. The window gives each group to the viewport as one `AidShape::Plan` with `locked`
(snap points, not pickable) under the id `ScenePlanGroup::aid`; the viewport's aid index finds the corners and middles of
the chains. Colours are `AidColor::Layer`: white and black (the usual defaults) become the plan colour of the theme, other
colours are made lighter on the dark theme and darker on the light one until they have a brightness of 0.55 or more
(dark) or 0.40 or less (light) with their hue kept.

Texts are in `ScenePlan::texts`: one `ScenePlanTextGroup` for each layer that has texts and is switched on, with the colour of the
layer, the texts behind an `Arc` that is made once for a placement (like the lines), and the id `aid` (from 2^41 on). The window
gives each group to the viewport as one `AidShape::Texts`, `locked`, colour `AidColor::Layer`; switching a layer off takes its
texts away with its lines. A text (`frato_geom::PlaneText`) has its place, the direction of the line of letters, the direction up
in the plane (the plane's normal crossed with the direction, so a plan on a wall stands upright on the wall), the height of a
capital letter and which point of the text stands at the place (left, centre or right; bottom, middle or top; baseline counts as
bottom). The viewport draws them as it draws other lettering (see `viewport.md`). The colour of a text is that of its layer, not
its own colour in the file. `--plan FILE [--plan-height MM]` of the program lays a plan under the model at the start.

In the window the plans stand in the tab of the aids, each with its layers. The eye in a row switches the plan or the
layer (also with the space bar), a click on the row brings its name and height and what can be done with all
layers, Enter moves the view there. The tools stand beside the import in the working area Exchange. A drawing that
holds nothing but plans is shown from above when it opens; the next one with timbers is shown in space again. The view
fits to a drawing of plans without stray strokes that make it more than four times as large. Beside parts, only what lies
around them counts, as far as they are long, so that a plan never makes the model a dot.

## Open points

- Hatches are outlines only; no line weights, no line types.
- A DXF file is read again from its path for each import; the plan does not remember its source file.
- Curves are chords; a circle is a polygon, so there is no snap to its centre.
- A plan far from its origin (more than 21 km) loses points; this is meant for building plans.
- Moving by dragging the plan in the window and rotating by two points are not built; `plan.move` takes the points.
