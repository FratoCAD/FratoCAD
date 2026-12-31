# The building for energy advice: list of parts, then the closed envelope

What a survey for energy advice needs from the model. It is derived each time it is asked for; nobody keeps a second model in step.
**A help for planning and no proof**; list and answer say so once. Rests on `u-value.md`, `rooms.md`, `materials.md`. The clear volume of rooms is a package of its own.

- **Stage 1** is the list of building parts. It needs nothing that is not there, and is useful alone.
- **Stage 2** closes the parts to one body, with A, Ve, A/Ve, gaps and IFC. It adds to the same command and renames nothing.

Both come after 0.7.0. Numbers in brackets are the sources at the end.

# Stage 1: the list of building parts

## 1. What a row is

One row for each wall between two corners, side of a roof, floor and opening, also for front, cheeks and roof of a dormer, and for a loose body with a typed value. A part is in the list if a heated room lies on one side of it at least; how many are not is said. A wall is divided where its other side changes. A room against the outer face, even flush with a corner, changes the shares but never their total outside area.

**Areas are those of each part as drawn, for no body is closed yet.** The list says it below its rows: `Flächen wie gezeichnet, Außenmaß je Bauteil. Streifen an Deckenrändern fehlen, die Summe ist nicht die Hüllfläche.` / `Areas as drawn, outside of each part. Strips at the edges of floors are missing; the sum is not the area of the envelope.`

- **Wall**: length of its outer face from corner to corner, times foot to top, under a roof up to its slope. **Floor**: its outline. **Roof**: each side within the outline, along the slope, without overhang and verge. **Body**: its largest face.
- **Opening**: the rough opening in which the frame stands, without plaster and lining [2]; in a roof width by length up the slope.
- **Dormer**: front, both cheeks and its own roof as the studs and slopes give them; what it takes from the roof is off there. Its window is a row without a U-value. Name it separately: the opening number applies to a roof light, not a dormer window. Work out the missing contribution separately (1.32 × 0.58 m at Uw 1.5 gives 1.1484 W/K); the total stays unknown.
- An opening that lies before the end of a wall across is divided like the wall, by its area on each side; only what lies in a part that is listed counts. Walls that are listed only partly are named with the area that is missing.
- **Gross** is with, **net** without the openings. Openings for stairs and chimneys are taken off too and have no row.

**Direction** is that of the outward normal, clockwise from north: its angle from the Y axis less `north` of the project, in whole degrees and as one of eight points, each 45° wide around its middle.
Without `north` it says `nicht gesetzt` / `not set` and nothing else. Pitch: 0° level, 90° upright. Level parts and those between two heated rooms have no direction.

## 2. Heated, and what a part borders on

**Heated** belongs to a room. As long as no room has a name, every room without an explicit setting counts as heated and a note says so; an attic with gables is a room too, so the note names it.
As soon as one has a name, the preset heats only named rooms; explicit settings still take precedence; a note names these. A loft or cellar in which no room is found is not heated. `envelope.set` says otherwise for a room or a storey. Without any room the command is refused, with the gaps that `room.name` gives.

**The written list shows it too**, in a short block of its own: every room with storey, area, heated or not, and why (`Vorgabe` / `preset` or `gesetzt` / `set`). Whoever gets the list by mail has to see that an attic was counted. In the answer the block is `rooms`.

The other side is the first of these that fits:

| `borders` | when | outer surface resistance |
|---|---|---|
| `neighbour` | the wall has `neighbour=heated`: a heated building next door; or a heated room behind another wall that stands against it | Rsi, as towards a room |
| `ground` | the wall or floor has `neighbour=ground`; or a free underside at most 500 above the lowest wall foot in the house (our limit) | 0: a face that touches material has none [7] |
| `heated` | a heated room | Rsi |
| `unheated` | another room, loft or cellar, also behind another wall that stands against it | Rsi |
| `outside` | all else | 0.04, or Rsi behind a ventilated gap |

What a wall borders on is looked up beside both faces, storey by storey, 150 above the floor there. Where a wall **across** meets a face, the stretch goes to what lies beside that, in halves if both sides differ, and to the inner space if one side is outside.

At a corner the line beside a face tells **what** is there, not **how far** the face goes.
Measure to the meeting of the two outer faces in plan, including the end of the wall that
runs through. At a sharp corner this includes the tip beyond the room; at a re-entrant
corner stop short. A tee or a free end is not such a corner.
For an inside angle α and thicknesses t here and s across, the extension from the inside
corner along this wall is (s + t cos α) / sin α. With equal thicknesses it is t cot(α/2).

