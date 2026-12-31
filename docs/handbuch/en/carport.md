# A carport

A carport or a terrace roof takes one command and can be changed afterwards. How to draw a larger carport from single timbers and make parts list, cutting plan, drawings and BTLx from it is in the [second part](#aus-einzelnen-hölzern).

**All cross-sections and distances are common ones. Whether they will do where you build is for a structural engineer to say, not for the program.** The same goes for how it is fixed to the ground and to the house.

## With one command

Button “carport”, then two corners. Or you type one line:

```
carport 0;0 6000;5000
```

The corners are the outer faces of the posts, and the first one is at the front, on the low side. This makes 30 timbers in the group “Carport 1”: six posts 140 × 140, two purlins 140 × 240, twelve braces and ten rafters 80 × 200, with tenons, birdsmouths and plumb ends. There are 2250 clear under the front purlin, and the roof rises to the back at 5°.

After that you name only what is to be different. The timbers follow, in one step each time:

```
carportdata height=2400 pitch=8
carportdata length=7500 posts=4
carportdata fixing=bolt
```

## Terrace roof and porch roof

At a house there is only one row of posts. On the other side a ledger lies flat against the wall. Type `terrace roof` or `porch roof` and click the wall:

<!-- frato: new given wand 0;0 6000;0 -->
```
terrace roof wall=1 depth=3000 at_house=2900
```

`at_house` is the upper edge of the rafters at the house. The pitch follows from it. You can also give `pitch`, and then the height follows. Without `length` the ledger gets as long as the wall. Without a wall in the drawing you give two points, from left to right as you look at the house: `terrace roof start=0;0 to=5000;0`<!-- frato: pattern -->.

What holds the ledger to the house is for you to add. If you move the wall later, the terrace roof stays where it is. A message then says that it no longer lies on the wall.

If posts stand on a floor, such as a roof terrace, the carport or terrace roof goes along when the floor gets higher or lower.

## All values

| Value | Meaning | Default |
|---|---|---|
| `length`, `depth` | length and depth over the outer faces of the posts, at a house the depth up to the wall | 6000, 5000, at a house 3500 |
| `angle` | direction of the purlins | 0 |
| `height` | clear height under the front purlin | 2250 |
| `top` | instead of `height`: upper edge of the front purlin | |
| `pitch` | pitch, 1 to 45 | 5 |
| `at_house` | instead of `pitch`, only at a house: upper edge of the rafters at the wall | |
| `posts` | posts in a row | by `post_spacing` |
| `post_spacing` | greatest distance of the posts | 3500 |
| `post_width`, `post_depth` | posts, along the purlin and square to it | 140, 140 |
| `gap` | room under the posts, for example for a steel foot | 0 |
| `purlin_width`, `purlin_height` | purlins | 140, 240 |
| `overhang` | purlin beyond the corner post | 650 |
| `ledger_width`, `ledger_height` | ledger, thickness and height | 80, 200 |
| `rafter_width`, `rafter_height` | rafters | 80, 200 |
| `spacing` | greatest distance of the rafters, which are spread evenly | 800 |
| `overhang_front`, `overhang_back` | rafters beyond the purlin | 400, 400 |
| `edge` | from the end of the purlin to the first rafter | 40 |
| `birdsmouth` | depth of the birdsmouths | 20 |
| `leg` | leg of the braces, `0` leaves them out | 600 |
| `brace_width`, `brace_height` | braces | 100, 100 |
| `tenon`, `tenon_thickness` | tenons, length and thickness. Without a length the tenons of the braces are 55 deep, with `axis` 80 long too. A length that you give is that of posts and braces. `tenon=0` leaves them out | 80, 40 |
| `tenon_direction` | tenons of the braces: `flat` with a mortise of one depth, `axis` along the brace, `square` to the other timber ([tenon](verbindungen.md#zapfen)). Carports of older drawings keep `axis` | `flat` |
| `fixing`, `diameter` | `bolt` or `screw` at every crossing, `none` only birdsmouths | `none` |
| `material` | material | C24 |

You change the defaults for new carports in the settings (Ctrl+,) on the page “Carport”, or with `usualcarport leg=700`.

**What the program tells you.** If a brace has no room beside a post, it is left out, and the message names the room there is. Beyond the corner post the purlin needs as much as the leg, with `axis` tenons a little more, or the tenon would come out at its end. If a purlin is longer than the longest timber in stock, it stays in one piece, and you are told.

**Lists and plans** work as with any other timber: `number`, `list`, `partsheet`, `btlx`. `plansheet carport.pdf`<!-- frato: run --> draws the plan view and the elevations with dimensions, `allplans group plans.pdf`<!-- frato: run --> one plan for each carport and `permit permit.pdf`<!-- frato: run --> elevations, sections and floor plan. In the IFC file it is a roof with its name.

**What you change by hand stays** as long as the timber is there, as with [walls](waende.md). Moving and turning takes the whole carport along. If there are several, the number comes first with `carportdata`, or you select one of the timbers. `removecarport 1`<!-- frato: run --> deletes it with all its timbers.

**What is missing:** a gable roof on posts, boards and battens. For those you take `roof`, see [Walls and roofs](waende.md#dächer) under “A roof without walls”.

## From single timbers

Here you draw a carport timber by timber, from the empty drawing to the parts list, cutting plan, hardware list, drawings and BTLx. That way you get to know the commands with which you build everything else, too. The model takes 14 lines.

![The finished carport: six posts, two purlins, eight braces, twelve rafters](../bilder/carport.png)

It is 7200 long and stands on two rows of three posts. The posts of a row are 3000 apart, the rows 5500. The roof rises at 5°. The cross-sections are common ones.

Begin with a new drawing (`new` or Ctrl+N). Type the lines one after the other into the command line and finish each with Enter.

## Purlins

<!-- frato: new -->
```
beam -600;-70;2250 x7200 140x240 name=Purlin material=C24
copy #1 @0;5500;5°
```

The first line makes the front purlin, 140 × 240, with its underside at 2250. The second puts the rear one beside it. `@0;5500;5°` means: 5500 further along Y, rising at 5° on the way. So the rear purlin lies 481.2 higher without you working anything out.

## Posts

```
beam -70;-70;0 z2250 140x140 name=Post material=C24
divide #3 0;0;0 6000;0;0 2 last=yes
copy #3-5 @0;5500;5°
length #6-8 start to=0;0;0
```

The first post gets the number 3. “divide” splits 6000 into two bays and sets no. 4 and 5. The three go back by the same distance as the purlin and fit exactly at the top. At the bottom they hang 481.2 above the ground. The last line lengthens each of them at its start down to the height of the point `0;0;0`.

## Braces and tenons

```
brace #1-8 600
tenon elements=#1-8
```

“brace” finds the corners between posts and purlins by itself and puts in eight braces 100 × 100 with legs of 600, with a tenon at both ends. At the four outer corners the purlin goes only 530 mm beyond the post. No brace is put in there, and the message says so. At the middle posts two braces arrive. Their tenons are 55 deep, and 30 mm of wood stay between them in the post.

The second line tenons the six posts into the purlins. With `elements=` the program looks for the pairs itself: everything that touches.

## Rafters

```
beam -480;-500;2432 @0;6500;5° 80x200 name=Rafter material=C24
birdsmouth elements=#1,#2,#17
cut #17 start 5
cut #17 end 5
divide #17 0;0;0 7040;0;0 11 last=yes
```

You finish one rafter and then spread it out. The height 2432 comes about like this: the top of the purlin is at 2490. At its outer edge the rafter is to be let in by 20 mm, so its underside is at 2470 there. It is another 430 to the foot of the rafter, and 430 × tan 5° is 38 mm: 2470 − 38 = 2432.

“birdsmouth” cuts both notches, the front one 20.3 mm deep. The two end cuts at 5° make the ends plumb. “divide” splits 7040 into eleven bays of 640. The eleven new rafters have the same cuts and birdsmouths.

## Bolts

```
fasten #1,#2,#17-28 bolt 12 head_depth=2
```

After that there is a bolt M12 × 460 with a nut and two washers at each of the 24 crossings of rafter and purlin. The top of the rafter slopes at 5°. In the recess of 2 mm the washer lies flat all the same.

At the end, check the model:

```
clash
```

The answer is “Nothing found.”.

## Lists, plan and BTLx

```
number production
list production parts.csv
cutting stock="4000 6600 7500 8000" path=cutting.csv
hardware hardware.csv
partsheet partsheets.pdf paper=a3
plansheet plan.pdf paper=a3
btlx carport.btlx
save carport.frato
```

Without a path, the files go next to the drawing. If you have not saved it yet, look in Documents. The parts list has seven items:

| No. | Count | Name | Cross-section | Length |
|---|---|---|---|---|
| 1 | 12 | Rafter | 80 × 200 | 6524.9 |
| 2 | 8 | Brace | 100 × 100 | 896.4 |
| 3 | 2 | Post | 140 × 140 | 2330 |
| 4 | 1 | Post | 140 × 140 | 2330 |
| 5 | 2 | Post | 140 × 140 | 2811.2 |
| 6 | 1 | Post | 140 × 140 | 2811.2 |
| 7 | 2 | Purlin | 140 × 240 | 7200 |

To check: a front post is 2250 + 80 of tenon = 2330 long, a rear one 2250 + 481.2 + 80 = 2811.2. The middle posts have numbers of their own because they have two mortises. All together it is 2.08 m³ and 874 kg.

The cutting plan gets by with 17 bars and 2.0 % waste: 12 × 6600 for the rafters, 2 × 7500 for the purlins, 2 × 8000 for the posts and 1 × 7500 for the braces. Put the lengths that your merchant has behind `stock`.

The hardware list names 24 bolts M12 × 460, 24 nuts M12 and 48 washers 44 × 4. The part sheets fill seven sheets, the plan one.

## Making it longer

If the carport is to be 300 longer, everything from X = 4500 on moves along. Purlins get longer; posts, braces and bolts go with them:

```
stretch by=300;0;0 corner=4500;0;0 opposite=30000;0;0
```

After that there are 940 between two rafters instead of 640. The message says so and names the line that puts a thirteenth one in between, with birdsmouths and bolts:

```
divide #24 0;0;0 940;0;0 2
```

## With the command “roof”

If the roof is to have two sides, boards or battens, let the command `roof` make the purlins and rafters. There, too, you can change the pitch later. One line then stands for purlins and rafters, and you put posts and braces underneath as above. How that works is in [Walls and roofs](waende.md#dächer) under “A roof without walls”.
