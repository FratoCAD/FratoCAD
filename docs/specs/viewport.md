# The 3D view: section, aids, small parts, notes

What the view offers beyond turning, picking and lasso. How it is built and handled otherwise is in
`docs/viewport.md`. The behaviour is our own; what a carpenter needs comes from
`docs/specs/workflows.md` and `docs/specs/feature-inventory.md` 2.14 and 2.15.

The view knows no timber and no commands. The window puts everything into the `Scene`, and whatever
is in the scene shows in the window and in every picture made without one.

## Edges

- Three strengths: the outline of a part, an edge between two faces that are both seen (thinner and
  lighter), and in the see-through modes an edge at the back (lightest). The outline of a cut face is the
  strongest line of all.
- An edge gets thinner and lighter as the face beside it gets narrower on the screen, down to nothing.
  A small part far away keeps its colour and does not become a dark lump. On paper two fifths and in the
  wireframes three fifths of the strength stay, because nothing else shows the part there.
- What lies behind a face leaves no trace on it, also when the two touch. The strip of an edge lies in the
  plane of the face beside it, but never nearer to the eye than that face itself: an edge that runs away from
  the eye is a few pixels long, and the plane of a face seen nearly from its edge would soon come metres nearer.
- A line where the kernel has divided a flat face or closed a round one is not drawn. It can still be
  snapped to.
- Round faces have an outline in every mode with edges. The colour of an edge is that of the theme with a
  small share of the colour of the part.

## Light and shade

- Three lights: the sky from above, a little light back from the ground, and a lamp from above on the
  left. A weak lamp on the right keeps the darker walls readable. The lamps turn with the view about the
  vertical, so of two walls at a corner the left one is always the brighter one and the top is brighter
  than both, from every side and in both themes. They do not follow when the view tilts.
- **Darker corners** (`Shading::contact`): where parts meet or stand close together, less light arrives.
  It counts what stands up to 380 mm around a place; near by the reach shrinks with the picture. What
  stands farther in front throws nothing on what is behind it, and an open face keeps its colour.
- **Shadow on the ground** (`Shading::ground`): soft, straight below the model, dark where a part touches
  the ground and wider and lighter under what is above it (nothing is left of it from about 4 m). It lies
  at the height 0, or at the lowest point of the model if that is deeper. From below it is not drawn.
  Ghosts, hidden parts, small parts and what the section takes away throw none.
- Both can be switched off, each for itself (`ViewportState::shading`, `Renderer::set_shading`, in the
  application the command `view.look`, see `settings.md`), and are left out where only lines are shown. Cut
  faces keep their plain colour. Lines, aids and notes are never shaded.

## What things are made of

A face shows what the part is made of (`SceneItem::material`, a `Pattern` of `frato-materials`), by a pattern that is
computed and never comes from an image:

| Material | What one sees |
|---|---|
| `Plain` | one colour: metal, glass, all small parts |
| `Timber` | grain along the timber, on the ends the rings of the trunk |
| `Glued` | the same in boards of 40 mm one above the other, each from a tree of its own |
| `Planks` | the same in boards of 140 mm side by side |
| `Strands` | flat strands crosswise, as on OSB, on the two large faces |
| `Board` | a fine speckle without a direction: MDF, and sheets of which nothing more is known |
| `Wool` | mineral wool, cellulose: soft fibres in lying, wavy layers, closer together at the narrow sides |
| `Felt` | wood fibre, wood wool: short fibres that cross each other, denser |
| `Beads` | EPS: beads of 6 mm |
| `Foam` | XPS, PUR: fine and even |
| `Brick` | courses of bricks 240 x 115 x 71 mm with light joints of 10 and 12 mm, every second course shifted by half a brick |
| `SandLime` | calcium silicate: courses of blocks 498 x 240 x 238 mm, bed joint 12 mm, upright joints closed |
| `Aerated` | aerated concrete: courses of blocks 624 x 249 mm as deep as the wall, joints up to 3 mm |
| `Veneer` | plywood, LVL: wide flames of peeled veneer on the face, plies of 3 mm at the narrow sides |
| `Chips` | chipboard: chips of 5 mm |
| `Cross` | cross-laminated and three-layer panels: boards of 140 mm on the face; at the edge an odd number of layers of about 30 mm, by turns along and across |
| `Concrete` | soft clouds and a few pores |
| `Plaster` | plaster, screed: grains of sand |
| `Gravel` | loose fill: stones of 26 mm |
| `Gypsum` | gypsum boards: nearly smooth paper, a grainy core at the edge |

