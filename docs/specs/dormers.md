# Dormers, and roofs that cut each other

Dormers are in the program: section 9 says how those with a shed roof are made, section 10 those with a gable or a hipped roof. So are
roofs that cut each other: `roof.md`, section 7. All of it builds on `roof.md`, above all on section 6 (openings). Sources are at the end; what has none is trade practice or our own choice.

## 1. What is meant

- **A dormer** (*Gaube*) stands in an opening of the main roof. It has a front with a window, two cheeks (*Wangen*) that
  are triangles, and a roof of its own: **shed** (*Schleppgaube*), **gable** (*Satteldachgaube*) or **hip**
  (*Walmgaube*). [WP] [BW]
- **Two roofs that cut each other**: a porch, an annex, a second house at another height, each drawn as a roof of its own.
  Wings with one outline are not meant. They are one roof today, also with eaves at different heights.

## 2. What the user does

- **`roof.dormer`** (gaube / dormer) places it by its front: both ends of it, its middle, or `side`, `position` and `up`.
  Values: `width` over the studs, `height` (at the front, from the main roof up to its own), `pitch`, `overhang`, layers and
  the window; `kind` once there is more than one. Its **depth is not asked**, it follows from height and pitches. With its
  number it is changed or removed.
- Changing the side keeps the distance up the slope unless a new one is given. Without a station on the new side, the front is centred along the eaves. Refuse a front whose middle falls outside the chosen slope, even if it fits on another. If the move fails for lack of room, name the retained distance and how to change it.
- It belongs to its roof as an opening does: it keeps its place seen from above, goes along when the roof is moved, lifted
  or copied, and stands under the roof in the list.
- **`roof.join`** (dachverschneiden / joinroofs) takes two roofs. From then on a change of one works out the other too;
  `remove` parts them again. Without the command, roofs stay as independent as they are today.

## 3. Surfaces

- Over every point of the plan **the higher surface counts**. Each surface loses the part over which another one is higher.
- Surfaces are plane, so two of them meet in a straight line. As the higher one stays, that line is a **valley**, or a
  break where both fall the same way, as above a shed dormer. It is never a hip or a ridge. Where a wall of the upper part
  stands on the lower roof, the line is a wall connection.
- The result is a roof like any other: areas, lengths of valleys, gable walls and lists take it as it is. It is checked like
  one: the lines lie in both surfaces, and the areas in plan add up to what both outlines cover.

## 4. Timbers

- **Main roof:** the opening of today with headers. Its trimmers are double unless said otherwise, since they carry the
  cheeks. [PP] [JLC]
- **Cheeks:** a sill along the trimmer, studs on it, a level plate on top. [PP] [JLC]
- **Front:** a wall with layers and a window on the lower header. [PP] lets the outer wall or the floor carry it;
  what does so here is for the engineer to say, the program does not reckon loads.
- **Shed roof:** rafters from the upper header to the plate of the front. It has to be flatter than the main roof.
- **Gable and hip roof:** the opening ends where the cheeks end. Behind it the main rafters run on under the small roof,
  and **valley boards** (*Kehlbohlen*) lie flat on them; the jack rafters stand on those. [ISB] [JLC]
- **Two roofs:** the smaller one lies on the larger one in the same way. Valley rafters with an open roof below, as in
  one house with wings, come later.

## 5. Values by hand, for the tests

- Shed dormer: depth = front / (tan main - tan own). 1200 at 45° and 15°: 1200 / (1 - 0.26795) = 1639.2.
- Gable dormer, 2400 wide, all at 45°: the ridge lies 1200 over its eaves and ends 1200 behind the cheeks. Each valley
  goes 1200 across, 1200 back and 1200 up: 1200 √3 = 2078.5.
- Every kind, single and double, on the real kernel: no findings in `model.check`.

## 6. Order of work

1. **Shed dormer.** It has no valley. Its cheeks stand on a slope: `Wall::foot` (`wall.md`, section 1). Done.
2. **Cutting surfaces**, `roof.join`, lists, gable walls. The outlines are cut with `i_overlay`, which `frato-floor` uses. Done.
3. **Gable and hip dormers** from both, with valley boards. Done.
4. **Valley rafters** for two roofs that are joined.

## 7. Not in it

Dormers across a ridge, hip or break; a front that goes on from the wall of the house and interrupts the eaves
(*Zwerchhaus*); triangular and curved dormers; proof of strength.

## 8. Decided

