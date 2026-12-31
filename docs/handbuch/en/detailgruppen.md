# Detail groups

Every workshop builds its walls in its own way at corners, junctions, windows and doors. In FratoCAD you put that down once as a **detail group**, and from then on you only say which group you want to build with. A group holds:

- the build-up of the outer walls and that of the inner walls,
- the grid and the other rules of the framing,
- a detail for each place: free end, corner, inner corner, wall at a wall, window, door, joint between elements, foot and head,
- if you wish, how [roofs are divided into elements](waende.md),
- if you wish, how [windows and front doors are fitted](fenster.md).

You find everything on the tab “Detail groups” below the model: on the left the groups, beside them a small picture of each detail of the chosen group. A click on a picture shows its values, and you change them there.

![The tab “Detail groups” with the pictures of the details](../bilder/detailgruppen.png)

**Check the sizes.** The groups that come with the program have usual sections. They are no structural proof, and you have to have lintels, studs and grid checked for your building as you always do.

## Building with a group

Choose a group, then draw. That is all: four outer walls, an inner wall, a window and a door.

```
detailgroup "Timber frame 160"
wall 0;0;0 8000;0;0
wall 8000;0;0 8000;6000;0
wall 8000;6000;0 0;6000;0
wall 0;6000;0 0;0;0
wall 5000;0;0 5000;6000;0
window 1 1500
door 3 4500
```

If a wall ends at another one from the side of the room, the program builds it as the inner wall of the group and says so the first time. If it is to be different, give `build_up=outer` or `build_up=inner` when you draw.

Three groups come with the program:

| Group | Build-up | What is special |
|---|---|---|
| Timber frame 160 | OSB 15, studs 160, gypsum fibre board 15, counter battens 40; inner walls like Inner wall 120 | corner with a stud lying flat as nailing base, two studs behind each tee, lintel 2 × 60/160 on edge |
| Timber frame 200 | OSB 18, studs 200, wood fibre board 35, counter battens 40; inner walls like Inner wall 120 | saves timber: noggings instead of studs behind the tee, lintel 2 × 60/200, the bottom plate runs through under doors |
| Inner wall 120 | gypsum fibre board 12.5, studs 120, gypsum fibre board 12.5 | one top plate, flat lintel 60/120 |

With `none` instead of a name, new walls get the usual rules again.

## Giving walls another group

Select the walls and then, on the tab “Detail groups”, the button “Build selected walls with it”. Or type it for one wall, or for all:

```
walldata 1 details="Timber frame 200"
walldata all details="Timber frame 200"
```

Build-up, corners, tees and openings follow. The timbers keep their numbers, and what you changed by hand stays. Layers that you gave a wall yourself stay as well, and a message tells you how to exchange them.

## Changing a detail

The easiest way is to click its picture and change the values below. The command “detailrule” does the same, with the name of the group and the place:

<!-- frato: table 2 -->
| Task | Entry |
|---|---|
| The longer wall runs through at corners | `detailrule "Timber frame 200" corner runs=longer` |
| Two studs behind each tee that stand out by 30 | `detailrule "Timber frame 200" tee base=pair reach=30` |
| Two jack studs on each side of a window | `detailrule "Timber frame 200" window jacks=2` |
| Three timbers as top plate | `detailrule "Timber frame 200" head pieces=3` |

The values for each place:

| Place | Values |
|---|---|
| Free end (`end`) | `studs` studs at the end, `gap` distance between them |
| Corner (`corner`) | `runs`, which wall runs through: `first` the one drawn first, `longer`, `shorter`; `studs` and `gap` as at the free end; `base`, the nailing base for the inner sheathing: `upright` a stud like the others, `flat` a stud lying flat, `none`; `reach`, how far it stands out into the room: 30, so that the sheet has something to be nailed to |
| Wall at a wall (`tee`), inner corner (`inner_corner`) | `base`, what stands behind the wall that meets it: `pair` two studs, `flat` one lying flat, `noggings` noggings at the spacing `every`, `none`; `reach`, how far they stand out on both sides: 30 |
| Window (`window`), door (`door`) | `kings` king studs and `jacks` jack studs on each side; `lintel` (`on_edge`, `flat`), `lintel_width`, `lintel_height`, `lintel_pieces` for the lintel; `sill_thickness` for the sill; `cripples` for the short studs; for doors `plate_through`: the bottom plate stays until the wall stands |
| Joint between elements (`joint`) | `longest`, `heaviest`, how long and how heavy an element may be at most; `studs` and `gap` as at the free end; `sheet_lap`, how far the outer sheets reach over the joint; `sheet_lap_inside`, how far the inner ones do; `plate_lap`, how far the upper top plate does |
| Joint between roof elements (`roof_joint`) | `widest`, `longest`, `heaviest`, `widths` and `rafters` as for [roofs in elements](waende.md) |
| Foot (`foot`), head (`head`) | `pieces` number, `thickness`, `material` |

