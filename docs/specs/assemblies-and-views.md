# Assemblies, joined parts, saved views and construction aids

Rows 25, 26, 32 and 33 of the gap table in `workflows.md` (section 5), in our own words. Public sources are
those of `workflows.md` section 3.6 (containers, joined groups), 3.14 (visibility and saved views) and 2
(construction lines). All four live in `crates/frato-session` as document data: they are undone with the
model and saved in the file (`model.json`: `assemblies`, `views`, `aids`, each a list, left out when empty;
an item that cannot be read is dropped, an older file without the keys opens as before).

## 1. Assemblies

An assembly ("Baugruppe") is an object with a number (its id, small, the lowest free one is given out), a
name, a production number with a text before it (`prefix`), a comment, a flag `joined`, its elements and its child assemblies.

- An element belongs to at most one assembly. An assembly belongs to at most one other; at most four levels.
  At most 1000 assemblies.
- `assembly.create` takes the elements. Complete assemblies among them become children of the new one. An
  element that belongs to an assembly which is not completely among the chosen is refused with a message
  that names it: it has to leave first (`assembly.remove`). Nothing is taken away silently.
- `assembly.create_by` makes many in one go (`workflows.md`, 3.6), by the same rules and as one step; if one of them cannot
  be made, none is. By `group`, `subgroup` or `storey` the elements with the same text belong together, capitals and spaces
  at the ends aside, and the assembly is called like it; subgroups count within their group ("Bund 1 / links"). By `contact` belong together, also
  through others, two elements with a joint or fastener between them, and two whose finished bodies are no more than
  0.1 mm apart, each taken as the box along its own axes; they get no name, or `name` with a number, from the one with the
  lowest element on. Elements without the attribute, or that touch nothing, are left out and a note counts them. What is one
  assembly already stays, so the command can be given again after more timbers have come.
- Copying (`modify.copy`, `modify.divide`, `modify.mirror` with `copy`) gives each copy an assembly of its own
  for every outermost assembly whose elements were all copied: same name, comment and `joined`, no number,
  children copied with it. A mirror image is another hand, so its number is never taken over. Moving, turning
  and mirroring in place change nothing. Partly copied assemblies are not copied.
- Both pieces of a split part belong to its assembly. Deleting elements removes them from the assembly; an assembly with nothing left disappears, up the chain.
  Undo brings both back.
- `assembly.select` selects the whole: from elements it takes the assembly of each one, or the next one up if
  that is already selected, so that calling it again climbs one level.
- Equal assemblies: two assemblies are equal if they hold the same parts in the same relative places. A part
  is the same if it would get the same part number (`lists.md`: 0.1 mm and 0.01 degrees, name and material), if its
  group is the same. From which end a timber was drawn does not count: where the finished solid is the same after half a turn
  about its length, width or height, its axes may be turned like that (`symmetries` in `frato-lists`). The solid decides, not
  the box, so a timber with a bore at one end has no such turn. A panel has a main direction, from its first corner to the second: a
  square one that is turned by a quarter in its plane makes another assembly, although it is the same part. The check of the numbers has the same rule for the parts.
  The places have a tighter one of their own, below, so a part that lies more than 0.01 mm beside its place makes another
  assembly. Places are compared as one of the parts sees them, laid on each of its equals in the other assembly, so
  one that was moved, turned or laid down stays equal: a truss of the main house and the same one of the wing are one
  kind. The axes of each part must agree to 1e-6 and the origins to 0.01 mm. A mirrored assembly is not equal, unless
  turning alone brings it onto the other one as well. The nesting inside is not compared, only the elements.
- `assembly.number` numbers the kinds in order of their first assembly, from `start`. A number that all
  assemblies of a kind already have, that is at least `start` and that no earlier kind keeps, stays. Known numbers that
  change are named in one note, unless `prefix` asks for another text before them.
  The assemblies of elements of walls, floors and roofs have the number of the element, see `elements.md`; no other
  assembly gets one of these.