1. A dormer is a part of its roof, no construction of its own.
2. The shed dormer comes first, then two roofs that cut each other.
3. The cheeks are walls with layers, not bare studs.
4. Valley boards are the usual way. Valley rafters are a choice, and come later.

## 9. The shed dormer

Code: `dormers.rs` in `crates/frato-roof` (timbers of the roof, rafters of the dormer) and in `crates/frato-session` (command,
front, cheeks). Its parts have the group of the roof and the subgroup "Gaube 1"; their keys begin with `r1/d1/`.

- **Place.** Kept is the middle of the front on the outer faces of its studs, seen from above. So the front stays where it is when
  height, pitch or the roof change, and the depth follows. It goes with the roof when that is moved, lifted, turned or copied.
- **Rafters under the cheeks.** Each cheek gets rafters of its own from the eaves to the ridge, the inner one flush with the inner
  faces of the studs, the second one outside of it (`double`, usual). Studs thicker than a single one stand out over it. A rafter
  that stands less than its width from there gives way. So does the next one beside them, on both sides of the cheek, where the field is
  no wider than allowed without it. If it were, and that rafter stood nearer than half the usual distance, it moves to the middle of
  the field. Where the one that gave way leaves a field wider than allowed, the next one moves to the middle between the cheek and
  the one after it; if that is not enough, the one that gave way stands in the middle of the field instead. Rafters that lean against the ones opposite or carry a collar tie stay.
- **Timber beside the cheeks.** What lies on the main roof ends at the cladding of the cheeks, so there has to be timber under it on the outside: under a full
  counter batten along the cladding, or 20 wide under boards alone. If the rafters under the cheek do not reach that far, a **packing** (Beiholz)
  lies against the outer one, from the eaves to where the cheek ends, 60 high and flush on top, in steps of 10 and at least 30 wide. `double` decides only how much is missing: with two
  rafters of 80 on studs of 120 with 15 on them and a counter batten of 50 it is 120 + 15 + 50 - 160 = 25, so 30; with one it is 105, so 110. If more than 120 is
  missing, as beside a thick cladding, one more rafter stands outside of the others. The clear width between the studs never changes. Where another rafter or the
  packing of the next dormer is in the way, the packing fills the room up to that. At the headers of a roof window or a chimney beside the dormer it ends and goes on behind them, between them
no wider than up to the opening; the headers carry there. A piece of less than 100 is left out.
- **Header above:** as over a window. The rafters of the dormer end at it with a cut that follows its face.
- **Header below:** upright, as thick as the studs, level on top at the height of the roof surface over the front, as high as fits
  between the edges of the rafters beside it, but not lower than 100. The rafters below end plumb at it. So the bottom plate of the
  front lies on the header as a whole.
- **Front:** a wall between the cheeks with one top plate. The rafters are notched over it: the whole plate carries, unless that
  took more than a third of the rafter. What is on its outside ends under the rafters.
- **Sheets** on front and cheeks are no strips narrower than 300, unless a wall is narrower itself.
- **Cheeks:** walls that run through at the corner. Their foot is the surface of the roof, their top the underside of the rafters over
  them; what is on their outside reaches up to the upper edge of those.
- **Rafters:** the outer two flush with the outside of the cheeks, the others evenly between them, no further apart than those of the roof. The
  outer ones run out on the rafters under them. Without a section of their own they are as wide as those of the roof and as high
  as fits against the header: height times the cosine of the angle between both roofs, down to full 20 mm. If only the width or only the
  height was given, the other one goes on following the roof. In drawings of 0.5.0 and before both count as given.
- **Window:** without sizes as large as fits, in steps of 10: between four studs, on the timber of its sill, under a lintel of 160. A
  front without room for one of 200 by 200 gets none, and a note says so. A size that does not fit is refused, with the largest one.
- **Areas:** the roof under a dormer does not count in the lists; its own roof, its cheeks and its front do.
- **Refused:** a roof that is not at least 6 degrees flatter than the main one; a dormer that reaches over the ridge, with how far; one too near
  the verge, with the least distance from there to the middle of its front; one too near a hip, a valley or a break; one that shares the place of its rafters
  with an opening or another dormer. For all of these the rafters under its cheeks count and what is on the outside of the cheeks, whichever reaches further, and at
  the verge the rafter there: 2400 wide on studs of 120 with 15 on them and two rafters of 80 it needs 1200 - 120 + 3 · 80 = 1320, with 300 on them 1500. Also refused: a front with less
  than 200 between the cheeks, or too low for its plates and studs; cheeks with less than 100 behind the build-up of the front.
