# Stairs

The buttons are on the tab “Building” of the tools, in the group “Stair”.

This version builds stairs with two strings, closed or cut. They run straight or turn, by a quarter or right back, on a landing or with winding steps. If you wish, they get a railing. You give the first step, the direction and the storey height. The program divides the steps and makes the timbers with all housings and cut-outs. Like wall, roof and floor, it stays a stair: if you change the height, the width or the steps, the timbers follow.

![A straight stair with 15 rises](../bilder/treppe.png)

## Making a stair

Button “stair”, command `stair first-step direction-point`<!-- frato: pattern -->. The first point is the front edge of the first step on the lower floor. The second only gives the direction in which the stair goes up. How long the stair gets follows from the steps.

The storey height counts from finished floor to finished floor, so with everything that lies on the floor. There are three ways to give it. If it is missing, the program asks for it:

<!-- frato: table 2 pattern=3 -->
| Task | Entry |
|---|---|
| Height as a number | `stair 0;0 0;4000 height=2700` |
| The second point lies on the upper floor | `stair 0;0 0;4000;2700` |
| There is already a floor over the first step | `stair 2000;1000 2000;5000` |

In a new drawing the first line gives 32 timbers in the group “Stair 1”: 2 strings 50 × 310, 14 treads, 15 risers and an exit tread that is flush with the upper floor. There are 15 rises of 180 and a going of 270. With `open stair` instead of `stair` it is made without risers.

The values:

| Value | Meaning | Default |
|---|---|---|
| `height` | storey height | see above |
| `width` | width of the stair, clear between the strings | 900 |
| `steps` | number of rises. The upper floor counts as the last step: 15 rises are 14 treads | by the rule |
| `rise` | instead of `steps`: the rise, roughly; the number follows | |
| `going` | going, from front edge to front edge | by the rule |
| `run` | instead of `going`: the run, from the first to the last front edge. The exit tread comes on top | |
| `form` | `straight`, `quarter_landing` quarter turn with a landing, `half_landing` half turn with a landing, `quarter_winding` quarter turn with winding steps, `half_winding` half turn with winding steps | `straight` |
| `strings` | strings: `closed` with the steps housed in them, `cut` with the steps lying on them | `closed` |
| `side` | the stair lies to the `left`, to the `right` or on both sides (`middle`) of the line | `middle` |
| `risers` | with risers | yes |
| `railing` | [railing](#geländer): `none`, `left`, `right`, `both` on both sides | `none` |
| `material` | material | C24 |
| `name` | name of the stair, which is also the group of its timbers | “Stair 1”, “Stair 2” … |

Width, treads, strings, housings, nosing and the height of the handrail that you always use are set once in the settings (Ctrl+,) on the page “Stairs and railings”, or with `usualstair tread_thickness=50 string_thickness=60`. They count for every new stair in every drawing. What is there already stays. The defaults in the tables here are the delivered ones.

## How the steps are divided

By default the program looks for a rise close to 180. It uses the step rule for the going: 630 minus twice the rise, but never less than `least_going` (default 230). With a total height of 2700 and 13 rises, that gives 230 instead of 214.6. What you fix stays fixed. The rest goes by it.

If a measure lies outside the limits, the program builds the stair all the same and tells you. With `stairdata 1 steps=13`<!-- frato: pattern --> for example: “The rise is 207.7 mm; the limits are 140 to 200 mm.” **Read these notes.** You change the limits with `stairparts`:

| Value | Meaning | Default |
|---|---|---|
| `least_rise`, `most_rise` | lowest and highest rise | 140, 200 |
| `least_going` | least going | 230 |
| `least_stride`, `most_stride` | two rises and one going | 590, 650 |
| `least_width` | least width of the stair | 800 |
| `least_inner` | least going of winding steps at the inner string | 100 |
| `most_flight` | most rises without a landing | 18 |
| `least_headroom` | least headroom, see below | 2000 |

## Closed or cut strings

![A stair with cut strings](../bilder/treppe-aufgesattelt.png)

In a stair with cut strings the strings are cut out in steps at the top, and the treads lie on them:

<!-- frato: new -->
```
stair 0;0 0;4000 height=2700 strings=cut
stairparts 1 rest=180 overhang=50
```

| Value | Meaning | Default |
|---|---|---|
| `rest` | wood that is left of the string below the cut-outs, measured square to the slope | 150 |
| `overhang` | how far the treads stand out over the string on each side | 40 |

Unlike in a stair with closed strings

- the width of the stair (`width`) is the length of the treads, with the strings standing below them,
- each riser stands on the tread below it, so the treads are deeper by the thickness of the riser,
- the strings run on at the top, 60 mm below the exit tread.

Instead of `stair … strings=cut`<!-- frato: pattern --> you can also type `cut stair`. `stairparts 1 strings=closed`<!-- frato: pattern --> turns it into a stair with closed strings again. The treads only lie on the strings. You put in yourself what fixes them.

## Stair with a landing

![A stair that turns back to the right on a landing](../bilder/treppe-podest.png)

Again you give the first step and the direction, this time for the first flight. `form` says where it goes from there, `turn` to which side:

<!-- frato: new table 2 -->
| Task | Entry |
|---|---|
| Quarter turn to the left, the second flight goes on at a right angle | `stair 0;0 0;4000 height=2880 form=quarter_landing turn=left` |
| Half turn to the right, the second flight goes back beside the first | `stair 0;0 0;4000 height=2880 form=half_landing turn=right` |
| A straight stair gets a landing | `stairdata 1 form=quarter_landing turn=right` |
| The landing comes after 5 rises | `stairdata 1 first=5` |
| Straight again | `stairdata 1 form=straight` |

It is shorter with `l-stair` for the quarter turn and `u-stair` for the half turn: `u-stair 0;0 0;4000 height=2880 turn=right`<!-- frato: run -->.

Left and right are those of somebody going up.

| Value | Meaning | Default |
|---|---|---|
| `turn` | the stair turns to the `left` or `right` | `left` |
| `first` | rises up to the landing | half of them |
| `gap` | well: distance between the flights of a half turn | 150 |

Rise and going are the same in both flights. The landing counts as a step: with a landing, 16 rises are 14 treads.

The landing is made of posts on the lower floor, beams between them and a panel on top. The quarter turn has four posts, the half turn six. The strings end at the posts. In a stair with cut strings all posts stand below the panel. You change the sizes with `stairparts`:

```
stairparts 1 post=120 beam_width=80 beam_height=180
stairparts 1 post_above=1000
```

| Value | Meaning | Default |
|---|---|---|
| `post` | thickness of the posts | 100 |
| `post_above` | how high all posts stand above the landing; `0`: only as high as strings and handrail need | 0 |
| `beam_width`, `beam_height` | section of the landing beams | 60, 160 |

**This is a design, not a proof.** You decide how strings, beams and posts are joined and whether they carry the load. The strings butt against the posts. The panel of the landing is one single piece, 1110 × 1130 in the quarter turn of the example. If you make it of planks or sheets, you divide it.

## Winding stair

![A stair with winding steps in a quarter turn](../bilder/treppe-gewendelt.png)

<!-- frato: new table 2 -->
| Task | Entry |
|---|---|
| Quarter turn to the left with winding steps, in the middle | `stair 0;0 0;4000 height=2700 form=quarter_winding turn=left` |
| Winding steps at the bottom | `stairdata 1 at=start` |
| The first flight is 1200 long, from the first front edge to the inner corner | `stairdata 1 before=1200` |
| Half turn to the right with winding steps and a well of 200 mm | `stair 0;0 0;4000 height=2880 form=half_winding turn=right gap=200` |

It is shorter with `winding stair` for the quarter turn and `half winding stair` for the half turn.

| Value | Meaning | Default |
|---|---|---|
| `at` | where the stair turns: `start` at the bottom, `middle` in the middle, `end` at the top | `middle` |
| `before` | instead of `at`: length of the first flight up to the inner corner | |
| `gap` | well of a half turn with winding steps, at least as wide as a post is thick, so 100 | 150 |

The walking line lies in the middle. The going is the same everywhere on it. At the inner string the steps get evenly narrower towards the corner, over as many steps as it takes for the narrowest to keep `least_inner`, by itself 100 mm. If there is not enough room for that, the program says how narrow it gets. Then a longer stair helps, or another place for the turn, or a smaller width.

Beside the post in the inner corner the narrowest step is usually a little narrower still, because the post stands 25 mm into the stair: in the first line of the table it is 110 mm at the inner string and 90 mm beside the post. The program compares only the measure at the inner string with `least_inner`. Both stand in the list “Constructions”. If the step is no narrower beside the post, only the measure at the inner string stands there. You can read the whole line when you hold the mouse over the row of the stair.

If it gets very tight in the corner, the next riser already begins there, and a riser has no room left for its groove. It is then lower than usual by the depth of the groove (10 mm by default) over its whole length and butts under its tread, which gets no groove at all. The program names all risers where this is so.

Each string is cut from one piece to the outline that its steps need. In the inner corner stands a post with the steps housed in it. The outer strings butt against each other in the corner. You put in yourself what joins them.

Winding steps only come with closed strings.

## Railing

![A stair with a landing and a railing on both sides](../bilder/treppe-gelaender.png)

A railing is made of posts, a handrail and upright balusters. You say on which side it stands. Here too left and right are those of somebody going up.

<!-- frato: new table 2 given treppe 0;0 0;4000 height=2700 -->
| Task | Entry |
|---|---|
| The stair gets a railing on both sides | `railing 1` |
| On one side only | `railing right 1`, `railing left 1` |
| Straight away with the stair, on the left | `stair 0;0 0;4000 height=2700 railing=left` |
| Only a handrail without balusters | `stairparts 1 baluster=0` |
| Without a railing again | `stairparts 1 railing=none` |

| Value | Meaning | Default |
|---|---|---|
| `rail_height` | top of the handrail, plumb above the front edges of the steps and above the landing | 900 |
| `rail_width`, `rail_thickness` | width and thickness of the handrail | 60, 40 |
| `baluster` | thickness of the balusters; `0`: none | 30 |
| `baluster_gap` | most room between two balusters | 120 |

One post stands on the lower floor in front of the first step, one on the upper floor behind the last. The posts at the landing get as long as the handrail needs. `post` says how thick all posts are. For a railing on the outside, a stair with winding steps gets posts in the corners there too, and the strings end at them.

The balusters stand on the strings and on the landing, and in a stair with cut strings on the steps. At the bottom and the top they are already cut to the slope. Between two posts all gaps are equal and never larger than `baluster_gap`. On the steps of a stair with cut strings they differ by up to 15 mm, so that each baluster stands wholly on one step and no more balusters are needed. If there is no more room than that between two posts, it stays free, as in the usual well.

The handrail runs straight from post to post. Over winding steps it is lower than `rail_height` at no front edge, but higher at some.

**The program does not check whether the height and gaps meet building regulations.** 900 and 120 are usual measures for stairs in houses. Where the drop is great, and in other buildings, more is asked for. Handrail and balusters butt. You put in yourself what fixes them, and whether the railing holds somebody has not been worked out. The button “guardrail” makes the railing around the stairwell on the upper floor, see [umwehrung.md](umwehrung.md).

Thickness and distance of the balusters come from the settings for guardrails. If the settings have a height below 900 or a distance above 120, the program takes them and says so, when you set them and at every new stair with a railing.

## Who says how the stair has to be

**Not the program.** The limits are usual measures from house building and no regulation. What counts for your stair is in the building regulations where you build and in the standards they point to. It also depends on what kind of building it is and who uses the stair. Whoever is responsible for the building sorts that out. No message only means that the limits set here are kept.

## Changing a stair

Button “stairdata”. If there is only one stair, you name only what changes. Otherwise its number comes first, or you select one of its timbers.

<!-- frato: new given treppe 0;0 0;4000 height=2700 -->
```
stairdata 1 height=2850
stairdata 1 width=1000 going=280
stairdata 1 by_rule=yes
stairdata 1 start=500;0 to=500;4000
```

`by_rule` sets number and going free again, so that they follow the rule. `start` and `to` move and turn the stair. With two values it stays at its height, with a third it goes to that height. `removestair 1`<!-- frato: pattern --> deletes it with all its timbers.

**In the list.** Open the lists (F4), tab “Constructions”. Each stair stands there with height, width, rises, going and form. You change the measures below the rows. More rises make each one lower, and the other way round.

Button “stairparts” changes what the stair is made of:

```
stairparts 1 tread_thickness=40 housing=20
stairparts 1 risers=no
```

| Value | Meaning | Default |
|---|---|---|
| `string_thickness` | thickness of the strings | 50 |
| `string_width` | width of the strings; `0`: as wide as steps and margins need, in full centimetres | 0 |
| `margin_above`, `margin_below` | distance of the steps from the upper and lower edge of the string | 40, 40 |
| `housing` | depth of the housings | 15 |
| `tread_thickness` | thickness of the treads | 45 |
| `nosing` | nosing | 40 |
| `riser_thickness` | thickness of the risers | 20 |
| `groove` | depth of the groove for the riser in the tread above it | 10 |
| `exit_tread` | exit tread | yes |
| `exit_rest` | how far the exit tread rests on the floor | 0 |

What you change on a timber by hand stays, even if the stair changes, as with the [walls](waende.md). At the end you delete the stair with all its timbers: `removestair 1`<!-- frato: run -->.

## Stair and floor

The stair cuts no opening into the floor. But it tells you how large the opening has to be, and names the command to type. An example in a new drawing:

<!-- frato: new -->
```
floor 0;0 4000;0 4000;6000 0;6000 height=2500
stair 2000;1000 2000;5000
```

The message for it: “Floor 1 is in the way of Stair 1. The opening has to be 3277 × 1000 mm: stairwell 1500;1448 2500;4725 floor=1.” That is just what you type:

```
stairwell 1500;1448 2500;4725 floor=1
```

After that it fits. At the top the opening ends where the strings end, and it is as wide as the stair with strings and railing. The handrail stands out a little over the string. If the stair only gets a railing later, the program tells you how to adapt the opening. If you want room at the sides, make it larger; more about this in [Floors](decken.md).

**Moving stair and opening.** It is best to move the opening. If it keeps its size, the stair and guardrail normally move with it, here by 200 to the right:

```
flooropening opening=1 at=2200;3086.5
```
<!-- frato: given zurück -->
To move only the opening, undo the last step and type this instead: `flooropening opening=1 at=2200;3086.5 take_along=no`<!-- frato: run -->. If the stair would stand in a wall after the move, or would not fit in another storey any more, it stays, and the program says what is in the way and by how much.

If you move the stair itself, the opening stays where it is, because its joists would have to change. The program tells you what to type to realign the opening with the stair. Only the guardrail follows this time. Close an opening only when no stair needs it any more.

If the stair is too long for its opening, `clash` names the run that fits.

If the stair turns, there has to be room over the landing too. The opening is then the rectangle around everything that lies too high under the floor.

If there is no floor yet, the stair names the opening for later. It then counts on a floor 300 mm thick. You give another thickness with `stairparts 1 ceiling=262`<!-- frato: pattern -->.

**Headroom.** That is the height plumb above the front edges of the steps. If less than 2000 mm are left under a floor, the program says so at once. `clash` finds beams, rafters and walls that are in the way:

```
clash
```

If you raise the floor, the stair gets higher with it. The step rule usually changes the run too. If the stair used to meet the edge of the opening across its full width and the exit moves away from that edge, the message says how far short of the edge or into the floor it now reaches. On a half turn the exit can stay in place even if the run changes. The message gives the command that keeps the old run. If you move the floor by hand or with “lift_above=no”, the stair stays as it is.

## Drawing and listing

`number` gives equal steps the same number. For a plan you select all timbers of the stair and type `plansheet stair.pdf`<!-- frato: pattern -->. It shows the stair from above and each flight in section, a straight stair from the front as well.

The part sheet of a string shows the housings of the first step with all measures. For the others it says where they begin, because they are all alike.

## Limits

- The sizes of the timbers are usual ones and **no structural proof**.
- Not there yet: handrails on the wall, more than one landing, curved strings (wreaths), spiral stairs.
- The housings are exactly as large as the steps. Clearance for glue or wedges is not included.
- You put in screws and stair bolts yourself, see [Joints](verbindungen.md).