- The pattern goes through the body like wood does. The heart of the trunk runs along the X axis of the
  part's frame, in the timber or beside it, a little bent. So the grain follows the timber and not the face,
  goes on around an edge, and a slanting cut shows long rings. Sheets are thin along Z.
- Every part has a trunk of its own and keeps it when it is moved, turned or cut. Timbers of one material
  differ a little in colour, by at most 6 percent at full strength.
- **Which pattern a material has** is decided in one place, `Materials::look`, and is written into no file; the row keeps
  one of the six grains (`materials.md`). Where the row says `board` or `plain`, the shipped row of the name decides, then
  the kind (insulation is wool, mineral is concrete, gypsum is gypsum), then the grain. The shipped row does not count
  if the row has another kind: a glazed tile is no brick wall. So old drawings have the finer patterns, too. `timber`,
  `glued`, `planks` and `strands` stay as somebody chose them. Two exceptions: chipboard never has the strands of OSB, and the shipped
  solid wood panel shows its layers as long as nobody has changed its row.
- **How it lies.** All but plain colour, timber, glued timber and boards go by the shape of the body: they are thin along its shortest side, run along the X
  axis of the part and lie one above the other along the third. In walls that is up.
- **Courses lie level in the wall as it stands.** They lie one above the other along that axis of the part that stands
  steepest, and begin at the origin of the part. If the part is a sheet (its shortest side less than a quarter of the next),
  that side never counts: a wall that lies flat keeps its courses, and paving shows stones in a bond. A part that
  is tipped changes its courses where another axis becomes the steepest, at about 45 degrees; moved, turned about the
  plumb line or cut it keeps them. The narrow sides show the same stones: heads at the end of a wall.
- The stones have public standard sizes: the normal format of DIN 4172, twelve courses to the metre, the format 16 DF
  of calcium silicate and the usual block of aerated concrete, as the public product tables of the makers of calcium
  silicate and aerated concrete list them.
- Lengths in a pattern are real ones: a ring is about 5.6 mm wide, a strand 24 mm. What would be finer than a
  pixel fades to the mean colour before that. So nothing flickers or swims far away, and a part keeps its
  colour from near to far; only the ends of a timber are a little darker than its sides. Courses, layers of wool and the clouds of concrete are
  large enough to be seen when a whole house fills the window.
- If the graphics card cannot take the patterns, every part has one colour, and the model is still seen. Direct3D 12 says
  so at once, and the window goes on without them. With Vulkan, or when a driver crashes, the window is lost, and
  the next start knows it from a note:
  - Before the first picture the window writes `patterns-tried-vulkan.json` or `patterns-tried-dx12.json` into the folder of
    the notes about crashes: version of the program, card, driver and interface. After ten pictures of the model, once
    the card has finished them, or when the window is closed before that, it takes the file away.
  - If a start finds such a note of the same version, card, driver and interface, it draws without the patterns and leaves the note.
    It says so once, and how to try again. Pictures for agents and for the catalogue follow the window.
  - `settings.graphics` takes the notes away, also when the same interface is chosen; a new version or driver counts as new.
  - A window holds its note locked. One that another window holds is no failure: the second window draws the patterns
    and notes nothing. If the folder cannot be written to, all is as if there were no notes.
  - `--mcp` and `--picture` write no note and read none.