Where a wall **alongside** stands against a face (a garage, a house next door), what lies behind it counts, over the length of the room there with its walls and from the foot to the top of that wall; above it the wall is free. If no room and no loft lies behind it, the rule for walls across holds.
The stretch keeps its outer length. Only the wall at the heated room is listed, with the U-value of its own layers; of two heated houses both are, each with a `neighbour`. Up to 5 mm between the walls count as none; over a wider joint both are outside. Up to four walls one behind the other are looked through.

For each heated room the list names a missing floor below or cover above, separately from
missing material values. In `missing.boundaries` each entry gives `room`, `side` (`below` or `above`),
`area_m2`, `at` (X, Y in mm in the largest open piece), `opening`, `holds_back` and the English and
German notes. Written lists name them too. Below, subtract all adjoining floor outlines at the
level from the measured room floor. Above, take the open area of the room volume (rooms, section 3).
A gallery open to another heated room or a strip on the wall between rooms is not a gap towards
the cold. Name gaps from **0.05 m²**. Only a gap exceeding the tolerance of the room volume
(**1 %** of the room, at least 0.005 m²) on one side holds back totals; always name such a gap. At both limits allow one millionth of the limit or 1 mm², whichever is larger, for intersections on the plan grid. Do not round the measured area.
The quantities of the parts drawn still stand.

On the same side of one heated storey, decks counted over their whole outlines
share a lap only once, in floor number order. From **0.05 m²** the same
list names the later deck with the full area of the lap and a point in it
(`opening` is false). Only the part off the walls can hold back totals,
by the room tolerance above. A bearing on a wall does not.

A room reaches the first overhead floor in each part of its plan. As for room volumes, a platform
with its underside at most 500 mm above the foot is not a ceiling. A higher floor counts only
over what the lower outline leaves free, or for a room on its other side. Between two heated
storeys, an unnamed void up to and including 500 mm **between** decks belongs to the heated
space: both decks are internal. A higher void is a space of its own. Below a room the nearer
deck screens the lower one too.

An explicit opening does not extend the room through the next storey. Deduct it from net area.
If there is no heated room on its other side, name it with area and point and say that the area
is not in the sum. Such an opening does not hold back totals. Chimneys get no such note.

There is no terrain model. A typed ground contact replaces only open air under the floor, never a room or another deck. The list marks this choice as typed. The same geometry can be a slab beside a cellar or a floor over a passage. Both lists name floors with a free underside counted as outside air and say how to set ground. If a room below makes an entry ineffective, the envelope list says how to remove it. Each floor is named once, even when divided between rooms.

Edges of floors under walls are shared among the spaces in proportion to their areas.
A partition takes no share of its own, even if the same room lies on both sides.
Known limit in 0.9.0: when a dropped ceiling stops short of the walls, its share
of the deck above may include wall strips that the panel itself does not cover.
The listed area and heat loss can then be too small without a warning. `borders` in the session crate gives this without the list.

Heat goes down through a floor with the heated room above it, up through one below unheated space, and up through a floor between heated rooms. `list.u_value` gets `towards=ground` for the same value. How the ground itself insulates (EN ISO 13370) is not reckoned.

## 3. U-value, mass, heat capacity

**U-value** is that of `u-value.md`. If it cannot be worked out, or leaves something out such as joists without `between`, the row says so; a part is never taken for less than it is without a word.

**Typed values**, for existing buildings: U-value 0.05 to 10 W/(m²K), mass 0 to 5000 kg/m², for a wall, floor, roof or loose body; for an opening the U-value. An opening uses its own typed value first. Only one window filling an undivided opening may supply its `uw` instead. A post or other divider leaves the whole opening without a value, even with just one field occupied; enter it with `envelope.set`. A typed value goes before a reckoned one and is marked `eingetragen` / `typed`; the answer has the reckoned one beside it.
Only a roof window can take a U-value in a roof opening. A chimney has no row and rejects a
nonempty value. Changing a window to a chimney drops its value in the same undo step and
says so. On opening a file a stray chimney U-value is dropped with one warning; a chimney
without it needs neither warning nor newer file version.

An opening without a U-value stays empty. A typed mass gives no heat capacity: whoever knows the material enters the layers.