- Numbers of their own for some of them: with `name` (`*` for any text) only assemblies of that name are numbered; the
  others keep what they have, and nobody else gets it. `prefix` stands before the number, `B101`: at most ten
  characters, no digit at the end. Each prefix has its own row of numbers from `start`, so `B1` and `1` go together, and
  equal assemblies with different prefixes have different numbers. Without `prefix` each assembly keeps its own. One that gets another prefix begins anew.
  `assembly.edit prefix=""` takes it away. Elements have none, because they are counted together. The number is written with
  its prefix in the list, on sheets and in the window, and a view that filters by assembly looks for both together. A copy has the prefix and
  no number.
- `list.assemblies` (and `CommandHost::assembly_list`, a `Table`): one row per assembly, outermost first, each
  followed by those inside it. Columns: number, name, comment, level, parts, contents ("2x Stud; 1x Rail"),
  volume (m3), weight (kg). Volume is the exact net volume of the solids; weight needs a density for every
  material in the assembly, otherwise the cell is empty. Auxiliary elements are left out. The totals count
  the outermost assemblies only.

### Making assemblies alike

An assembly that is there several times is changed once, and `assembly.alike` makes the others like it (`workflows.md`,
3.6, "container block"). There is no lasting link: until the command is given the others stay as they are.

- `from` is a timber of the changed assembly that lies in it as before, `to` the same timber in each of the others. From
  the one to the other goes the way of all parts, turned as the timber lies; `end` as in `modify.transfer`.
- Without `to` all assemblies of the same name are meant (capitals aside). In each the timber is looked for that has the
  name, kind and measures of `from`. Refused if one of them has none, or if there are several in one assembly.
- The assembly is the one that holds the timber directly, with all assemblies inside it.
- All timbers of the others are replaced by copies, with new numbers of elements, and joints between them and to timbers
  outside are made as for `modify.copy`. A note counts the joints to timbers outside that are gone.
- What is its own stays with each: name, number, comment, joining and the place in an assembly above it. A copy whose
  source has the group, subgroup or storey of `from` gets that of the timber in its place.
- Refused: timbers without an assembly, two of one assembly, parts of walls, roofs and floors, and an assembly in which
  nothing else lies as in the changed one.
- One undo step for all.

## 2. Joined parts: one mechanism

The original keeps joined groups and containers apart. Here a joined group is an assembly with `joined`
set: one object, one place in the file, one rule for copying and deleting. `edit.join` makes an assembly
without name, number or comment; `assembly.edit` can switch the flag on any assembly. `edit.separate` ends
the joining of the outermost joined assembly each element is in: if that assembly has nothing of its own
(no name, number, comment) it is dissolved, otherwise only the flag goes.

While the switch is on (`edit.join_mode`, default on; a state of the session, not in the file, not undone),
`edit.select`, `modify.move`, `modify.copy`, `modify.rotate`, `modify.mirror` and `modify.divide` work on
everything that is joined to the elements they are given. Other commands (delete, attributes, joints,
length) always work on the elements named. With the switch off nothing is expanded.

## 3. Saved views

A saved view ("Ansicht") has a name (1 to 80 characters, compared without regard to case), and either
- `hidden`: the elements that were hidden when it was saved, or
- a filter: `name`, `group`, `storey`, `material` or `assembly` and a text; shown are the elements whose value equals
  the text (case and spaces at the ends ignored). For `assembly` the text is the name or the number of the
  assembly the element is in or of any assembly above it, or
- a filter of several attributes: `all` or `any` and conditions like `storey=1; material=C24` (up to 20, the German words for the
  attributes count as well). With `all` every attribute that is named has to fit, and one that is named more than once has one of
  these values: `storey=1; storey=2; material=C24` is the C24 of two storeys. With `any` one condition is enough. Kept is one word for
  each attribute, so the drawing does not depend on the language. Source: `workflows.md` 3.14; the form is ours.