- The strength (`Shading::grain`) goes from 0 to 100 percent, 50 to begin with. At 0 every part has one
  colour. Edges, the selection, highlights and the shade lie over the pattern. There is none where
  only lines or plain colours are shown, on faces made by the section, and on ghosts.
- The application finds the material and the colour by its name in the list of materials. An unknown name and none count as wood, an unknown one in one of four
  tones, always the same. Wood that is at least 300 mm wide and eight times as wide as thick is shown as
  boards side by side.

## Faces that lie in each other

A hull lies over what it holds, a board over the timber it is let into, a sheet over a sheet that was
drawn twice. Where such faces share a plane and look the same way, one part owns the whole of what they
share, so there are no patches, and it stays the owner while the view turns:

- the selected part before those that are not selected,
- then the smaller part, by the volume of the box around it; the larger one can still be told from the
  rest of it,
- then the part with the greater id.

Two faces share a plane up to a distance of 0.01 mm. What lies before another face by more than that,
if only by the thickness of a foil, stays before it at every distance. If parts lie before each other in
a ring, the shared faces count first.

The owner is seen because its faces are drawn a fortieth of a pixel nearer for each part that it goes before.
On a face seen nearly from its edge that is much depth, more than a sheet is thick, so the side of a stud came
through the sheet before it as thin lines, other ones at each size of the window. Everything in a plane steeper than
45 degrees therefore steps back by one amount that is the same for all of it: the order among those faces stays,
and none of them comes before what really lies in front.

The owner is also what the pointer picks. In the section, bodies that lie in each other share the cut
plane and follow the same rule, and a small part is seen before the element it sits in. Only parts that
are shown count, so hiding the owner gives the face to the next one.

## Axes

About one man in twelve sees red and green alike, so no axis is told by its colour alone.

- **Letters.** X, Y and Z stand at the cross in the corner, at the ends of the axes in the origin 0;0;0, and at the pointer while a
  point is held to an axis (`x` was typed, or the pointer is caught by an axis or its parallel). The letters in the origin go behind
  a solid like the lines do; where the end of an axis is outside the picture, its letter stands beside it at the edge. The line on which a
  point is held and the dashed line to the point have the colour of that axis in every view. The letter at the pointer stands beyond the
  point and beside the line, away from the measure.
- **Colours** (`Theme::with_axes`, command `view.axis_colours`): red, green, blue, which is the usual set; green, yellow, blue; or
  three of one's own. The second set differs in brightness as well as in hue. Every colour has a contrast of at least 3 : 1 to the
  ground of the window; one that has less gets darker on a light ground and lighter on a dark one and keeps its hue.
  Pictures made without a window (agents, catalogue) always have the usual set.
- **Axes of the chosen part** (`PartAxes`, command `view.part_axes`): three thin dashed arrows with L, B and H, in English L, W and H, the
  letters that moving, stretching and mirroring take (`commands.md`). L is yellow, B blue and H green in every set. They begin at the
  start of the part in the middle of its section and are at most 46 points long at every distance, also toward the viewer. A letter that would lie on another one goes further out.
  - They are shown for one part, and for several if length, width and height of all of them run on parallel lines (up to 0.1 degrees), also
    if one is turned by 180 degrees. Then they stand once, at the part that `l`, `b` and `h` mean.
  - An arrow that points at the viewer is left out. There are none if the start is outside the picture or cut away by the section,
    on paper, and while a point is asked for with the pointer within 75 points of the start. Snap marks lie over them.

## Selected parts behind others

A selected part that others hide shows its outline there, thin and in the colour of the selection, without
filling. Whoever chooses a stud from the list sees where it stands. This ends above 24 selected parts,
where nobody could tell the outlines apart, and it is not done for what is under the pointer, on paper
and in wireframe.

## Section

