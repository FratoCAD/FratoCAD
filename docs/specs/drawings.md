# Plans that are kept in the drawing

A plan can stay in the drawing under a name. It follows the parts, and what somebody moved, hid or gave another scale stays
so while they change. The behaviour and the keys below are our own; no plan or file of another product was looked at. What a
sheet looks like is described in [plans](plans.md) and [ground plans](ground-plan.md); only what is different is written here.
The commands stand in [commands](commands.md) under `drawing.*`.

## How a plan is drawn

1. The parts are worked out and laid out like a plan of `sheet.plan`, at the scale, on the paper and with the views at the places
   that the plan keeps.
2. The changes by hand are applied: a thing is moved together with all that belongs to it, or left out.
3. Lines are interrupted under texts. So the gap goes along with a moved text, and a hidden one leaves none.
4. Hatching is laid around the texts.

Without changes the sheet is the same as that of `sheet.plan` with the same scale and places, line by line.

- The first drawing chooses paper, scale and places as `sheet.plan` does, and these are kept. Later neither changes by itself.
  So `drawing.new` answers only when the first picture is there, and the first `drawing_sheet` has it at once.
- A view is kept by the lower left corner of its picture on the paper, without its dimensions. If a wall grows to the left, that
  corner stays and the wall grows to the right.
- A view that has no room is drawn nevertheless. A notice says that it runs over the edge of the paper or into the title block, or that two
  views lie over each other. The first such notice names `drawing.arrange`, which lays all views out anew, and the next larger paper.
- The notices come by weight: what is missing or cut off, what lies over something else, changes that wait, and last numbers and lists.
- **What kind of sheet it is, is settled when the plan is made**: that of a wall, a truss, a floor, a house and so on, and which walls, floors, roofs
  and loose parts it stands on (`recipe.stands`). The first is told by `sheet.plan` from how all parts lie. On a kept plan the views and the
  section go by what it stands on only. Parts that come later are drawn and have dimensions like the others, but do not decide: a loose timber
  beside a wall leaves the plan with the views of the wall and the changes by hand on them. A plate of the wall that was pulled out of its plane does not either.
- Only when nothing is left of what the plan stands on do all its parts decide, at each picture, and a notice says so. `drawing.arrange` then
  settles it anew. Otherwise it keeps the kind. A plan with single views only needs none of this.
- `drawing.new` with exactly the parts of a construction, an element, an assembly, a storey or a group makes a plan of that: parts that
  come later are on it. Other parts are kept one by one, and a notice says how many of them are gone. Without `elements` it is the whole drawing.
  Without `name` it is called like what it shows, also if one wall is all there is, else “Plan”; a name that is taken gets a number behind it.
- The sets of views (`auto`, `truss`, `wall`, `floor`, `house`) turn with the parts. A single one such as `front` looks along the axes of the drawing. A side that is added to a plan with only single views looks along the axes too, so that the views stay in line.
  *Limit:* the view from above in the set of a wall does not turn either, as in `sheet.plan`: a wall at an angle lies askew in it. A view from above that is added later (`drawing.view_add`) lies as
  the front of the wall shows it, so that both are in line.

## Sources

A plan shows one or more *sources*. A source is what one call of `sheet.plan` could be asked for: parts, views, layers, a section. The first one is
what the plan was made of; the title block and the part list are about it. Each view that somebody adds is a source of its own with a number from 2
on, and the keys of all that is in it begin with that number: `s2/top/chain/below`. So the same parts can be on a plan twice, and a chain moved in one view stays
where it is in the other. A number is not given twice while the source is kept. A plan of an older version is a plan with one source.

Adding a view works out only that view. What is seen in the others is kept as long as their parts and their own settings are the same.
When a timber is split or cut into several pieces, an explicit choice of parts for a plan or view also takes in the new pieces.
They stay out of any view that left the original out. Welding the pieces together removes the absorbed pieces from a choice
or exclusion that already includes the survivor. A sheet of a single part still follows that part.
If the split leaves new pieces outside a construction view, the answer names the plan and says how to add a view of them.

## Views

**Adding** (`drawing.view_add`). A side of the parts is seen square to them, also if they stand askew. A section goes through a point, a saved view shows the
parts that are visible in it from the same side. All of these can show other parts than the plan.

- The view goes to the first free place on the paper where neither it nor its dimensions touch anything. A side goes in line with the view that it
  belongs to, if there is room: the top below the front, the left and right views beside it. The part list and the title block are not free as long as
  there is room elsewhere. Without any room it is put beside the right edge of the paper; the answer says that it is not printed there and offers the next larger paper.
- A detail without a scale takes a smaller one, but one larger than that of its view, before it goes beside the paper. If there is no room, the answer names
  the scale and the paper that have it. What somebody put on the sheet or into a view takes the room of its lines and letters.
- A detail of planned walls on a ground plan for a permit shows their timbers and layers at 1:20 and larger, and at any scale if `layers` is given.
  When the set is changed to closed walls, these keep their timbers and all other details go along; back again gives the sheet from before.
  It is not changed over when it gets another scale later. Ground plans have no fasteners, and so neither has the detail.
- Sections and details share one row of letters from A on. Each keeps its letter for good, also when another is taken away; a new one gets the next after
  the last. The line of a section with its letters is in each view that it crosses. If no view can show that line, a notice says so.
- A section hangs on a part of the view it was drawn in, with its place and its direction: on one that the cut goes through, the nearest to the given point,
  else on the nearest part of the view. So it goes along when the wall is moved or turned. Only without any part it stays free, and a notice says so.
  *Limit:* the section that a plan was made with (`section` of `drawing.new`) does not hang on a part.
- *Limit:* there is no isometric view with the parts pulled apart.

**A detail** is a rectangle or a circle in a view, drawn as a view of its own at a larger scale, by itself without dimensions, called “Detail A”. A thin ring with
the letter stands around the place in the view that it comes from. It hangs on a point of a part, the foot of a stud for example, and goes with it. Without
a part in the rectangle it hangs on the nearest one of the view. If its part is deleted, it stays where it was and hangs on what is next to it. If the part turns by more than 1°, the
view stays as it is, and a notice says that it shows its timber from another direction now.
The same is said of a whole view if another side of its largest part is turned to it than when it came onto the plan, by more than 45°; below that the
notice about askew timber says enough. Arranging the plan anew takes the views as they look then.

**A piece** (`from`, `to`) is all of a view that is drawn, and hangs on a point of a part in the same way. A thin broken line runs along the edges where parts go
on. A line of dimensions has only the places inside. The dimension of the whole is left out, because it would measure the piece. Running values keep the zero of the whole view and
their keys. If that zero lies outside of the piece none is drawn, and a remark on the sheet says for each such view from where its values count. `whole=yes` shows all again.
On a side where a piece of a ground plan ends inside the house, the chains of the openings and of the steps on that side go, for their walls are not in it. A chain that says no more than the one farther out goes as well.

**Timber that stands askew.** If all parts with dimensions in a view stand so that their level lengths are drawn more than 0.5 mm short, the sheet and a notice say so by the
name of the view. A brace, a rafter or one wing of a building among square ones is no such case, and heights are not asked.

**Nothing to show.** If the parts of a view are gone or its layers are, the view sleeps, also the first one, and a notice names it. A plan without any other view is
an empty sheet with that notice. Every command that changes a plan works on it all the same.

**The scale** of a view is written with its name. When it is changed the middle of the view stays where it is on the paper, and the view leaves its lines.

**The scale that the sheet names** in its title block, in the field `{scale}`, in the messages, in `drawing.list` and in the answer of `drawing.print` is always one at which a view is drawn:
that of the plan if a view stands at it, otherwise that of the view that is largest on the paper. A detail counts only where there is nothing else. A view at another scale says so in its heading.
If no view stands at the scale of the plan, `drawing.arrange` keeps the named one for the plan, and a view that is added takes it, unless somebody gave the plan a scale. All other views keep scale and place then,
also those that are hidden, taken away or show nothing just now. `drawing.edit scale=` leaves a view
alone that got its scale by hand; if that is all of them, the message says which scale the title block names.