It also keeps `scene`, a JSON object of the application (camera, display mode, work plane) at most 64 KiB,
which the session never reads. `view.save` replaces a view of the same name (200 views at most).
`view.restore` sets what is hidden, as `edit.show` does (it has its own history, it is no step of undo and
no unsaved change) and answers `{name, mode, scene}`; the application applies the scene. A filter is worked out
anew at each restore, so new elements that match are shown. Deleted elements drop out of a view of hidden ones.

`view.restore` has a `mode`: `replace` (default) as above; `add` shows what the view shows besides what is visible
already and leaves the camera alone (`scene` in the answer is null); `camera` changes nothing that is hidden and only
answers the scene, of which the application takes the camera and leaves display, work plane and section alone; it is refused for a view that has none. The list of views has a button for each of them.

`keep=chosen` leaves those chosen parts visible that are visible before a `replace`, and a note counts those the view would have hidden. They are guests of the view: `sheet.plan`, `drawing.new`, `sheet.view` and lists with `parts=visible` go without them unless they are named, and the file has them as hidden. `edit.show` with `show`, `isolate` or `all` and `view.save` by `hidden` make them belong. The
default is `none`: lists, plans, files and agents mean the view as it was kept. The window says `chosen` for a click and for
a typed line, except for the view that it shows already, as long as the same parts are visible as after that click. Saving over a view tells how many visible parts did not belong to it, how many fall out, and that a filter is gone.

`view.save_each` makes a filter view for every value of `by` that the elements have: `storey` (default), `group`,
`name`, `material` or `assembly` (the names of the outermost assemblies). Values that differ only in case or in
spaces at the ends are one, and elements without a value count for nothing. Each view is called like its value, cut to
80 characters. A view that has the name already stays as it is, and if it shows something else, a note names it. The
answer is `{views}`, the names of the new ones. It is refused if no element has a value, if all the views are there
already, and if there would be more than 200. One step of undo takes them all away.
Source: workflows, section 3.14; what happens to names that are taken is ours.

The ids `view.top`, `view.front` and the like belong to the application (`crates/fratocad/src/views.rs`).

### The views below the model

As soon as the drawing has a saved view, a row between the model and what lies below it has a tab for each, in the order of the
list. Source: `workflows.md` 2.1 and 2.8 (scene tabs); the form is ours.

- A click goes to the view, as `view.restore` does. The one that was restored or saved last is marked, also after the camera has
  moved on: another click on it goes back there. A view that is saved by a property is marked only once it is restored, because
  saving it hides nothing.
- A right click offers another name (`view.rename`), saving it as it is now, and deleting.
- Long names are cut and stand in full in the hint. Tabs that have no room are counted by the last one (`+ 4`), which opens the list
  of the views.
- Without saved views there is no row, nor if the area of the model is too low to give some of it away. A setting takes the row
  away for good.

## 4. Construction aids

Lines (through two points, `endless` or only between them), points, rectangles (corner, next corner, width
across, in the plane with the normal `up`, default Z) and building grids. A grid has axes A, B, C... across X
at the given distances and 1, 2, 3... across Y; its distances are a text such as `6000; 2*4500` (semicolon
list, `n*d` for n times d, decimal point or comma, at most 100 per direction), the first axis is at
`origin`, and the axes run `overhang` beyond the outer ones. At most 2000 aids, a grid counts as one.

`aid.timber` makes beams along an aid, as ordinary timbers that keep no link to it: one between the two points of
a line (also of an endless one), four along the sides of a rectangle, one on each axis of a grid that `axes` names.
The names are separated by spaces, commas or semicolons, `A-D` stands for all from A to D, capitals do not matter,
and an axis named twice counts once. On a grid axis the beam reaches from the first axis across it to the last; the
`overhang` only serves the names. `line` says where in the section the line runs: in its `middle`, or in the middle
of the `top` or `bottom` side. The height side faces as in `beam.create`: up or towards `up`, for a post along Y.
Beams that cross or meet at a corner go through each other until a joint is made. A point is refused, and so are
`axes` for what is no grid. `delete_aid` deletes the aid in the same step. Source: feature inventory, section 2.2,
"Beam from axis"; axes, sides and refusals are ours.