- A point and a normal; the side the normal points to is taken away. With a depth a slab is left.
  It moves along its normal (`moved`) and turns over (`turned`).
- `view.section_axis` (`gridsection`, `achsschnitt`): upright through an axis of a building grid, by its name; the side
  towards the viewer goes. `depth` makes a slab of it. `aid` says which grid is meant; if several have the axis and
  none is said, the command is refused with their numbers.
- `view.section_slab` (`slab`, `scheibe`): leaves `depth` (default 1000) behind the plane, or with `whole` everything.
  Without a section it first makes the one of `view.section`. Moving and turning keep the slab.
- Cut faces are filled and drawn with the pattern of their material, see "Cut faces". Small parts are filled
  with a darker shade of their own colour and have no pattern.
- A face that is flush with the plane is not a cut face. A mesh with a gap loses a strip of the
  filling. Above 4,000 crossing lines a body gets the outline only.
- What is taken away cannot be picked, hovered, caught by a lasso or snapped to. A cut face belongs
  to its element (`FRONT_CUT`, `BACK_CUT` instead of a face number) and can carry a work plane. The
  points where the plane cuts through edges are snap points.
- The section also cuts aids. Notes go when their place is gone.

### A box around the selection

`view.section_box` (`schnittkasten` / `sectionbox`) leaves only what lies in a box around the selected timbers: a joint with its
surroundings, one room, one truss in a finished house. Source: `feature-inventory.md`, "Clipping/section box"; the form is ours.

- The box stands square to the axes of the drawing. It is as large as the selection and `margin` larger on each side (200 mm unless
  given; negative ones cut into the parts). Without a selection it is as large as all that can be seen, which with a negative
  `margin` still shows the inside.
- It is a section with six planes: cut faces, picking, snapping and aids follow the rules above, and each side has a face number of
  its own. What the box takes away is not hidden: it stays in lists and sheets. Only the sheet of the view (`sheet.view`) is cut
  like the window, see `commands.md`, "The view on a sheet".
- Its front is the side that looks at the viewer most when the box is made. Moving the section moves this side alone and leaves the
  others, so that one opens the box step by step; it stops 1 mm before the back. Turning it over makes the back the front.
- `ungeschnitten` takes it away. A box is saved with a view like every section.
- It cannot be combined with a section or a slab: the last one counts. A box without room inside is refused.

## Cut faces

A cut face shows what was cut, by a tone and by a pattern. Which pattern a material has is decided in one place for
the view and the sheets: `Materials::look` gives a `Filling`, from the kind of the row in the list of materials
(`materials.md`, section 1). The patterns follow the usage of building and joinery drawings: end grain slanting,
long grain along the fibres, sheets square to their faces, insulation a wave. How they are drawn is our own.

| `Filling` | Kinds of material | Pattern in the view |
|---|---|---|
| `Timber` | `solid`, names that no list has | cut across the grain: slanting lines that bend like the rings of a trunk; cut along it: lines along the grain, every second one broken |
| `Glued` | `glued` | the same in lamellas: across, the lines slant the other way from lamella to lamella; the joints between them are stronger lines. A lamella is as near to 40 mm as the height allows with equal ones, as on the outer faces |
| `Sheet` | `sheet` | short lines from face to face, nearly square to them |
| `Gypsum` | `gypsum` | dots |
| `Insulation` | `insulation` | a wave from face to face |
| `Mineral` | `mineral` | slanting lines, a full and a broken one in turn |
| `Metal` | `steel` | slanting lines in pairs; thin: filled dark |
| `Glass` | `glass` | groups of three short strokes with much room between them |
| `Covering` | `covering` | lines crossing each other |
| `Membrane` | `membrane`, names such as foil, vapour barrier | filled dark |
| `Other` | `other` | plain slanting lines |

- **Tone.** The fill is a light shade of the material's colour, the lines a dark one. So the lines can be seen on
  every colour, and the outline stays the strongest line.