- **Said:** a front that stands before the wall, over the eaves; a purlin that runs through the dormer.
- **The pitch goes along.** A dormer that was given no pitch has the usual one, and gets it anew when the roof gets another pitch. One with a pitch of its own
  keeps that (`own_pitch`), and the answer of `roof.edit` names those with their pitch. In drawings from before a pitch that is the usual one counts as not given.
- **Usual:** 2400 wide, 1200 high at the front, 15 degrees or what is 6 degrees flatter than the roof, 300 overhang, `studs 120; panel 15`.

- **Layers:** if the roof has layers, its dormers get the same ones (`roof.md`, section 8).

Not made: a roof that reaches over the cheeks, insulation in the cheeks other than by their own layers, a floor or ceiling in
it. A wall that ends at the roof below a dormer does not know of it.

## 10. Dormers with a gable or a hipped roof

`kind` of `roof.dormer` is `shed` (Schleppgaube, usual), `gable` (Satteldach) or `hip` (Walm). What section 9 says of the place, the rafters
under the cheeks, the header below, the sheets, the window and the areas holds for all three. This section says what is different.
Code: `dormer_roofs.rs` in `crates/frato-roof` works out the small roof, `dormers.rs` in `crates/frato-session` its front and cheeks.

**The small roof is a side roof** as in `roof.md`, section 7: a roof of its own with an outline, sides and rules, whose back side runs on until it
meets the main surface. Surfaces, valleys, valley boards, jack rafters and layers come from there. Two things are different, since there
is an opening below it and no wall: a level timber never stops at a wall, and the lining always ends at a gable over the header (below).

### Measures

*W* is the width over the studs, *H* the height at the front, *m* the pitch of the main roof, *p* that of the dormer, *h* the height of its rafters.
Everything counts from the main surface at the front.

- **H** is the height of the roof surface over the outer face of the cheeks. So it is the same measure as on a shed dormer. The ridge lies
  *W*/2 · tan *p* higher.
- **Depth** *H* / tan *m*: there the main roof has the height *H*. **The tip**, where ridge and valleys end, lies
  (*H* + *W*/2 · tan *p*) / tan *m* behind the front.
- **Foot purlin** (Fußpfette): 60 high, as wide as the studs. The rafters are notched over it by the usual birdsmouth of the roof, but by no more than a
  third of their height. Its top is *H* - (*h* - notch) / cos *p*. The cheeks end 60 below that. Under a hip the notch is no deeper than
  60 cos *p*, which counts from 48 degrees on: at the corner a hip rafter comes down by notch / cos *p* below the top of the purlins, and the plates of the
  walls 60 below it have to stay whole.
- **The opening ends** where the top of the foot purlin meets the main surface, so where the cheeks end. There the header lies, and behind it the main
  rafters run on.

### Timbers

- **Main roof:** opening, headers and rafters under the cheeks as in section 9. The rafters behind the header stay as they are.
- **Foot purlins** on both cheeks run out to the verge and carry the last rafters there. At the back they lie on the rafters under the cheeks,
  with a slanting cut in the main surface. A hipped dormer has one over the front too; at the corners they are lapped.
- **Rafters** in pairs, as far apart as those of the roof at most, with its section unless something else is given. Those before the end of the opening stand on
  the foot purlins. Where the main roof is in the way of their tails, these end above it, as high as the valley boards behind them, so that its
  boards go on below; where nothing would be left of them on the purlin, they end plumb at the cheek. The ones behind stand on the valley boards.
- **Ridge board** (Firstbohle), 40 wide and as high as fits over the gable of the front, in steps of 10. It ends on the valley boards.
- **Hip rafters** where hipped: as wide as the rafters, with the same plumb cut, notched over the foot purlins and clear of the walls at every pitch.
- **The front under the verge:** with little overhang the verge rafter stands in the plane of the outer layers of the front. What of them runs round the corner beyond the
  studs then ends under that rafter and falls with it.
