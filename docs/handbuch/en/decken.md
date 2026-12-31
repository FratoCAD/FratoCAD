# Floors

The buttons are on the tab “Building” of the tools, in the group “Floor”.

A floor is made in one step: joists, edge joists and the sheets on them. You cut out stair and chimney afterwards. The program makes headers, trimmers and tail joists by itself. Like wall and roof, it stays a floor: if you change height, spacing or openings, the timbers follow. They are ordinary timbers that you can number, join and have in lists.

![A floor on four walls, with a stairwell and a chimney](../bilder/decke.png)

## Making a floor

Button “floor”. The floor lies on walls or on an outline of points:

<!-- frato: pattern -->
| Task | Entry |
|---|---|
| Floor on all walls | `floor` and then Enter once more, or `floor all` |
| the same, with the joists between the walls | `floor all edge=inside` |
| with a bearing of 100 mm on the walls | `floor all rest=100` |
| Floor on four corners, underside of the joists at 2500 | `floor 0;0 4000;0 4000;3000 0;3000 height=2500` |

The walls have to form a closed outline. If there is no wall yet, the command asks for the corners straight away. If there are several storeys, the program takes the topmost one. If you mean other walls, select timbers of them first and type `floor selection`<!-- frato: pattern -->.

An example: draw four walls in a new drawing, 8000 × 5000 inside, and lay a floor on them.

<!-- frato: drawing decke -->
```
wall 0;0 8000;0
wall 8000;0 8000;5000
wall 8000;5000 0;5000
wall 0;5000 0;0
floor all
```

That gives 37 timbers and sheets in the group “Floor 1”: 13 joists and 2 edge joists 80 × 240, all 5350 long, and 22 sheets of OSB/3, 22 mm thick. The joists reach to the outer edge of the framing. They lie on the walls, with their underside at 2500 and the top of the sheets at 2762.

The values:

<!-- frato: pattern -->
| Value | Meaning | Default |
|---|---|---|
| `height`, `measure` | height, measured at the underside of the joists (`bottom`) or at their top (`top`) | on walls, that of the walls |
| `edge` | `outside`: on the walls, to the outer edge of the framing; `inside`: between the walls, from inside face to inside face, flush with them at the top | `outside` |
| `rest` | bearing on the framing, measured from the inside | |
| `along` | direction of the joists | the shorter way |
| `joist_width`, `joist_height` | width and height of the joists | 80, 240 |
| `spacing` | spacing of the joists, centre to centre | 625 |
| `above` | layers on the joists, see below | `panel 22 OSB/3` |
| `lift_above` | take along what stands on the walls: a roof, walls | yes |
| `name` | name of the floor, which is also the group of its timbers | “Floor 1”, “Floor 2” … |

Joists, spacing, board and material that you always take you set once in the settings (Ctrl+,) on the page “Walls, floors, roofs”, or with `usualfloor joist_width=100 spacing=500`. Then every new floor begins with them, and the command line shows the values before Enter. Floors that are there already stay as they are.

If the points of the outline all have the same height and it is not 0, it counts as the underside of the joists. Then you need no `height`. The outline may have angles and slanting sides. A joist at a slanting side gets the right cut.

The timbers get names: Joist, Edge joist (along the edge), Wall joist (on a wall), Trimmer (beside an opening), Header (across in front of it), Tail joist (from the edge to the header). The sheets are called “Upper sheathing”.

## Walls below and on the floor

The program finds out by itself which walls carry the floor and which stand on it. If such a wall runs with the joists, it gets a joist of its own, the wall joist. It lies in the middle of the wall. With `along_walls=beside` two joists lie beside the framing instead, and with `along_walls=none` there is none. A wall below an edge joist or a trimmer needs none.

If you move the wall, its joist goes along. If you draw a new wall on the floor, a joist is made below it, and the message says so. A wall carries the floor if it ends at the underside of the joists or at most 50 mm below it.

Draw two inner walls into the example above, one along the joists and one across them:

```
wall 4000;5000 4000;0 build_up=inner
wall 4000;2500 8000;2500 build_up=inner
```

The program makes joists over 13 m in pieces that butt over a wall. `longest` changes this length. With `split=yes` the joists butt over every wall that they cross. If there is no wall for a joint, the joist stays long, and a message counts such joists. If an inner wall ends more than 50 mm below the joists, they do not butt there either; the message names the wall and how much it lacks.