- **Across or along.** Wood counts as cut across if its grain (the X axis of the part) stands within 60 degrees of
  square to the plane. All others are layers: thin along the shortest side of the part. Where the plane runs
  nearly in the layer (within 30 degrees), a sheet has slanting lines and insulation rows of waves.
- **Side by side.** Two bodies of one material are told apart: lines slant to the left or to the right by the
  number of the part, and the fill is a trace lighter or darker.
- **Still.** A pattern lies fixed in the body and does not move when the view or the section does. Its density
  follows the zoom in steps of two; from step to step every second line fades. Where a face is seen so flat that
  lines would run together, they fade away.
- **Thin.** What is narrower than 4 points on the screen has no pattern, from 8 points on it has all of it, and in
  between it fades in. Metal is filled dark up to 6 points and has its lines from 12 points on. The width is
  that of the rectangle with the same area and girth, so a steel angle counts as thin as its legs.
- Selection and highlights tint the fill, ghosts are seen through, and there is no pattern in wireframe. Without hidden lines
  the fill is the ground of the window and the lines have the colour of the part.

## Snapping

The order of the kinds stands in `snapping.rs`. `PointInput::snap_kinds` switches kinds off; the next one in the
order then takes the place, also for the point of a click on an element (`PickReport::snap`).

The origin 0;0;0 is a point like a corner, with its own mark, and hidden by what lies in front of it. A corner at the same place goes before
it. It has the switch of the main axes. The field of the command bar names it while the pointer has it.

With `PointInput::measures` the place on the lock is a measure: only a certain point (`SnapKind::is_point`) is carried over to the line, else the
place nearest to the ray of the pointer counts, in whole millimetres. `ResolvedPoint::is_blind` says that the view looks along the line.

The centre of a face is that of its area as it is, with notches and holes, so it can lie beside an L-shaped face or in a hole. It
is offered while the pointer is on that face, and not where the section has taken it away. The switch for the middles has both.

## Aids

Line, endless line, point, polyline, grid axis with its name in a bubble, and a plan: many lines
under one id, meant for one layer of a DXF file. Solid, dashed or dash-dotted; colours from the theme.

- Solids hide them. A locked aid gives snap points but cannot be picked, as a plan under the drawing.
- Texts of a plan (`AidShape::Texts`, in the plane of the plan) are drawn with the letters of the view. A text keeps its
  height in the world, so it grows and shrinks with the zoom, turns with its plane and is mirrored when seen from behind. It is
  left out when the letters would be smaller than 5 pixels on the screen (the mean of their height and their length per
  height), when its place is outside the picture by more than its length, behind the eye or cut away by the section; at most
  2500 are drawn in a picture, in the order of the list. Letters are made in sizes in steps of 19 per cent and are scaled the
  last bit, so the font image stays small while the view zooms. A text is hidden by a solid as a whole, judged at its place:
  the depth of the place stands for all of its letters. Texts give no snap points and cannot be picked.
- Snap points: ends and corners, middles, crossings with each other and with edges of elements, the
  foot of the perpendicular from the reference point, any point on the line.

## Small parts

Bolts, screws, washers: one mesh, many frames. Each has an id of its own and names its owner, an
element or a joint. All can be switched off together. They give no snap points, and a lasso leaves
them out.

## Colours, ghosts, notes

- Highlights beside the selection: *finding* and *partner*. The selection covers them, and so does
  the element under the pointer.
- A ghost is seen through. It cannot be picked, caught or snapped to and hides nothing.
- A marker is a number or sign above its place, a dimension a line with arrows and text. Both keep
  their size on the screen and stand before all solids. A dimension seen from its end is left out.

## Ways to show the model

Four ways for work on the screen, in this order, each with a name, a command and a button of its own in the
group "Darstellung", where the one that is seen is marked:

| Command | Word | What one sees |
|---|---|---|
| `view.wireframe` | drahtmodell / wireframe | all edges, see-through |
| `view.hidden_lines` | sichtkanten / visiblelines | the same without hidden edges: bodies are filled with the ground of the window |
| `view.colour` | farbig / coloured | solid bodies in plain colours, with light, shade and edges |
| `view.material` | textur / textured | solid bodies with the pattern of their material, see "What things are made of"; so it begins |

- `view.display` (Alt+D) goes round all four. Whichever way one is chosen, the names of all four stand
  below each other in the upper left corner of the view for two seconds, with the present one marked, and go by
  themselves. In the middle they covered the ridge of the building. What lasts (work plane, section) stands above
  them.
- Lines of both wireframes have the colour of the part, on the ground of the window. The colour keeps its hue
  and becomes as dark on a light ground, or as light on a dark one, as a contrast of 5 to 1 takes. An edge
  without room between its neighbours keeps three fifths of its strength.
- **Which colour** counts in the wireframes and in `view.colour`: that of the part, else that of the row of its
  name (`names.md`), else that of its material. `view.material` always shows the material.
- **Quiet colours:** the colours of the shipped materials are those of nature, and in them most woods look alike, so
  that `view.colour` was hardly different from `view.material`. For a material whose colour is one of the shipped
  ones, `view.colour` and the wireframes take a quiet colour of its own (`crates/fratocad/src/quiet.rs`). A colour that somebody
  wrote into the list of materials stays.
- **Options** of these ways belong to `view.look` (`settings.md`), so that they need no buttons of their own:
  `edges` for the lines on solid bodies, `hidden` for dashed hidden edges instead of none. Dashes are counted from a
  fixed place in the world, so that edges behind each other do not fill each other's gaps. Hidden edges that are
  dashed can be picked and snapped to, as in wireframe.
- **On paper:** `view.paper` (Alt+Shift+D) draws dark lines on white paper without the ground grid, for pictures and
  prints. The same command goes back to the way before.
- A section: wireframe shows the outline of each cut, the one without hidden lines also the pattern of the material
  as lines in the colour of the part, the solid ones the usual cut face.
- The program remembers which of the four was seen last (`settings.md`), and a saved view keeps its own.

## What the view says about itself

Whatever changes the meaning of a click or hides something can be seen while it lasts:

- **An angle** is measured with two clicks (`measure.angle`, `winkelmessen`, `protractor`, Alt+Shift+M), on edges, on faces or on one of
  each. Two edges have the angle between their directions, also where they never meet; two faces that of their planes, square to the line in
  which these meet; an edge and a face that between the edge and its shadow on the face. A round timber counts by its axis. The angle is the one between the two places
  that were clicked. A click on a corner begins the angle at that corner, with a point on each leg. Typed with its three points it is
  one line as before.
- What a click would mean lights up before it, with its name at the pointer: edge, axis, line, face or corner. An edge that something hides or the
  section takes away is not offered, and one that is seen always is, however many hidden ones lie beside it. On a face that is slim in the
  picture the edges reach a quarter of its width from each side, so that the face can be pointed at too. A part that is not worked out yet gives no value and says so.
- After the first click the bar shows what that one has by itself: the slope against level, and of an edge its length and its direction in plan
  against X. After the second the angle, what is missing to 180 degrees and both slopes. A click on a value copies the bare number.
- The **plane** stands in the bar, before or after the clicks: true (at first), as seen, in the plane of a face that is clicked, square to X, Y
  or Z. As seen, the number follows the picture. An edge that is square to the plane is a point in it: that is said, and no number.
- The arc with its number lies over all parts until the next angle, a change of the model or Esc. Parallel sides have a distance instead, measured
  square to the first one. Up to a sine of 0.0001 (half a millimetre over 5 m) sides count as parallel. With a plane they are said to be parallel in
  this plane, without a distance where one covers the other. The same edge or face twice is refused.
- The numbers come from the boundary of the solid. The command changes nothing and is one of the session, so that the command line and agents
  have it too. The choice of what it says is ours.