- **Valley boards**, 40 thick, on the main rafters behind the opening, from the header to the tip.
- **The gable over the header**, only if the roof has layers between or below its rafters. Behind the header the main rafters run on under the small roof, so over the header
  a triangle stays open from the room into the hollow between both roofs. It is closed upright over the header: a sill cut to the main surface, 40 high at its back edge,
  a plate of 60 under the rafters on each side, and studs of 60 at most 625 apart, the first in the middle, none shorter than 100. All of them are as thick as the header seen
  from above, in steps of 10 from 40 to 60. The sill ends at the valley boards or where the rafters come down to it, whichever comes first, and there the
  plates end plumb. A pair of rafters stands over it. A sloping gable in line with the header would lean into the
  room and meet the hips. **Under a hip** whose rafters cross the header before the ridge, a level plate ends the gable below the hip rafters.
- **Jack rafters beyond the plates.** Under a hip with an overhang those that meet the hip rafter outside of the front and the cheeks have no plate under them: they
  hang on the hip rafter. That is usual up to the common overhangs, if they are screwed to it and to a fascia. They are built, and a hint gives their number.

### Front and cheeks

They are walls that end at a roof as in `roof.md`, section 5, with the same code (`gables.rs`): the cheeks and the front of a hipped dormer
as side walls under eaves, the front of a gable dormer as a gable. So what is on their outside ends under the rafters. The foot of the cheeks is
`Wall::foot`. The overhang at the sides covers at least what is on the cheeks.

**Window:** as large as fits, in steps of 10. In a gable its lintel may reach up between the slopes: both ends of the lintel, 60 beside the window, stay below
the slanting plate. Under a hip it stays below the level plate.

### Layers

Both roofs have the same ones. They end at the valley, in the plane between both surfaces. Behind the opening the main roof has none under the small roof,
where the valley boards lie. Inside, the lining of the small roof, and what is between its rafters, ends plumb at the gable over the header. That gets the same insulation and the same
lining, from the header up to the lining under the rafters and from cheek to cheek. The upright face of the header itself stays as it is.

Under the overhang at the sides the main roof has to be closed up to the valley, or one looks from under the eaves into the house:

- Every layer there goes on until its upper side meets the small roof, and at the back until the valley boards. On the other side it ends at the cladding of the
  cheeks, and behind the tip of that at the rafter under the cheek.
- The tails of the rafters of the small roof end as high as the valley boards are thick. Layers up to that height go on below them. Sheets and boards
  higher up are cut around them, battens end before them.
- What a layer of the main roof gives way to is the outline of the layers of the small roof between its underside and its upper side, seen square to
  the main surface: with their square ends at the eaves, their plumb ends at the verge, and the valley. Where nothing of the small roof is, nothing is cut.
- **Closed at the corners and at the tip.** Boards and sheets of the small roof are cut on the slant along valley, ridge and hip, in the plane between both
  surfaces. Those of the main roof are cut square. So they touch along an edge: along the valley and beside the corner of the eaves their upper edge,
  below the verge the lower one. What is left is a wedge that is open to one side only, from inside or from outside, and no slot that
  goes through, however thick the boards are.

### Changing, usual values

- **Usual:** 2400 wide, 1200 high, as steep as the roof but at most 45 degrees, 300 overhang all around, rafters as those of the roof, two rafters under
  each cheek, `studs 120; panel 15`, with a window.
- `side_overhang` is the one over the cheeks; without it, it is `overhang`. A shed dormer has none.
- **Another kind** keeps place, width, height, layers, overhang and window. If no pitch is given it gets the usual one of its new kind, since 15 degrees is no gable
  and 45 no shed. Its parts are new ones, but for front, cheeks and main roof, whose keys stay.

### Refused and said

- **Refused:** a front too low for the rafters, the cheeks and their plates, with the least height; a pitch below 5 or above 75 degrees; a tip over the ridge of the main roof, with how far; a hipped dormer whose hips would not meet before
  the main roof, with the least height; a dormer too near the verge, a hip, a valley or a break, or too near an opening or another dormer: its
  overhang at the sides and the stretch up to the tip count. Beside another dormer the layers count too: they end square to the small roof, so all of them
  together stand out by their height · sin *p* beyond the eaves. The refusal names the least distance from middle to middle. All else as in section 9, with the
  same words.
- **Said:** rafters shorter than `shortest` that were left out near the tip, and what section 9 says.

### By hand

All on a main roof of 45 degrees, 2400 wide, 1200 high, studs 120, 300 overhang all around, rafters 80 x 200. The notch is 40.

