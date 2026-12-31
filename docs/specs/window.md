# Windows and house doors in a wall

What a carpenter builds around a window that a joiner makes: `frato-window` works it out, the commands `windows.*` do it.
In our own words, from trade practice and these public texts:

- Gap between frame and timber, 10 to 15 each side, about 15 in timber frame, 20 to 30 below for the sill:
  [measuring windows](https://www.clean-invoice.com/wissen/allgemein/fenster-richtig-ausmessen),
  [carpenters on gaps](https://bau.de/forum/fenster-tueren/10907.php), [below](https://bau.de/forum/fenster-tueren/11191.php).
- Metal sill at 5° with a second sealing level under it:
  [detail sheet](https://www.keim.com/fileadmin/content/Documents/WDVS/Detailzeichnungen/Detail_3_3_3_Fenster_nachtraegl-Einbau-Metallfensterbaenke.pdf).
  Its drip edge 20 at least and better 40 in front of the facade, ends turned up or with end pieces:
  [Bauhandwerk, table on DIN 18339, DIN 18351 and EN 13914-1](https://www.bauhandwerk.de/download/1324344/Tabelle_1_Metallabdeckungen_-_Fensterbaenke_-_aussen.pdf).
- Reveal boards and the sloped board under the sill in timber walls:
  [details of timber walls](https://sievert.de/_Resources/Persistent/6/f/6/8/6f686ba81f00836e9c36e3288cd6e66128d0499d/doc_bro_akurit_broschuere_holzbau_detailzeichnungen__sde__ain__v1.pdf).
  Window in the insulation layer, insulation over the frame, membrane turned up behind the sill:
  [brochure on sealing windows](https://www.baulinks.de/bkd_file/pro-clima/proclima_Systembroschuere_Fenster_4_0_20260923.pdf).
- Inner sill 30 to 50 in front of the wall: [hausjournal.net](https://www.hausjournal.net/wie-weit-muss-eine-fensterbank-ueberstehen).
- Opening symbol, the tip of the triangle at the handle: [fensterblick.de](https://www.fensterblick.de/fenster-din-links-rechts.html).

Sizes that no source names are our own choice within usual practice and marked with a star. All are values that a carpenter
changes. No proof of strength, tightness or heat; a remark never says that a detail is tight.

## 1. Words

| Word | German | Meaning |
|---|---|---|
| Frame size | Rahmenaußenmaß, Bestellmaß | outer size of the window frame, as on the order |
| Rough opening | Rohbauöffnung | the opening between the timbers, as `wall.opening` knows it |
| Gap | Fuge, Luft | between frame and timbers: sides, top, bottom |
| Setback | Rücksprung | from the outer face of the studs in to the outer face of the frame |
| Cover | Überdeckung | how far something reaches over the frame, seen from the front |
| Reveal board | Laibungsbrett | lines the opening from the frame to the face of the wall |
| Outer, inner sill | Fensterbank außen, innen | |
| Wedge | Keilbrett | sloped timber under the outer sill |
| Support | Tragklotz, Auflager | carries the frame on the sill timber |
| Surround | Montagerahmen | battens around the opening that carry a frame in front of the studs |

Left and right are those of a person **inside** who looks out.

## 2. Sizes

- **Rough opening = frame + gaps** (and the room for a shutter box over the frame). `hold` says which of the two stays when
  the other or a gap changes: `opening` or `frame`. Whoever sets a window into an opening that is there, or names no frame
  size, holds the opening; whoever types a frame size holds the frame.
- A typed frame size with the opening held is taken up by the gaps, the difference at the sides in halves, above and below at the
  top. A gap below nought is refused.
- **Changes by `wall.opening`:** with the opening held the frame follows. With the frame held it stays as ordered, the gaps
  take the difference, and a note says so; an opening that is too small for it is refused. A gap at a side that is then
  below 5 or above 40 is called unusual in the note.
- Gaps: sides 15, top 15, bottom 30. If none is given for the bottom, it is as large as the sills need, at least 30, in steps
  of 5; a given one that is too small for the sills is refused with the size that would do. Doors: bottom 0.

## 3. Installation

One value, `frato_window::Installation`, without a session in it. A window carries it; a group of details may hold it for the
situation "window" later. Depth is counted across the wall.

Boards, sills and the wedge have the value `by_wall`: **the build-up of the wall decides**, now and after every change of the layers. A
typed thickness, or 0 for none, wins.

| Side of the wall | Outside | Inside |
|---|---|---|
| battens in it (ventilated cladding, lining on battens) | reveal boards, sill, wedge | boards and sill |
| sheets only (plaster on wood fibre board) | the layers cover the frame, sill | boards and sill |
| bare studs | nothing | nothing |

| Value | Default |
|---|---|
| Place | `flush`: outer face of the frame at the outer face of the studs. `middle` of the studs, `front`: inner face of the frame at the outer face of the studs, or a free setback |
| Outer cover | 30* at the sides and at the top, to the visible edge, if board or layers lie before the frame |
| Layers | each group (outer sheets, facade, inner sheets, lining) runs to the reveal: behind the board, or as far as the cover if there is none and the layer lies right before the frame, else to the rough opening. A measure of its own is the cover over the frame; 0 ends at the frame |
| Outer reveal board | `by_wall`: 20* thick, from the frame to the face of the wall; the upper one runs through; the sides end 5* above the sill, cut to its slope |
| Outer sill | `by_wall`: aluminium 2*, slope 5°, 40 in front of the facade, 20* under the frame, from layer end to layer end; ends `caps`, `turned_up` or `plain`; or a board of any thickness |
| Wedge | `by_wall`: where 30* or more lie between frame and face of the wall; cut to the slope. Without one the layers run up to the sill |
| Inner cover | 10* |
| Inner reveal board | `by_wall`: 20* thick, from the face of the wall to the frame; the upper one over the sides, the sides on the inner sill |
| Inner sill | `by_wall`: 20* thick, its top level with the lower edge of the frame, 40 in front of the wall, there 30* longer at each side |
| Support | `blocks` 100* long under both uprights, and in the middle under two casements; `rail` all along; or `none` |
| Surround | battens 60* wide around the opening, as deep as the frame stands in front of the studs; made if its middle does |
| Shutter box | none; height, depth and place: `over_frame` in the opening or `before_lintel` in the outer layers |

- **Outer sheets** are the layers outside the studs up to the first battens, the **facade** is everything from there on. Inside
  the same: **inner sheets**, and the **lining** from the first battens on.
- A layer in whose depth the frame lies cannot cover it and ends at the rough opening, or outside the surround.
- The layers below end under the wedge or the outer sill, and under the inner sill.
- Between the studs a board needs its room: the cover is at least the thickness of the board less the gap.
- A frame that would stand out of the wall is refused with the setback that is possible.
- What is too thin to be made (less than 5) is left out.

**The bought window** is drawn simply: frame 70 wide, casement 75 wide and 15 nearer to the room, pane 28, handle at the side away from
the hinge, and the symbol of how it opens. One or two casements, `fixed`, `turn`, `tilt` or `tilt_turn`; hinge `left` or
`right`. It is a bought part: no timber, not numbered, not cut, in none of the timber lists. The window list has it.

**Sliding** (`slide`, `lift_slide`; the second only has another word on the order). Always two leaves, one of them fixed; `hinge` is the side of
the one that moves. The opening in the frame is C = width - 2 × 70, each leaf (C + 75) / 2 wide less 4 of play all round, so they overlap by a
profile. Each is (depth - 4) / 2 deep, the fixed one in the outer half, the other one in the inner half. The handle is at the side where the leaf
closes. The symbol is an arrow the way it goes, half as long as the leaf. 3000 × 2200 gives leaves of 1459.5 and panes of 1309.5. The frame has to be at least 600 wide.

**Two leaves without a post** need no value: the two casements of `leaves=2` meet in the middle.

**Threshold**: the height of the lower piece of the frame instead of 70. In a door opening sliding (then 20 if nothing is typed) or a threshold
makes a terrace door of the house door: a frame all round and leaves with panes that open as `opens` says. Its gap below and its sills stay those
of a door. The list calls it `Terrassentür` and names the threshold that is built, typed or not. If a sliding door gets another way of opening, the 20 stay
as its value, so it keeps its panes; only `threshold=0` makes a house door of it. The lights beside it have no threshold unless they get one of their own.

**Glazing bars**, in every pane alike: so many equal panes, `w = (W - (c - 1) b) / c`, or the middles of the bars from the left (seen from inside)
and the lower edge of the pane. Upright bars run through, level ones go between them. `glued`: up to 10 thick on both faces of the one pane.
`dividing`: as deep as the casement, with a pane of its own in each field. In a pane of 872 × 857 bars of 25 leave 2 × 3 panes of 423.5 × 269. At most 12 panes in
one direction, bars 10 to 100 wide, at least 50 of glass between them and beside them. A house door without a pane refuses them; if a window becomes one, it keeps
them and does not show them.

**Usual glass and bars** from the settings go into new windows, not into a door without a pane, and never make one refuse: bars that do not fit are left out, and
one note names them and the windows.

**For the order** and nothing else: `glass`, `ug` and `uw` (0.1 to 10 W/(m²K), 0 for none), `safety` (adds `Sicherheitsglas` to the glass), `colour_outside`,
`colour_inside`. The U-value of a wall takes no windows into account, so nothing is calculated from these.

**Symbols**: on the outer face of the window in the 3D view, on the sheet of the window from inside, in the elevations of a permit for windows that face the
viewer and that no wall or roof hides. In a ground plan, where the cut meets the opening, the leaves of a terrace door swing as those of a house door do, and the arrow of a sliding one lies 120
inside the wall.

**IFC**: a sliding door has the operation `SLIDING_TO_LEFT` or `SLIDING_TO_RIGHT`, seen along the Y axis of the storey; in a wall along that axis it is
`USERDEFINED` with `SLIDING`. A sliding window gets an `IfcWindowType`, named by its kind and size, with the way both panels open. The values of the order are in the property set of the program.

**Later**, not decided yet: the window as a joiner makes it, with profile sets and corner joints. The data name
the frame by its size and not by its profile, so such a set can be added as one more value.

## 4. Commands

They begin with `windows.`, because `window.` stands for the window of the program. The number of a window is `windows=1`.

| Command | Word | Does |
|---|---|---|
| `windows.create` | fenster, window | at a point or by number of the opening; makes the opening if there is none. `all` (alle) fits out every window opening that has room for one, all at once if they fit together; if not, one after the other shows which ones do not, and these are left out and named with the reason, and only if none fits it is refused. `like` takes everything from another window |
| `windows.edit` | fensterdaten, windowdata | the window as on the order: size, depth, casements, hinge, hold, remark |
| `windows.fit` | fenstereinbau, windowfit | gaps, place, support, surround, shutter box, or `like` another window |
| `windows.outside` | fensteraußen, windowoutside | outer layers, reveal, sill, wedge |
| `windows.inside` | fensterinnen, windowinside | inner layers, reveal, sill |
| `windows.delete` | fensterweg, removewindow | the opening stays |
| `list.windows` | fensterliste, windowlist | the order for the joiner, with the windows in dormers and roofs |

The windows of dormers and the roof windows have no frame in the drawing. In the list they stand after the others, equal ones in one line, as `Gaubenfenster` and `Dachfenster` with the opening: width, and height in the front of the
dormer or up the slope, with the pitch in the remark. Chimneys are no windows. They belong to no storey: with `storey` a note counts them instead.

**One counting.** Openings, windows and doors are counted together through the drawing, and a window has the number of its opening:
`Fenster 2` stands in opening 2, and `wall.opening opening=2` means both. Only further windows between the timbers of one
opening get the next free number, which no opening has then. Until version 0.2.0 windows were counted by themselves. In a drawing in which
a number means two things because of that, a note says once with both numbers that a new window or opening has another number than earlier versions
would have given it, whichever command made it. A drawing begun with one counting never comes to that, and nothing is said there. The numbers in such drawings stay, and nothing is guessed: if `opening=2`
could mean opening 2 with its window as well as a `Fenster 2` in another opening, the command is refused and names both, and
`window=2` says which. A number that no opening has is refused, also if a window has it: the refusal names that window and its `window=`. If only one of them has a window, the opening of that number is taken, with a note. Code: `opening_numbers.rs`.

Without numbers the last four work on the selected windows, or on the only one; several are changed at once. In a door opening
`windows.create` sets a house door: a leaf without a pane, no sills. The bare opening is `öffnung` as before, and those of older
drawings stay bare.

`fenster 1 1500 1200 1200` keeps its order: wall, place, width and height **of the rough opening**, sill. The size of the frame has names
of its own, `frame_width` and `frame_height`.

The window list joins equal windows in one line: position (`F1, F3`), count, kind, frame width and height, frame depth,
casements, how it opens, hinge from inside, height of the sill above the foot of the wall, rough opening, remark. Glazing bars, threshold, glass, Ug, Uw and the
colours have columns only if a window in the list has something there. Of a sliding one the way it opens names the leaf that moves, and it has no hinges.

## 5. What follows what

- The opening belongs to the wall, the window to the opening. Moved, copied or changed walls take their windows along; if a
  wall gets other layers, the installation is worked out anew. Whoever copies or mirrors the timbers of a whole wall gets its windows with it;
  a mirrored wall consists of plain parts, and so does its window. `wall.above` with `openings` makes new windows with the same values.
- If the opening is deleted, its window goes with it, and a note says so. A deleted window leaves the opening, and the layers
  of the wall end at it as before.
- If somebody moves the whole window along its wall, the opening goes with it. Out of the wall it cannot go.
- A dissolved wall leaves the window with the values it had. Parts changed by hand stay as with every construction.
- **Timbers in the opening** (`details.md`, section 4). A drawn post or transom that goes from edge to edge makes two fields of the
  opening, and each of these can be divided again. One command puts a window into every free field, each with its gaps, its supports, its
  boards and its line in the order; the layers of the wall end around each window and cover the timber between them. A window there has the size of
  its field, so its own width and height are refused, and an ordered frame goes by its field with a note. A field under 200 wide or high
  stays open in every layer, and a note names its size. A timber
  that ends in the middle of a field is in the way of a window, and the refusal names it. What reaches no more than 40 into a field is in the gap.
- **A field is the same one after a change if the same timbers and edges of the opening are around it,** whatever its size and its number are then. Its window stays in it with
  number and name, a field without one stays empty, and the layers around a dissolved window stay as they were. If a timber comes or goes, a field goes on in the one that has
  the most timbers, and then edges, in common with it; those with a window choose first. The number of a timber counts as long as the detail is the same one, also when it is drawn on; in another detail a timber is the same if it is at the same place in the
  opening, and counts as much as an edge. A field that gets too small loses its own window and no other one, and a note names that. That
  holds for the last one too: the opening stays with its strips. New fields get windows like the first one, with numbers of their own.
- **The leaf of a door** stands in a field that begins at the floor of the opening or on a threshold, a timber that lies there: in the widest one, and of equally wide ones in the one that has it. If another field is the
  widest after a change, the leaf goes there with its number and name and changes places with what was in it. If no such field is large enough, there is no leaf: it goes, and a note says so.
  Every other field gets a window with one pane that does not open, in the drawing, on the sheet and in the order. Who sets another way of opening for a side light gets it, as such lights
  are often built, and it keeps that. Beside the leaf all layers end at the floor.
- **Detail groups** (`details.md`). `detail.save` with a wall also takes how its windows and house doors are built in, for each detail
  that they have; the first window with a detail counts. `detail.draw` does the same for the one opening. If another detail becomes the usual one
  and has no rules of its own, it takes those of the one before. A new window in a wall of the group is built in like that, a detail
  without such rules goes by the usual one of its situation, and a group without any changes nothing. `like` and typed values win.
  When a wall gets a group, or an opening another detail, the windows there take the rules, and a note names them. Sizes that are
  held stay held.
- The window is in the storey of its wall. A door over the edge of a floor leaves the outer layers that hang down there
  (`Skirt`) as they are: its opening begins at the foot of the wall in every layer.

**Bought parts elsewhere.** Frame, casements, pane, handle and shutter box are auxiliary parts, so no list of timbers, no numbering, no
BTLx file and no weight has them. But they are there in the building, so the check for clashes, plans, STEP and IFC take
them without being asked.

**IFC.** One `IfcWindow` or `IfcDoor` with these parts in it; boards, sills, wedge and supports stand beside it as parts of their own.
The handle is an `IfcDiscreteAccessory` and the shutter box an `IfcShadingDevice` (`SHUTTER`), so that no evaluation counts them as columns or beams;
frame, casements, pane and leaf are `IfcPlate`. A class in the table of names goes before that.
Its overall height and width are those of the opening, as IFC 4 defines them; the size of the frame, how it opens and the
side of the hinges are in the property set `FratoCAD`. A file read again gives the parts, not a window that can be changed.

**Sheet.** `sheet.plan` on one or more parts of one window, with the views left to the program, draws all of it from inside, cut upright with the outside at the left, and cut level with the
outside above. 250 of the wall are around it. The dimensions are the gaps and the frame, and in the upright section
the faces of the wall, of the studs outside and of the frame. The timbers of the wall have no numbers there and count neither in
the list nor in the overall size of the sheet. The weight takes in the window, with 420 kg/m3 for its frame. The
framing plan of a wall or a house stays without windows; `layers=all` shows them.

## 6. Two worked examples

Wall `outer`, from inside: sheet 15, studs 160, sheet 15, counter battens 40, so the studs lie from 15 to 175 and the wall
ends at 230. Opening 1200 × 1200, everything as by default. X from the left edge of the opening, Y from the inner face, Z from the lower edge.

- Frame 1200 − 2·15 = **1170** by 1200 − 15 − 30 = **1155**; Y 97 to 175, Z 30 to 1185.
- Outer layers reach 15 + 30 − 20 = **25** into the opening at sides and top, 0 below. Inner ones 15 + 10 − 20 = **5**, below 30 − 20 = **10**.
- Outer sill: 20 + 55 + 40 = 115 level, so 115 / cos 5° = **115.44** wide and 1200 − 2·25 = **1150** long. Its top is at 30 at the
  back, at 30 − 20·tan 5° = 28.25 at the frame and 30 − 75·tan 5° = 23.44 at the facade.
- Wedge 1150 × 55, upper face 2 / cos 5° = 2.01 lower: **26.24** high at the frame and **21.43** outside.
- Outer boards 55 wide: the upper one 1150, the sides up to 1200 − 45 = 1155, on their outer edge 1155 − 23.44 − 5 = **1126.56** long.
- Inner sill 1190 between the studs, 1190 + 2·30 = **1250** in front, 97 + 40 = **137** deep.
- Inner boards 97 wide: the upper one 1190, the sides 1200 − 5 − 20 − 30 = **1145**.
- Blocks 100 × **55** × 30: 78 − 20 = 58, less 2·sin 5° = 0.17 by which the lower side of the sill leans in, in steps of 5.

**Studs and one sheet outside**, 160 and 15: the first thing that people try. No note, no boards, nothing inside. The frame is the same,
Y 82 to 160. The sheet covers it: it reaches 15 + 30 = **45** into the opening. The sill is 20 + 15 + 40 = 75 level, **75.29** wide
and 1200 − 2·45 = **1110** long. There is no wedge; the sheet runs up to the sill, 30 − 35·tan 5° − 2.01 = **24.93** into the opening.

## 7. Limits

Frame 200 to 6000, depth 40 to 200, gaps 0 to 300, slope 0 to 30°, boards up to 100 thick; the window lies in one wall and in a
rectangular opening. A refusal names these limits. If the opening goes beyond its wall, the wall answers. Not there yet: sashes above each other, windows in roofs, wing walls,
inner doors with lining and architrave.