- **Distances** (`view.measure`) and angles stand side by side, and a switch in the bar goes from one to the other. Two parallel edges or faces
  are measured square across, and so is a corner or another marked point from an edge or a face. Two marked points, and any point that is typed or
  clicked in the open, count as they are. Between sides that are not parallel the places that were clicked count, and the result says so. Edges
  that lie at one place in the picture: the nearer one. A part under the pointer goes before axes, the origin and aids behind it, unlike in
  drawing. What a click would give stands at the pointer. A change of the model takes the result away.
- Esc and Backspace take back a first click, also of an angle, and the button says "Zurück". Then Esc ends.
- **Measuring** (`view.measure`, Alt+M) and the **zoom box** (`view.zoom`, Alt+Z) stand in the command bar like a
  command: the name, the steps with the open one marked, and what to click. The button is marked. Esc, Enter on
  the empty line, the button "Beenden" or the same command again end them. A command that was asking for its values
  waits meanwhile and goes on where it was. A command that is started ends them.
- Points for measuring are typed as for a command, too: `0;0;0`, `@…` and `x500` from the first point, or from the last one that was
  measured. While it runs, letters and digits go to the line and start no command by their key. A word that is no command is told and ends nothing;
  one that is a command starts it.
- The result of a measurement, with distance, dx, dy and dz, stays in the bar until there is another one, and in the
  status line after measuring has ended.
- The **work plane through three points** (`view.plane_points`) asks for them on the command line. The present work
  plane rests meanwhile, so that points beside it can be clicked. Evened out, it goes through the first point: plumb
  keeps the way it faces as seen from above and is refused within one degree of level; three points nearer than 0.1 mm
  to one line are refused.
- With a work plane the letter **`n`** stands beside `x`, `y` and `z` for the direction square to it, on the side it faces:
  `n3000` for a point, `n` alone to hold the next point to that line, `n` or `-n` for a direction. So a timber is placed
  by its section in the plane and a length. Without a work plane it is refused with the reason. What was typed that way is
  kept with its coordinates, so that the line means the same in another plane. Dividing and mirroring take only `x`, `y`
  and `z` as the letter before a distance.
- A **work plane** and a **section** stand in a line in the upper left corner of the view, with the key that ends
  them, and mark their buttons.

## Moving the view

- `set_view`: from a side or from the corner. Views from a side are parallel (`sides_parallel`), and the corner view
  has the projection from before the first of them. Whoever changes the projection by hand has the last word.
- The **axis cross** in the lower left corner: while no command asks for a point, a click on X, Y or Z looks at the model from
  the side this arm points to: X from the right, Y from the back, Z from the top. A click on its middle goes back to the corner view, as
  the arm that points at the viewer cannot be hit. These are the views of `view.right`, `view.back`, `view.top` and `view.space`, and
  nothing else of the click counts: what is
  chosen stays chosen, also with something behind the cross. What a click would take is thicker, or has a ring in the middle. While a command
  asks, the arms answer it as before (`commands.md`).
- **The opening** is 45 degrees over the height and at most 60 over the width (`Camera::shape_to`): up to 1.4 : 1 the
  height decides, in wider views the width. So the model far from the middle is not pulled askew and agrees with the
  axis cross within some degrees; the cross itself stands square to the view. When the view changes its shape, the eye goes nearer or farther and
  everything at the target stays as large.
- **Who stands in the model** (`view.stand`, `view.walk_on`, `view.walk_back`) keeps the eye where it is when the view changes its shape: that
  goes before the size at the target, which changes then. It holds after the wheel, moving, the head turned, `view.turn` and
  parallel and back, until a turn about the model by hand, a view from a side or the corner, or a fit.
- A **kept view** is written as a view of a usual shape has it: 45 degrees, and the distance from which the target is as large. A
  standpoint is written with the same eye and the target exactly 3000 mm before it, and is known by that when it is fetched; any other view
  counts as one from outside. A standpoint kept in parallel is one of these.