**How the pieces meet over the wall** is set with `joist_joint`. On an inner wall of 100 mm each piece of a butted joist rests on only 50 mm, and nothing holds the two together. So there are two other ways:

| Value | Joint |
|---|---|
| `butt` | butted over the middle of the wall, the default |
| `beside` | side by side: both pieces run past the wall and overlap by 300 mm in all. Every second piece moves aside by the width of a joist, and the third lies in line with the first again. `overlap` changes the overlap |
| `scarf` | spliced in one line. `joist_splice` chooses the splice: `lying` with one half on the other, `upright` with the halves side by side, `slanted` |

```
joists split=yes joist_joint=beside
joists overlap=400
joists joist_joint=scarf
joists joist_splice=slanted
joists split=no joist_joint=butt
```

Side by side, a piece moves to the right or, if something is in the way there, to the left. A field beside such a joist gets up to two joist widths wider. If there is no room, the pieces butt, and a message names the place. It is the same for joists that lie lengthwise on a wall, and over a wall that runs askew. With a splice, the joint stays butted where a header ends at it, or so close to it that its hanger would have no room. The splice is one as in [Joints](verbindungen.md): you can change each by itself, and it stays that way when the floor changes. The program sets no screws, bolts or nails. If new floors should always be joined like this, choose it in the settings (Ctrl+,) under “Drawing” at **Joists in pieces**.

The answer of the command gives under `span` the greatest clear width between two walls or girders that carry the floor. It helps whoever works out the section.

## Stair and chimney

Button “flooropening”. Give two opposite corners of the opening. Or the middle, with the length along the joists and the width. The words `stairwell` and `chimney` mean the same command and say at once what it is to be.

<!-- frato: table 2 -->
| Task | Entry |
|---|---|
| Stairwell from corner to corner | `stairwell 3000;1000 4000;4000` |
| Chimney, 400 × 400, middle at 6500;2500 | `chimney at=6500;2500` |
| Make opening 1 wider | `flooropening opening=1 width=1100` |
| Remove opening 2 | `flooropening opening=2 remove=yes` |

The height of the points only matters if several floors lie one above the other. Then the floor nearest to the points is meant.

See [Stairs](treppen.md) for how to move the opening with or without the stair and guardrail.

| Value | Stair (`stairs`) | Chimney (`chimney`) |
|---|---|---|
| Length along the joists (`length`) | 3000 | 400 |
| Width (`width`) | 1000 | 400 |
| Distance of timbers and sheets (`clear`) | 0 | 50 |

`kind` is `stairs`, `chimney` or `other`. **You decide the distance to the chimney.** It depends on the fire regulations where you build and on the maker of the chimney. The 50 mm are only a default.

**What holds headers and tail joists** is said by `joists joint=…`<!-- frato: pattern -->:

| Value | Meaning |
|---|---|
| `hanger` | joist hangers of sheet steel. The timbers end square in them, and every hanger stands in the hardware list. This is the default |
| `tenon` | tenon, lying flat, at most 40 long |
| `dovetail` | dovetail, let in from above, at most 30 long |
| `butt` | butted, without hardware |

Tenons and dovetails extend at most 45% of the way into the supporting timber, rounded down to whole millimetres. In timber 80 mm thick that gives 36 mm for the tenon and 30 mm for the dovetail.

All three are ordinary joints that you can change like others, see [Joints](verbindungen.md). If there is too little room beside a hanger, its flanges are turned in. The sheet then stands behind the end of the timber: saw it 2 mm shorter there. A message counts these ends. Where a joist lies on a wall there with at least 40 mm, it gets none, such as the edge joist on the end wall at a flush girder. Double timbers need one hanger for both together. The program does not make that yet; a message counts these ends. The timber then has a comment such as “1 joist hanger 80 × 240”, so that it is not missing in the parts list. What it carries and how it is nailed is said by the papers of its maker.

In drawings from alpha 0.4.0 and before, a comment on the timber stands in place of the hangers, such as “1 joist hanger 80 × 240”. It stays until you change the floor the next time. Then the hangers come and the comment goes wherever one is. What you wrote yourself stays.

The trimmers run through beside the opening from edge to edge. An opening at the edge of the floor gets no header there. If two openings lie close together, they share a trimmer. If there is not enough room, the message says how much has to stay free.

## Girders

If the way from wall to wall is too far, a girder carries the joists in between. Button “girder”. One point is enough: it then runs across the joists over the whole floor. With two points it goes from one to the other. If the outline of the floor changes, an end at the edge goes along with the edge and one at a wall with the wall; an end inside the floor stays where it is. If several floors lie one above the other, the next one above the point is meant.

