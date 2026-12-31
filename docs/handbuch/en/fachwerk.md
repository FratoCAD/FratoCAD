# Timber-framed wall

One command draws a wall of visible timbers: sill, posts, rails, braces and plate, with tenons, lapped corners and wooden pegs. In older walls give `pins` again to fill the holes, or select the timbers and use “pegs”. It stays one wall. When you change the height, the posts or an opening, the timbers follow.

For a wall with insulation and sheets use `wall`, see [waende.md](waende.md).

**All sections and distances are usual values and no proof of strength. Whether they hold in your case is for a structural engineer to say, not for the program.**

The buttons are on the tab “Building” of the tools, in the group “Wall”.

## From the line to the list

Button “timberframe”, then the points of the line and Enter at the end. Or type one line:

<!-- frato: expect 1 elements=15 -->
```
timberframe 0;0 4400;0
```

The line is the **outer face**. The wall lies to the left of it when you look from the first point to the second. With `inside=right` it lies to the right, with `inside=left` to the left again. At a new angle the wall keeps its side along the line. Retracing the line (both new ends nearer the opposite old ends) keeps the wall in place, so right becomes left and vice versa. This makes 15 timbers in the group “Timber-framed wall 1”:

- a sill and a plate, 140 × 160,
- two corner posts 160 × 140 and three posts 140 × 140, evenly spaced,
- one row of rails, 120 high,
- a brace at each end.

Add a window and a door. The place counts from the left end of the wall, seen from outside:

<!-- frato: expect 2 elements=17 -->
```
timberframeopening position=1200
timberframeopening position=3100 kind=door
```

![A timber-framed wall with a window and a door](../bilder/fachwerk.png)

A post stands on either side of each opening. A rail runs above each opening and another below the window. The program spreads the other posts again. The sill ends beside the door. With `timberframedata door_sill=through`<!-- frato: pattern --> it runs through below it.

Click a timber, then **Edit timber-framed wall** in its properties. The lengths of all sides are
shown, with the timber's side marked. To edit an opening, click in its clear gap or on its jamb
or rail, then click **Opening**. Its current measurements are filled in under **Constructions**.

Now make the wall higher and move the window to the left:

```
timberframedata height=2700
timberframeopening opening=1 position=1000
```

Check, number and read the list:

```
clash
number production
list production timberframe.csv
```

In the list the timbers are called sill, corner post, post, rail, brace and plate. Their length includes the tenons.

## Corners and closed walls

A line with several points makes walls that belong together. All corners are 90 degrees. `closed=yes` closes the line:

<!-- frato: new -->
```
timberframe 0;0 6000;0 6000;4000 0;4000 closed=yes
timberframedata side=1 length=7000
```

Sill and plate are half lapped at the corners, and a corner post stands there. The sides count from left to right, seen from outside. If a sill or a plate is longer than the longest timber in stock, the program splices it with a half lap over a post. At a corner, corner posts are at least as wide as the wall is thick.

## Posts, rails and braces

<!-- frato: new given fachwerk 0;0 6000;0 -->
```
timberframedata posts=1200/2300/4100
timberframedata rail_heights=900/1700
timberframedata braces=all
timberframedata fields=1/4
timberframedata posts=even rail_heights=even braces=ends
```

- **Posts:** `post_spacing` is the greatest distance. `posts` sets the middles by hand, from the left end of the side. If the wall has several sides, give `side` too.
- **Rails:** `rails` is the number of rows. `rail_heights` gives the upper edges above the foot.
- **Braces:** `braces` is `ends`, `all` or `none`. `fields` names single bays; they count from the left over the whole wall. `kind=cross` sets crossed braces below the windows.

In a wide, low bay the brace stands at 45 degrees and ends before the next post. If the bay is too narrow, or an opening is there, the brace is left out and a message names the bay. Crossed braces are also left out if there is no room below the window to lap them.

## Infill

With a material, every field gets a body that has a weight. `infill_inset` sets it back behind the outer face. Without `infill_thickness` it is as thick as the wall less this inset, also when the wall gets thicker or thinner later. A thickness that you give stays:

```
timberframedata infill=Lehmstein infill_inset=20
timberframedata infill=none
```

## All values

| Value | Meaning | Default |
|---|---|---|
| `height` | height with sill and plate | 2500 |
| `to_floor` | instead of `height`: up to the underside of the floor with this number | |
| `base`, `on_floor` | height of the foot, or the floor the wall stands on | height of the first point |
| `thickness` | thickness of the wall and of all timbers | 140 |
| `sill_height`, `plate_height` | height of sill and plate | 160, 160 |
| `post_width`, `corner_width` | width of posts and corner posts, seen from the front | 140, 160 |
| `rail_height`, `brace_width` | height of rails, width of braces | 120, 140 |
| `post_spacing`, `rail_spacing` | greatest distance of posts, greatest height between rails | 1100, 1100 |
| `brace_gap` | distance between brace and post | 100 |
| `brace_joint` | joint of the braces: `tenon` or `step` | `tenon` |
| `tenon`, `tenon_thickness` | tenons, length and thickness | 60, 40 |
| `tenon_direction` | tenons of the braces: `flat` with a mortise of one depth or `square` to the other timber ([tenon](verbindungen.md#zapfen)). With both the plate comes down from above. Walls of older drawings keep `square` | `flat` |
| `pins` | wooden peg diameter, `0` leaves them out. Where less wood than its own diameter would stay around it, it is missing, and a message names the place. Without a value a tenon that has no room for 20 gets 16 | 20 |
| `door_sill` | sill at doors: `cut` ends beside it, `through` runs through | `cut` |
| `longest` | longest timber for sill and plate | from the list of materials |
| `infill`, `infill_thickness`, `infill_inset` | infill: material, thickness, set back | empty, as thick as the wall |
| `material` | material of the timbers | C24 |

`timberframeopening` takes `width`, `height`, `sill` (height above the floor) and `measure`: whether `position` means the start, the middle or the end. With `opening` and a number you change an existing opening; with `remove=yes` as well it goes away.

You change the defaults for new timber-framed walls in the settings (Ctrl+,) on the “Timber framing” page, or with `usualtimberframe post_width=160`.

## Good to know

**What you changed by hand stays** as long as the timber is still there, as with [walls](waende.md). If a changed length no longer goes with the new values, the timber gets its normal length and a message names it. Moving, turning and copying take the whole wall along; mirrored, they are single timbers. If there are several, select a timber of the wall or give `timberwall=2`. `removetimberframe 1`<!-- frato: run --> deletes it with all its timbers.

**If the floor changes,** the wall goes along: if it stands on the floor, its foot stays on top of it. If it ends under a floor, it reaches up to the underside again. What counts is where the wall stands, not whether you typed `to_floor` or a number. Openings, posts and rails with fixed measures stay where they are. If they no longer fit, nothing changes, and the message gives the reason. With `lift_above=no` in the command for the wall or the floor the timber-framed wall stays as it is.

**Floors and roofs** do not stand on a timber-framed wall by themselves. Give them their corners and their height, see [decken.md](decken.md) and [waende.md](waende.md#dächer).

**The window itself** is only there in walls made with `wall`. In a timber-framed wall the opening stays empty.