- `look_from`: to an angle from the front to the right and one above the horizon, larger or smaller, about a point.
  `view.turn` (`viewpoint`, `blick`) types it: `blick 30 20 zoom=2`. Agents have the same as named views.
- **Back to an earlier look:** `view.look_before` (`blickzurück`, Alt+←) and `view.look_after` (`blickvor`, Alt+→) go
  through the places from which one has looked, ten steps back at most (`workflows.md` 2.4). A place counts once the
  view has stood still there for 0.6 seconds; what a drag or a flight passes does not. Whoever turns the view after steps
  back begins a new way from there. Only position, zoom and projection come back, never the way of showing, a
  section or what is hidden. Another drawing begins anew, and nothing of it is stored.
- **Closer:** `view.near` (`heran`, Alt+↑) fills the view with what is chosen, the second time with the face that was
  clicked, the third time it goes back to where one was before the first step (`workflows.md` 2.4). The direction stays.
  Without a clicked face the second step goes back at once. A choice changed in between begins with the new one and still leads back
  to the first place. Whoever turns or zooms by hand in between begins anew. With nothing chosen the program says so.
- `view_face`: square onto a flat face, the element fills the view.
- **Walking through the model** (`workflows.md` 2.4; the commands and keys are ours). `view.stand` (`standpoint`, `standort`) puts the eye
  `eye` (1650) above a point of the floor and looks level at another one, in perspective. Without the second point the direction
  stays, without the first one the eye goes down to that height above Z = 0 where it is. `view.walk_on` and `view.walk_back` go 500 mm
  the way one looks, always level, and `view.look_left` and `view.look_right` turn the head by 15 degrees without a step. The four are for
  perspective and say so elsewhere.
- A turn goes about the point under the pointer. Beside the model it goes about the middle of what is seen of the
  model (the box around the hits of 16 x 12 looks into the picture), so the model cannot fly out of the picture.
  Moving the view takes the plane of the target there.
- `start_zoom_box`: the next drag with the left button draws the box. A press without a drag or
  Escape calls it off.
- `transition`: seconds from one view to the next; 0 jumps. A drag or the wheel ends the movement and
  works at once with what is seen.
- `follow`: keeps up with a model that grows. As long as nobody has turned, moved or zoomed the view
  since it was framed, it shows the whole model, so it is framed again when something sticks out. A
  view that somebody has chosen stays, unless less than half of the new parts can be seen in it; then
  the whole model is shown. The window calls it once for each command, when all of its parts are
  built. Parts that were hidden or changed are not new.

## Clicks

**The active point.** A click that chooses an element puts it on the corner of this element that is nearest to the
pointer on the screen, whatever the snap switches say and however far away it is. The corners are those of the
finished body, with tenons and cuts. The ends of a round timber have no corners: there it is the nearest of their
middles and the points of their edges. If a corner of the face under the pointer is at most 12 points further away than the
nearest one, it is meant: on a thin panel the one above and not the one below. A double click puts it on the point of the surface under the pointer. While
something asks for a point the click is that point, as the snap marks say. The point stands in the properties as
long as it lies on what is chosen (within 1 mm of a part), and commands and measures start there (`commands.md`,
"Measures as attributes" and "The active point as the usual start").

A right click beside the drawing, wherever in the window, is one step back while a command asks something, like Esc.
A menu that is open closes first. In the drawing the right button keeps its own meaning.

The circle marks the point that is caught, up to 12 points from the pointer. A press beside an element, with nothing
under the pointer itself, takes the element whose point is caught, and the pointer lights it up before. What lies under the
pointer itself always goes first, so that a slim timber can be chosen beside a thick one.

A press on something that is no element comes as `ViewportOutput::clicked`, not as an event. While a
point is asked for, every press is about the point.