**Mass** is `Σ ρ d` in kg/m² over all layers, timbers with their share. **Two heat capacities**, both `Σ ρ c d / 3600` in Wh/(m²K), with ρ in kg/m³, c in J/(kgK), d in m:

- **whole** (`gesamt`): all layers;
- **inside** (`wirksam, 10-cm-Regel`): from the room inwards, up to whichever comes first [4, 6]: 100 mm; a ventilated gap; the first layer with λ under 0.10 W/(mK), or with such insulation between its timbers; half the thickness, but only if a heated room is on the other side too. Then each side has its value and both count: the row has their sum, the answer beside it `heat_capacity_sides`.

Source 5 takes half the thickness in outer walls too, and 0.08 as the limit; we follow 4, the German practice. Annex A of EN ISO 13786 has a simplified way that we could not read, so the list names the 10 cm rule and not that standard.

## 4. Commands

**`list.envelope`** (`hüllliste` / `envelopelist`) changes nothing: `path` (CSV, XLSX, PDF; without it only the answer), `storey`, `language`. It is a command of its own because `list.u_value` has a row for each layer, and its file would become another one.

```json
{"measured": "as_drawn",
 "parts": [{"part": "wall 1", "kind": "wall", "name": "Süd", "storey": "EG", "construction": "…", "borders": "outside", "azimuth": 180, "compass": "S", "pitch": 90,
   "gross_m2": 30.0, "net_m2": 23.1, "u_value": 0.254, "u_typed": false, "u_reckoned": 0.254, "mass_kg_m2": 583.9, "mass_typed": false, "heat_capacity": 162.4, "heat_capacity_inside": 48.8}],
 "sums": [{"kind": "wall", "borders": "outside", "compass": "S", "net_m2": 23.1, "mass_kg": 13488, "heat_capacity_wh_k": 3751, "heat_capacity_inside_wh_k": 1126}],
 "mass_kg": 13488, "heat_capacity_wh_k": 3751, "heat_capacity_inside_wh_k": 1126,
 "rooms": [{"room": 1, "name": "", "storey": "DG", "area": 72.71, "heated": true, "why": "preset"}],
 "missing": {"u_value": ["opening 1"], "mass": [], "heat_capacity": []}}
```

The columns have the order of `parts`, with units in their heading. Below: net area by kind, border and direction; mass and both capacities, each per m² times net area, parts between heated rooms included, windows and doors not. What is not known is empty (`null`), never 0, and each sum names how many parts it lacks.
Parts, sums and rooms are three sheets in Excel and three tables one below the other in CSV and PDF.

**`envelope.set`** (`hüllwerte` / `envelopedata`), one undo step, takes one of `room`, `storey`, `wall`, `floor`, `roof`, `opening`, `elements`, and: `heated` (`yes`, `no`, `preset`) for rooms and storeys; `u_value`, `mass` (an empty text takes them away); `neighbour` (`heated`, `ground`, `none`) for walls, (`ground`, `none`) for floors. With `none` the drawing decides again.
An opening in a roof is named by `roof` and `opening`. Without any of them the selected parts are meant; what else is selected does not count. A storey keeps no value: its rooms get it.
Refused: a value that does not belong to the target or is outside its limits; a neighbour on a wall between two rooms or a floor with no free underside; a call that sets nothing.

**Notes:** which rooms count as heated and why; no north; how many values are typed; parts without a value; that this is no proof.

## 5. In the file

Version 8, only if one of these keys is there: an older program would lose them on saving. Without them a drawing keeps its version and its bytes. Nothing reckoned is written.

| Key | Where | Value |
|---|---|---|
| `heated` | entry of the room under `rooms`; it may then lack `name` | `true`, `false` |
| `u_value`, `mass` | wall, floor, roof in its recipe, loose body; an opening only `u_value` | number |
| `neighbour` | wall in its recipe | `"heated"`, `"ground"` |
| `neighbour` | floor in its recipe | `"ground"` |

`heated` follows its room as the name does (`rooms.md`, section 4). What says nothing but `heated` goes with a room that is gone, or at the next change of the walls if it never had one, and a note says so; undo brings it back. With a name it waits as the name does, is told with it, and a note says when a room has both again.
`room.name` with an empty name and no room takes all that waits away and names it; naming one room touches no other entry, and a name that waited brings its `heated`. Notes say when rooms have become one and that changes what was set for a part, and when a part of a divided room has it no more.
A value that cannot be used is dropped with a note; the part stays.

