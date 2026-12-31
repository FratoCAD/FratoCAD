# Guardrails

A railing where somebody can fall down: around the opening of a stair, on a gallery, a balcony, a terrace. It consists of posts, a handrail, a lower rail and balusters. It stays a guardrail: you change every size later, and its timbers get into lists, plans and files like those of a stair. The railing beside the steps belongs to the stair, see [treppen.md](treppen.md).

**The program does not check how high a guardrail has to be and whether it holds anybody.** A height of 900 and no more than 120 between the balusters are usual measures for houses. Where the drop is high, and in other buildings, more is asked for. What applies is in the building regulations of your country. Whoever is responsible for the building settles that.

## Along an edge

Button “guardrail”. Give the points of the edge one after the other, then Enter. All of them are at one height, the top of the floor. An example for a gallery at 2700, with a corner:

<!-- frato: new -->
```
guardrail 0;0;2700 5000;0;2700 5000;3000;2700
```

The line is the edge of the floor. The guardrail stands on the side to which the line bends; along a straight line that is the left as you walk along it. The outer faces of the posts are 20 behind the edge. If it stands on the wrong side, turn it over: `guardraildata 1 side=right`<!-- frato: run -->.

<!-- frato: new table 2 -->
| Task | Input |
|---|---|
| All around, for example on a roof terrace | `guardrail 0;0 5000;0 5000;4000 0;4000 closed=yes` |
| With a gap for a gate, 900 wide | `guardrail 0;0 5000;0 gaps=1000;1900` |
| With two gaps | `guardrail 0;0 8000;0 gaps="1000;1900 4000;4900"` |
| With upright boards | `guardrail 0;0 5000;0 infill=boards` |
| With horizontal rails | `guardrail 0;0 5000;0 infill=rails` |
| Only posts and a handrail | `guardrail 0;0 5000;0 infill=none lower_rail=0` |

A gap is two distances, measured from the beginning of the line. A post stands on both sides, and between them exactly as much stays free as you say.

## Around the opening of a stair

If the stair goes through an opening in the floor, the program knows the edge already:

<!-- frato: new given decke 0;0 4000;0 4000;6000 0;6000 height=2500 | treppe 2000;1000 2000;5000 | treppenloch 1500;1448 2500;4725 floor=1 -->
```
guardrail stair=1
```

Where one steps off the stair it stays open. These sides get no guardrail either, and a message tells you so:

- Sides along which a wall runs.
- Sides beside which there is no floor.

If a wall divides the guardrail into two pieces, the longer one is made. For the other one the message has the line to type, with your sizes.

If the stair has a post for its own railing at the top, the guardrail joins it. There is no second post beside it.

If you move the opening without resizing it, the guardrail follows unless you set `take_along=no`. A hand-drawn guardrail follows only if its entire length runs along the edge of the opening at floor level.

**If the floor is raised, it goes up with it. With any other change of the stair, the opening or the floor it stays where it is.** The program tells you once that it does not fit any more. This line puts it around the opening again:

```
guardraildata 1 from_stair=yes
```

If the stair has got longer than its opening, the message has the line for the opening first.

If you move everything together it still fits, and there is no message.

## Changing a guardrail

Button “guardraildata”. If there is only one guardrail, name only what changes. Otherwise its number comes first, or you choose one of its timbers. In the lists (F4) it is under “Constructions”, where you can change its sizes as well.

<!-- frato: new given umwehrung 0;0 5000;0 5000;3000 -->
```
guardraildata 1 rail_height=1000
guardraildata 1 spacing=1200
guardraildata 1 posts=2
guardraildata 1 gaps=1000;1900
guardraildata 1 gaps=none
guardraildata 1 line=0;0 6000;0 6000;3000
```

| Value | Meaning | Default |
|---|---|---|
| `rail_height` | upper edge of the handrail over the floor | 900 |
| `inset` | distance of the posts from the edge | 20 |
| `post` | thickness of the posts | 80 |
| `spacing` | largest distance of the posts, from middle to middle | 1500 |
| `posts` | instead of `spacing`: number of posts in between, on each straight piece; a gap divides it into two | |
| `rail_width`, `rail_thickness` | width and thickness of the handrail | 80, 40 |
| `longest` | longest piece of the handrail | longest length in stock of the material |
| `lower_rail`, `lower_width` | height and width of the lower rail; height `0`: none, the balusters stand on the floor then | 60, 40 |
| `lower_gap` | room below the lower rail | 80 |
| `infill` | what is between the posts: `balusters`, `boards`, `rails` or `none` | `balusters` |
| `baluster`, `baluster_gap` | thickness of the balusters and the most room between them | 30, 120 |
| `board_width`, `board_thickness`, `board_gap` | Maximum board width, thickness and maximum gap. If the gaps would be too narrow, the program cuts all boards in the bay to the same narrower width | 120, 20, 20 |
| `bar_height`, `bar_width` | height and thickness of the horizontal rails | 60, 30 |

Between two posts all distances are the same and never larger than set. If two posts are as near as that, nothing comes between them. Beside a sharp corner a baluster can stand further away from the slanting post. If there is no room for one, the program names the shortest length that works. At the corners the handrail has a mitre. Over the posts in between it runs through. If it gets longer than `longest`, there is a butt joint over the middle of a post.

What you change on a timber by hand stays as long as there is that timber. If it goes, the program names the change that is lost. `removeguardrail 1`<!-- frato: run --> deletes the guardrail with all its timbers.

Height, posts, their distance and balusters that you always use are set once in the settings (Ctrl+,) on the page “Stairs and railings”, or with `usualrailing rail_height=1000 spacing=1200`. They count for every new guardrail, not for those that are there. The defaults in the table are the delivered ones. You get a warning for a height below 900 or a gap over 120 when you set these defaults or use them for a new guardrail. The gap warning applies only to balusters and horizontal rails.

Keep sizes of your own as a preset, as with every command, see [verbindungen.md](verbindungen.md).

## Drawing and listing

In the lists the timbers are in the group of the guardrail under “Posts” and “Railing”. For a plan, choose all its timbers and use the button “plansheet”, see [zeichnungen.md](zeichnungen.md). In an IFC file it is a railing.

## Limits

- The handrail, the lower rail and the balusters only butt. Tenons, screws and brackets at the floor you set yourself, see [verbindungen.md](verbindungen.md).
- You type the edge or click its corners. Clicking a whole edge at once is not possible yet.
- Not there yet: guardrails that slope, railings of glass or steel, round handrails, caps on posts.