<!-- frato: drawing unterzug table 2 given wand 0;0 8000;0 | wand 8000;0 8000;5000 | wand 8000;5000 0;5000 | wand 0;5000 0;0 | decke alle -->
| Task | Entry |
|---|---|
| right across below the floor, at y = 2500 | `girder 0;2500` |
| Put the posts closer together | `girder girder=1 spacing=2000` |
| without posts | `girder girder=1 posts=no` |
| level with the joists, which hang in it | `girder girder=1 place=flush` |
| Remove girder 1 | `girder girder=1 remove=yes` |
| from one point to another | `girder 1000;2500 6000;2500` |

**Below the joists** (`under`, the default) they lie on it as on a wall. Joists that are made in pieces butt over it too. The girder ends at the walls, because their tops lie at the same height. It does not go into the wall. If it is to rest there, you make the recess by hand.

**Flush with the floor** (`flush`) it lies between the joists, level with them at the top. They end at it and hang in it the way `joists joint=…`<!-- frato: pattern --> says. If it is made of several pieces, the joint moves back with its post until it is clear of the joist and its hanger. If it cannot, for example over a wall, a message names the joist, and that gets a comment in place of a hanger. The girder then lies on the walls itself. If it is deeper than the joists, it stands out below and ends before the walls again.

**Posts** stand at each end that no wall carries, and evenly in between. They go down as far as the walls below the floor. If the walls get higher, the posts get longer too.

| Value | Meaning | Default |
|---|---|---|
| `width`, `height` | width and height | 160, 280; flush, as high as the joists |
| `posts` | posts | yes |
| `spacing` | greatest distance between posts, centre to centre | 3000 |
| `post_width`, `post_depth` | posts along and across the girder | as thick as the girder is wide |
| `foot` | height at which the posts stand | foot of the walls |
| `material` | material of girder and posts | like the joists |

**These sizes are no structural proof.** Section, posts and foundations are worked out by somebody whose job that is.

## Floors in elements

Button “floorelements”. It divides level floors into elements that are built in the workshop and laid with the crane. The joints run with the joists and lie on their centre lines. They never go through an opening with its headers, nor through a post. Each element gets a joist of its own at the joint, and the sheets end there.

![A floor in four elements, one of them lifted to show it](../bilder/deckenelemente.png)

<!-- frato: drawing deckenelemente table 2 given wand 0;0 8000;0 | wand 8000;0 8000;5000 | wand 8000;5000 0;5000 | wand 0;5000 0;0 | decke alle -->
| Task | Entry |
|---|---|
| Divide all floors into elements | `floorelements all` |
| Elements up to 2 m wide and 600 kg | `floorelements all widest=2000 heaviest=600` |
| Full widths from the first edge on, the last two share the rest | `floorelements all widest=2550 widths=full` |
| One shared joist at the joint instead of two | `floorelements all joists=shared` |
| The sheets reach 40 mm over the joint onto the next joist | `floorelements all joists=own sheet_lap=40` |
| A joint by hand, on the nearest free joist | `floorjoint 5000;2500` |
| A joint exactly 3000 from the first edge | `floorjoint 1 3000` |
| Move joint 1 | `floorjoint floor=1 joint=1 position=4300` |
| Remove joint 1 | `floorjoint floor=1 joint=1 remove=yes` |
| Everything in one piece again | `floorelements all remove=yes` |

| Value | Meaning | Default |
|---|---|---|
| `widest` | greatest width across the joists | 2550, as wide as a lorry |
| `longest` | greatest length along the joists | 12 000 |
| `heaviest` | greatest weight in kg, with insulation and membranes as in the [element list](kran.md) | 2000 |
| `widths` | `even`: all as equal in width as possible; `full`: full widths from the first edge on | `even` |
| `joists` | joists at the joint: `own` one for each element, `shared` one for both. The element before it gets it | `own` |
| `sheet_lap` | how far the sheets reach over the joint | 0 |

With 0 there is no limit. The first edge is the left one, or the front one if the joists run from left to right.

**If the floor is longer than `longest`,** each element also ends over a wall or a girder, if the floor rests on it there over its whole width. It is the same where the joists butt and where a flush girder runs across. The message names the wall or the girder. The girder and its posts belong to no element, because they already stand when the floor arrives. If there is no such place, the element stays too large, and a message says so.