## 6. By hand

| Case | Reckoning | Result |
|---|---|---|
| Walls around 10 x 8 m outside, 3 m high, north 0 | 10 · 3; 8 · 3 | S and N 30.00, E and W 24.00 |
| … turned by 23° to the left; or not turned, `north=23` | front 180 - 23 = 157, and SE ends at 157.5 | SE 157°, NE 67°, NW 337°, SW 247° |
| … 2 windows 2.00 x 1.20 and a door 1.00 x 2.10 in the front | 30 - 4.80 - 2.10 | gross 30.00, net 23.10; three rows, no U-value, named as missing |
| Gable roof of 45° on that outline, overhang 500 | 10 · 4 √2 each side | 56.57 twice, pitch 45°, S and N |
| Inner wall, masonry 175, 1800 kg/m³, 1000 J/(kgK) | 0.175 · 1800; · 1000 / 3600; half is 87.5 mm | 315 kg/m²; whole 87.5; inside 43.75 from each side |
| … as a bare outer wall | 100 mm count | whole 87.5; inside **50.0** |
| Plaster 15, sand-lime brick 300, EPS 120, render 10 (densities 1500, 1800, 20, 1900; c 1000, EPS 1270) | 22.5 + 540 + 2.4 + 19; 584 548 / 3600; (22.5 + 85 · 1.8) / 3.6; 1 / (0.17 + 0.0214 + 0.3030 + 3.4286 + 0.01) | 583.9 kg/m²; 162.4; 48.75; U 0.254 |
| Floor whose U-value towards the outside is 1.26 | layers 1 / 1.26 - 0.17 - 0.04 = 0.584; 1 / (0.17 + 0.584) | towards the ground **1.33** |

**A house of 1962**, a survey made up for a trial: 9.99 x 8.49 m outside, walls of plaster 15, brick 300 (λ 0.58), render 25; ground storey 2.50 high.
U = 1 / (0.17 + 0.0214 + 0.5172 + 0.025) = **1.36**. With 1400 kg/m³, the density that DIN 4108-4 has beside λ 0.58 (source 1 of `materials.md`): 22.5 + 420 + 47.5 = 490 kg/m², whole 136.1, inside (22.5 + 85 · 1.4) / 3.6 = 39.3.
North and south walls 9.99 · 2.50 = 24.98 gross each, knee walls 9.99 · 0.46 = 4.60, floor 84.82. Net areas of the walls without the openings of the survey (S 2.01 x 1.38, 1.26 x 1.13, 1.01 x 2.13; N 1.38 x 1.26, 0.63 x 0.76, door 1.01 x 2.13; E and W 1.25 x 1.26 each): see `energy.md`, section 6.

## 7. Limits

No energy demand, no certificate, no temperature factors, no thermal bridges, no gains through glass. One heated zone. A neighbour kept under 19 °C [3] is entered as neither. A wall partly in the ground is divided by hand.
Copies of walls take typed values and neighbours along, but not `heated`, as they take no names along either. A loose body takes typed values only, no layers. The simplifications for surveys, such as measuring over niches, are not applied. Until stage 2 stands on the ceiling at the collar ties, a roof with collar ties counts up to the ridge; a note says so.

# Stage 2: the closed envelope

**Conditions.** the solid build-ups: masonry and concrete as one body, a floor without joists, a slab on the ground, its layers without timbers, and layers on a roof without rafters. the ceiling at the collar ties: the ceiling at the collar ties, with a U-value of its own. How these are drawn and kept is said there; stage 2 has **no keys of its own**.

## 8. Bounds

- **Envelope area A**: the faces between heated rooms and what is not heated, by outer dimensions [2, 3]. **Heated gross volume Ve**: what A encloses [3]. **A/Ve** in 1/m.
- **Sideways**: the outside of the outermost layer that counts for heat; behind a ventilated gap nothing counts [2]. Towards an unheated room the far face of the wall between [2].
- **Below**: the **top of the raw slab** of the lowest heated storey, wherever the insulation lies: on the ground, over a cellar, over outside air [1]. The slab itself is not in Ve.
- **Above**: the top of the uppermost layer that counts for heat: under a cold loft the top of the insulation, in a roof the outermost such layer of the slope [1]. The guide [2] still draws the ceiling at the raw slab, which the committee has called wrong [1].
- **Raw slab** is the layer that carries, of a joist floor the top of the joists. For joists no source says it; it is our choice.
- A **heated neighbour** closes the envelope and bounds Ve but is **not in A**, since no heat is taken to pass [3, § 29].
- **Ve is not the air volume.** The clear volume of the rooms stands on a line of its own, `Luftvolumen der Räume` / `Air volume of the rooms`.

