# Windows and front doors

The buttons are on the tab “Building” of the tools, in the group “Window”.

You buy the window itself from the joiner. The program fits it into the wall: it makes the opening in the framing, keeps the gaps free, lets the layers of the wall end at the frame and puts in reveal boards, sills, the wedge under the sill and support blocks. The window belongs to its opening. If you change the wall or the opening, all parts follow.

![A window in an outer wall, cut open in the middle](../bilder/fenster-einbau.png)

## Fitting a window

Button “window”, command `window place`<!-- frato: pattern -->. Click on the wall and press Enter. That is all it takes: you get an opening of 1200 × 1200 with the sill at 900 and a window in it. If you click into an opening that is already there, the window goes in there.

The example begins in a new drawing with an outer wall of 5 m:

<!-- frato: drawing haus expect 2 elements=55 -->
```
wall 0;0 5000;0
window 1 1500
```

The program works it out: opening 1200 × 1200, gap at the sides and top 15, at the bottom 30, so the frame is **1170 × 1155**. The outside of the frame is flush with the studs.

More examples for a long wall that already has three empty openings:

<!-- frato: drawing beispiele table 2 given wand 0;0 16000;0 | fensteröffnung 1 9000 | fensteröffnung 1 11000 | fensteröffnung 1 13000 -->
| Task | Entry |
|---|---|
| Window at 1500 | `window 1500;0` |
| Window in wall 1, 3500 from the start of the wall, opening 1200 wide and 1000 high | `window 1 3500 1200 1000` |
| Window by the size on the order, the frame is 1010 × 1260 | `window 1 5500 frame_width=1010 frame_height=1260` |
| Two casements, hinges on the right | `window 1 7000 leaves=2 hinge=right` |
| Window into opening 2 | `window opening=2` |
| Into all window openings that are still empty | `window all` |

You fit a **front door** the same way: first the door opening, then the door into it. In the wall of the first example that is opening 2:

<!-- frato: drawing haus -->
```
door 1 3500
window opening=2
```

`door all`<!-- frato: pattern --> puts a door into every empty door opening, as `window all` does with windows.

`width` and `height` are always the **opening** between the timbers, `frame_width` and `frame_height` always the **frame** as it stands on the order. Frames are 200 to 6000 wide and high. Sliding and lift-and-slide windows need a frame at least 600 wide. You make just the opening without a window with `opening` or `window opening`. Drawings from older versions have empty openings. `window all`<!-- frato: pattern --> fills them all at once. If one of them is too small, it stays empty, and a message names wall, opening and reason.