**In line.** Views of the same scale that show the same places stand in line: the top under the front has every stud on one plumb line, a side view
beside it every height on one level line. The same holds for other views that look the same way to the right, such as the elevations of a house above each other. The plan
keeps which view goes by which (`under`, `beside`), and not the distance, so the lines hold when the parts
grow. The view the others go by keeps its lower left corner. Moved across the line one goes alone, moved along it takes the others
with it, but only those whose line holds now. `in_line=no` unties, `in_line=yes` ties to the nearest view that fits and puts the view at the usual distance below or beside it if it
would lie on another. A view with a scale of its own is in no line. A view that would be led off the permitted range comes loose, stays at the last allowed place, and that is told.

**What a view shows** is set for it alone: name, hidden edges, numbers of the parts, dimensions (all, overall, none), hatching, layers of a wall, and parts that
are left out. An isometric view has no dimensions. If parts are left out, `drawing.list` says in which view and how many. A value that is so already is no change.

**Names.** A command takes the key of a view or its name. If two views have the name, it is refused with their keys.

**Taking away** (`drawing.view_delete`). The view keeps its place in the file, and the changes by hand in it sleep. It comes back with them if the same is asked for again: side, parts,
place and layers. A name, scale or place given then counts. The last view with something to see cannot go.

**Arranging** (`drawing.arrange`) lays out all views that are on the plan, at the largest scale that has room, on the present paper or on another. It is one step of undo.
Every line that held is kept, if need be at one of the next two smaller scales; one that cannot be kept is told. Changes by hand on dimensions and numbers stay, and so does a scale that somebody
gave to a view, when it was added or later, or to the plan. If not everything has room at that one, the views run over the edge, and the notice says that the scale was kept.
`drawing.edit scale=0` lets the program choose the scale of the plan again. If `drawing.edit` changes it by itself, it says so.

## Keys

Everything on a sheet is a thing with a key. The key says what a thing means, not where it lies, so it is the same on the
next drawing. Its pieces are separated by `/`:

    <view>/<kind>/<of what>

A part is `e` and its number in the document (`e12`), things without a number of their own are `other`. A place where a dimension begins or ends
is the part and, where both its ends are measured, the end: `e12+` the one its own axis runs to, `e12-` the other. Of the three axes of the part
that one counts which lies most along the line of dimensions. So the ends keep their keys when a wall is turned and its plan looks at it from the
other side, although left and right change places on the paper. A mirrored timber keeps its start and its end; of the two axes across it
one is turned round in mirroring, and along that one `-` and `+` change places.

The first piece says from which entry of `views` a view comes, never which other views there are at the moment:

- `front`, `top`, `section` and so on is a view of a set, or a single view if the plan asks for no set.
- `single-front` is a single view beside a set.
- `set2-front` is one of a second set.
- `cut` is the section that was asked for with `section`.

| Key | Thing |
|---|---|
| `front` | the view with everything in it |
| `front/name` | its heading with the scale |
| `front/part/e12` | the lines of a part |
| `front/number/e12` | its number |
| `front/fastener/j3` | the bolts, screws or steel parts of joint 3; it can be hidden, but not moved |
| `front/fastening/j3/bolt` | their label, by the smallest number of its joints and the kind of fastener: `bolt`, `rod`, `screw`, `dowel`, `hole`, `plate` or `folded` for hangers and brackets. The other joints give further keys. A label that does not stand for the first bolt of its joint has the number of the first one that it stands for: `bolt.3` |
| `front/distances/e12-`, `e12+` | the line of distances of the fasteners along a timber, from its start and from its end |
| `front/distances/e12/j3` | the one across it for the fasteners of joint 3 |
| `front/distances/e12-/j3.1/j3.2` | the distance from the first to the second one of joint 3; `high/j3.2` is the one to the end of the timber |
| `front/chain/below`, `front/chain/left` | the line of dimensions that counts from one end |
| `front/chain/below/e12` | one value in it; `low` and `high` are the ends of the view where no part is known, `p350` a place 350 mm from the low end that has neither |
| `front/chain/left/e1j3` | the value at the hole that joint 3 makes in part 1. Every other hole but its first has a number, as `e1j3.5`; `e1j3-e12` if it makes the same for each of several timbers and this one is for part 12 |
| `front/length/below`, `above`, `left`, `right-2`, `inside-1` | a line of lengths from place to place; with a number where a side has several |
| `front/length/below-loose`, `above-loose`, `left-loose` | the line of lengths of the timbers that belong to no wall, floor or roof, such as the posts of a hall. It lies behind the line of the walls, or in its place where there are no walls, and is called the same in both |
| `front/length/below/e12/e14` | the length between two places |
| `front/overall/width`, `front/overall/height` | the whole view |
| `front/slope/e12` | the angle of a slanting part |
| `front/height/<words>` | a mark of a height |
| `front/grid/A`, `front/grid/A/B` | an axis of the building grid, the distance of two |
| `front/trace/<view>`, `/1`, `/2` | where another view is cut, and its two letters |
| `front/ring/<view>` | the ring around a detail, with its letter |
| `s2/front/…` | the same in a view that was added |
| `front/bore/<diameters>` | the count of the bores, such as `bore/50+14` |
| `front/note/<what>` | a text in a ground plan, by what it is about: `room-1-2-3-4`, `opening-1-3`, `stair-2`, `hole-1-2` (floor 1, opening 2) |
| `ground/length/below-openings`, `-steps`, `-whole` | the lines of lengths outside of a ground plan by what they measure; `above`, `left`, `right` alike |
| `ground/length/inside/wall-5` | the line of lengths along wall 5, with its openings |
| `ground/length/inside/across-right-1-3-5` | the line through the rooms, by its direction and the walls it meets |
| `front/spot/1`, `/text` | a place marked for the crane |
| `front/lines`, `front/dashed`, `front/ground`, `front/north` | lines that belong to no part, the ground, the arrow to the north |
| `sheet/frame`, `sheet/title`, `sheet/list`, `sheet/remarks` | what belongs to the sheet |

- Where several parts end at the same place, the one with the smallest number gives the key, the others give further ones, and `low` or `high` is
  the last of them. A change keeps up to 16 of these. If the first part is deleted, the change still finds the place by the others. If another
  part becomes the outermost one, the change stays with its own.
- The number behind the joint in `e1j3.5` belongs to the hole and is no count. It follows from the line of the bolt and from what the hole is for, and not from what else
  the joint makes, how many bolts meet the timber or how long the rows are. The bolts of the first row have the lines 0, 1, 2 …, those of the second one 500, 501 …, because a joint has 500 bolts at most.
  Line *n* has the numbers 4*n* + 1 for its hole, 4*n* + 2 for the part of it that holds the thread of a screw, 4*n* + 3 for the recess at the head and 4*n* + 4 for the one at the nut. The slot for a
  steel plate is 1000001. The number 1 is never written: `e1j3` is the hole of the first bolt, also when it is the only one, and when it is missing no other one is called so.
- So a change stays with its hole when a recess comes, a row grows, or a bolt passes the timber. Where a screw takes the place of a bolt, the hole in the last timber is one for a thread
  and another one than before: a change there sleeps.
- In labels and distances (`bolt.3`, `j3.3`) stands the line itself, from 1 on; the second row begins with 501. The brackets on the other side of a timber begin with 501 too.
- Numbers of joints are never given twice, so what was done to the hole of a joint that is gone never goes
  to another one. A hole that no joint makes, as in a body from a file, is `e1o2`, the second one in the part: nothing lasting tells it from the others.
- The two places of a length stand in the order of their part numbers, two axes of the grid in that of their names, so it is the same length from either side.
- Things that would have the same key are `…~1of2` and `…~2of2`, from left to right and then from below, by the point of the view that they measure or belong to and not by
  where their text stands on the paper. Two at one point are both `…~1-2of2`, and a change belongs to both. An example is `front/grid/1~1of2` where two grids have an
  axis 1. If one of them goes or another one comes, all of them are called something else, and their changes sleep and are told instead of going to the
  wrong one. The sign `~` stands for nothing else; in a name or a text it becomes `_`.
- *Limit:* the marks of sections and rings, the label of equal holes and the texts of lifting points have no such point and would go by their place on the paper. Each of them has a key of
  its own today, so none is numbered.
