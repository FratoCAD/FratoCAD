# Fastening of sheathing

Staples, nails and screws that hold the sheets of walls, floors and roofs. One rule on a layer; every number is reckoned from it.
**The spacings are presets that can be changed. They do not prove the wall**: loads and strength are not looked at, and every list and answer says so.

Marks: **P** published, link given. **A** assumed, not found in a public source. **O** our own choice.

## 1. Sources

| what | source |
|---|---|
| Spacing 150 at edges for nails, 200 for screws, 300 inside for walls (10.8.2); 150 and 300 for floors and roofs (10.8.1); equal along the perimeter (9.2.4.2) | P EN 1995-1-1:2004 (the standard itself; only its numbers are used) |
| Staples: crown at least 6d, 14d in the timber, crown more than 30° to the grain (8.4). In the timber 8d for smooth nails, 6d for others (8.3.1.2), 6d for screws (8.7.2) | P same |
| Equal spacing on all edges of a sheet, vertical joints only on a stud | P [HSBI aid 3](https://www.hsbi.de/media/fachbereiche/campus-minden/ueber-uns/labore-lehrgebiete/labore/labor-konstruktiver-ingenieurbau/leporello/leporello-3-bemessungshilfen-fuer-holztafeln-nach-din-en-1995-1-1-2020-05-25.pdf) |
| Wire 1.53 to 1.8, usual staple lengths 45 and 50 | P [ausbaupraxis.de](https://www.ausbaupraxis.de/klammern--aber-richtig-17112021) |
| At the joint of two wall elements the sheet laps by 27 and is fastened every 70 on the site, with staples or ring nails of 2.1 | a carpenter's answer, December 2026 |
| Contours for nails, staples, screws | P schemas [BTLx 2.0.0](https://www.design2machine.com/btlx/BTLx_2_0_0.xsd), [2.1.0](https://www.design2machine.com/btlx/BTLx_2_1_0.xsd), [2.2.0](https://www.design2machine.com/btlx/BTLx_2_2_0.xsd), [2.3.0](https://www.design2machine.com/btlx/BTLx_2_3_0.xsd), [2.4.0](https://www.design2machine.com/btlx/BTLx_2_4_0.xsd); [BTL V10.6](https://www.design2machine.com/btl/btl_v106.pdf) p. 129 |

## 2. The rule

| value | word | limits | preset |
|---|---|---|---|
| kind | `kind` | staple, nail, screw | staple; screw for floors |
| diameter x length | `size` | 0.5 to 12, 10 to 400 | staple 1.8x50, nail 2.8x65, screw 4.5x60 |
| crown, staples only | `crown` | 4 to 40 | 11 |
| spacing at edges | `edge` | 10 to 1000 | 150 |
| spacing inside | `field` | 10 to 1000 | 300 |
| distance from the sheet edge | `distance` | 5 to 150 | none: middle of the timber behind (section 4) |
| rows at each edge | `rows` | 1 or 2 | 1 |

- Presets: 150 and 300 are P and suit all three kinds. The sizes are O: they reach far enough through a sheet of 15 (50 − 15 = 35, 14 x 1.8 = 25.2) or, for floors, of 22 (60 − 22 = 38, 6 x 4.5 = 27). Crown 11 is O, just above 6d = 10.8. No maker's catalogue.
- **Rows on the site.** What is fastened in the workshop lies on a timber of the element. A place that lies only on timbers of another element is driven when both stand (`is_on_site`, section 5). The same holds in a divided construction for its timbers that are in no element: hip and valley rafters, purlins and the girders that part a floor stand before, an upper top plate with joints of its own and what lies across a joint come on afterwards. A piece that was cut off one of these by hand goes with it as long as it lies in line. Three values are for these:

  | value | word | limits | preset |
  |---|---|---|---|
  | spacing on the site, at edges | `site` | 10 to 1000, or `none`: as `edge` | 70 in walls, none in floors and roofs |
  | another fastener there | `site_kind` | staple, nail, screw, `same` | `same` |
  | its diameter x length | `site_size` | as `size` | staple 1.8x50, nail 2.1x50, screw 4.5x60 |

  70 and the nail of 2.1 are the carpenter's; its length of 50 is O (35 behind a sheet of 15, 8 x 2.1 = 16.8 are needed). His answer was about walls, so floors and roofs get no value of their own. Rows that are on the
  site and cross the sheet as field rows keep `field` and take the fastener of the site. `site_size` alone gives a fastener of the kind of the rule. `site=none` takes the fastener of the site off too.
  **An upper top plate that is put on when the walls stand** (`plate_lap`, the detail "Lapped joint") leaves the edge of the sheet to both plates (O, a carpenter's answer may change it): the row on the lower one, which is in the element, is driven in the workshop, and one on the upper one on the site, with the fastener of the site and the spacing of the edges, not `site`, as that is meant for the joint of two elements.
  A wall that stands directly on another one counts as another element where the inner sheet laps over the joint of the storeys (`floor.md`, section 7), also if neither wall is divided.
  A rule from before that has no `site`: rows on the site stay spaced as at the edges, and nothing changes. All that is said about length, wood behind and room holds for the fastener that is driven there.
- Changing the kind without a size takes the size preset of the new kind; everything else stays.
- The rule is an optional field `fixing` of `frato_wall::Layer`, because walls, floors, roofs, dormers and detail groups all share that type and copying a recipe copies it. Only layers with the role `Panel` take one; others are refused. No rule means nothing is reckoned.
- **Single sheets:** a map `ElementId` → rule or "none" in the document (`sheet_rules.rs`). It goes before the rule of the layer. A sheet drawn by hand can only have this one.

### Typed

Command `sheathing.fasten`, words `beplankung` / `sheathing`, group Modify, undoable. With `elements: "all"`, skip and name constructions without the requested sheet layer. Explicit numbers stay strict; ambiguous layers still need a choice.

    beplankung Wand1 layer=2 kind=staple size=1,8x65 edge=150 field=300

- `elements`: walls, floors, roofs, or sheets. A sheet of a wall stands for its layer; with `only=yes` for itself. Hand-drawn sheets always stand for themselves.
- `layer`: place in the build-up line, counted from 1. Floors and roofs put the name of the slot before it (`above 1`, `below 1`), layers of a dormer its number (`dormer 3 2`). May be left out if there is one panel layer or if a sheet was chosen; otherwise the call is refused and lists the panel layers with their numbers.
- What is not given stays; on a layer without a rule it comes from the presets.
- `kind=none` takes the rule off; with `only=yes` the sheet gets no fasteners. `kind=layer` with `only=yes` puts the sheet back to the rule of its layer.
- Only `elements`: changes nothing and reads back rule, number, rows and remarks (`value.sheathing`, one entry per layer or single sheet).
- `distance=none` goes back to the middle of the timber. `edit.inherit` with `by=sheathing` fastens sheets like another one.
- Several walls: the same layer number in each. If one has no panel layer there, nothing is changed.

Answer: `OSB 15 of Wall 1: 1612 staples 1.8x65 on 26 sheets, 150 at edges, 300 inside. Presets, not a proof.` /
`OSB 15 von Wand 1: 1612 Klammern 1,8x65 auf 26 Platten, 150 am Rand, 300 im Feld. Vorgaben, kein Nachweis.`

### In the window

The list "Constructions" shows the properties of the chosen walls, floors and roofs. Below them stand two boxes and the fields of the table above: "Sheets" chooses the panel layer, "Fastening" its kind or "not fastened". A change asks `sheathing.fasten` for all chosen constructions. Beside the layer stands what holds now: `OSB 15: staple 1.8x65, 150 / 300` or `not fastened`. In a small window the fields scroll, so that the row of the chosen construction can still be read above them.

A chosen sheet shows its rule as a line in its properties. A rule for one sheet alone is given by the command with `only=yes`. A detail group shows no fields of its own: it takes the rule with the layers of the construction it was learned from. In the toolbar the commands stand behind "more": it is full.

## 3. What happens to the rule

| action | rule of the layer | rule of a single sheet |
|---|---|---|
| wall moved, stretched, raised, window moved | stays, rows reckoned anew | stays while the sheet keeps its id; if the sheet goes, a note names it |
| build-up line typed anew | goes to a panel layer of the same material **on the same side of the studs**: first to one of the same thickness, then to one of another, in order. It never changes the side. A note names both layers if the thickness is another one, and the lost rule with the reason if none matches | as above |
| divided into elements | stays | the part that keeps the id keeps it; new sheets follow the layer |
| copied, mirrored | goes along; rows are reckoned on the mirrored sheet | goes along by the id map of the copy |
| detail group learned, given, saved as a file | goes along | is not part of a group |
| sheet deleted by hand | its fasteners go | goes |
| construction dissolved into parts, or mirrored | each sheet gets it as its own rule. Plain parts belong to no element or wall. If site places are lost, a note gives the changes in workshop, site and total counts against the original sheets, also for a mirrored copy. The workshop uses its own spacing, so the total can change. | stays |

Code that rebuilds layers and would drop the field: `walls.rs` (`relayer`, `keeps_layers`), `floor_rules.rs`, `roof_layers.rs`, `dormers.rs`, `details.rs`, `detail_groups.rs` (`give`, `learn`). One function `carry_fixings(old, new)` in `wall_layers.rs` serves them all. The comparison in `keeps_layers` leaves the rule out.

**File:** version 7 if a layer of any construction or detail group has a rule, or the map of single sheets is not empty; the condition stands in `Doc::format` before the one for version 6. The same test decides the version of a file of details. Otherwise nothing changes, byte for byte. Values from a file are checked against the limits above; a rule that breaks them or cannot be read (an unknown kind, a spacing that is no number) is left out and told; its wall, floor, roof or detail group stays. The same holds for groups of details from a file.

## 4. Where the rows run

One pure function in the new `frato-wall/src/fixing.rs`: sheet outline, timbers behind, rule → rows and remarks. It works in the plane of the sheet and knows no document. All numbers in this section are O unless marked.

**Step 1, timbers behind.** From the sheet towards the core of the construction, the first layer of timbers counts (framing or battens); sheets, boards and membranes between are passed through and add to the thickness. Timbers come from the whole wall, floor or roof, not only from the sheet's own element, so a sheet across an element joint is held on both sides. For a hand-drawn sheet: every beam with a side parallel to the sheet (up to 1°) that touches it (up to 0.5 mm). What counts is the side of the timber that lies on the sheet: one of its four, or one that is sawn along it (up to 1° to its axis), as the two slopes of a backed hip rafter. An arris holds nothing, so a hip rafter that is not backed and a valley rafter below its sheets do not count; the end of a post cut to the slope does not either. A timber counts with that side alone, as its end cuts leave it, where it stands now (moved by hand too): behind a plumb cut a jack rafter is longer than its upper side, and the other slope of a hip rafter lies under the next sheet. Bores and notches are not taken off. Beams that no wall, floor or roof made count as well if they touch the sheet on the same side. Outline ∩ sheet = its **strip**.

**Step 2, edges.** Outer outline and holes, neighbouring edges in one line joined. For each edge take the timbers that run along it (up to 1°), begin within 150 of it and overlap it by at least 100 (or wholly, if the edge is shorter).
- **Each stretch of an edge is held by the nearest of them there.** So a sill timber that is shorter than the edge above it holds its length, and what lies beside it takes the next timber. A timber counts only if it holds at least 100 that no nearer one holds.
- Timbers of the element and others do not share a row where each of them holds at least 100 of the edge: the row is parted where the timber changes, each piece ends 20 before that and has its own spacing. A shorter piece goes with the row, and step 8 tells its places.
- An upper top plate that comes on later holds the edge once more, whatever is behind it (section 2). The rows square to it end at the row of the workshop.
- Timbers share one line if every one of them then keeps 10 on both sides of all rows; otherwise each has its own line, and the line further in runs only where the nearer one does not. No place is set twice where two timbers overlap along the edge.
- A stretch of 100 and more without a timber is told as free with its length, each by itself. Timbers up to 2 apart count as touching. One whose strip is under 10 wide is passed over, and the next one within 150 may hold the stretch.
- `u` = distance from the edge to the timber (0 if the edge lies on it), `b` = width of the strip square to the edge. If they differ among the timbers of one line, the largest `u` and the smallest `b` hold. Both are measured where the two long sides of the timber run, so without its end cuts.
- No such timber, or `b` under 10: the edge is **free**, it has no row and is told. Joists or studs that only cross it do not hold it as an edge.
- Distance of the row: `a = u + min(b, 60) / (rows + 1)`. So 15 on half a stud of 60, 30 on a whole one. Reason: the middle leaves the same room to the edge of the sheet and of the timber.
- `distance` typed: `a` = that value if every row then keeps 10 to both sides of the strip, else as above, and told.
- `a − u` under 10: the row is set all the same and told as "too little room". With `rows=2` it falls back to one row first.
- Where the sheet is up to 100 wide and its two opposite edges (up to 1° apart) lie on one strip, that carries one row in its middle, with the edge spacing, for both; `rows=2` gives one row there too, and that is told. On a wider sheet each edge has its own row.

**Step 3, ends.** The line of a row is the edge moved inwards by `a`. It ends where it meets the line of the neighbouring edge. If that edge is free it ends 20 before it, at an inward corner at the end of its own edge. Where no timber at all lies behind, the line is interrupted; every piece ends 20 inside the timber, and pieces without a timber running along are dropped. A line whose ends have changed places (a sharp tip) has no row. An edge under 100 gets only its corners; more than two such edges in a chain (a round hole) are told as one free edge with their whole length.

**Step 4, places.** `n = ceil(L / edge − 0.001)`, at least 1; `n` equal spacings `L / n`, `n + 1` places. Equal and never larger than the preset.

**Step 5, corners once.** A place where two rows meet belongs to the longer row; if equal, to the edge that comes first, counted against the clock from the lowest left corner in the sheet's own frame. The other row starts at its next place.
A place where a row of the site meets one of the hall belongs to that of the site, also if that one is shorter: the last place of the row below lies on the stud of the next element or on the hip rafter, and nobody can set it in the hall. Only if it lies on a timber of the element, as on the rim of a floor beside a joist of the next one, it belongs to the row of the hall.

**Step 6, second row.** Moved inwards by another `min(b, 60) / 3`, its places in the middle of the spacings of the first: `n` places, no corners. One that is nearer than 10 to a place of a first row, a field row or another second row, as in a sharp corner at a hip or a gable, is left out and not counted.

**Step 7, field rows.** Every strip at least 20 wide and 100 long gets a row on its middle line, except for the length where the same timber already carries an edge row. Timbers side by side each get their own, also where they are so narrow that the crowns of their staples meet. The line ends at the edge rows it meets; this **end place is not set**, as the edge row holds there. If the timber ends up to 100 before an edge row with timber all the way (a stud on its sill), the line runs on to that row, and its length counts up to there: a jack rafter whose strip is shorter than 100 gets a place if the row at the hip is 100 or more away. What is left of a line under 100 gets nothing. At a free edge or at the end of the timber it ends 20 before, and that place is set. Then `n = ceil(L / field − 0.001)`.

**Step 8, what a row is.** Each place is told by the timber on whose side it lies (up to 0.5 beside it): in the hall if one of these is in the element, else on the site. A row is parted where that changes, as at the last place of a jack rafter that lies on the hip rafter behind it. A place without any timber (more than 2 beside all) is left out. Rows are cut to their own first and last place. So for every row: number = length / spacing + 1. A row with one place has length 0. All outputs take rows from here.

**Remarks**, gathered per layer: free edges with number and length; too little room, with the timber by `model.called(id)`; fastener too short (less than 14d, 8d, 6d in the timber for staple, nail, screw; the shank of a nail is not known, so 8d); fastener longer than the wood behind the sheet, with the timber and how much wood is there, one line for equal ones. It is measured square to the sheet to the next side along the timber, which in a hip rafter is not the lower one. A side that leans up to 15° to the axis counts too, as in a beam sawn to a taper; what is steeper is an end of the timber and does not count. That is looked at in every place: what lies directly behind the sheet without a gap (up to 0.5) counts together, so the second of two boards of a lintel does not count if there is air between them. Where the two slopes of one timber hold a sheet each and the axes of their fasteners meet before both end, one note names the timbers, how deep the fasteners reach behind the sheet and at which depth the axes meet; the rows stay where they are.

**Layers on layers.** Each layer has its own rule and rows; the layers between count in the length only. Rows of two layers may meet in the same place; that is not looked for.

**Limits:** 10 000 places per sheet, 2 000 000 per drawing. A rule that goes beyond is refused; from a file it is left out and told. A sheet whose outline has more than 1000 corners has no rows; the message says so, and that fewer corners or no fastening for this sheet help, as no spacing does.

## 5. Interface for the plans

Plans show text and rows, never every nail. The type stands in `frato-session/src/sheathing_rows.rs`, as `frato-command` knows neither `ElementId` nor `DVec3`; the plans are made in `frato-session` too:

```rust
pub struct SheathingRow {
    pub key: String,          // "fixing/e12/edge-1", "fixing/e12/e31"
    pub sheet: ElementId,
    pub from: DVec3,          // first own place, on the outer face of the sheet, world
    pub to: DVec3,            // last own place; equal to `from` for a single one
    pub is_edge: bool,
    pub is_on_site: bool,     // lies on no timber of the element of the sheet (section 2); a beam drawn by hand goes with the sheet
    pub kind: FixingKind,     // Staple, Nail, Screw
    pub diameter: f64,
    pub length: f64,
    pub crown: Option<f64>,
    pub spacing: f64,         // as fitted; 0 for a single one
    pub preset: f64,          // as typed, for the text "e = 150": of the edge, the field or the site
    pub count: u32,
}
// Session: pub fn sheathing_rows(&self, sheets: &[ElementId]) -> Arc<[SheathingRow]>   (empty slice: all)
// pub fn fixing_text(rule, language) -> String   (the short text below)
```

- Key as in the scheme of the plans: lower case, `/` between, parts as `e<ElementId>`. These are the list keys. [Plans](drawings.md#fastening-the-sheathing) add the view and guard the identity of the edge or piece.
- Edge rows are numbered against the clock from the lowest left corner of the sheet **in the sheet's own frame, not in the world**, so that turning a wall by 23° keeps every key; holes after the outline; second row `edge-1/row-2`. Field rows carry the id of their timber. Further pieces of the same row get `/2`, `/3`; those on an upper top plate that comes on later stand before those behind it, and of a row that is parted in step 8 the longest piece keeps the key.
- A plan key survives rigid motion and a change of fastener size or spacing. If the outline, a piece or its timber changes, an ambiguous change sleeps and is reported rather than being passed on to another row.
- Order: by sheet id, then edges, then fields. The same drawing gives the same order.
- Short text per sheet or element: `Kl 1,8x65 e = 150 / 300`. It is made by one function, `fixing_text`, in German and English; list, properties and plans all call it.

## 6. Output

**List.** Command `list.sheathing_fasteners` (`beplankungsliste`), a list of its own in the menu beside the hardware, answered in the command line and written as a table with `path`, just like `list.hardware`: neither has a tab in the window or a layout in `list.export`. `list.hardware` stays as it is, row for row and sum for sum. Reason: single fasteners are drawn one by one, these are reckoned from presets.
- One row per element, layer and fastener: element, layer, kind, size, crown, edge spacing, field spacing, sheets, number, of these on site. A layer whose rule has `site` gets a row of its own for what is driven on the site, with that fastener and its spacing in the column of the edge; the other one then counts the hall only. What keeps the spacing of the edges there, as on an upper top plate, is one more row. Hand-drawn sheets outside any element are gathered in a row "no element". Elements by their number, those rows last.
- Below it the sum per fastener for the whole drawing, with a price if the material list has one for `Staple 1.8x65`, else for `Staple` (`Klammer`, `Nail`, `Nagel`, `Screw`, `Schraube`), as in the hardware list. No weight: that of a staple is not known from its size.
- Stands in the answer and under the table in the file: `Reckoned from presets, not a proof. No waste, no packs.` / `Aus Vorgaben gerechnet, kein Nachweis. Ohne Verschnitt und Gebinde.`
- If only this list has content, the note of the empty hardware list points to it.

**BTLx 2.1**, one processing per row on the sheet, on the side that points away from the timbers (3 or 1, see `btlx.md`).

| kind | processing | written | not possible in 2.1, so a user attribute |
|---|---|---|---|
| nail | `NailContour` | `NailLength`, `NailSpacing` | `FratoCAD.Diameter` |
| staple | `CrampContour` | `NailSpacing` | `FratoCAD.Diameter`, `FratoCAD.Length`, `FratoCAD.Crown` |
| screw | `ScrewContour` | `ScrewLength`, `NailSpacing`, `ScrewDiameter` on the segment | none |

- P: names, places and limits of these values; the schema allows them on every part; `UserAttributes` stands before `Contour`; staples have no length before 2.2 and no width before 2.3. P: 2.4 renames to `StapleContour` and `Spacing`.
- P in BTL V10.6 only: a spacing that does not fit may be shared out anew by the machine side, equal and not larger. We write the fitted one, so there is nothing to share out.
- **A, accepted by the project management:** a fastener sits at the start and at the end of the segment. No BTLx manual says so. The user attribute `FratoCAD.Count` gives our number.
- A row with a single place cannot be written as a line. It is left out and told with its number and its sheets.
- No angle of the crown is written; it is the preset of the machine. No `LockoutArea`.
- Rows of the site are left out: the file is for the machine in the hall, and there is no timber behind them yet. The answer says how many places on how many sheets were left out.
- Sheets of the same shape keep the same production number, but the rows belong to the key by which `export.rs` gathers equal parts: different rows give two parts in the file.
- **Reading:** `CrampContour`, `ScrewContour` and `StapleContour` are counted among the details like `NailContour` now; no rule is made. Reason: the file has no layers, and rows do not give back presets. `btlx.md` line 338 and `read/cuts.rs` follow.

**IFC:** on the sheet, set `FratoCAD`, two properties: `SheathingFastening` (text with kind, size, spacings) and `SheathingFastenerCount`. No bodies and no `IfcFastener`: thousands of them would make the file heavy and say no more.

**`model.check`:** kind `sheathing`, lowest severity, one find per layer and remark. Free edges are found for walls only: floors with tongue and groove have them on purpose, there they stand in the answer.

## 7. Display

- A thin line for each row with a stroke of 12 mm across it at every place, 1 mm before the outer face of the sheet; a single fastener is a cross; edge and field rows in magenta, which is neither wood nor steel nor the mark of a selection, a partner or a finding. Not part of the body, not chosen by a click, and nothing snaps to them.
- `view.sheathing` = `auto` (preset: only for the chosen wall, floor, roof or sheet), `on`, `off`; beside `view.labels`, saved like it (`sheathing` in the names of the file, only if it is not `auto`; no higher file version, as nothing but the view depends on it).
- The strokes have their size in the drawing, not on the screen: from far away they shrink into the line, so no rule about pixels is needed. With more than 200 000 places in view only the lines are drawn.
- Cost: 150 sheets with about 10 rows and 60 places each are 1 500 lines and 9 000 points in one buffer. Rows are reckoned once per state of the document, and only if something is to be shown, listed or checked. Goal: under 20 ms for all 150, nothing at all without a rule. The builder measures it.

## 8. Acceptance cases

Spacings 150 / 300, one row. Sill and top plate 60, studs 60; x to the right, z up from the corner of the sheet. "Inner" = without corners.

1. **Whole sheet** 1250 x 2700, half studs left and right (b = 30, a = 15), stud in the middle.
   Sides: 2700 − 2·30 = 2640; 17.6 → 18 of 146.7; 19 each = 38 with corners. Bottom, top: 1250 − 2·15 = 1220; 8.13 → 9 of 135.6; 8 inner each = 16. Middle: 2640 / 300 = 8.8 → 9; 8 inner. **62.** 26 sheets: 1612.
2. **Sheet cut round a window**: 1250 x 2700, cut away x 655 to 1250, z 900 to 2100. Stud 595 to 655 full height, sill timber z 840 to 900, lintel z 2100 to 2200; half studs at x = 0 and 1250.
   Row lines: x = 15, 1235, 625 (a = 30); z = 30, 2670, 870 and 2130 (lintel: b = 100, counts as 60, a = 30).

   | row | L | spacings | inner |
   |---|---|---|---|
   | left | 2640 | 18 | 17 |
   | bottom, top | 1220 | 9 | 8 + 8 |
   | right, below / above | 840 / 540 | 6 / 4 | 5 + 3 |
   | side of the window | 1260 | 9 | 8 |
   | below / above the window | 610 | 5 | 4 + 4 |

   57 inner + 8 corners = 65. Field, stud at 625 below the window 840 → 3 spacings, 2 inner; above 540 → 2, 1 inner. **68.**
3. **Gable sheet** 1250 wide, left 1000, right 1937.5 (slope 3 in 4), sloping plate 60, half studs at the sides, stud in the middle.
   The sloping row lies 30 square to the edge = 30 · 1.25 = 37.5 lower: z = 962.5 + 0.75x.
   Left: 973.75 − 30 = 943.75 → 7, 6 inner. Right: 1888.75 − 30 = 1858.75 → 13, 12 inner. Bottom: 1220 → 9, 8 inner. Slope: 1220 · 1.25 = 1525 → 11, 10 inner. 36 + 4 corners = 40. Middle: 1431.25 − 30 = 1401.25 → 5, 4 inner. **44.**
4. **Narrow strips**, 2700 high.
   150 wide, half stud left (a = 15), whole stud right (a = 30): sides 19 + 19; bottom and top 150 − 45 = 105 → 1 spacing, 0 inner. **38.**
   50 wide, all on one stud: one row at x = 25. **19.**
5. **Two sheets on one stud**, 19 places each, 38 on the stud. Stud 60: rows 15 left and right of the joint, no remark. Stud 45: 11.25, no remark. Stud 36: 9, still 38, remark "too little room".
6. **Floor sheet** 2500 x 1250, joists 60 every 625, the outer two shared with the next sheets.
   Long edges free: short edges a = 15, L = 1250 − 2·20 = 1210 → 9, 10 places each = 20. Three joists inside: 1210 / 300 = 4.03 → 5, 6 places each = 18. **38**, remark: 2 free edges, 5000 mm.
   With noggings 60 under the long edges, shared: long 2470 → 17, 16 inner each = 32; short 1220 → 9, 8 inner each = 16; 4 corners; joists 1220 → 5, 4 inner each = 12. **64**, no remark. The noggings carry edge rows only.
7. **Two rows** (`rows=2`) on case 1 with whole studs of 60 at both sides: a = 20, second row at 40. Sides: 2700 − 40 = 2660 → 18, 19 + 18 = 37 each. Bottom, top: 1250 − 40 = 1210 → 9, 8 inner + 9 = 17 each. Middle: 2660 → 9, 8 inner. 74 + 34 + 8 = **116.** On half studs 30 / 3 = 10: still two rows.
8. **Length**: OSB 15 on the studs and gypsum 12.5 over it, staples 1.53x35 for the gypsum: 35 − 27.5 = 7.5, needed 14 · 1.53 = 21.4: remark. 1.53x50: 22.5, no remark.
9. **File**: drawing without a rule saves the same bytes as before; with one it is version 7; taken off again, the old version.
10. **BTLx** of case 1: 5 `CrampContour`; left row 2640 long with spacing 146.667, bottom row 948.9 with 135.556 (first own place at 150.6), middle row 2053.3 with 293.333. Sum of `FratoCAD.Count` = 62.

11. **Joint of two wall elements**, 2700 high, OSB 15 inside, joint at 4375, `sheet_lap_inside` 27, staples 150 / 300, `site` 70 (`details.md`, section 7).
   Sheet before the joint, 3750 to 4402: the row of the site lies 13.5 from its edge at 4388.5, on the stud from 4375 to 4435. Its ends lie on the middle of the plates, 30 from below and above: 2640 / 70 = 37.7 → 38 spacings of 69.47, **39 places**, with both corners.
   Without `site`: 2640 / 150 → 18, 19 places. Sheet behind it, 4402 to 5625: its edge has 33 of the same stud, so its row lies at 4418.5, in the hall, 19 places.

12. **Hip roof** 9000 x 7000, 40°, overhang 500, rafters 80 every 667, hip rafter 120, OSB 22, screws 150 / 300. The first sheet at a hip has its corners at (0, 0), (2000, 0), (2000, 1250), (957.56, 1250) in its plane.
   The slanting edge is 1574.6 long and lies on the arris. 60 in plan are 67.4 in the slope, so u = 0, a = 30. The edges below and above are free: 1534.6 → 11, **12 places**. Right edge on half a rafter: 1210 → 9, 10 places. Rafter at 1333: 1210 → 5, 6 places. Rafter at 667, from 20 to the row at the hip at 821: 3 spacings, 3 places, the end belongs to that row. **31.**
   With `backed_hips=no` the edge at the hip is free too, and the rafter at 667 ends by itself: 10 + 6 + 4 = **20.**
   Depth in the hip rafter 30 beside the arris: 26.7 in plan, and sin 40° · cos 45° = 0.4545 of the way goes to its other side: (26.7 + 60) / 0.4545 = **190.8**.
   There the axes of the fasteners in both slopes meet at 30 · √(1 − 0.4545²) / 0.4545 = **58.8** behind the sheet; at 55° at **42.2**, which nails 2.8x65 (43 behind the sheet) reach and are told.
   Divided into elements, the 12 at the hip are on the site.

13. **Upper top plate put on later**: case 1 with a lower top plate 2580 to 2640 and that one over it to 2700, `site` 70. In the hall 62: sides 30 to 2610, 2580 → 18, 19 each; 8 inner below and above, 8 in the middle (2580 → 9). On the site 1220 → 9, **10 places** at 2670, not 19.
14. **Sheet 300 over a joint** at 950, 1250 wide, `site` 70, right edge free: each plate has 15 to 930 in the hall (915 → 7) and 970 to 1230 on the site (260 / 70 → 4, 5 places). Hall 19 + 7 + 7 + 8 = **41**, site 5 + 5 + 8 = **18**.
15. **Rims of the element, joist of the next one**, 1250 x 500: the corners at that joist lie on the rims and belong to the hall, 10 + 10 + 2 = **22**; 2 are left for the site.

Every case also turned by 23° and mirrored: same numbers. After a stretch of the wall and undo: the same keys.

## 9. Limits

Cladding boards, battens and membranes take no rule. Cuts and openings that are joints and not part of the outline (a socket) do not take places away. Round timbers, steel and bodies of other programs hold no sheet. No staggering between neighbouring sheets, nor between the two sheets on a hip rafter (told if the fasteners can meet), no angle of the crown, no minimum distances of EN 1995 Table 8.2 and 8.3 (15 at the edge of a timber is less than 10d = 18 for staples of 1.8). One rule for all edges of a sheet. Hall or site is told by where a fastener enters: at the tip of a jack rafter, above all in steep roofs, it can leave the timber again through the plumb cut and end in the hip rafter. At a joint of two wall elements nothing is set in the last stud of the element but its field row. Walls that were mirrored or taken apart may get a few more fasteners at a corner, as the sheet then holds on every timber that touches it.

## 10. Steps for the builder

1. **Rule and rows.** New `frato-wall/src/fixing.rs`, `frato-session/src/sheathing.rs` (command, cache, `sheathing_rows`, `fixing_text`), `sheathing_rows.rs` (`SheathingRow`, timbers behind), `sheet_rules.rs` (rules of single sheets, section 3), `layer_slots.rs`; field in `frato-wall/src/model.rs`; `carry_fixings` and the callers of section 3; `inheriting.rs`, `doc.rs`. Cases 1 to 9.
2. **Output.** New `frato-session/src/sheathing_list.rs`; `frato-io-btlx` (`export.rs`, `processing.rs`, `read/cuts.rs`), `exchange.rs`; IFC; `checks.rs`; `btlx.md`, `lists.md`, `checks.md`. Case 10.
3. **Window and manual.** `scene.rs`, `view.sheathing`, `frato-ui/src/lists/walls.rs`, `lists/details.rs`, `inspector.rs`, `input/words.rs`; manual in both languages with case 1 as the example.

Being changed by others now, so touch late and little: `frato-wall/src/panel.rs`, `fasteners.rs`, joints in `checks.rs` (`rows1`); lists, `frato-lists`, `frato-ui/src/lists/`, `lists.md`, `listen.md` (`quant1`); `doc.rs`, `frato-command/src/lib.rs` (`plan1`, which also adds a condition for version 7); `inheriting.rs` neighbours and `fasteners.md` (`silent3`).