## 9. Closed bodies and gaps

- Each part of section 1 is one plain body with its layers summed, without timbers and joints. Walls meet in the mitre between inner and outer edge; an inner wall ends at the inner face. Walls stand on the raw slab and go to the upper bound or the underside of the roof, past the floors between.
  Slabs go through below them; layers above the slab, and ceilings, end at their inner faces. Roofs are cut upright at the outer face of the walls, and meet at ridge, hip and valley in the plane between the two sides.
- Gross areas are shares of A now. Mass and capacities in all come from the bodies, so a corner is not counted twice; the values per m² do not change.
- **Closed**: the faces, with openings filled, bound the heated rooms, and no edge belongs to one face only. Up to **5 mm** is closed by itself, as in `rooms.md`. A wider gap makes it **open**: no A, Ve or A/Ve, and the list stays that of stage 1.
- **Known limit:** a second ceiling drawn as a deck of its own under another one can lose the strips over the walls, without a message: 54.00 instead of 63.36 m² in a house of one room of 9 × 6 m. Drawn as layers of the deck above (`below="air 100; battens 30; panel 12.5 Gypsum board"`), it counts in full.
- **A gap is named** by storey, both parts or the part and what is missing (`no ceiling over Wohnen`), its middle, width, and height from and to. The 60 widest are listed and the rest counted.

`list.envelope` then has `measured` `closed`, and besides `closed`, `area_m2`, `volume_m3`, `ratio`, `air_volume_m3` and `gaps`: `[{"storey", "between", "at", "width", "from", "to"}]`. New parameter `show`: the window shows the plain bodies and marks the gaps until the next command.

## 10. IFC

`file.export_ifc parts=envelope` writes the plain bodies in place of the timbers, never both. An open envelope is written as drawn, with a note and without A and Ve.

| What | Entity | Sets [7] |
|---|---|---|
| wall | `IfcWall` | `Pset_WallCommon`: `IsExternal`, `ThermalTransmittance`; `Qto_WallBaseQuantities`: `GrossSideArea`, `NetSideArea`, `GrossVolume`, `GrossWeight` |
| slab, ceiling, side of a roof | `IfcSlab` `BASESLAB`, `FLOOR`, `ROOF`, the last in an `IfcRoof` | `Pset_SlabCommon`: the same and `PitchAngle`; `Qto_SlabBaseQuantities`: `GrossArea`, `NetArea`, `GrossVolume`, `GrossWeight` |
| opening | `IfcOpeningElement` with `IfcWindow` or `IfcDoor` | `Pset_WindowCommon`, `Pset_DoorCommon`: the same two |
| room | `IfcSpace` | `Qto_SpaceBaseQuantities`: `NetFloorArea`, `NetVolume` |
| layers | `IfcMaterialLayerSet` | `Pset_MaterialThermal`: `ThermalConductivity`, `SpecificHeatCapacity`; `Pset_MaterialCommon`: `MassDensity` |
| borders | `IfcRelSpaceBoundary` | `EXTERNAL`, `EXTERNAL_EARTH`, `EXTERNAL_FIRE` (another building), `INTERNAL` |

`IsExternal` is true for outside and ground. The common sets have no field for a heat capacity per m² or for "typed"; these, A, Ve and `borders` stand in the set `FratoCAD`.

## 11. By hand

0.00 is the top of the raw slab, 3.00 the top of the insulation on the ceiling.

| Case | Reckoning | A, Ve, A/Ve |
|---|---|---|
| Box 10 x 8 x 3 m, also turned by 23° | 160 + 36 · 3; 80 · 3 | 268.00, 240.00, 1.117 |
| Heated up into a gable roof of 45° whose outer layer meets the wall face at 3.00 | 80 + 108 + gables 32 + roof 113.14; 240 + 160 | 333.14, 400.00, 0.833 |
| The same roof over a cold loft | the ceiling closes it, roof and gables have no row | as the box; ceiling 80.00 `unheated` |
| … 200 of insulation taken off that ceiling | 160 + 36 · 2.8; 80 · 2.8 | 260.80, 224.00, 1.164 |
| … 100 of insulation put under the ground slab | the lower bound stays | as before |
| Box, west wall to a heated neighbour | 268 - 24 | 244.00, 240.00, 1.017 |
| Box with the openings of section 6 | they are parts of A | 268.00, 240.00, 1.117 |
| Box, front wall 50 mm short at the east corner | | open; gap 50, front and east wall, 0 to 3000 |