- *Limit:* a place without a part is known by how far it is from the end, so its change sleeps when the place moves. The numbered lines of lengths (`left-2`) count outward; only
  plans have them that cannot be kept. The distance of two axes from different grids (`grid/A/B`) goes by their names alone: when one of the grids is deleted and the other has an axis of that name, it is
  the distance to that one, and a change goes along.
- Blanks, commas, semicolons and slashes in a word become `_`, and it has at most 40 characters.
- `own/7` is what somebody put on the plan, see [below](#dimensions-by-hand); `own/7/1/2` is the value between its points 1 and 2.
- *Decision:* the key of the view and not its letter stands in `trace` and `ring`: a letter is what somebody reads and could be another one day.

## Fasteners

How bolts, screws and steel parts look is described in [plans](plans.md#fasteners). A kept plan begins with signs and labels.

- `drawing.new` and `drawing.edit` have `fasteners` (`true`, `symbol`, `none`) and `fasteners_measured` (`no`, `groups`, `each`; not `all`, which means all parts on the line of `drawing.new`). They belong to the plan and stand in its
  recipe under `fasteners`.
- In the window both stand among the properties of the plan if nothing is chosen, and if fasteners or their labels are. Their German names on the line are `verbindungsmittel` and `abstände`. While a plan is open the words
  `verbindungsmittel`, `bolzen`, `beschriftung` and `abstand` alone, or with a value that the parameter takes (`verbindungsmittel aus`, `abstand gruppen`), mean `drawing.edit`. With anything else behind them they are the
  commands they are without a plan, so `bolzen 1000;-50;100 y` makes a bolt; `abstand` with points is `drawing.dimension`. `lochdurchmesser` is `drawing.diameter`.
- `drawing.edit` with `view` sets the look of that view, with `things` that of single joints (`front/fastener/j3`). A label (`front/fastening/j3/bolt`) stands for the fasteners of all its joints. A joint is always shown as a whole, and the answer names each with what it holds: `joint #1: 2 bolts, 1 plate`. The one of a joint goes before the one of its view, and that before the one of the plan.
- Hiding the fasteners of a joint is the same as `none` for it: what lies behind them is seen. `drawing.show` brings them back, with their sign also where the view or the plan shows none.
- A label by hand, hidden or moved, belongs to its row and not to single joints. The change knows up to 1000 of the places in it and goes to every label that holds one of them. If a row parts, both halves follow; if two
  become one, the first move counts, and it is hidden if one of them was. A change to one half leaves the other as it is.
- `drawing.things` only counts the fasteners that a plan or a view leaves out (`not_shown`). With `find=fastener` it lists them.
- `drawing.reset` takes the looks of joints and views back, not that of the plan.
- A plan taken over with `drawing.keep` shows its fasteners as it was printed, without signs, so that the print stays up to date. A plan from an older file does too.

## Fastening the sheathing

`drawing.new` and `drawing.edit` take `sheathing=rows` or `none` for the whole plan.
The choice stands beside the fasteners in the plan properties. Only `rows` goes into the recipe
and needs file version 8. An unknown value is told with the plan name and the warning that
saving drops it. Ground plans, permit plans, loads, single parts and isometric-only views
do not take rows. In German type `beplankung=reihen` or `beplankung=ohne` on a plan.
Without it, even with fastening rules, the picture and the print fingerprint stay as before.
With it the [rows and their texts](plans.md#rows-on-sheathing) count towards that fingerprint.

A row has the key of its view, sheet and edge or timber. For instance
`front/fixing/e12/edge-top-1250000x2500000` is the top edge of a rectangular sheet,
with its size in thousandths of a millimetre in case a cut piece keeps the id.
On other outlines `edge-3of8` also carries the local span, so another opening with the same
edge count cannot take over a hidden row. A field row has the timber id, e.g.
`front/fixing/e12/e31`. Pieces have a span guard too, further pieces end in `/2` and so on.
Hide the whole row by this key.
The text, `front/fixing/e12/text`, can also be moved. The smallest sheet number gives the key,
the others give further keys. Changes sleep as below when the row or label goes away.

## Changes by hand

A change belongs to a key and holds a move (`by`, millimetres on the paper, to the right and up) and whether the thing is hidden.

- Lines of dimensions move only square to themselves, everything else in any direction. The lines of parts, the ground, the title block and the part list
  can neither be moved nor hidden. A thing that is moved takes along what lies in it.
- **A text that belongs to a room of a ground plan** keeps its move as a distance in the building: 900 mm are 18 mm at 1:50 and 9 mm at 1:100, so it stays in its
  room at every scale. Everything else keeps millimetres of the paper.
- Moving a view changes the place that the plan keeps for it, and is no change of its own. Views in line with it go along, see above.
- **A change that finds nothing sleeps.** The part was deleted, or has no number any more. It stays with the plan, a notice names the view, how many
  there are and of what kind, and it works again when the thing comes back, for example by undo. A part that is
  deleted and drawn anew has another number and is another part. `drawing.reset lost=yes` drops what sleeps and nothing else.
  A part number for which there was no room is not on the plan, so a change on it sleeps too.
- For the same reason walls, floors, roofs, openings, rooms and assemblies get no number that a kept plan names, in what one of its sources shows or in the key of a change. New ones
  go on counting from the highest of what is there and what is named.
- A change that says nothing any more (moved back, shown again) is dropped.
- `drawing.reset` takes back the things it is given. All changes go only with `all=yes`: without anything it is refused, says how many changes there are,
  and names them. It answers with how many were taken back. A view that shows nothing at the moment loses the place it was given by hand. When it
  shows something again, a notice says that it has none, and `drawing.arrange` gives it one. A view with settings of its own, a letter or a source of its own stays where it was.
- A value of a chain that stood right over its tick gets a line to it as soon as somebody moves it.

## Dimensions by hand

The behaviour is our own. How dimensions look follows the usual rules of technical drawing: a line square to what is
measured, a stroke at each place, the value over the line, in a slanting line along it.

### Rules

- **The number always comes from the model.** Nobody can write another one over it. A text can stand before and after it,
  such as `ca.`, and it can be rounded.
- When a model edit loses a hold or would change a number because a point slipped, the answer names the plan,
  dimension and numbers before and after. Use the points, direction and writing of the dimension. If the numbers
  need a drawing of the page (for instance an automatic chain), name the dimension without numbers instead.
  Several such dimensions share one notice: the first three and how many more on each plan.
  Give an unchanged number only once and say when a point has lost the timber or the dimension now rests.
  If one point is free, tell a later change of number when another point moves. A station deliberately dropped
  from an automatic chain measures nothing: leave it alone, even when its part is deleted.
  Following a feature that moved on purpose is not a slip. Undo and redo give no such notice.
- **A plain point uses the same hold as a dimension in the model.** Choose the depth in the view first, then
  check the finished body there. A real timber or steel corner or end beats a grid line within 1 mm. Otherwise the grid
  wins and the point stays free. The answer names such choices. The point keeps its exact place, not a rounded one.
  A point outside the finished body stays free. A corner or end follows changes of shape. Other points on the material
  follow rigid motion but keep their world position on a recut, even if the origin moves. A mirror reflects a point
  with its part; a copy leaves it with the original. Opening a file does not change any point.
- **A point can hang on a hole**, on its middle or on its rim, and **on the crossing of two edges** of two parts. The hole is named by its
  part and the joint that made it, never by its place or its diameter; the crossing by both edges, and it is worked out anew each time.
  Only what is drawn and visible in the view can be picked.
- **It is measured as one sees it**: in the plane of the view, not through the depth. If the timbers lie askew to the view, the number is
  smaller than the timber. The plan says so in one line that names these dimensions, and the answer and the values of the dimension say both:
  `3682, on the timber 4000`. It counts from 0.5 mm and from 0.1°. Points that only lie at different depths of a view square to the timbers are no reason.
- **Nothing is lost silently.** On deletion or replacement a plain point keeps its place, taking a new hold there if possible.
  Only a dimension whose points all hung on deleted parts goes. A free point counts as remaining. A single-part sheet
  still passes to an equal part or waits for its own. If a hole or an edge is gone or cannot be seen in this view, the dimension sleeps: it is not drawn, the plan
  says why, and it is back as it was as soon as the hole is. The same holds for the two points that give the way of a straight or square dimension,
  and if fewer than two places are left.

### Kinds

| Kind | Points | Shows |
|---|---|---|
| Dimension | two or more | each distance, the running sum, or both; or only the whole |
| Angle | two on an edge (against the level or the plumb line), three with the tip in the middle, four on two edges | degrees with one decimal |
| Diameter | a hole or something round seen as a circle | `Ø14` or `R7` |
| Height | one | the height over zero in metres with a triangle, in views from the side only; on a permit over its ±0.00 |

A dimension measures level, upright, straight from the first to the last point, or square to the edge through the first
two points. If nobody says which, a line over or under the points measures level and one beside them upright. Only for a line on neither side the
longer way decides. The two points that give the way of a straight or square dimension are kept apart from the measured ones, so
it still measures along the same way when one of them is taken out of the chain.
On a straight dimension the strokes from the points to the line leave gaps around existing text if at least a millimetre of stroke remains at each end.

With three points for an angle the tip hangs on both edges if it lies where they cross. If it lies on one timber alone while the legs lie on two,
the angle is accepted, and the answer says with which timber the tip goes.
Arc lengths and coordinates are not there yet.

### Which part a point belongs to

A point on the paper has no depth. Of all parts on the line of sight through it, those that are seen there come first. Where
edges of several meet, the one counts on which the point lies best: on the part itself before beside it, then the one with a
corner close by, then the one in front.

A point given by coordinates hangs on a hole or a crossing if it meets the middle, the rim or the crossing. All points of a dimension belong to
one view. The window refuses a point in another one. A command has only coordinates, so it can refuse only a point more than 10 mm beside the picture of the view.

Views of further sources, details and pieces have dimensions by hand as all others do. One whose points lie outside of the piece that its view shows by now is left out and told; it
is there again when the piece is larger.

### Corners of cuts

On a part sheet or a view from the side a point can hang on a birdsmouth, notch, groove or single cutting plane
(end, plumb, ridge or trim). After a hole centre and a corner of the building, before a timber corner or crossing,
take a visible corner of the finished rectangular timber within 0.5 mm in the view. Not the place where a section
crosses an edge. This applies to own dimensions (also their direction), angles, heights and note tips, including
points put anew. It changes neither old points nor text positions, ground plans or added and dropped places of program chains.

| Entry inside `cut` (file version 7) | Meaning |
| --- | --- |
| `element`, `joint`, optional `partner`, `role` | Part and maker as for a hole, role from 0 through 4294967295 |
| `faces` | One or two [part sheet face words](part-sheets.md#the-faces-of-a-cut), or `plane` for one cutting plane |
| `sides` | One or two of `start`, `end`, `front`, `back`, `under`, `top` |

Exactly three independent planes must meet within 0.01 mm of a surviving corner on those faces. A face word must
be unique even among the faces outside the timber. No numbered or round faces, foreign bodies, second tool or
distance in a free direction. If a corner is missing or hidden, the whole dimension sleeps and the plan names
the cut. There is no substitute position. Unknown words sleep and are kept; wrong types, conflicting forms,
out-of-range numbers and wrong numbers of planes are damage. In a turn or mirror all three planes must have
unambiguous partners, or the point sleeps. A single cutting plane of the same maker and role keeps its name
when the angle changes; its two timber sides must still match. If keeping a point in place and turning it with
the timber would give different corners, the point sleeps. Pick it again to choose the intended corner.
Copying to another sheet never makes a free point out of it.

### On a ground plan

`drawing.ground_plan` keeps the ground plan of a storey. There a point hangs on a **wall** wherever the wall says more than a single
timber, because studs come and go with every change of a wall while the wall and its openings keep their numbers. A corner of a wall or a jamb comes before the corner
of a timber, a timber before a mere line of the wall. Its height is that of the cut.

| | It hangs on | Otherwise |
|---|---|---|
| Along the wall | a jamb or the middle of an opening, by the number of the opening; the built end of the face it lies on | its distance from the nearer end of the wall |
| Across the wall | the axis, the inner or the outer face; a face of a layer, by the place of the layer counted from the outside | its distance from the nearer face |

- A distance is kept only where there is nothing to hang on. The axis of a wall and the middle of an opening are not drawn, but the pointer
  catches there.
- A layer is the same one if its place, its kind and its material are the same. Between two layers the point belongs to the
  framing. For the framing the grade of the timber does not matter, and no thickness matters for any layer.
- A layer stays the same one when one of its sides becomes a face of the wall, because the sheet before it is gone.
- If the opening is gone, or another layer is in this place, or the wall does not reach to the place any more (along it or across it, by more than
  0.5 mm), the point **drops out** and the plan says so by name: "Opening 1 in wall 5 is no longer there". It never takes the next opening or the next layer. As long as two
  points are left, the dimension goes on with them: 200 / 5000 / 125 / 2875 / 200 without the partition is 200 / 8000 / 200. With fewer it sleeps. The point or the dimension is back as soon as the thing is.
- A point inside a wall hangs on a single timber only if the cut shows that timber and the point was caught at its corner or its edge. Everything else inside a wall hangs on the
  wall, so a plate that is cut at a door takes no point along.
- Messages call a dimension by its numbers ("Dimension 1500 / 1000 / 5500"), one that sleeps by its last ones, and a text of a room by the name of the room. *Limit:* of a file that was opened
  the last numbers are those of the last change of the plan.
- To measure along or across a wall that lies askew on the sheet take `straight` or `square`, with two points on the wall as the edge.
- A place that is taken out of a chain or added to it hangs on the same things. A new window shows in the chain of its wall, and what was
  changed there stays.

### In elevations and sections

There the height of a point hangs on the building and not on a timber, and its place along the view does as on a ground plan. Both are kept apart, so a
window that is moved takes the point along and a higher sill lifts it.

| | It hangs on | Otherwise |
|---|---|---|
| Height | sill or head of an opening; foot or top of a wall, or of one of its layers; the upper or the lower face of a floor or a roof, or of one of their layers; eaves and ridge of a roof | its distance from the foot of the wall, if nothing of the wall is at that height |
| Along the view | what a wall gives on a ground plan; the end of a roof's edge; the nearest wall | it stays where it is |

- This goes for every point of `drawing.dimension`, `drawing.level`, `drawing.chain` and the like, clicked or typed. A view of single parts keeps to its timbers.
- The middle of a hole comes first, then a corner of the building, the corner of a timber, a crossing, an edge of the building, the edge of a timber. So a dimension from the
  sill does not hang on the timber below the sill.
- A face without a layer is that of the whole build-up. Finished floor to finished floor is 2750, and 2770 when the upper floor gets 20 thicker. A layer that
  gives a height is the one in its place if its kind and its material are the same, or else the only one of that kind and material: the joists are found again under one more sheet.
  If there is none or there are several, the point drops out, and the message names studs, joists and rafters as such and other layers by their place.
- **What climbs is measured where the view cuts it.** The top of a gable wall or the face of a slope has another height at another depth. A point on what a section cuts
  belongs to the cut and not to the wall that gives its place to the right: if the section moves, the height is that of the new cut. If the section does not cut the
  wall or the roof there any more, the point drops out and the plan names it. A point on what is seen behind the cut keeps to the nearest edge of that.
- For a ridge or eaves the height is that of the edge, not the height of the cut. When picking a point, the slope must be seen at the station and the edge must span it
  along the view. A section beyond the ridge can still show the other slope and give the height of that ridge.
- In a fixed elevation a straight two-point dimension square across a roof slope keeps measuring its thickness when the pitch or depth changes.
  The second point follows the normal from the first. Both stations must be free or offsets beside a wall, not named edges, and the normal must lie in the view.
  This does not apply to a section.
- A point is only hung on what gives back the very height and place that were pointed at, within 0.5 mm. Otherwise it takes the next thing there, and in the end the timber.
- Only what the view shows is caught. What stands behind a wall is not, also at the height of its upper edge. Of several things at one height the nearest one counts, and of
  one wall its opening first. A door has no sill to hang on, and the slopes of dormers are not caught. *Limit:* only walls hide something here, not floors and roofs.
- **The answer says on what each point hangs**, as soon as one of them hangs on the building: "The points hang on: 1 foot of wall 1; 2 sill of opening 1 in wall 1".
  A point that hangs on nothing is told there as well.
- If the opening, wall, floor, layer or roof is gone or hidden, the point drops out and the plan names it, as on a ground plan. The point comes back with its support.
  A floor caught at the cut must still meet the cut. The rim of a stair opening counts, the hole does not.
- **An end can move past a kept point.** Even a millimetre less bearing moves the end of a floor past a witness placed exactly there. A level floor, wall foot or
  top, ridge or eaves still gives the same height up to 1000 mm past its visible end. The witness stays where it was along the view. Over a visible slope of
  the same roof its level edge still counts even farther away. The original support must remain visible in this view. Another visible floor or roof of the
  same kind at the old station rules this out; it never takes over. A rising line or slope has no such allowance: its height depends on the station.
- *Limit:* if the house is mirrored its walls and roofs become single parts. What hung on them sleeps and is told.

A file keeps such a point as `side`, with what gives the height in `up`, the place along the view in `along`, and `at_cut` if its depth is that of the cut.
Even one such point, including one added to or dropped from a chain, needs file version 8. Version 0.7.0 keeps the point but can give a deleted opening's number to another
opening. Older files of version 7 with these points open as before and are written as version 8 on saving.
This version keeps forms that it does not know unchanged and lets the dimension sleep, also for a new word, a new entry or a missing one anywhere
inside of `side`. Even `false`, zero or empty text in an unknown entry counts. Only known optional entries may be left out or give their usual value.
If `side` cannot be read, nothing else in the point is taken in its place. Numbers out of range and values of another type are damage: the dimension is left out and told. On the sheet of a part that goes on with an equal one, such a point does not
go along: the dimension sleeps and never measures to a foreign part. *Limit:* a form for the faces of a joint (`cut`) has names of sides in it, and 0.7.0 cannot turn them round when it mirrors
the timber. Its dimension can hang on the opposite side afterwards.

**When the house is turned**, the plan still lies along the walls, so after a quarter turn the front is at another side of the paper. The plan remembers how every wall lay, and after
the change it counts in quarter turns. A dimension goes with the wall that its first point hangs on: level becomes upright, and its line stays on the same side of the wall. A move
and a change of a chain go with most of the walls, from the chain below to the one on the right and so on. *Limit:* if the house is mirrored its walls become single parts, and the plan has none any more.

**What was changed at a thing** is found by the walls and openings it is about, never by its text or its order. A room is known by the
walls around it. If one of them is replaced or gone, the change goes to the room with the most of the old walls, but only if there is just one such room and it has
more than half of them. Besides, the smaller of the two areas has to be more than half of the larger one: of 11.9 m² and 6.8 m² that become 19 m² only the first hands on what was
changed (0.62 and 0.36). Otherwise it waits and the plan says so. With the same walls as before the area does not matter. The lines through the rooms go by their walls in the same way. A key names up to about 30 walls one by one. Of more it names the first, the last,
their number and a sum of all; such a room or line is found again only as long as its walls are the same.

**A storey without a name** is counted from below, but the plan does not go by that number: it remembers the walls of the storey and shows the one with
the most of them. If two have as many, the nearer foot decides. If even that is a tie, the plan shows nothing and says so.
When walls with different feet count as one storey for a time, the plan keeps the walls it knew and goes by their foot,
not by the lowest wall of the combined storey. A whole storey that moves takes the plan along. If none of them is left it shows the storey that begins where that did, at most 500 mm higher or lower. Without one the plan
says that its storey is gone, and shows nothing. Its title follows the storey ("Ground plan Storey 1" becomes "Ground plan Storey 2" when walls are put up
under it, "Ground plan OG" when it gets that name), a title given by hand stays. New walls do not get the number of a wall that a plan remembers.

A kept or printed plan that remembers a half-timber wall in its storey or a side in its wall directions needs file version 8.
Their numbers begin at 2³²; 0.7.0 would silently discard the whole list. A half-timber wall in the model alone does not require this.

A storey has one kept ground plan. If it is there already, `drawing.ground_plan` changes nothing and answers with it, and the window opens it; `drawing.copy` makes further ones. A section, a detail and a piece are made from it as from any other view; the section shows
the parts of the storey.

### Where the line lies

The distance of the line is kept in millimetres of the paper, so at another scale it is as far from the view as before.
A level or upright line outside the view keeps its distance to the edge of the view. All others keep it to their first
point.

### Numbers

Unit and rounding stand on the plan as a rule for all of its dimensions, also those of the program, and a single one can
have its own. One whose unit is not that of the plan says it behind the number: `300 cm` on a plan in millimetres. Every value of a rounded chain is rounded by itself. 623 and 624 rounded to 5 give 625 and 625, and the whole of
1247 gives 1245. Both stay: a value that was changed to make the sum come out would say something about the timber that is
not true. Equal distances of the program are drawn together, as in `3 x 625`, only if each of them is written the same by itself.

### Chains of the program

A place can be added to a chain that the program made, or taken out of it; the values beside a place that is gone
become one. A place added by hand follows the same rule as one on a dimension by hand. The line itself
still belongs to the program and can go when the parts that give it go.

A place that comes back is the very one that was taken out: whoever points at it or close by gets 1875 and not the edge of the stud
beside it. In a chain that goes by axes a new place on a stud takes its axis. A chain with a place that somebody added is drawn also
if nothing else than its two ends is left.

### Commands

`drawing.measure` gives whole views their dimensions, see "Measured in one go". `drawing.dimension`, `drawing.angle`, `drawing.diameter`, `drawing.level` put something on the plan, `drawing.chain`
changes the places of a chain, `drawing.set` changes the values of what was put there, `drawing.remove` takes it off.
`drawing.move`, `drawing.hide` and `drawing.show` work as with everything else, only that a move changes the thing itself: there is no
own place it could be put back to.

### Measured in one go

`drawing.measure` puts chains of heights and widths into an elevation or an upright section, or into all such views of a plan.
On a [ground plan](ground-plan.md#dimensions) widths are straight chains on just the walls left out because they stand askew.
Their edges hang on the walls and the stops on the corners and jambs. Asking only for heights there, or measuring a
ground plan where no wall stands askew, is refused. They are dimensions like
those that somebody clicks: their points hang on walls, openings, floors, roofs or timbers, they are moved and changed by the same commands, and
the file knows nothing of where they come from. Nothing is measured anew by itself; another call adds what is missing. A call is one step of undo.

- **Heights** go upwards at the left, away from the height marks. A witness starts at the left corner if a kept point would still count there,
  otherwise at the nearest visible place on that support. A sill or head goes with the wall of the opening. It counts as long as some of the
  opening is seen, even when a wall in front hides the corner. Of equal eaves the ones running past the corner
  come before those seen end on, so making a hip into a gable does not lose the height. A mark with no such place is left out and named.
  The outer chain has the ground if it is not at ±0.00, the finished floors,
  sill and head of the usual opening of each storey, the eaves and the ridge, each height once. The usual opening is the one that leaves the fewest heights
  of the others unsaid. One more chain farther inside has, for each storey, what is most frequent among the rest. The answer says how many heights are in neither.
- **Widths** go below. The outer line is the whole over the outer faces, the inner one goes from corner to corner over the jambs of the lowest storey
  that has openings. Each further storey whose openings are elsewhere gets a line of its own if there is room. In a section it is the outer and inner faces
  of the same wall, cut less than 0.1° from square; how many are cut aslant is told.
  A wider opening over two smaller ones needs its own span even if both jambs already occur below.
- An opening counts if it is seen whole: another wall hides it. A part of the building other than a wall hides none.
- A view restricted to chosen parts gets no building dimensions. The file records excluded parts, not how the
  selection was made: a minority left visible counts as a selection. Visible roof and dormer windows are counted, not measured.
- **A building of single timbers** has the heights of its height marks, and the widths go over the axes of the posts and their outermost faces at the cut of the ground plan.
- **What is there** is known by its places, not by who made it: a chain with all the places of a new one, or a height that any upright chain of the view
  has, is not made again. A chain with some of them gets the others, at the place where somebody moved it.
  Its points are numbered anew then so that they have no gap. *Decision:* a gap in the numbers of a chain means that `drawing.chain` took a place out.
  Then the answer says how many places are missing and nothing is added. It is the same if a place beyond an end of the chain is missing: the last point
  leaves no gap. Complete chains are matched first. A whole counts only by its two ends, never for the openings.
  The main chain grows with a new storey. A chain holds 100 points including those waiting for their parts. A replacement
  can continue on a second chain on the same line; otherwise the answer counts what did not fit.
- **Room:** the lines begin 9 mm from the picture and are 8 mm apart, or 6.5 and 6 where there is less, and go past what belongs to their own view.
  They never lie on another view, on something else on the sheet or beyond the frame. If not all have room, further heights, further storeys and
  the whole go first, in this order from the last to the first; the answer names them and a larger paper or smaller scale with more room, without promising that every number fits.
  With no room for any of them the command is refused.
- A line that a later call adds stands farther outside than those that are there, also if it would belong inside.
- The ground hangs on the foot of a wall with a distance. If the ground of the permit is changed, the chain does not go along.
- Every value is rounded by itself, as in every chain by hand. The sum can differ from the ridge mark by 1 mm in metres
  (0.1 mm in millimetres); rounding differences accumulate over longer chains.

### In the window

- "Dimension" in the row above the paper asks for `drawing.measure` for the whole plan, and a right click on a view offers it for that one. In a narrow window
  the row leaves it out; the menu of "+ View" has it as well.
- A command that puts something on a plan asks for its points by clicks on the paper. It opens a plan if none is open. The view of the first click
  counts for all, and a click in another view is refused with the reason. Only the place of the line is free. Points catch at the middles of circles first, which have a sign of
  their own, then at ends, middles and crossings. The place of the line does not catch, and with Alt nothing does. A point that hangs on nothing shows a hollow sign before the click.
- The name of what was caught stands beside the sign: the opening, or the part the point hangs on (`CommandHost::drawing_name_at`). In a ground plan a point on the jamb of an
  opening goes before those of the frame in it, as long as the jamb is within reach (`DrawnView::openings`). What lies directly under the pointer, within 1 mm of the
  paper, comes first all the same: a corner of the frame, or the edge of a stud beside the opening. Where the opening is not two points on the
  screen farther away, nobody can choose with the mouse, and it is the opening. For the frame one zooms in.
- Until the last click the line and its numbers are drawn from the clicks (`dimension_sketch.rs`), with the numbers written as on the sheet
  (`CommandHost::drawing_number`). What stays comes from the session.
- The points that were clicked belong to one plan and one state of the drawing. Another plan, an undo or a change of the model ends the command and says so.
  A click on a picture that is being worked out anew is not taken. The first Esc takes the points back, the second one ends the command.
- While a plan is open, words such as `dimension`, `measure`, `chain`, `angle` and `height` mean the commands of the plan. They stand first in the list,
  and Enter takes them.
- The prompt of the angle says what the next point is and what Enter gives with the points there are.
- One chosen dimension by hand shows squares at its points; one that is pulled becomes `drawing.set` with `point` and `to`.
- A chosen chain, also one of the program, gets or loses places with each click until Esc: `drawing.chain`. The places that were taken out are
  shown and caught first when places are added. There a click on a place that the chain has takes it out, so that the typed word does both. The mode belongs to the
  chain also if one of its numbers was chosen, and a click that takes nothing out says why.
- The window asks `drawing.things` for what is chosen, once for each choice and each sheet, and never while a new picture is worked out.
- In `drawing.things`, a visible hand measurement gives its printed texts in `values.numbers`, and a visible note gives its current tip
  in `values.at` (unscaled millimetres in its view, or sheet millimetres for a note on the sheet). Other values describe how the item
  was placed. Hidden and sleeping items keep their last stored values, not a current measurement or tip.

## Drawn things

Lines, shapes, faces, texts, notes, signs and pictures are further kinds in the list `own`, next to the dimensions. They have the same
keys, are moved, hidden and taken off by the same commands, and are changed by `drawing.set`.

### Where they belong

- To a **view**: their points are millimetres of the building in its plane. They go along with the view and with its scale. Letter heights,
  pens and the sizes of signs are those of the paper at every scale.
- To the **sheet** (`view` is empty): their points are millimetres of the paper from its lower left corner.
- What begins inside the picture of a view belongs to it, everything else to the sheet; `on` says otherwise.
- What is drawn in a view **holds on one point of one part**: the part that is seen under the middle of the thing (a sign: under its point), else the
  nearest one in this view. It goes along with that point and keeps its form and its size; it is neither turned nor mirrored. A group in one view holds as one. A thing
  that is put elsewhere or changed holds on what is there then. If the part is gone, it stays and holds on the nearest one that is left.
  On a **ground plan** it holds on a wall: on the opening whose width it stands in front of or in, up to 500 mm from the wall, else on the nearer end of
  the nearest wall, and across it on the nearer face. If the opening goes to another wall in the view, what hangs on it follows.
  On a wall outside the view the whole group rests, with a notice, until the wall is in the view again. Deleting the opening while it is away leaves the group resting. If the opening is gone it holds on its wall, if the wall is gone on the nearest one of the storey.
  A mirrored arrow or face keeps its form too: only the point it holds on goes to the other side.
  *Decision:* so a cloud around a window follows the window, a bolt follows its stud, and a house that is moved as a whole changes nothing on the paper. An
  earlier version followed the mean way of all parts; that left both behind when a wall was turned or begun elsewhere.
- The tip of a note hangs on its part like a point of a dimension, and its text keeps the distance to it in millimetres of the paper.
  A note whose part is gone sleeps and is told.
- What lies wholly outside the piece that a view shows is not drawn and is told. Things of a view that was taken off rest until it is back.
- A thing on the sheet keeps its distance to the nearest corner of the paper when the paper gets another size, a group as one.
- What stands beside the paper or runs over its edge is told by its name, by the command that put it there and on the plan.
- Whether views lie over each other, and where `drawing.arrange` puts them, goes by their pictures and the program's own dimensions, not by what
  somebody put there.
- `drawing.level` puts the triangle past the program's dimension lines that it would lie on, away from the point, if there is room beside the view. Moved by
  hand it stays where it is put.

### What they show

- Everything is black, only faces can be grey. A line has a kind of line of the program or a pen of its own (0.13, 0.18, 0.25, 0.35, 0.5, 0.7 mm; full,
  dashed, dash-dotted, dotted).
- Texts are 2 mm high, from 1.8 to 20 mm, with up to 60 lines and 4000 letters, and interrupt the lines and hatchings below them. Letters that the typeface does not
  have are told.
- Fields in braces are filled in at each picture: `{name}`, `{number}`, `{scale}`, `{date}`, `{project}`, in a note also `{part}`, `{size}`,
  `{length}`, `{material}`, each also by its German word. A part without a name gives its number (`#5`). What is no field, or has no value there, stays as typed and is told.
- The values of the scale bar come from the scale, north from the project. A height mark is `drawing.level`: its number is always that of the model. On a sheet
  of a permit it counts from the ±0.00 of that sheet, on every other plan from height zero of the project. Plans of 0.7.0 show another number where the two differ.
- **Order:** faces, the plan itself, lines, texts. Among their like the later one lies over the earlier; `drawing.order` changes that.
- **Fasteners that are only drawn** are signs too: bolt, screw, dowel, nail and hole, seen from the side with two ends or along the axis with one. They use the
  signs of [plans](plans.md#fasteners), but every line is 0.13 mm and what is seen along its axis is an open circle without a cross. The diameter is that
  in the building and goes by the scale of the view, also in a symbol; it is never less than 1.2 mm on the paper. They hang on no hole, are not in the model and count in no list, and the window says so.

### Pictures

PNG and JPEG, up to 5 MB and 20 megapixels each and 50 MB together. They lie in the drawing beside the plans, under a name made of their
content, so one that is used twice is kept once, also in a PDF or an SVG. All of them have 150 million pixels at most, counted the same way when one
is put and when a drawing is opened. PDF, SVG and the window show them; DXF draws a frame in the place of each and says so.

### Groups, copies, symbols

- A thing can belong to one group; `group/<n>` names all of its members wherever things are named.
- A copy on the same plan stands beside the original. On another plan it stands at the same place of the building, in the view that looks the
  same way. What hung on a part hangs on it there if that plan shows it, else it stands free, and that is told. A dimension without a part to measure
  or a thing without a view stays behind, and that is told too. A copy of a group is a group of its own. All of it is one undo step.
- A symbol is a file of its own in the folder `symbols` of the profile, in millimetres of the paper around its middle. It hangs on nothing, keeps its size
  on every plan and becomes a group there. Dimensions cannot be part of one. An agent or a script cannot keep symbols. The step in the window asks only for
  the name; `symbollöschen` / `deletesymbol` deletes one.
- A symbol of which a thing or a picture cannot be read is not offered. The program says which one and why when it starts, and when it is asked for by its name.
  Its pictures are only unpacked when it is put on a plan.
- Ctrl+C keeps the keys of the things, not the things. No number is given twice while the drawing is open, so a copy whose original was deleted or undone is
  refused with that reason and never puts something else.

### In the window

- The bar beside an open plan has a button for each kind. It types the word of the command, so button, search and command line are one way. While it runs
  the button stays pressed; Esc or the same button leads out. What was just drawn is chosen.
- Points catch at the model, at own lines and else at whole millimetres of the paper from the point before; a little off the straight way they stay level
  or plumb. Lengths and angles are typed as in the model. A line or a shape that is pulled open with the pressed button gets the same points as with two clicks.
- A text is written where it stands. Shift and Enter begin a line, Enter ends, Esc leaves it as it was; a double click opens it again.
- The first click chooses a group, the second at the same place the thing itself.
- Ctrl+C and Ctrl+V keep the copy within the program. The clipboard of the computer is neither read nor written.

### In the file

Each plan has a list `own` and the number `last_own`. A thing has `id`, `view`, `kind` and what the kind needs; its key on the
sheet is `own/<id>`. What is drawn in a view has `hold`: `on`, the point on its part, and `seen`, where that was in the plane of the view when the thing was put
there. One that makes no sense is left out, and the thing stays where its points are. A number is never given twice within a plan. If the creation of a thing is undone, its number is free again, because whatever
named it is undone with it. The numbers go up to 100 000 000, those of the points of a dimension to 1 000 000. What is given
and what is read have the same limits, and if no number is left, the command refuses. A kind that this version does not know is kept, told and
written back unchanged, so further kinds can follow. Fields that it does not know are kept as well, also inside the values of
a thing. Pictures stand once in `pictures` beside `plans`. At most 5000 things for each plan, 100 points for each dimension and 10 000 for each line or face are read; the rest is left out before it is looked at. A list or a
number that makes no sense counts as lost and is told on opening.

A point is a place `at` with the `part` it is on, `hole` (`element`, and `joint`, `partner` and `role` as in the keys of holes: the joint, the timber the hole is for where there are several, and its number among all that the joint makes in the part, from 0; `rim` for a point on the edge) or `crossing` (two edges of two places each).
The two points that give the way stand in `edge`.

## Printing and state

- `drawing.print` writes what the drawing keeps. If the part list has no room beside the title block, it follows on a sheet of its own.
- Every print keeps the fingerprint of what was drawn, as for `sheet.plan`. `sheet.check` and the drawing list compare with it. They ask whether
  the *parts* still are as they were printed, and their words say so. If a view was added, taken away or set up in another way and no part changed, they say that of the views. Moving a dimension on the plan
  does not make a print out of date, nor does another paper, language or title block layout. Project data in the title block counts for every sheet.
- `drawing.keep` takes the fingerprint over and takes the plan out of the printed ones, so that it is not named twice.
- The sheet of a single part is kept by its part number, or by `drawing.new parts=…` (`part-sheets.md`, "A sheet that is kept").
- A plan of a printed permit brings all sheets of that permit, as they are divided on the print, see the next section.
- *Limit:* plans of a load cannot be kept. The refusal says so.

## Plan sets

A set is a name and a list of plans in their order. It has a number from the same row as the plans, so neither is given twice. A plan is in one set at most, and any plan can be in
any set. A set whose last plan goes is gone too.

**The plans of a permit** (`drawing.permit`) are what `sheet.permit` prints, sheet by sheet, found and divided by the same code. What shares a sheet are its sources 1, 2, 3 and so on. Without
changes the set prints the same sheets, line by line. The set keeps what it was asked for: views, scale, letters, ground, walls, unit, language and paper.

- From then on the division into sheets, paper, scales and places stay. `drawing.arrange` lays one sheet out anew.
- The number of a sheet is its place in the set, `2 / 4`, worked out when the sheet is drawn. It is no part of what the parts are asked for, so a new order puts no print out
  of date and nothing is worked out anew. A number given by hand stays.
- The sheet of a single part keeps the number of its part in the title block, because the timber is found by it. It has its place in the order and is counted.
- A name follows the house as long as nobody gives another: `Ansichten`, `Ansicht Süd` after the project has a north, `Grundriss OG` after the storey has its name.
- **What is gone sleeps.** A sheet none of whose plans can be drawn, such as that of a storey that was deleted, stays in the set with all that was changed by hand. It says what is missing, is not printed and not
  counted. If only some of its plans are gone it shows the others.
- **What is new is told and never added by itself.** Every sheet of the set and the list of plans say once what the permit would have now and the set has not, and how to get it.
  `drawing.permit` with `set` always puts each missing plan on a sheet of its own, behind the last sheet that comes before it in a permit, and leaves the others as they are.
  With `views` it adds plans of these kinds only. If the set gets its sections that way, its ground plans show from then on where they run, and the answer says so. What somebody took out of the set, or deleted out of it, counts as not wanted: it is not told, and only `views` with its kind brings it back.
- Ground, letters, walls and unit are changed for all plans of the set in one step. ±0.00 stays where it is on the paper.
- `drawing.keep` of a permit that was printed takes over all its plans that can be drawn, on the paper that somebody chose for the print. What is gone is not kept and named with the
  reason; its print stays known. If that is the plan somebody asked for, nothing is kept.
- What only some plans of a sheet need (a remark, how to read raised digits) is asked of all of them and stands there once.
- Elevations and sections beside each other stand with their ±0.00 on one line, also if one of them gets lower, as with the ground.
- `drawing.list` names the sets first, each with its plans. `sheet.check` names a set once and behind it the sheets needing a new print. A changed name or number on the permit also counts; the list says that the title block changed, not the parts.
- Two sets have different names, whether letters are large or small.

**Sets of single parts.** A set is one of parts if all its plans are sheets of single parts. That is seen by the plans; nothing in the file says it.

- Several sheets made in one step go into the set of parts if there is just one, otherwise into a new one, `Einzelteile` or `Single parts`. A single one goes into it if there is one, and stands alone
  otherwise. Sheets and set are one step. Sheets that lie in no set and are kept already are named, not moved.
- New sheets are put in by part number: behind the one with the next smaller number, those without a number last. The others stay in their order, so an order made by hand is kept.
  `drawing.plan_set` with `by_number` orders all of them.
- The list says once how many part numbers have no sheet in any plan, if the set has at least half of all numbers; a set of a few chosen parts lacks nothing. Printing the set says it too, the single sheets do
  not. A sheet has the number of its timber, or of one that was equal to it. Bodies are not compared for that. It counts the parts with neither a number nor a sheet too; then its button numbers
  the parts, and after that it adds the sheets. A part that was changed and keeps an old number is told by `update` only: to find it all bodies have to be there, and the window would wait for them after each change.
- **`update` brings the set in line with the house** in one step. Numbers without a sheet get one, put in by number, in the language and on the paper that most have. A sheet that shows
  nothing any more goes if nothing was done on it by hand. Otherwise it stays and is named. If parts of several sheets became equal, those of the smallest element stay; all stay if one has
  work by hand. Copies of the same element stay even when other elements become equal to it.
  Different orientations keep the sheets apart if one differs from the automatic layout at the same scale; orientation alone does not keep a sheet whose timber is gone.
  Work by hand is a change, a thing of one's own, a scale, a line in the title block, or another paper or language than most
  sheets of the set have. A sheet with a name of its own stays too. One from a file without `title` looks the same, so the answer gives both as the reason.
- Parts without a number, and those with the number of a different part, get no sheet from `update`. The answer counts them and says that numbering comes first, even when all parts sharing a number already have sheets.
- What goes makes room under the limit of 2000 plans. If the new sheets still do not fit, none of them is made: `update` takes away what has no part, and says how many are missing and why. It is refused only if nothing
  goes either.
- An answer about more than five new plans is one sentence with their number, the set, the scales and how many have something to say, and then each kind of remark once with the first five
  plans. Remarks are of one kind if they differ only in numbers and quoted names. `value` holds all numbers.
- *Limit:* how the paper lies is not remembered as chosen by hand, so a sheet with nothing else done on it can go.

**In the window.**

- Where `sheet.permit`, `sheet.ground_plan` and `sheet.part` ask for their values, two buttons say what becomes of the plans: print, or keep. For `sheet.part` it is `drawing.new` with the chosen parts in `parts`,
  all if none are chosen. `only_worked` and `only_stale` count for printing only; ticked, they are told instead of kept. For the others keeping runs `drawing.permit` or `drawing.ground_plan` with
  the values given so far and asks for no file. As printing does, it takes every storey, whatever is selected (`elements` is empty then). The first sheet is open afterwards, and a
  message says where the others are.
- Ground plans of a permit do not count as those of `drawing.ground_plan`: they show closed walls.
- If there are plans and no saved views, whoever comes to that tab of the lists finds the plans first.
- In the list of plans a set is one row with its name and the number of sheets. It is folded at first. What is unfolded is remembered while the program runs, for the drawing that is open, and
  does not stand in the file. Only rows in sight are drawn (`folding.rs`, which knows nothing of plans).
- A sheet that is pulled to another place gives `drawing.plan_set` with the whole order in `drawings`. On the row of its own set it
  goes to the front, and in the empty room below the list to the end if its set is the last thing there. Letting go where it was gives no command, nor does Esc, nor another set or plan, nor any place outside of the list.
- A sheet that sleeps is grey and says why in the place of its number. What the set has not stands once above the rows, on one line for each set with a button that
  gives `drawing.permit set=`, or the command that the message leads on with: for a set of parts `drawing.plan_set set= update=yes`, or first `list.number`. A right click on the head of such a set orders it by number or brings it in line. Three rows always stay in sight below these lines.
- Messages call a set by its name, and by its number too only if another one has the same name.
- The sheets of a set have a tab only if somebody opened them. The tab begins with the place in the set, `2/4`. Closing it changes nothing in the drawing.

Keys on the plans of a permit, besides those above. None depends on a text, a name, a point of the compass, the count of the storeys or an order. An elevation is `side`, a section `section`, a ground plan `ground`; further ones on the sheet are
`s2/side` and so on:

| Key | Thing |
|---|---|
| `side/height/zero`, `/ground` | ±0.00 and the ground |
| `side/height/storey-3-4-5` | the finished floor of a storey, by the walls that stand in it |
| `side/height/eaves-2`, `/ridge-2` | eaves and ridge, by the number of the roof |
| `side/height/building-3-4`, `/floor-6` | the top of a building or a part of it without a roof, by its walls or its floor |
| `side/height/bottom`, `/top` | the lowest and the highest place of a building of single timbers |
| `side/slope/pitch-2-side-1` | the pitch of a roof, by its number and the side; `-part-2` for the second pitch of a broken side, `pitch-2-dormer-1-…` on a dormer, `timber-12` on a single timber |
| `side/note/…` | the same words where they stand on a slope that faces the viewer |
| `section/length/inside/storey-3-4-5` | the chain with the clear height of a storey, by its walls |
| `…/clear`, `…/floor-2` behind it | its values: the clear height, and the thickness of the floor over it, by the number of the floor. With a place more by hand the pieces are `clear-low` and `clear-high`, without one the whole is `clear+floor-2` |
| `section/note/thick-2` | the thickness of a roof, by its number |

- Where several share a height, as the eaves of two roofs, the first gives the key and the others give further ones.
- Words on a slope and pitches belong to the plane they stand on: only sides of one roof in that plane share them. If another roof with the same pitch gets the words, what was
  changed at them does not go along; it sleeps and is told.
- Keys that name more than 100 characters of walls write those that follow each other as `1to44`. A key of a storey, a room or a building is found again with some walls more or less. Only where
  that is too long as well, with more than about a dozen gaps between the numbers, the key ends in a sum of all walls. Then one wall more or less makes it another key, and what was changed there sleeps.

## The window

`CommandHost::drawing_sheet` never waits. It answers with the last picture that is known and `is_working` while the next one is worked out.

- What needs the drawing is put together at once. Hidden lines take longest and are worked out on another thread, one plan at a time,
  and only for a plan somebody asks for. If the parts change meanwhile, that work is told to stop and begins anew.
- What is seen of the parts is kept as long as they and the choice of views are the same. Moving, hiding, scale and paper need only the last
  steps. The newest few plans are kept, and those of older undo steps are found again if nothing else pushed them out.
- Commands wait for the picture and use the same store.

## In the file

Version 7, only if the drawing holds plans; without any it has the version it would have had. The plans stand in `drawings`:

```json
{"last": 3, "plans": [{"id": 3, "name": "Truss", "recipe": {}, "paper": "a2", "scale": 20, "scale_by_hand": true, "foot": 60,
  "views": [{"id": "front", "name": "Front", "at": [40, 120], "scale": 10}],
  "changes": {"front/chain/below": {"by": [0, -10]}, "front/overall/width": {"hidden": true}}}]}
```

- Further sources stand in `sources`: `{"id": 2, "recipe": {}}`. Their views stand in `views` with all others, by their whole key (`s2/top`).
- A view may have `under` and `beside` (the view it is in line with), `letter`, `away` (it was taken off), `show` (`name`, `hidden`, `numbers`,
  `hatching`, `dimensions`, `layers`, `without`: numbers of parts), `piece` (`at`, `low`, `high`, `round`, `of`: the view that it is a detail of) and `cut` (`at`,
  `toward`), `seen_from` (the same two for the largest part of a whole view). `at` is a point on a part, in its own frame, or a place in the drawing. All of it is left out where nobody set it.
- `last` is the highest number that was given, to a plan or to a set. No number is given twice, also after a plan was deleted, so `last` stays in the file when
  the last plan is gone. Older programs pass over it. As long as the drawing is open, the number of a plan that was undone is not given again either.
- At most 2000 plans (0.7.0 reads 500, so a drawing with more needs file version 8), 60 further sources and 10 000 changes for each, 200 characters for a key, 10 000 mm for a place or a move, scales from 1 to 1000.
- A file is read entry by entry. What makes no sense is left out, the rest is opened, and a note says how many plans and entries were lost.
  A plan that asks for more entries of `views` than a sheet has room for (12) is one that makes no sense.
- `sets` holds the plan sets: `{"id": 5, "name": "Bauantrag", "plans": [1, 2, 3], "permit": {"scale": 100, "text": 2}, "without": []}`. `permit` is there if the set was made for one, `without` holds what
  is not wanted in it. A plan that stands in two sets belongs to the first, a plan that does not exist is left out, and a set without plans too; the note counts them.
- `title` in a plan is the name that the program gave it. As long as it is the name of the plan, that follows the house.
- `recipe.stands` names walls, floors and roofs by kind and number and not by their construction, because walls that are joined become one construction.
- *Limit:* `file.insert` leaves the plans of the other file behind and says so.
- `last_own` is the same for the things on one plan. A change of `own/<n>` without such a thing counts as well. A face must be one that could be drawn: an outline that
  crosses itself is left out and told.
- What this version does not know is kept in the drawing, in each plan, each view and each change, and is written again.