Aids are in `Scene.aids` (a grid gives one `SceneAid` with kind `GridAxis` and the axis name per axis) and in
`CommandHost::aids`. They are never elements: not in lists, not in exports, not part of joints.

### Dimensions

`aid.dimension` keeps a measured distance in the drawing (row 42 of `workflows.md`, section 3.12: dimensions in 3D).
It counts as an aid: undone, saved, listed and deleted like one, never an element. `aid.clear` leaves the dimensions,
as they belong to the parts and not to the drawing up.

- `points`: 2 to 100 points; more than two make a chain. The order does not matter: they are put in order along the
  direction, and points in the same place of it (within 0.1 mm) count once. At least two places have to be left.
- `along`: `straight` (default, from the first to the last point), or the `x`, `y` or `z` of the world. Only the
  distance in this direction counts.
- `through`: a point that the line of the dimension goes through. From each measured point a thin line leads square
  to the direction to it.
- `show`: `each` distance (default), the `running` sum from the first point, written at the end of each piece, or
  `both`.

**Tied to the parts.** For each point, in this order:

1. A corner or an end of a finished timber or steel member, including wood added by a joint.
2. A grid line within 1 mm. The point stays at the given coordinates, even if the grid goes.
3. A sheet or another place on or inside a part, including an edge, face or axis.

Allow 1 mm when choosing a hold, including for points read back from rounded coordinates. Keep the
exact offset, never snap a number to the part. Hidden parts, holes and air beyond the finished body
do not count. Prefer the nearest real corner or end in the first group. In the last group prefer a
sheet corner, then the nearer box corner. Break ties by part number. Where a part and the grid meet,
the answer says for each such point whether it follows the part or stays put. A point on neither stays put.

A corner (also of a sheet) or an end follows the part through a change in size or cut. Other points on the
part follow a move or turn only if the finished shape in its own frame stays the same. When only the
section of a straight timber or steel bar changes, keep the station and follow the finished sides in
width and height, keeping the middle or the distance to the nearer side unless a cut or joint takes
that place away. A joint elsewhere may change size with the section. If a point no longer fits, keep
its world position and measure from the nearer side afresh on the next change (25 mm from the left
at widths 60, 20, 60 becomes 5 mm from the left at both later widths).
For other changes keep the old world position, tied there if the part still reaches it.
Compare before and after the whole command,
not at an intermediate cut. A reflection in place reflects the measured points; a copy leaves them alone.
Direction and line turn with the first tied part. A dimension is seen only while all its parts are.

Dividing a member (also at a door) or joining pieces is not stretching the piece that keeps the
number. Keep the measured stations. Likewise when a wall, floor or roof lays out members anew:
compare their places in the drawing, not distances from the new start of the construction. Follow
a common move or turn of the whole unit, or a timber stretched along its line from a fixed end.
If the number is reused at another place without such a motion, treat it as a replacement.

When a part goes or is replaced, keep the point where it was. Choose a visible hold there in the
order above, otherwise leave it free. Say once which dimension lost its hold. Only when every
point was tied to a deleted part does the dimension go too; report that instead. A free point
keeps the chain alive. Opening a drawing does not reinterpret or correct saved measurements.
The same saved places are used; the rule applies to subsequent edits.

In the scene they are `Scene.dimensions`, one entry with its pieces for each dimension, not `Scene.aids`: nothing
snaps to them. In `CommandHost::aids` the kind is `dimension`, and the points are those on its line.

## What the application does

Draws and snaps to `Scene.aids`; shows `CommandHost::assemblies`, `saved_views` and `aids`; keeps its camera
in the `scene` of `view.save` and applies the `scene` of `view.restore`; routes the ids `assembly.*`, `aid.*`
and `edit.join*` to groups of tools; shows the state of `Session::join_mode`.