If a mullion or a transom from your [detail group](detailgruppen.md#ein-detail-selbst-zeichnen) stands in the opening, each field gets a window of its own, with gaps of its own and in the size of its field. In the list for the joiner equal ones stand in one row with their number. If they are to get wider or higher, change the opening. In a door opening the door stands in the widest field that begins at the floor or on a sill, and each other one gets a fixed window. If a side light is to open, change the way it opens there. A field under 200 stays open, and a message names it.

You describe the window you order with these values:

| Value | Meaning | Default |
|---|---|---|
| `depth` | thickness of the frame | 78 |
| `leaves` | casements, 1 or 2 | 1 |
| `opens` | `tilt_turn` tilt and turn, `turn`, `tilt`, `fixed`, `slide`, `lift_slide` lift and slide | `tilt_turn` |
| `hinge` | hinges `left` or `right`, **seen from inside**. With sliding it is the leaf that moves | `left` |
| `threshold` | flat threshold instead of the lower frame, 10 to 100 high, 0 means none | |
| `bars` | glazing bars in every leaf | none |
| `bar_width`, `bar_kind` | width of the bars, and whether they are glued on (`glued`) or divide the glass (`dividing`) | 25, `glued` |
| `glass`, `ug`, `uw` | glass as text, U-value of the glass and of the window in W/(m²K) | |
| `safety` | `yes` writes “safety glass” into the order | no |
| `colour_outside`, `colour_inside` | colour outside and inside as text | |
| `material` | material of the frame | Wood |
| `remark` | remark for the order | |

Two casements meet in the middle without a post. That is a French casement, and it needs no value of its own.

## Sliding, threshold and glazing bars

A **sliding window** always has two leaves: the fixed one stands outside, the other one slides past it inside. `hinge` says which one moves. `lift_slide` is drawn the same way, only the order says “lift and slide”.

In a door opening it becomes a **terrace door** with panes and a flat threshold of 20. If a terrace door is to open like a front door, give it only the threshold. A sliding door that you change to another way of opening keeps its panes and its threshold; only `threshold=0` makes a front door of it.

The example begins with a new wall of 9 m. The door is window 1:

<!-- frato: drawing terrasse -->
```
wall 0;0 9000;0
door 1 500 3030 2215
window opening=1 opens=slide hinge=right
window 1 5000 bars=2x3 bar_kind=dividing
```

The frame of the door is **3000 × 2200**. Between its sides 3000 − 2 × 70 = 2860 are clear. The leaves overlap by 75 in the middle, so each is (2860 + 75) / 2 − 8 = **1459.5** wide. The window has a pane of 872 × 857. With bars of 25 there are 2 × 3 panes of **423.5 × 269**.

<!-- frato: drawing terrasse table 2 -->
| Task | Entry |
|---|---|
| The left leaf is to slide | `windowdata 1 hinge=left` |
| Lift and slide door | `windowdata 1 opens=lift_slide` |
| Terrace door that swings, with two leaves | `windowdata 1 opens=turn leaves=2 threshold=20` |
| Bars: two panes beside each other, four above each other | `windowdata 2 bars=2x4` |
| Bars at fixed places: upright at 300 and 600, level at 400 | `windowdata 2 bars=300;600/400` |
| Wider bars | `windowdata 2 bar_width=40` |
| No bars any more | `windowdata 2 bars=none` |
| Glass and colour for the order | `windowdata 2 glass=4/18/4/18/4 ug=0.5 uw=0.8 safety=yes colour_outside="RAL 7016"` |

The places count from the left and the lower edge of the pane, seen from inside, to the middle of the bar. Between two bars and beside them 50 mm of glass have to be left, and there are at most 12 panes in one direction. A front door without a threshold has no pane and takes no bars.

Glass and bars that you always use stand in the [settings](erste-schritte.md#einstellungen) under “New windows”. Windows that are already there stay as they are. If the usual bars do not fit into the pane, the window comes without them, and a message says so.

You see how a window opens on its outside in the drawing, on its sheet “From inside” and in the elevations for a building permit: a triangle with its tip at the handle, for sliding an arrow. In the ground plan the arrow lies in the room before the leaf.

## Opening or frame: what stays?

As long as nothing is ordered, the **opening** leads: if you make it wider, the window gets wider.

If you give the size of the frame, the **frame** leads, because it is ordered. The opening goes by it. If you do change the opening later, the frame stays, and the gaps take up the difference. The program tells you, for example: “Window 1 keeps its frame of 1170 × 1155; the gap is 5 at the sides and 15 at the top now.” If the frame no longer fits, it refuses.

<!-- frato: drawing haus table 2 -->
| Task | Entry |
|---|---|
| The window is ordered, the frame is to stay | `windowdata 1 hold=frame` |
| New frame size, the opening stays, the gaps change | `windowdata 1 frame_width=1140 hold=opening` |
| New frame size, the opening follows | `windowdata 1 frame_width=1000` |
| By the opening again | `windowdata 1 hold=opening` |

The middle of the window stays where it is, and so does the height of the sill.

## Gap, place and support

Button “windowfit”. First select a part of the window or type its number. If there is only one window, you need neither.

| Value | Meaning | Default |
|---|---|---|
| `gap_sides`, `gap_top` | gap at the sides (each side) and at the top | 15 |
| `gap_bottom` | gap at the bottom. If you say nothing, as large as sill and wedge need, at least 30, none for doors | |
| `place` | `flush` with the outside of the studs, `middle` in the middle of the studs, `front` in front of the studs in the insulation | `flush` |
| `setback` | instead of `place`: setback from the outside of the studs, negative means in front of it | |
| `support` | `blocks` two support blocks, `rail` a timber all along, `none` nothing | `blocks` |
| `surround` | mounting frame of battens around the opening: `by_wall` only if the window sits in front of the studs, `yes`, `no` | `by_wall` |
| `box_height`, `box_depth` | room for the shutter box on the frame. The opening gets higher or the frame lower | none |
| `box_place` | `over_frame` on the frame, `before_lintel` in front of the lintel | `over_frame` |

Examples for window 1:

```
windowfit 1 gap_sides=10
windowfit 1 place=middle
windowfit 1 setback=20
windowfit 1 box_height=200 box_depth=110
```

## Outside and inside

The defaults go by the **build-up of the wall**:

- **Ventilated cladding** (there are battens): reveal boards on three sides, a sloping sill, and the wedge under it. The layers end behind the boards.
- **Without battens** (render on wood fibre board, or only sheets): no boards. The outer layers cover the frame by 30.
- **Sheets inside:** reveal boards and sill inside. If there is nothing inside, the window has no boards inside either.

If the build-up changes, the parts change with it. What you give yourself stays. With `by_wall=yes` the build-up counts again.

Button “windowoutside”:

| Value | Meaning | Default |
|---|---|---|
| `cover` | how far the reveal covers the frame, up to the visible edge | 30 |
| `reveal` | thickness of the reveal boards, 0 means none | by the build-up 20 |
| `sill` | thickness of the sill, 0 means none | 2 (aluminium) |
| `slope` | slope of the sill in degrees | 5 |
| `overhang` | how far it stands out in front of the wall | 40 |
| `tuck` | how far the sill reaches under the frame | 20 |
| `ends` | ends: `caps` with end pieces, `turned_up`, `plain` | `caps` |
| `wedge` | wedge under the sill | by the build-up |
| `sheets`, `facade` | a measure of its own for the sheathing and for battens and boarding. Negative means: ends before the frame | |
| `reveal_material`, `sill_material` | material | larch, aluminium |

Button “windowinside”: `cover` (10), `reveal`, `sill` (20), `overhang` (40), `ears` (how much longer the sill is at each side in front of the wall, 30), `sheets`, `lining`, `reveal_material`, `sill_material`.

Examples:

```
windowoutside 1 cover=25 overhang=50
windowoutside 1 ends=turned_up
windowinside 1 reveal=0
windowinside 1 sill=25 sill_material=Oak
windowinside 1 by_wall=yes
```

If a window is to be fitted like another one, take `like` and the number of a part of that window. A way of fitting that you often need you keep as a [preset](verbindungen.md) or in your [detail group](detailgruppen.md): fit a window into a wall the way you always do, and take the wall into your group with `keepdetails`. New windows in walls of this group then sit just the same. What you type when fitting comes first.

## Window and wall

- If you move or copy the wall, the windows go along.
- If you move a whole window along its wall, the opening goes along. It cannot leave the wall.
- If you copy a window along the wall, the copy gets an opening of its own.
- If you remove the opening, the window is deleted too. With `removewindow 1`<!-- frato: drawing beispiele run --> only the window goes, and the opening stays. `opening opening=1 remove=yes`<!-- frato: pattern --> closes the opening too.

## Lists, sheets and other programs

- **Window list:** `windowlist windows.csv`<!-- frato: run --> writes the order for the joiner as CSV or Excel, with equal windows in one row: item, number, frame size, thickness of the frame, casements, way of opening, hinges seen from inside, height of the sill, opening and remark. Columns for glazing bars, threshold, glass, U-values and colours join them as soon as a window has something there. The windows in dormers and in the roof stand below as “Dormer window” and “Roof window”, with the size of the opening. They have no frame in the drawing. With `storey` they are missing, because a roof belongs to no storey, and a message says how many there are.
- **Parts lists:** boards, sills, wedge and blocks stand in the lists like other parts. Frame, casement and pane do not, they come from the joiner.
- **Sheet:** click a part of the window or type `select Window 1`<!-- frato: drawing haus run -->, then `plansheet window.pdf`<!-- frato: run -->. The sheet shows the window from inside, in the upright and in the level section, with the wall around it.
- **IFC and STEP:** the window goes along, in IFC as one window with its parts. **BTLx** gets only what the saw cuts: timbers and boards, no aluminium sill ([more about this](austausch.md#btlx-ausgeben)).

## What is still missing

The frame is drawn simply, without profiles and corner joints. Fanlights and corner windows are not there yet. When one window fills the whole opening, heat loss is calculated with its U-value `uw`, not the glazing value `ug`. Interior doors with linings and architraves are not available yet. The program does not draw membranes and sealing tapes. You decide yourself which sealing and which fixing are needed.