**As with the walls** each element is an assembly: “Floor 1 / 2” with a parts list, a weight and a sheet of its own, see [Assemblies](baugruppen-ansichten.md) and [Sheets](zeichnungen.md). In the list “Constructions” the elements stand under their floor. There you move a joint by changing the place where the element begins. If the floor changes, the elements are divided anew. A joint by hand stays where it is as long as there is room. If timbers of a floor are selected, `elements`<!-- frato: pattern --> divides the floor instead of the walls.

## Floor and roof

Draw from the bottom to the top: walls, floor, roof. If a floor lies on the walls, `roof all`<!-- frato: pattern --> puts the roof on top of the floor. The wall plate then lies on the sheets.

If the roof already stands when you make the floor, it goes up with it. Both are one step, and `undo` takes both back. If the roof is to stay where it is, you say `floor all lift_above=no`<!-- frato: pattern -->. A message then names what no longer fits.

Gable walls end below the floor that lies on them. `wallabove` closes the gable above, see “Putting walls on a floor” under [Walls](waende.md). Without a roof the same command puts the next storey on the floor.

## Changing a floor

Button “floordata”. If there is only one floor, you name only what changes. Otherwise its number comes first, or you select one of its timbers. `all` changes all floors at once.

<!-- frato: drawing decke -->
```
floordata height=2600
floordata along=1;0;0
floordata 1 name="Attic floor"
```

The second example turns the joists into the X direction. The openings stay where they are.

**Longer and wider.** A rectangular floor has a length and a width: `floordata length=10500 width=8000`<!-- frato: pattern --> or the fields in the list. The length is measured across the joists. The start stays; with `end=start` or `end=both` it moves, as with the [roof](waende.md).

**In the list.** Open the lists (F4), tab “Constructions”. Each floor stands there with its area, and indented below it are its openings and girders. You change the measures below the rows.

**What stands on the floor goes along.** If the floor gets higher, thicker or thinner, the walls, roofs and timbers above follow. A [timber-framed wall](fachwerk.md) that ends under the floor gets its new height. More about this under “Higher and lower” at the [walls](waende.md).