1. **Gable of 45 degrees.** Depth 1200, ridge 2400 above the foot, tip 2400 behind the front. The top of the foot purlin is
   1200 - 160 √2 = 973.73, and so far behind the front the opening ends. The eaves lie 900 above the foot and end 900 behind the front. A valley goes from there
   1500 across, back and up: 1500 √3 = 2598.1, of which 1200 √3 = 2078.5 lie behind the cheeks. Seen from above a surface is 1500 wide, 1200 long at the
   eaves and 2700 at the ridge: 2.925 √2 = 4.137 m², both 8.273 m². The main roof loses (2400 · 1200 + 2400 · 1200 / 2) √2 = 6.109 m². Two cheeks of
   1200 · 1200 / 2 are 1.44 m². The front has 2400 · 1200 + 2400 · 1200 / 2 = 4.32 m² less the window. The board begins at 973.73, where the valley is 1426.27 beside
   the ridge. As in `roof.md` it is 1426.27 √3 - 40 √(2/3) - 40 / √6 = 2421.4 long and 240 wide.
2. **Gable of 30 degrees.** The ridge lies 1200 tan 30 = 692.8 higher, the tip 1892.8 behind the front. Behind the cheeks a valley is
   √(1200² + 2 · 692.8²) = 1549.2 long, in all √(1500² + 2 · 866.0²) = 1936.5. A surface is 1500 wide, 1326.8 long at the eaves and
   2192.8 at the ridge: 2.6397 / cos 30 = 3.048 m². The main roof loses (2.88 + 1200 · 692.8) √2 = 5.249 m². The planes meet at an angle with
   the cosine cos 30 · cos 45, 52.24 degrees: the board is 200 / sin 52.24 = 253, so 260 wide.
3. **Hipped, 45 degrees.** The hips meet 1200 behind the front, and the ridge is 1200 long. A hip goes from the corner of the eaves 1500 across, back and
   up: 2598.1. The front surface is a triangle of 3000 by 1500, 2.25 √2 = 3.182 m², each side (2.925 - 1.125) √2 = 2.546 m². With one pitch
   the whole is 8.273 m² as under the gable. Eaves 3000 + 2 · 1200 = 5400.

4. **The gable over the header** of 1: over the front edge of the header the rafters meet 2400 - 200 √2 - 973.73 = 1143.43 above it. Thickness 80 / √2 = 56, so 50; sill
   50 + 40 = 90 high. Between the valley boards it is 2 (2400 - 973.73 - 50 - 40 √2 - 240 √1.5) = 2051.5 long; the middle stud 1143.43 - 60 √2 - 90 = 968.58, those beside it 595 less at their inner edge: 373.58.
   Under the hip of 3 the level plate ends below the hip rafters at 1200 - 40 / √2 - 230 √1.5 = 890.03, and the middle stud is 740.03 long.

On 60 degrees a hipped dormer of 45 and 2400 width needs *H* above (1200 + 100) tan 60 - 1200 = 1051.7.

Two gables as in 1 need 2 (1200 + 300) = 3000 from middle to middle, and under layers of 85 in all 3000 + 2 · 85 sin 45 = 3120.2.

The lowest front on 45 degrees with a pitch of 45: 160 √2 for the rafter over its notch, 60 each for the foot purlin and the plate of the cheek, 60 √2 for the
slanting plate at its foot, and a stud of 100: 220 + 220 √2 = 531.1.

### Not made

Valley rafters over an open roof below, a half hip, another pitch for the hipped front than for the sides, a triangular dormer, purlins or collar ties in the
small roof, supports under its ridge board, a timber under the ends of the boards at the laid valleys (a hint counts them, `roof.md`, section 8). Between the end of the cheeks and the valley the lining keeps to the line of the cheeks.

## Sources

- [WP] <https://de.wikipedia.org/wiki/Dachgaube>: kinds and parts.
- [BW] <https://www.baunetzwissen.de/bauen-im-bestand/fachwissen/dach-konstruktion/historische-dachgauben-3010573>: kinds.
- [PP] <https://www.planningportal.co.uk/permission/common-projects/loft-conversion/building-regulations-new-dormer>:
  trimmers, double rafters under the cheeks, what may carry the front.
- [JLC] <https://www.jlconline.com/how-to/framing/framing-gable-and-shed-dormers_o>: headers, cheeks on the rafters, valleys
  laid on the main roof.
- [ISB] <https://www.isb.bayern.de/fileadmin/user_upload/Berufliche_Schulen/Berufsschule/Material/Aufgaben_math._zeichn._Grundlagen/Bautechnik/ZIM_LF11_mK.pdf>:
  the valley board as a task in the training of carpenters.