The front of the box with the insulated wall of section 6, no openings, each layer as long as its middle between the mitres: 3 · (9.990 · 19 + 9.860 · 2.4 + 9.440 · 540 + 9.125 · 22.5) = **16 549 kg**, where stage 1 has 30 · 583.9 = 17 517.
Inside: 3 · (9.125 · 22.5 + 9.225 · 153) / 3.6 = **1347 Wh/K**.

**The house of 1962**, heated up to a ceiling at the collar ties. With `b` the lower bound, `e` where the roof's outer face meets the wall face and `t` the upper bound, `h = e - b`, `d = t - e`, roof 45°:
A = 84.82 + 2 · (9.99 h + 8.49 h + (8.49 - d) d + 9.99 · d √2) + 9.99 · (8.49 - 2 d), Ve = 9.99 · (8.49 h + (8.49 - d) d).

Measures: floor above at 2.50 + 0.22 = 2.72; knee wall 0.80 and room 2.30 high; walls 0.34; rafters and ties 160; insulation 100, lying below, the rest ventilated. Lining and battens of 36.5 are not told; they follow from the areas in the report.

| | b | e | t | A | Ve | A/Ve |
|---|---|---|---|---|---|---|
| Report: underside of the ground floor, top of rafters and ties | -0.17 | 2.72 + 0.80 + 0.0365 √2 - 0.34 + 0.16 √2 = 3.458 | 2.72 + 2.30 + 0.0365 + 0.16 = 5.217 | 342.0 | 426.0 | 0.80 |
| Our bounds, raw slab 60 below the finished floor (40 screed, 20 insulation) | -0.06 | 3.458 - 0.06 √2 = 3.373 | 5.217 - 0.06 = 5.157 | **335.2** | **410.7** | **0.816** |

By our bounds: north and south wall 34.30 each, gables 41.11, slopes 25.20, ceiling 49.18, floor 84.82.
The two differ because the report counts the ground slab and the ventilated 60 above the insulation, and source 1 neither. Each 10 mm on the raw slab gives 0.37 m² and 0.85 m³.
With the report's own bounds the formula gives its 342.0 and 426.0, which checks the geometry apart from the rule.

## Sources

Read on 2026-12-27. DIN V 18599-1 and EN ISO 13786 are not public; their rules are taken from pages that state them, in our words.

1. DIN, answers of the committee on DIN V 18599-1:2018-09, no. 1: <https://www.din.de/resource/blob/799128/a4803a5a7c116127326d6d0bf1f3ee34/auslegungen-din-v-18599-1-data.pdf>
2. Federal guide to energy certificates for non-residential buildings (2023), 3.1.2 and 3.2.2, figures 3-4 and 3-5: <https://fib-bund.de/Inhalt/Leitfaden/Energieausweise/2023-09_Leitfaden-energiebedarfsausweise-nichtwohnungsbau-2023-dl.pdf>
3. Building energy act (GEG, by now titled GModG), § 25 (9) and (10): <https://www.gesetze-im-internet.de/geg/__25.html>, § 29 on buildings in a row: <https://www.gesetze-im-internet.de/geg/__29.html>
4. Planning manual of the sand-lime brick industry, chapter 11 (2018): <https://www.kalksandstein.de/media/08_downloadcenter/12_pka_7_kap11_sommerlicher-waermeschutz_de.pdf>
5. The Concrete Centre, guide to its calculator, after ISO 13790: <https://www.concretecentre.com/TCC/media/TCCMediaLibrary/Products/Dynamic-thermal-properties-calculator-user-guide.pdf>
6. BauNetz Wissen, glossary: <https://www.baunetzwissen.de/glossar/w/wirksame-waermespeicherkapazitaet-7285729>
7. BR 443 (source 2 of `u-value.md`) on surface resistances; buildingSMART, IFC4 ADD2 TC1 and IFC 4.3, the pages of the entities and sets named in section 10