**Walls do not change by themselves.** Each wall remembers what it is built with, even if you change or delete the group. The tab “Detail groups” says how many walls are still in an older state, and a button brings them to the new one. The list of constructions shows the state of each wall too. To type:

```
walldata all details="Timber frame 200"
```

If you change the framing of a single wall with `framing`, that stays with this wall, and the list adds “changed”.

## Another detail at one place

There can be several details for a place. The first is the usual one. Give a further one a name, and you can choose it for a single window or the end of a wall, in the fields of the list or like this:

```
detailrule "Timber frame 200" window detail=Wide kings=2 jacks=2
opening opening=1 detail=Wide
```

With `detail=none` the usual one counts again. `usual=yes` makes a detail the usual one, `remove=yes` removes it.

## Drawing a detail yourself

If the values are not enough, draw the detail. That works for corners, windows, doors and joints between elements. The program puts up a short piece of wall as a sample, built as before, beside everything else or where you want it with `at=0;-3000`. There you move, delete and draw timbers and sheets as everywhere else, here for example a post in the middle of the window:

<!-- frato: new -->
```
detailsample "Timber frame 160" window
beam 1450;-175;900 z1200 100x160 name=Post
drawdetail "Timber frame 160" detail=Double
```

From now on the group builds windows like this, higher and wider ones too. The post makes two fields of the opening, and `window` puts a window of its own into each:

```
wall 0;4000 9000;4000 details="Timber frame 160"
window 2 3000 2400 1300
```

So that this fits into every opening, the program finds out what holds each part: the post stays in the middle of the opening and stretches from the sill to the lintel. The messages say so for each part, and so does the tab “Detail groups” below the picture of the detail. If the program has guessed wrong, you change it there, or like this:

<!-- frato: table 2 -->
| Task | Entry |
|---|---|
| Part 8 keeps its distance from the left edge | `partrule "Timber frame 160" window 8 along=near` |
| Part 8 is repeated every 400 up to the right edge | `partrule "Timber frame 160" window 8 repeat=along every=400` |
| Part 8 goes | `partrule "Timber frame 160" window 8 remove=yes` |

Left and right are as seen from the room. At a joint between elements each part belongs to the element on whose side it lies. What goes across the joint, such as a cover strip, belongs to neither: it goes on when both stand. Slanting and round timbers, joints and cuts do not come along yet; a message tells you so.

From now on the sample is itself built with the detail and shows every change to the group at once. Leave it standing while you are still working on it: change something there and type `drawdetail` once more. What you have not touched keeps its number and your settings. When you no longer need the sample, delete it; the detail stays in the group. If a fitted [window](fenster.md) stands in the sample, the detail also remembers how it is fitted.

## Elements and their joints

The program divides walls with a detail group into elements by itself as soon as they are longer than 12 m or heavier than 2000 kg. If there is no room for a joint, an element stays larger, and a message names it. The joints lie on the centre lines of studs, never in a window, in a corner or behind a wall that meets it. Each element is an assembly: it is called after its wall, for example “Wall 1 / 2”, and has a parts list, a weight and a sheet of its own.

<!-- frato: new -->
```
detailgroup "Timber frame 160"
wall 0;0;0 14000;0;0
```

12 m go on the road without a permit, and a small crane lifts 2000 kg close to its mast. You set both to suit your lorry and your crane, for one wall or in the group for all:

<!-- frato: table 2 -->
| Task | Entry |
|---|---|
| Wall 1 in elements up to 5 m | `elements wall=1 longest=5000` |
| Elements up to 800 kg, for all walls without a solid core if nothing is selected | `elements heaviest=800` |
| New walls in the group: at most 8 m and 1500 kg per element | `detailrule "Timber frame 160" joint longest=8000 heaviest=1500` |
| A joint by hand, on the nearest free centre line of a stud | `elementjoint 6000;0;0` |
| A joint exactly 9000 from the start of the wall | `elementjoint 1 9000` |
| Move joint 1 | `elementjoint wall=1 joint=1 position=5000` |
| Remove joint 1 | `elementjoint wall=1 joint=1 remove=yes` |
| Joints lapped instead of in one line | `elements wall=1 detail="Lapped joint"` |
| The inner sheets 27 over the joint, onto the stud of the next element | `elements wall=1 sheet_lap_inside=27` |
| Fit the windows only on the building site; then they do not count in the weight | `elements wall=1 windows=site` |
| Wall 1 in one piece again | `elements wall=1 remove=yes` |

`elements` works for walls without a group too. In the list “Constructions” the elements stand under their wall, with length and weight. There you move a joint by changing the place where the element begins.

**Sheets that reach over the joint.** With `sheet_lap_inside` the inner sheet of one element stands over and that of the next stays back by the same. The element before the joint stands over, in the direction in which the wall was drawn. Once the wall stands, the sheet is fastened there to the stud of the next element, see [Fastening sheets](waende.md). All inner layers go along, an installation layer too. If no stud lies behind the edge of the sheet with 10 on both sides, a message says so. “Lapped joint” has 27 inside and 0 outside. This is what a carpenter does and no proof.

You divide floors the same way, see “Floors in elements” under [Floors](decken.md).

## Screwing elements together

On the building site the elements are screwed to each other. Tell the program once how, and it sets the screws at every place, bores for them and counts them. Here is a joint between two elements in a wall 2.70 m high:

<!-- frato: new -->
```
detailgroup "Timber frame 160"
wall 0;0;0 8000;0;0 height=2700
elementjoint 4000;0;0
elementscrews 1 joint screw=8
```

The screws go through the end stud of one element into that of the next. If you give only the diameter, the program finds the length. **All values are presets and prove nothing:** the program does not calculate whether the screws hold what they have to.

<!-- frato: table 2 -->
| Task | Entry |
|---|---|
| Screw all walls together by the presets if nothing is selected | `elementscrews screw=usual` |
| Two rows at the joint, staggered | `elementscrews 1 joint screw_rows=2` |
| Corners with wide flange heads 10 x 120 | `elementscrews all corner screw=10x120 screw_head=flange` |
| 8 mm screws at the joint between elements, for all new walls of a group | `detailrule "Timber frame 160" joint screw=8 screw_spacing=400` |
| See what there is | `elementscrews all` |
| No screws at the joint any more | `elementscrews 1 joint screw=none` |

If you name no place, corners, tees and the head of a wall below a floor get screws. The joint between elements, a wall on a floor (`foot`) and a wall on a wall (`on_wall`) get some only if you name the place, because other things mostly hold them.

| Value | Meaning |
|---|---|
| `screw`, `screw_head` | the screw, such as `8` or `8x110`; `countersunk` or with a wide `flange` |
| `screw_spacing`, `screw_ends` | the largest spacing of the screws; how far the first and the last one are from the end |
| `screw_rows`, `screw_staggered` | one row or two; the second one staggered |
| `screw_from` | the side from which they are driven: `usual`, `other` |
| `screw_bore` | pre-bore none of the timbers (`none`), the first (`first`) or both (`both`); if you do not say it the first, as soon as the screw is thicker than 6 mm |
| `screw_made` | screwed together on the building site (`site`) or in the workshop (`workshop`) |

**The screws follow the wall.** If you change the height, a joint or a window, the program works the rows out anew, and each keeps its number. If a bore or a nogging is in the way, the screws move aside. If there is no room or no timber, the row is left out, and a message says why. `clash` says it for as long as it is so. What the message suggests, the program has tried at this place before. If corners, tees or joints between elements in the storey have screws and one place of that kind has none, `clash` names it with both walls. With `screw=none` at that wall you say that none belong there.

**Changing a row by hand.** Click it and change it like any other joint. From then on the rule leaves it alone. A row that you delete does not come back either. Both hold for the place: if another door comes in to the left, they stay with the same piece of the plate. If you switch the rule off, a changed row stays. You give it back to the rule with the button “Follow the rule again”, or like this:

```
elementscrews follow=yes
```