**If the walls change,** the floor follows their height, and the joists on and beside the walls go along. The outline stays as it is at first. `floordata from_walls=yes`<!-- frato: pattern --> takes it from the walls anew. `settle`<!-- frato: pattern --> brings the edge to the wall that moved, at its old distance, and with `take_along=yes` it goes along at once ([waende.md](waende.md#länger-und-breiter)). The openings stay in their place. `edge` and `rest` fetch the outline anew as well.

`removefloor 1`<!-- frato: pattern --> deletes floor 1 with all its timbers, openings and girders.

## Joists and sheets

Button “joists”. Here are the rules by which the timbers are made.

```
joists spacing=500 joist_height=220
joists double=trimmers,headers
joists rim=yes blocking=walls,rows
joists above=none
```

The second example doubles trimmers and headers. The third puts a rim in front of the ends of the joists, and blocking over the walls and in rows. The fourth takes the sheets away, for a picture of the joists for example.

| Value | Meaning | Default |
|---|---|---|
| `spacing_from` | the spacing begins at the left or front (`start`), at the right or back (`end`) or at a point (`line`). With `even` all spacings are equal and at most as large as `spacing` | `start` |
| `line` | the point for `spacing_from=line`; a joist runs through it | |
| `edge_joists` | edge joists | yes |
| `double` | two side by side for: `joists`, `edges` edge joists, `trimmers`, `headers`, `walls` joists on or beside walls; several with commas | none |
| `header_width` | width of the headers | like the joists |
| `joint` | what holds headers and tail joists, see above | `hanger` |
| `along_walls` | joists for walls that run with them: `on`, `beside` or `none` | `on` |
| `longest`, `split` | longest joist, with its overlap or splice; joint over every wall | 13 000, no |
| `joist_joint` | how pieces of a joist meet: `butt`, `beside` or `scarf`, see above | `butt` |
| `overlap`, `joist_splice` | overlap side by side; kind of splice: `lying`, `upright` or `slanted` | 300, `lying` |
| `rim`, `rim_width` | rim in front of the ends of the joists, its width. The joists get shorter by this width. A rim as wide as the joists goes along with `joist_width` | no, like the joists |
| `blocking` | blocking: `ends` at the ends of the joists, `walls` over walls across the joists, `rows` in rows; several with commas | none |
| `blocking_spacing`, `blocking_width` | greatest distance between the rows, width of the blocking | 2500, like the joists |
| `min_clear` | least clear distance between two joists | 50 |
| `shortest` | shorter joists are left out, and a message counts them | 300 |
| `batten_width`, `batten_spacing` | width and spacing of the battens | 60, 500 |
| `sheet_width`, `sheet_length` | sheet | 1250 × 2500 |
| `sheets_along` | sheets run with the joists instead of across them | no |
| `row_offset`, `smallest_strip` | offset of the rows, narrowest strip | 625, 100 |
| `joints_on_joists` | joints of sheets on joists | yes |
| `material` | material of the joists | C24 |

A joist of the grid that would lie too close to a trimmer or an edge joist moves a little to the side. The distance to the next joist never gets larger than the spacing because of it.

**Slanting edges.** What is out of square by at most 5 mm over its whole length counts as straight. Above that it depends on the angle at which the joists meet the edge:

- **45° and steeper:** the joists run to the edge with a slanting cut and keep their bearing on the wall. Between them, blocking lies at the edge from joist to joist, so that the sheets have timber.
- **Flatter than 45°:** an edge joist lies at the edge, and the joists end at it with a slanting cut. If the floor is too narrow for it somewhere, a note names the side with its length. Blocking then lies there where it has room.

With `rim=yes` a rim lies at every edge, and all joists end at it.

**Too little bearing.** If a joist lies on the studs of the wall by less than 40 mm, a note gives the place and the millimetres. It then needs a joist hanger or another support. The program puts none there, because at the height of the joist the wall usually has no face for it. If there is a timber, you name the pair yourself with `hanger`. With `edge=inside` that goes for all joists, because they end at the wall. If a joist has no wall at all although part of its edge lies on one, the note has it with 0 mm. There is no note if the joist lies on walls or girders at two places further in and only runs out beyond them, over a set-back entrance for example, or if the whole edge is cantilevered.

**Layers.** `above` is a text as for the walls, from the joists upwards, with semicolons between the layers:

```
joists above="panel 22 OSB/3; membrane 1; insulation 30; panel 18"
```

The words are `panel`, `battens` (across the joists), `counterbattens` (along them, below or on each joist), `insulation`, `membrane` and `air`. Panels and battens become parts, the others take up room. If two layers of sheets lie on each other, their joints are staggered.

`below` is the layers below the joists, from the joists downwards. They end at the walls, and each room is covered by itself:

```
joists below="battens 30; panel 12.5 Gypsum board"
```

`between` is what lies between the joists, from their underside upwards. It makes no timbers and counts for the U-value. It cannot be higher than the joists; if it is, the program says how much fits. Above it there is air:

```
joists between="insulation 100 Mineral wool 035"
uvalue floor=1 flow=down towards=outside
```

`uvalue` takes a floor as lying between two rooms, with the warm one below. With `flow` and `towards` you say it differently, here for a floor over an open passage. More about this at the [walls](waende.md). If you name neither what lies between the joists nor what is under them, only what lies on them counts. The answer says so: “without the layer of the joists”.

## Changed by hand

It is the same as for the [walls](waende.md): what you change on a joist by hand stays, even if the floor changes. A deleted joist stays deleted. “resetparts” brings back the shape that the floor has for it. “makeplain” turns the floor into plain timbers.

If you move all timbers of a floor, the floor moves. If you copy them all, the copy is a floor too, with its openings and girders. At the end you delete the floor with all its timbers: `removefloor 1`<!-- frato: run -->.

## Drawing and listing

`number` numbers the floor like everything else. For a plan, click the floor in the list, which selects all its timbers, and type `plansheet floor.pdf floor`<!-- frato: pattern -->. The file then has two plans. The first shows the joists from above and in two sections, one along and one across them. The second, “top”, shows the sheets from above. With layers below the joists there is a third, “underside”, which is seen from above as well. More about this in [Sheets](zeichnungen.md).

## Limits

- The sizes of the joists are usual ones and **no structural proof**. Span, section and bearing are checked by somebody whose job that is.
- Where joists of several pieces lie side by side or are spliced, the program sets no nails, screws or bolts.
- The program puts joist hangers at headers, tail joists and flush girders, not at walls.
- A beam that you draw yourself is no girder to the floor. The headroom over a stair does not take girders into account.
- No blocking is made over slanting walls.
- A floor has one direction of joists. For an L-shaped house with changing directions you make two floors.
- Openings are rectangles, along or across the joists.
- At most 100 m in each direction, 100 openings, 500 walls and 10 000 timbers in a floor.
