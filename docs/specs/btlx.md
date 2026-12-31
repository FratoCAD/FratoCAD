# BTLx export and import

Status: written on 2026-12-22, all joint kinds on 2026-12-23, reading on 2026-12-26. Code: `crates/frato-io-btlx`. The format is the open XML exchange
format of design2machine, [documentation](https://www.design2machine.com/btlx/documentation.html). FratoCAD writes
it for the exchange between CAD programs, so that a timber arrives as a beam with its processings and not as a dumb
solid. Feeds, tools, nesting and machine control stay out of scope. These are our own words; the sketches and tables
of the format are not copied.

## 1. Version and licence

- **Version 2.1.0**, [XSD](https://www.design2machine.com/btlx/BTLx_2_1_0.xsd), [manual (PDF)](https://www.design2machine.com/btlx/BTLx_2_1_0.pdf).
  Current is 2.4; 2.0, 2.2 and 2.3 exist too. There is no public list of which program reads which version. We chose 2.1
  because it is the first version in which every processing has a number (`ProcessID` became required), it is older than
  the current one by four years, so readers that stopped at 2.2 or 2.3 still take it, and the open readers and writers
  we looked at (compas_timber writes 2.0.0, btlx-parser reads 2.x) handle its processings. The XSD allows exactly one
  value for `Version`, so a reader that knows 2.1 takes the file as it is. Raising the version later means writing the
  new number and re-checking the parameter ranges of section 5.
- The XSD has no licence header and design2machine names no licence for it; the terms page says nothing about the
  schema. **The XSD is not in the repository.** To check files, download it to a scratch folder (section 7).
- The schema includes the X3D schema from web3d.org by URL. We write no `Shape` element, so this does not matter for the
  files, but a validator must be able to resolve or stub it.

## 2. What the file holds

**Which parts.** By default what the saw cuts: timber, glued timber, boards of wood, insulation boards that are parts, and every part whose material is unknown. Gypsum, mineral boards, tiles and
other coverings, foils, metal and glass stay out, by the kind of the material in the table (`materials.md`); a note names each material with its count. With `all` they are in the file as well. If nothing
is left, the command is refused and a file of that name stays as it was. `material`, `name` and `element` (number or name) take only some parts, for one machine or one table: patterns with `*`, several
separated by `;`, and a part has to fit each choice made, within the selection if there is one. A note counts the parts that stayed out; a word that fits no part is
refused with what there is.

```
BTLx (namespace https://www.design2machine.com, Version 2.1.0, Language de|en)
  FileHistory/InitialExportProgram   program name, version, date and time (only if the caller gives a time stamp)
  Project (Name, GUID, Number, Customer, Architect, Editor, Comment)
    Parts
      Part (Count, Length, Width, Height, SingleMemberNumber, Designation, Storey, Group, Package, Material, Comment)
        Transformations/Transformation (GUID)/Position   one per piece: ReferencePoint, XVector, YVector
        Outlines/Outline                                  panels only: contour and holes on reference side 3
        UserAttributes                                    FratoCAD.Section, FratoCAD.Elements, the user's attributes
        GrainDirection (1, 0, 0)                          bars only
        ReferenceSide (Side 3)
        Processings                                       the processings, each with ProcessID, ReferencePlaneID
```

- **Length** is that of the finished part, the same as in the lists (`lists.md`): from its first to its last point along X,
  tenons included, slanting ends by their longest point. Whoever loads the file saws a blank of this length.
- **Number** is `SingleMemberNumber`: the part number of the production list and the sheets (`list.number`). While no
  part has a number, it is the id of the first element of an entry, which no other entry has, and a note says so. If
  only some have one, the others get none, because an id could be the number of another part. The schema gives the
  attribute a type (a whole number) and no meaning; next to it are `AssemblyNumber` (a text) and `OrderNumber` (a whole
  number), which we do not write. An `ID` is only for reference planes of one's own. The user attribute
  `FratoCAD.Elements` lists the ids of all elements of an entry in the order of the transformations.
- **Name** is `Designation` (the element's name, else its id as `E8`), **storey** `Storey`, **group** `Group`, **subgroup** `Package`,
  **material** `Material`, **comment** `Comment`. Our section is in `FratoCAD.Section` (`80x160`: width x height).
- **Joints.** Every processing carries the user attribute `FratoCAD.Joint` with the ids of the joints it comes from, one
  for each piece of the entry.
- **Count and position.** Parts that the production list takes for the same workpiece (`frato_lists::identical_twins`:
  the same wood within 0.1 mm, however it lies in its frame and in whatever order it was cut) and that have the same
  number and attributes are one `Part` with `Count`. It has the processings of the first and one `Transformation` for
  each piece, which turns the part to where that piece lies. The blanks are compared as they are in the file, so timbers that
  were drawn unequally long are one part if as many cuts give them the same shape. One drawn 2700 long and one cut to 2700 stay two parts, as only
  one of them has a cut there. So do those that the part list has given different numbers. Mirror images are different parts. The GUID of a
  transformation is made from the document id and the element id (`{xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx}`, shaped like
  a version 4 UUID, not random), so the same input gives the same file.
- **Section and length.** `Length`, `Width`, `Height` are the blank as sawn. A timber may be drawn longer than it ends up, up to
  the middle of a purlin for example; the model keeps that length, and the file does not have it. The blank begins and ends where
  the finished part does (`frato_io_btlx::finished`), and all processings count from this start. A cut that takes nothing from this
  blank is left out; one that shapes its end stays, a square one at the very end too. A part without a solid, because its cuts leave nothing
  of it or because it cannot be built, is not in the file; section 6 says how it is named. A round section is written as the box around it, with a note.
- **Oversize.** Nothing is written for it.
- **Grain direction** is along the part's X for every beam.
- **Panels.** The part is the box around the outline as drawn, also where a cut takes an edge away, the outline is `Outlines/Outline` on side 3 with its holes as
  `Apertures`. We write no `FreeContour` for it: the outline describes the shape, and cutting it is machine work.
- **Auxiliary elements** are left out on purpose, so there is no note for each; the command says in one line how many there are of each kind: bought in, bought for windows and doors, bought infill, auxiliary part. The kinds are those of the lists. Times are written only when the caller supplies an ISO 8601 stamp.

## 3. Coordinates

All lengths are millimetres, all angles degrees. The part's coordinate system has X along the length, Y across the
height, Z across the width; the part fills `0..Length`, `0..Height` (Y), `0..Width` (Z). Each of the six sides has its
own system with X and Y in the side and Z pointing **out of the material**, so depths are measured along `-Z`.

| side | origin | X | Y | Z (out) | lies at |
|---|---|---|---|---|---|
| 1 | (0, 0, 0) | X | Z | -Y | Y = 0 |
| 2 | (0, Height, 0) | X | -Y | -Z | Z = 0 |
| 3 | (0, Height, Width) | X | -Z | Y | Y = Height |
| 4 | (0, 0, Width) | X | Y | Z | Z = Width |
| 5 (start face) | (0, 0, 0) | Z | Y | -X | X = 0 |
| 6 (end face) | (Length, Height, 0) | Z | -Y | X | X = Length |

The reference edge of side 1 to 4 is the line along the side's X axis through its origin. `StartX` is measured along the
reference edge from the start face, `StartY` across the side from the reference edge, depths are positive into the
material. Sources: the manual's page on reference sides, checked against the open writer compas_timber (MIT), which uses
the same six frames.

**How our timbers lie in it.** The manual draws the part (page 5) with its height upright, side 1 below and side 3 above.
We turn each part about its length so that a reader finds what other programs write:

| | Width | Height | side 1 | side 3 |
|---|---|---|---|---|
| bar | the smaller side of the section | the larger one | the lower one of the two narrow sides | the upper one |
| square bar, round timber (as the box around it) | the side | the side | the lowest of the four | the highest |
| panel | across the outline | thickness | Z = 0 of the element | the top, with the outline |

So a purlin 140/280 is `Width` 140, `Height` 280 with Y upwards, whether it was drawn upright or lying and then turned up. A
sole plate 160 wide and 80 high is `Width` 80, `Height` 160 with Y level; its top is side 2 or 4. "Lower" is meant in the
building where the first piece of an entry lies: of the ways in which the larger side is the height, the one whose Y points
up the most is taken. If none is below, as with the posts and the narrow sides of a sole plate, side 1 is at Z = 0 of
the element if its section is at least as high as wide, else at Y = 0. A square post has it at Z = 0.

The part starts where the finished wood starts, with what a tenon added. `ReferencePoint` is the corner on the left of side 1, seen
from the start; `XVector` runs along the timber, `YVector` over the height. Mirrored elements keep right-handed frames, so
mirrors need nothing special.

**What the published examples show.** Read on 2026-12-23: 16 of the [example files](https://www.design2machine.com/example-btlx/index.html)
of design2machine, with 148 bars and 46 sheets. One timber program wrote all of them, so they show the habit of one program and
no rule; the schema says nothing about it, and the files are not in the repository.

- Bars have the smaller side as `Width`, however they lie: purlins 160/220, rafters 80/180 and hips 140/240 with Y upwards, sole
  plates 80/160 with Y level. The planks of a log wall are an exception, 180/100.
- Sheets have their thickness as `Height`, and the outline is on side 3.
- Birdsmouths are on side 1, most end cuts on side 2 (we write square ones on side 1), `ReferenceSide` is 3 for every part.
- Equal parts have the same `SingleMemberNumber`: 11 equal rafters are number 14. So it is a number of the list and not of the
  single piece. Each piece is a `Part` of its own there, with `Count` 1. `OrderNumber` is coarser and `AssemblyNumber` empty.

## 4. Meaning of the processings we write

Page numbers are those of the 2.1.0 manual. Where its sketches leave a sign or a reference open (marked **[c]**), we read
how compas_timber (MIT, `src/compas_timber/fabrication`) understands the parameter and followed it. No code was taken.
**[e]**: the example files of another program agree (section 7). Nothing was checked in a viewer (section 8).

**The angle pair.** Four processings say how a face stands by `Angle` and `Inclination`, both interior angles of the wood
that stays: `Angle` between the reference edge and the line of the face on the side, `Inclination` between the side and the
face; 90/90 is square. With `h = 90 - Angle`, `v = 90 - Inclination` for `end` (`h = Angle - 90`, `v = Inclination - 90` for
`start`), the normal of what goes is `(cos h cos v, sin h cos v, -sin v)` in the coordinates of the side, negated for `start`.

**JackRafterCut** trims the whole part at a plane through `(StartX, StartY, StartDepth)` of the reference side.
`Orientation end` removes the side towards the end. We always put the point on the reference edge
(`StartY = StartDepth = 0`), and choose the side to which the plane stands closest to square.

**LongitudinalCut** (p. 12) is a plane along the part through the line `StartY` from the reference edge. `Inclination` is its
angle to the side, positive if it goes down towards the reference edge; the normal of what goes is `(0, -sin i, cos i)`
**[e]**. Without limits it runs over the whole length and right through. `ToolPosition` keeps the saw in the wood that goes:
`right` for a positive inclination, `left` for a negative one. `StartY` may lie beyond the side when little wood stays.

**DoubleCut** (p. 14) is two planes through `(StartX, StartY)`, each with an angle pair. With `Angle1` below `Angle2` the wood
between them goes and leaves a notch in the end **[c]**.

**Drilling** (p. 48): the axis meets a side at `(StartX, StartY)`. `Inclination` is the angle between the side and the axis
(90 for a hole square to the face), `Angle` (0 to 360) turns the horizontal part of the axis from the negative X direction
towards positive Y **[c]**: the inward direction is `(-cos a cos i, sin a cos i, -sin i)`. `DepthLimited no` goes through;
otherwise `Depth` is measured square to the side, down to where the axis meets the flat bottom of the hole (the sketch
points at the middle of the bottom). We write `no` only if the bottom meets the wood of the blank nowhere, whichever sides it has left by;
over a corner it may have passed no side as a whole. A slanting hole whose axis is out while a
part of its bottom still stands in the wood keeps its `Depth`, which is then more than the part is thick: said to go through, it would be
drilled on (by 46.7 mm for a hole of 70 at `Inclination` 36.9). A hole with a value outside the range of the schema, such as a `Depth` over
50 000, is left out and named. Holes may enter at the end faces (sides 5 and 6). A hole that starts inside the wood
and comes out is drilled from there.

**Lap** (p. 31 to 33): a start face through the reference point `(StartX, StartY)` with an angle pair, a floor **square to that face**,
and a second face parallel to the first. *Published* is what the manual draws or says, *observed* what files of other programs
show, *assumed* what only we say.

- `Angle` and `Inclination` stand for the start face as in the pair above. Its line on the side goes through the reference point; the
  manual calls that line the axis of `Inclination`. The angles are those of the wood that stays. *Published, observed.*
- **The floor is square to the start face.** The sketches have a right angle at both ends of `Length`. So with `Inclination 90` it is
  parallel to the side, otherwise it leans: `90 - Inclination` against the side, up towards its far end above 90, down below. *Published.
  Observed:* in the examples the floors of a hip and a valley rafter whose laps have 45 and 135 degrees come out upright in the building, square to
  each other as the wall plates are; with a floor parallel to the side they would lie askew to everything. compas_timber reads it so too.
- `Depth` is measured square to the side, down to the edge where the floor meets the start face, not to the floor straight below the reference
  point. Along the start face that edge is `Depth / sin Inclination` away from the line. *Published. Observed:* the depths there are 12 x sin 45 and 31 x sin 45, so whole numbers along the face.
- `Length` lies in the floor, square to the start face, up to the second face. *Published.*
- `StartY` moves the reference point across the side; `Width` runs from there across the side, also where the start face is oblique. *Published.*
- `Slope` turns the floor within the start face, about its corner at the reference point; positive takes the far edge down. *Published. Observed* in one
  purlin, whose floor comes out square to the length of the building only this way. We write 0 and do not read others.
- `Orientation start`: the lap lies from there towards the end of the part, `end`: towards its start. *Published, observed.*
- With `LeadAngleParallel` and `LeadInclinationParallel` the front and the back wall are parallel to the front of the part. *Published.*
- Which face `FaceLimitedStart` means with `Orientation end` is not said, and nothing is assumed: we limit both, and do not read a lap with only one of them.

We write a `Lap` only with an upright start face (`Inclination 90`), so its floor is parallel to the side. Where a face leans and the floor
does not, as beside the tenon of a brace, it is a `Pocket`. Open at the top; at the front and the back too if it runs across the side. Where a pocket comes out at
one edge or at an end only, it begins at `StartY` and is `Width` wide, with `FaceLimitedFront` and `FaceLimitedBack` for the walls that are there; the
start face is square then. A lap that is open at its far end reaches past the part with both faces limited.

**Up to version 0.6.0 FratoCAD had this wrong**: it wrote and read the floor parallel to the side at any `Inclination`. In such a file every `Lap` whose
`Inclination` is not 90 stands for other wood than was meant; section 9 says how we read them.

**Mortise** (p. 52): a rectangle whose short edge's middle is `(StartX, StartY)`; `Length` runs from there in the direction
`(cos a, sin a)` (`Angle` from the reference edge, counter-clockwise seen from outside), `Width` is centred across, `Depth`
goes down square to the mouth. The mouth can be turned about that short edge: `Slope = 90 - turn`, a positive turn taking its
far end down (the examples of the dovetail mortise, p. 60, show the sense) **[e]**. A slanting mortise is written with a mouth that
rises (`Slope` above 90), so that no wood is left above it; `Depth` is then that along the tool. `Inclination 90`,
`StartDepth 0`, shape square.

**Tenon** (p. 50): trims the part at the shoulder plane through `(StartX, StartY, StartDepth)` and leaves a box standing
**square on the shoulder**. The point is the middle of the box's top edge; `Length` runs from there down into the depth, `Width`
is centred across, `Height` is how far the box stands off the shoulder. `Rotation 90` is no turn. On an oblique shoulder `Length`
runs down along the shoulder. A tenon of ours that is square to its host is just that. One along its beam is a `Tenon` only where the
shoulder is square to the beam; side chosen so that `Length` is the longer side **[e]**.

Round edges are `Shape radius` with `ShapeRadius`, of the tenon and of the mortise, also where the narrow sides are half round:
the radius says it without doubt. A round mortise or a slotted hole whose mouth opens at an edge of the part is left out with a note.

**BirdsMouth** (p. 24 to 27): two faces that meet in a valley. The valley runs from `(StartX, StartY)`, `StartDepth` below the
side, to `StartY + Width`, `Depth` below the side: two different depths make the notch of a hip or valley rafter. `Angle` lies
between the reference edge and the valley seen from above, `Inclination1` and `Inclination2` are measured square to the valley.
For `Orientation start`, `Angle` counts from the direction of the start of the part and the inclinations from that of its end,
for `end` the other way round **[e]**. The first face is the seat. Front and back are never limited, as our notch always goes
right across the rafter. Where the seat would run on beyond the purlin, `WidthCounterPartLimited` ends the notch: the sketches on p. 24
and 27 measure `WidthCounterPart` along the first face, square to the valley, and draw the third face there parallel to the second.
So the third face stands `WidthCounterPart * sin(Inclination2 - Inclination1)` away from the second. Seat and sides of our purlin are
square to each other, where the two are the same.

**Pocket** (p. 46): `(StartX, StartY)` and `StartDepth` below it is one corner of the floor. The axes of the side are turned
about Z by `Angle`, then about the new Y by `Inclination`, then about the new X by `Slope`, right-handed; `Length` lies along
the X found this way, `Width` along Y. The four tilts are the angles between the floor and the walls inside the pocket,
90 for an upright wall, less where it narrows towards its mouth. The order and the sense of the turns and the arcs of the tilts are drawn on p. 46; no example has
a `Pocket`. Always open at the top. A `Pocket` with `Angle`, `Inclination` and `Slope` 0 or a turn about Z alone has its floor parallel to the side whatever its walls do.

**SimpleScarf** (p. 70): the end is cut at `StartX`, blunt for `DepthRefSide` below the side; from there a slope falls over
`Length` to a second blunt face, `DepthOppSide` high measured from the opposite side.

**StepJointNotch** (p. 76 and 77): the strut stands on the side from `StartX`, its back edge. `StrutInclination` is its lean,
`StrutHeight` its height square to its length. `step` carries at the front, its face halving the outer angle, `StepDepth` deep;
`heel` at the back, square to the strut, `HeelDepth` deep; `double` is both. The notch is as wide as the part or, with
`NotchLimited`, `NotchWidth` from `StartY` **[c]**.

**NailContour, CrampContour, ScrewContour**: a row of fasteners of a sheet ([sheathing-fasteners.md](sheathing-fasteners.md), section 6), one straight
`Line` on side 3 or 1, the one they are driven in from. `NailSpacing` is the distance from one to the next; the first sits at `StartPoint`, the last at
`EndPoint`. That both ends count is said nowhere and *assumed* by us, so `FratoCAD.Count` among the user attributes gives the number. 2.1 knows no
diameter of nails and staples and no length and crown of staples: `FratoCAD.Diameter`, `FratoCAD.Length`, `FratoCAD.Crown` say them. A single
fastener cannot be a line; it is left out with a note. Rows that are driven on the site, onto a timber of the next element, are not written: the file is for the
workshop. A message gives their number.

## 5. Ranges (from the 2.1.0 XSD) and what we write

| processing | parameter | range |
|---|---|---|
| all | `ProcessID` | unsigned, unique in a part (we number from 1); `ReferencePlaneID` 1 to 6 |
| JackRafterCut | `StartX` -100000 to 100000; `StartY`, `StartDepth` 0 to 50000; `Angle`, `Inclination` 0.1 to 179.9 | |
| LongitudinalCut | `StartX` -100000 to 100000; `StartY`, `Depth` 0 to 50000; `Inclination` -90 to 90; `Length` 0 to 100000 | |
| DoubleCut | `StartX` -100000 to 100000; `StartY` -50000 to 50000; both `Angle` and `Inclination` 0.1 to 179.9 | |
| Drilling | `StartX` -100000 to 100000; `StartY` -50000 to 50000; `Angle` 0 to 360; `Inclination` 0.1 to 179.9; `Depth`, `Diameter` 0 to 50000 | |
| Lap | `StartX` -100000 to 100000; `StartY` -50000 to 50000; `Angle`, `Inclination` 0.1 to 179.9; `Slope` -89.9 to 89.9; `Length` 0 to 100000; `Width` 0 to 50000; `Depth` -50000 to 50000 | |
| Mortise | `StartX` -100000 to 100000; `StartY` -50000 to 50000; `Angle` -180 to 180; `Inclination`, `Slope` 0.1 to 179.9; `Length` 0 to 50000; `Width`, `Depth` 0 to 1000 | |
| BirdsMouth | `StartX` -100000 to 100000; `StartY` -50000 to 50000; `StartDepth`, `Depth`, `Width` 0 to 50000; `Angle` 0.1 to 179.9; `Inclination1`, `Inclination2` 0 to 180 | |
| Pocket | `StartX` -100000 to 100000; `StartY`, `StartDepth` -50000 to 50000; `Angle`, `Inclination`, `Slope` -179.9 to 179.9; `Length` 0 to 100000; `Width` 0 to 50000; tilts 0.1 to 179.9 | |
| SimpleScarf | `StartX` -100000 to 100000; `Length`, `DepthRefSide`, `DepthOppSide` 0 to 50000 | |
| StepJointNotch | `StartX` -100000 to 100000; `StartY` -50000 to 50000; `StrutInclination` 0.1 to 179.9; widths, depths and `StrutHeight` 0 to 50000 | |
| Tenon | `StartX` -100000 to 100000; `StartY`, `StartDepth` -50000 to 50000; `Angle`, `Inclination`, `Rotation` 0.1 to 179.9; `Length` 0 to 50000; `Width`, `Height` 0 to 1000 | |

A value outside its range makes the processing "not writable": it is left out with a note. Numbers are written with at
most six decimals (directions of the transformation with nine), so values are rounded by 0.5 micrometre.

## 6. Joint to processing

A joint that BTLx knows as a whole is written as that. Everything else is written cut by cut, by the shape the cut **leaves in
the part**, not by the tool the model cuts with: a tool reaches beyond the wood, so it has more faces than the cut. We keep the
faces that leave a trace (0.01 mm of wood does not count) and choose by them. Equal joints therefore give equal processings,
whichever way the part lies in its frame.

| model | on the guest | on the host |
|---|---|---|
| end cut, trim, ridge cut, plane cut | `JackRafterCut`; along the beam `Lap` if parallel to a side, else `LongitudinalCut` | |
| tenon, square on its shoulder (always with `tenon_direction=square`) | `Tenon` | `Mortise`, or `Lap` if it opens at an edge |
| tenon along its beam, oblique shoulder (brace, strut) | for each side of the tenon that has wood beside it a `Lap` where the shoulder is upright on that side, a `Pocket` where it leans | `Mortise` with a `Slope` |
| tenon with a level end (`tenon_direction=flat`) | beside each flat side a `Lap`, at the heel a `Pocket`, at the toe a `DoubleCut`, for the end a `JackRafterCut` | `Pocket` with a level floor, its heel wall leaning |
| birdsmouth, also of hip and valley rafters | `BirdsMouth` | nothing is cut |
| step joint | `JackRafterCut` (toe: two), `DoubleCut` (heel) | `StepJointNotch` |
| dovetail | two `BirdsMouth` for the flanks and a `Lap`; where the toe of an oblique shoulder lies beyond the tip, also a `DoubleCut` | `Pocket` with leaning walls |
| half lap; splice, straight or hooked | `Lap`, hooked two for each beam | the same |
| splice, slanting | `SimpleScarf`, and a `Lap` for the clearance | the same |
| bridle joint | `JackRafterCut` unless it ends square, and one `Lap` for each side of the tenon | `JackRafterCut` likewise, and for the slot a `Lap`, or a `Mortise` where the raw part goes on past its mouth |
| splice, slanting and hooked | two `Pocket`, and a `Lap` for the clearance | the same |
| notch, rectangular guest | nothing is cut | `Lap`, `Mortise` or `Pocket` |
| notch without a partner | by its shape `BirdsMouth`, `Lap`, `DoubleCut`, `Mortise` or `Pocket` | |
| notch, round guest; drilling; bolts and screws with a hole | `Drilling` | `Drilling` |
| slotted hole of a fastener | `Mortise` with `Shape radius` | the same |
| panel outline and holes | `Outline` with `Apertures` | |

The order for a cut with flat faces: two faces that belong to a birdsmouth, one face alone, `Lap` across sides 1 to 4 or a slot across an end,
`Lap` with walls in front or behind, square `Mortise`, `Pocket` with a floor parallel to its side, `BirdsMouth`, `DoubleCut`, `Lap` on the ends, then slanting `Mortise` or `Pocket`, whichever stands closer to square, the
mortise if both do. Of several sides the one to which the cut stands closest to square wins, for a `Lap` with walls in front or
behind then the one with the smaller depth, and then the lower number.

**What lies outside of the part.** A mortise is written only if its mouth lies in the side; a pocket that comes out at an edge or an end
is a `Lap`, and askew to the part a `Pocket` whose limits name the open sides. Values outside of the part remain in these places: a `Lap` that is open at an end is
10 mm longer than the wood, and a `Pocket` reaches 10 mm past every open side; the `StartX` of a `JackRafterCut` is where its plane meets the reference
edge, which for a cut along a long bevel lies beyond the end (the string of a stair by 255 mm); the same holds for `StartX` of an oblique `Lap`.
The `StartX` of a `Drilling` is beyond the end where only the rim of the hole is in the wood.

Why not the processing of the same name:

- **Tenon along its beam on an oblique shoulder.** The BTLx tenon would stick out square to the shoulder. The laps and pockets
  describe our shape exactly, but a machine does not see one tenon in them. Who wants one takes `tenon_direction=square`.
- **StepJoint**, the strut's side: the labels of step and heel on p. 74 contradict those of the notch on p. 76 and 77, also in
  2.4. The cuts are exact and need no reading.
- **DovetailTenon, DovetailMortise**: their foot flares with the flanks and the flank angle ends at 35 degrees; ours has a
  straight foot and any angle up to 45.
- **HipValleyRafterNotch**: `BirdsMouth` carries the hip with its two depths.

**Left out, named once for each kind and reason with its count and the parts, in German and English:** bodies of other
programs (their processings are not known); planes and holes that leave the direction of the beam or of a side by less than
0.1 degrees; a hole or a cavity that comes out at no side; a cut that is no intersection of flat faces; any value outside the
ranges above (a mortise is at most 1000 mm deep and wide); a joint that gives no cut (its warning is repeated). Round sections
become boxes, with a note. A note names up to five parts and gives the number of the others.
A timber or panel for the saw that has no solid is left out as a whole, never written with its drawn length. One note names
these parts with number, name and reason, up to ten, and gives the number of the others; it is in `left_out` and
`left_out_de` too. The other parts are written.

## 7. Checks

- **Geometry** (`crates/frato-io-btlx/tests`): a small reader written for the tests turns the processings back into
  `frato_geom` cuts from section 4 alone, builds the blank and the solid with `frato-kernel`, places it with the
  transformation, and compares volume, surface area, extent and the place and size of every flat face with the solid of the
  original part. This runs for all joints of the table, each as drawn, turned about an odd axis and mirrored. Braces, step
  joints, dovetails, birdsmouths, splices, bridle joints, slanting bars, notches without a partner and cuts along the beam also run with the parts on all four sides
  and in both directions, against volumes derived by hand; the parameters of an end cut, two tenons, a slanting mortise, a
  birdsmouth and two bevels are derived by hand in comments. One table has a purlin (drawn in three ways), a sole plate, a
  square post, a round timber and a sheet, with the size and the side and place of holes on all six sides by the manual's drawing.
- **Whole drawings**: on 2026-12-23 the parts of six drawings (a carport, a hall, three house roofs with 245 to 350 parts, and one with each
  kind of joint) were written, read back and compared the same way: all 1010 in the same place with the same faces and volume, nothing
  left out. This is no test in the repository.
- **Files of another program** (the examples of section 3, on 2026-12-23): from their parameters we worked out by section 4 where
  the faces lie in the building. In a house roof the seats of all 140 birdsmouths come out level and their heels upright along
  the purlins, those on hips and valleys too; the end cuts of the jack rafters come out upright and at 45 degrees in plan, the laps
  upright and along the walls, and the bevels of 19 boards in the slope of the roof. With the angles read the other way none of
  those that are not square does. The slanting tenon of a brace and the mortise in its post, from two files, meet in the same point
  with the same directions. This was a calculation on the side and is no test in the repository.
- **Schema**: every written sample validates against the 2.1.0 XSD. A Rust validator for XSD that we could trust was not
  found, so this is done by hand with .NET, with the schema's X3D include replaced by a stub:
  `$set = New-Object System.Xml.Schema.XmlSchemaSet; $set.XmlResolver = $null; $set.Add("https://www.design2machine.com", "BTLx_2_1_0_local.xsd")`,
  then read each file with an `XmlReader` created with `ValidationType Schema`. `cargo test -p frato-io-btlx --test btlx
  dump_samples -- --ignored` writes the samples to the target folder. The tests check the structure (unique process
  numbers, namespaces, counts, GUIDs, escaped names) themselves.

## 8. Not checked

- No viewer: BtlViewer is not licensed for us and we do not run foreign programs. Our own reader follows the same understanding
  as the writer, so it cannot find a sign that both take wrongly. The places still marked **[c]** are the weak points: the angle of
  a slanting hole, which wood a `DoubleCut` takes, and `StartY` of a limited step notch.
- Round trip through a foreign program.

## 9. Reading (`file.import_btlx`)

A file of another timber program comes in as beams and sheets with cuts, so that one can work on like on one's own drawing. The
reader understands the processings by section 4, the same way as the writer. Where our writer has no example (contours, `CounterSink`,
`DepthBounded`, limits) we read how compas_timber (MIT) understands them; no code was taken.
Any version 2.x is read: names and parameters that exist only later or earlier are simply not there. The older BTL, plain text, is refused.

**Parts.** `Length` is that of the element, X runs along it. Z of the element is the part's Y (its height), so a purlin 140/280 is
140 wide and 280 high in its own frame. A part with an outline on side 3 or 1 is a panel with its holes; arcs become chords that
leave them by at most 0.05 mm, slanting edges (`Inclination` of a contour or a line, 0 is upright) become square and are counted. A closed
`FreeContour` on side 3 or 1 that goes right through a sheet belongs to its outline: with `CounterSink`, or with the tool on the inner side of the line, it is
an opening, with the tool on the outer side the outline itself. Without either a part is a panel if it is at least 300 mm
wide and five times wider than thick, else a beam. `FratoCAD.Section` makes a round timber round again. Every `Transformation` is one
piece. If the `Count` is larger, or there is no place at all, as in a file made only for a machine, the pieces left lie beside each
other along -Y with 100 mm between them, and a message says how many. `at` says where the origin of the file goes.

**Names.** `Designation`, `Storey`, `Group`, `Package`, `Material`, `Comment` and the user attributes go where the writer took them from.
`SingleMemberNumber` is the part number if the file is ours and the drawing has no numbers yet; that of another program becomes the
attribute "Kennzeichen" / "Tag", as with IFC.

**Processings** become what they take out of the wood: a plane cut, a notch between two to six planes, or a hole.

| processing | becomes | not read if |
|---|---|---|
| JackRafterCut | plane cut | |
| LongitudinalCut | plane cut; with a limit at its start or end a notch | limited in depth; a slanting end |
| DoubleCut | notch if `Angle1` is below `Angle2`, else two plane cuts | |
| Drilling | hole | |
| Lap | notch; a face that is not limited is left out | `Slope`, a lead angle of its own, closed at the top, only one of start and end limited with `Orientation end`; `Angle` not 90 together with walls or a `StartY`, as it can be read in two ways where it begins and how the walls stand |
| Mortise | notch, open to the outside also from a `StartDepth`; round ends become square and are counted | `Inclination` not 90 |
| Tenon | plane cut at its end and a notch for each side with wood beside it | `Rotation` not 90 |
| BirdsMouth | notch, with `WidthCounterPart`, and with walls if it is square to the edge | `HeightCounterPart`, a lead angle of its own |
| Pocket | notch, right through if its floor is not limited | `InternalAngle` not 90, closed at the top |
| SimpleScarf | plane cut and notch; its holes are missing and counted | |
| StepJointNotch | one notch for each tooth | with a mortise; the strut leans the other way |
| Marking, Text, NailContour, CrampContour, ScrewContour, StapleContour | nothing, counted among the details | |
| all others, also a `FreeContour` that is not an outline or opening | not read | always |

**Values that are left out** have the default that the schema names for this value of this processing, often not the neutral one: a hole is
limited and 50 deep, `Inclination` of a `LongitudinalCut` is 45, `Angle1` of a `DoubleCut` 45, `StartY` of a `Mortise` 50, both depths of a `BirdsMouth`
20. All of them are in one table, `read/defaults.rs`, and the reader asks for no value beside it.

- *Published:* nearly every element of a processing may be missing (`minOccurs="0"`), and the manual has the same defaults in its tables. By the rules of XML Schema the default
  of an element counts only where the element is there and empty; one that is missing has no value at all. *Assumed:* the default of the manual is meant for that case too, because
  nothing else in the format says what a missing value is. We read both cases alike.
- `MachiningLimits` may be missing as a whole; then its attributes have their defaults: all faces limited but the top.
- `Orientation` has no default and must be there. `StrutInclination` of a `StepJointNotch` may be missing by the schema, but has no default. Without one of them the processing is not read.
  Neither is one with a value that is no number, or no yes or no where one belongs.
- *Published:* the defaults of the values we read are the same in the schemas 2.0.0, 2.1.0, 2.2.0, 2.3.0, 2.3.1 and 2.4.0, except `DepthLimited` of a `Drilling`: `no` in 2.0.0, `yes` since. The `Version` of the file decides, 2.0 or a later one. If it is missing or not made of numbers, a `Drilling` without `DepthLimited` is not read; all else is read as ever.
- Our own files of all versions say every value that we read, except those that do not count: `Depth` of a hole that goes through, `WidthCounterPart` without its limit and `ShapeRadius` of square edges.

`ReferencePlaneID` may be one of the part's `UserReferencePlanes`. What can be meant in two ways is not guessed: the wood stays, and the
message names the kinds of processings with their counts. A cut that takes the whole part is not read either. A cut that takes nothing, such as a square one
exactly at the end, is left out; the details give the count. A plane that misses a corner or an edge of the blank by less than 0.01 mm goes
through it (the file has places and angles rounded, and a face so thin cannot be built), if it moves nowhere in the blank by more than that. One that takes nothing then is left out too. A cut between several
planes keeps them as they are read if it would not fit the timber otherwise: a lap over the whole width that stops 0.005 mm before the far side. Cuts that the model refuses, such as a hole beside the wood, are taken out again and counted.

**Parts that cannot be built.** After the file is in the drawing, the command waits up to 20 seconds for the solids and names each part of which
its cuts leave no solid, with the reason. If some are not worked out by then, a note says how many are open; whether these can be built is
not known at that time. The parts stay in the drawing.

**Our own files up to 0.6.0** have a leaning `Lap` with the wrong floor (section 4). They are known by `ProgramName` and `ProgramVersion` of the `InitialExportProgram`: up to
0.6.0 the floor of such a lap is read parallel to the side, as it was meant, and a warning says that the file has to be written anew before anybody saws from it. Later versions
write no leaning `Lap` at all; whatever comes under a later version or another name is read by section 4. A start face that leans by no more than 1e-6 radians is upright: it is
written as exactly 90 and read without a warning. If an `EditingProgram` says that another program has changed such an old file, its leaning laps are still read as ours,
because nothing in the file tells whose they are; the warning then says that these timbers have to be checked in the drawing.

**What the file does not know:** which timbers meet at a joint, bolts, screws and plates, and bodies.

**Hostile files.** At most 512 MiB, 200 000 pieces, two million cuts, corners and words in all pieces together, a million tags in one
part, 64 levels. Only one part at a time is held as a tree; `Shape` (X3D) is passed over.

**Checks.** Every scene of section 7 is also read back: each part has the volume and the flat faces of the original, nothing is counted as
unread, and no cut has an issue. Parameters that our writer never writes have volumes by hand. Not checked: a file of another program, as
none is in the repository and the site with the examples cannot be reached from where this was written; the names of the elements of
`UserReferencePlanes` are from memory of the format.