**Sheets that stay off.** Whoever drives screws inside the bay has to reach it. If the bay beside the joint has sheets on both sides, the program names the sheets that stay off until the screws are in. It changes nothing in the elements.

**The site list** names every row: which elements, which screw, how many, at what spacing, what is bored and what stays open. Rows that join only existing or demolished parts are left out. Below it stands the sum for each screw. In the window you find it beside the other lists.

```
sitelist path=site.csv
```

### The fixing batten beside the bottom plate

Where a wall stands on a timber floor, a timber of 60 x 60 lies inside beside it on the raw floor. It is screwed to the floor and to the bottom plate, and so it holds the wall. With the groups that come with the program it is there by itself as soon as a floor lies under a new wall:

<!-- frato: new -->
```
detailgroup "Timber frame 160"
floor 0;-1000 6000;-1000 6000;4000 0;4000 height=0
wall 0;0;262 6000;0;262
```

The raw floor is made of the sheets and boards that lie on the joists without a gap. Insulation and screed are no part of it. If the wall stands on the screed, the timber still lies on the raw floor, and a message names both heights. Where the height of the floor changes below the wall, each part gets a piece of its own.

The timber ends at doors, at every wall that is in its way, at openings in the floor and at stairs. It follows when you change something there. In the corner of a room one goes through and the other butts against it. Pieces too short for two screws are left out, and a message names them. The timber belongs to no element: it does not count in the weight of one and is added on the building site.

**Downwards** not every screw meets a joist. A message at the first wall says how many sit in the sheet alone. For all walls together it is in the check. There it also says with how much thread the screws hold, if that is less than usual. Where the sheet is missing as well, the program sets no screw and says how many these are. Blocking between the joists helps. If there is no timber below at all, as on concrete, this row is left out, and that is said as well. The program does not work out whether the timber holds the wall.

<!-- frato: table 2 -->
| Task | Entry |
|---|---|
| A wider timber, 80 x 60 | `detailrule "Timber frame 160" foot foot_batten=80x60` |
| Screws every 250 | `detailrule "Timber frame 160" foot foot_batten_spacing=250` |
| On concrete and without a floor as well | `detailrule "Timber frame 160" foot foot_batten_on=any` |
| No fixing batten | `detailrule "Timber frame 160" foot foot_batten=none` |

Walls that stand already get it only when you give them the group again. If the wall has an installation layer inside, its battens end on the timber. If that layer is thinner than the timber, the timber runs into the sheet in front of it, and a message names both sizes.

## Roofs in elements

A group can also say how roofs are divided. Those that come with the program do not: a roof stays in one piece until you divide it with “roofelements” or give the group a detail for the place “Joint between roof elements”. Then the program divides every new roof by itself:

<!-- frato: new -->
```
detailrule "Timber frame 160" roof_joint widest=2500 heaviest=1500
detailgroup "Timber frame 160"
roof 0;0;0 10000;0;0 10000;8000;0 0;8000;0 height=2500 pitch=30
```

You give the group to a roof that already stands in the list “Constructions” or with `roofdata`. That also brings it to the new state when the group has changed. For single roofs you make a further detail and choose it:

```
detailrule "Timber frame 160" roof_joint detail=Narrow widest=1600
roofdata roof=1 details="Timber frame 160"
roofelements roof=1 detail=Narrow
```

What you tell a roof yourself with “roofelements” counts for more than the group, until it is given the group again. A message then names the values that were replaced. Joints that you set by hand always stay. With `roofdata roof=1 details=none`<!-- frato: run --> only they are left.

## A group of your own

Build a wall the way you want it and make a group of it. You can also change one that comes with the program: your version then counts instead of it.

<!-- frato: new -->
```
wall 0;0;0 5000;0;0 build_up=inner
framing 1 spacing=500
keepdetails Partition wall=1
keepdetails Partition new_name="Inner wall 500" note="Grid 500 for tiles"
```

You can choose groups of your own in all your drawings. Each drawing also holds the groups that its walls are built with. If you pass the drawing on, it looks just the same to the other person. If you open somebody else's drawing, its groups stay in that drawing until you keep one for all drawings with “keepdetails” and its name.

You can also pass groups on without a drawing, as a file:

```
writedetails C:\Exchange\mine.fratodetails names="Inner wall 500"
readdetails C:\Exchange\mine.fratodetails
dropdetails "Inner wall 500"
```

Walls that are built with a deleted group stay as they are.
