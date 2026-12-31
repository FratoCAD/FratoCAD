# Lessons in the window

Somebody who builds in timber sits down for a quarter of an hour and has learned something at the end that they
need tomorrow. A lesson leads through one piece of work in the real program, on a real drawing, with the real
commands. Nothing in it is a film or a picture: what is made can be saved and gone on with.

Sources: our own manual (`docs/handbuch`) and the usual behaviour of guided tours in programs. Own texts.

## 1. For the user

**Way in.** On the empty drawing a fourth card, "Üben" / "Practise", beside "Einen Balken zeichnen". The command
`help.lessons` (words `üben`, `übungen`, `lernen`, `lektion`, `tutorial` / `practise`, `lessons`, `learn`; `anleitung` offers
it below the manual) opens the same from everywhere. With a drawing open it is seen in the small menu beside the button of the
manual, together with the example, and in the settings under "Über FratoCAD". No new place in the main bar.

**The choice.** One row for each lesson: name, what one can do afterwards, about how many minutes, and how far one
has come ("noch nicht", "Schritt 4 von 9", "geschafft"). Any lesson can be taken first. A click starts it, or goes
on with it. "Von vorn" starts it afresh.

**While it runs.** A card lies at the left upper corner of the model, as narrow as its text allows, and can be
folded to one line. It shows:

- the name of the lesson and "Schritt 3 von 9",
- what to do now, in at most three short sentences, the first one saying what it is good for,
- the ways to do it: the button (its picture and word) and the line to type, which one click puts into the command
  line without starting it,
- "Zeig es mir": the program does the step itself, as one command that can be undone,
- "Beenden", and beside a near miss "Rückgängig".

The card never takes the keyboard, never blocks the model and never covers the command line or a message. In a
window of 720 x 440 points it is folded at first. Whatever moves the view to the whole model keeps clear of the open
card, otherwise it lies on the end of the sill where the first post comes. Where an open card would lie under a
message, it is folded until the message is gone.

**Pointing.** The button that is meant has a yellow frame. If it stands on another tab of the tools or behind
"mehr", the tab or "mehr" has the frame until it is open. Once the command runs, the frame goes to the command line.
In a layout without that button only the line is shown. So it is where the button would first ask for much
that has nothing to do with the step: moving a window and a wall of the house.

**Recognising.** Nobody clicks "Weiter". The program looks at the model after every change, and when the step is
done, the card says so ("Geschafft. Der Pfosten steht.") above the next one. That stays until something else is changed:
a sentence that goes after a few seconds moves the text below it while somebody reads. How it was done does
not matter: clicked, typed, copied, or in another order. A step that is already done is passed over.

**Nearly.** If what was made is not what is asked for, the card says what differs, in one sentence with both numbers:
"Der Pfosten ist 1900 hoch, für das Rähm brauchst du 2000." Never "wrong". "Rückgängig" is offered beside it and nowhere else:
where nothing differs it would take back what somebody has made for themselves. If the program refuses the command itself,
as with a tenon whose timbers were named the other way round, the card says that as well.

The line and "Zeig es mir" then mend the drawing as it stands. They never draw a timber into another one:

- a timber that is right but for its place is moved there (`schieben #2 @-20;0;0`),
- one that lies where the right one belongs, inside another one or is one too many is deleted,
- a joint that is one too many or has no effect is released.

Walls, openings, floors, roofs and carports are mended the same way:

- a value that is off is set by the command that changes the thing (`carportdaten 1 höhe=2400`); floor and roof take outline
  and height from the walls (`deckendaten 1 von_wänden=ja`),
- timbers of a carport that were deleted or moved by themselves come back (`rücksetzen konstruktion=1`),
- what is one too many, of the wrong kind or on another wall is deleted (`wandweg 5`), and the step draws it afresh.

Whoever does nothing but what the card offers comes to the end from any of these states. A thing that was right once is never deleted
because it was moved, turned or left behind: the lines bring it back.

Only then comes the line of the step again. It is told at the step that somebody works at, not later at the tenon.

**Leaving and going on.** "Beenden" leaves the drawing as it is; it is an ordinary drawing. Closing the program asks
about saving as always. When the lesson is taken up again:

1. the drawing on the screen, if it is the one of the lesson,
2. else the file it was last saved in, if that is still there and at least as many steps hold in it as were done,
3. else a new drawing in which the program does the finished steps itself.

Unsaved work in another drawing is asked about as with `file.new`. If the file holds something else by now, it stays as it
is, a message says so, and the lesson goes on in an empty drawing. The new drawing has nothing of the one before: no name, no
folder, no marked view, no check that is still running. The same is so for the example.

**The end.** What was learned in two or three lines, the page of the manual that goes on from there, the next lesson.

## 2. How a lesson is written

Lessons are data in `frato-ui`, not code: a table of lessons, each with its steps.

| Field of a step | Meaning |
|---|---|
| `title`, `text`, `done` | in German and English |
| `command` | the command whose button is pointed to; none for steps of looking |
| `line` | the line to type, in both languages; also what "Zeig es mir" does |
| `goal` | the condition that ends the step, from the short list below |

**Goals** speak about the model, never about how it came about:

| Goal | Holds when |
|---|---|
| `Part` | there is a timber with this section, length and direction (lying, standing, any), so many of them; each may stand against a part found before (on it, under it, at its end) and has the place that the text names; no other timber is in the same place, and none of the kind is left over where the step says so |
| `Joints` | a joint of this kind works between each of these pairs, no other timber is inside the parts, and there is no further joint where the step says so |
| `Built` | each wall, opening, floor, roof or carport that the step names is there, with the values named |
| `Numbered` | every timber has a production number |
| `Told` | one of the named parts was chosen, the command was done or the list is open (lists, sheets, checks, turning the view: what leaves nothing in the drawing). A check that goes on beside the window counts when it is through |

A step told in several parts (back, then on again) has a command and a line for each. Between them an earlier goal may
fail for a moment, because the last step was taken back; as long as it can be done again, the lesson waits for that. If
something else is changed instead, the step begins with going back once more.

A part that was chosen before the step began counts as soon as it is chosen again. A list that is open already counts at once.
The view counts as turned when a button of "Sicht" is clicked, also if the view was that one already. Where the step asks for a look
at an angle, only a view counts that has come to rest and does not look straight down: `oben` turns the view as well.
If there is nothing to take back, as in a file that was just opened, a remark on a timber is offered first.

**Things that are built** (`Built`) are known by their number once they were found, before that by their values; a wall
by the way it runs, since a house has only one wall that runs along x at its foot. A name is given to each (`front`, `carport`),
so that later lines meet the right one. The kind is a value like the others: an opening for a door is no window. For each value:

- what is said when it is off, with both numbers, and the word of the command that sets it; without such a word the thing is deleted,
- whether a later step gives it another value. Until somebody is at that step it has to be as this step or as that one wants it; from
  then on the later step asks for its own,
- which value it has before the step. As long as it has that one nobody has begun, and nothing is said.

A step that builds several things shows the line for the first one that is missing. What nobody asked for ("Wand 5 ist zu
viel") is said beside the step and does not hold it up. What a later step asks for is not too many.

How thick walls and floors are depends on the settings, so no goal asks for it: floor and roof have to reach over the walls by
the same on every side, and roof and gables stand where the floor ends. The size that a sentence names comes from the sides that are
right.

A carport also has to be whole. How many posts and rafters there are and where the purlins lie follows from its values. Braces
and rows are compared with their mirror image, since one end of a carport is like the other.

A storey is no goal of its own: its walls stand at the height of the floor.

The place `Ground` is the height 0. The sill is known by it; without it the top plate would count as the sill once
somebody has deleted that.

A goal gives a name to what it finds (`post`, `sill`). The text and the line of a later step use the name, `{post}`,
and the window puts the number of the part there. So a lesson goes on when somebody has deleted a part and drawn it again.

**Places** are absolute, because the lines are: a sill somewhere else would make every later line wrong. The place is the lowest
corner of the timber, and a lying one runs along x from there. Across, a part that stands on another one has the room
that this one gives it, so a post in the middle of the sill is as good as one at its edge.

**Tolerance.** Lengths and places to 1 mm, sections exactly, directions to 0.1 degrees. Names, materials and
colours do not count unless the step is about them. Width and height of a section may be exchanged only where
the step says so.

**The step that is due** is the first whose goal does not hold. Goals of the model are looked at afresh after every
change, so undo leads back by itself; `Told` stays done as long as the lesson runs. For that, no later step may
break the goal of an earlier one; section 5 tests it. Looking happens when the model has changed and is worked out,
not in every frame. Measured once on the desktop, release build: below 0.06 ms in the lesson as it is, 8 to 12 ms (one
of 24 looks 26 ms) with 4780 loose timbers beside it, the size of the big house in `docs/speed.md`.

**Lines are complete.** They name every value that matters, sections and heights too, because the user may have other
usual values. A new drawing for a lesson takes no template.

## 3. What is kept

`settings.json`, key `lessons`: by the id of the lesson the number of steps that are done and of the `Told` ones among them,
whether it was finished, and the file it was last saved in. All steps are counted because a drawing that was never saved
cannot be looked at any more. A lesson that this version does not know stays in the file. Nothing is written into
the drawing.

## 4. The lessons

| Id | Name | Work | Minutes |
|---|---|---|---|
| `frame` | Der erste Rahmen | sill, post, copy, top plate, tenons, look round, properties, undo | 10 |
| `carport` | Ein Carport | one command, then change height, pitch and posts; move it; check; number; list | 10 |
| `timbers` | Ein Carport Holz für Holz | purlins, posts, braces, rafters with birdsmouths, bolts (the page `carport.md`, shortened) | 25 |
| `house` | Ein kleines Haus | four walls, door, window, floor, roof, change the pitch, a storey | 20 |
| `sheets` | Vom Modell aufs Papier | numbers, part list, cutting plan, part sheets, overview plan, BTLx | 15 |

A lesson about plans that are edited in the window follows when they exist.

**`frame`, step by step** (millimetres; the pattern for the others)

| Nr. | Work | Line | Goal |
|---|---|---|---|
| 1 | Schwelle | `balken 0;0;0 x3000 120x200 name=Schwelle` | lying along x from 0;0;0, 3000, 120 x 200: `sill` |
| 2 | Bild drehen | none | `Told`: the view was turned |
| 3 | Pfosten | `balken 100;0;200 z2000 100x100 name=Pfosten` | standing, 2000, 100 x 100, foot on `sill`, 100 from its start: `post` |
| 4 | Kopieren | `kopieren #{post} @2700;0;0` | two standing on `sill`, 2700 apart, and no third one |
| 5 | Rähm | `balken 0;0;2200 x3000 120x200 name=Rähm` | lying, 3000, 120 x 200, on both posts, above `sill`: `plate` |
| 6 | Zapfen | `zapfen #{post} #{sill}` | a tenon between `post` and `sill` |
| 7 | Alle Zapfen | `zapfen` over the four parts | four tenons that work and no fifth one |
| 8 | Maße ansehen | click a post, or `wählen #{post}` | `Told`: a post was chosen; the text points to the length in the properties |
| 9 | Zurück und wieder vor | `rückgängig`, `wiederholen` | `Told`: both |

By hand: the sill is 200 high, so the posts stand at 200; 200 + 2000 = 2200 is the lower edge of the top plate, whose
upper edge is at 2400. Posts from 100 to 200 and from 2800 to 2900: 100 are left at each end of the 3000.

**`carport`, step by step**

| Nr. | Work | Line | Goal |
|---|---|---|---|
| 1 | Carport | `carport 0;0 6000;5000 höhe=2250` | one carport at 0;0;0 along x, 6000 x 5000, 2250 high, with all its timbers in place: `carport` |
| 2 | Ansehen | `oben`, `schräg` | `Told`: from above, then at an angle |
| 3 | Höher | `carportdaten {carport} höhe=2400` | height 2400 |
| 4 | Steiler, auf acht Pfosten | `carportdaten {carport} dachneigung=8 posts=4` | pitch 8 degrees, 4 posts in a row |
| 5 | Verschieben | `schieben alle x 1000` | it begins at 1000;0;0 |
| 6 | Prüfen | `kollision` | `Told`: the check is through |
| 7 | Nummern | `nummern zweck=produktion` | `Numbered` |
| 8 | Listen | `stücklisten` | `Told`: the part lists are open; the text points to the order list there |

What it teaches: a carport is changed by its values and not timber by timber, and the joints come along. First check, then
numbers, then lists. Pitch and posts are one step, because two values in one line is the only new thing in it.

By hand: the posts are 140 x 140. The front ones are as long as the clear height, 2400. The rear ones stand 5000 - 140 =
4860 further back: 2400 + 4860 x tan 8° = 2400 + 683.0 = 3083.0. Two rows of 4 are 8 posts, with two braces at each: 16.
The purlins reach 650 over the posts at both ends, 7300 long. The first and the last rafter lie 40 inside of that and are 80 wide:
7300 - 80 - 80 = 7140 from axis to axis, at most 800 apart gives 9 fields, so 10 rafters. With 2 purlins 36 timbers. The
rafters reach 400 out in front and behind: 5800 / cos 8° = 5857.0 along the slope, and 200 x tan 8° = 28.1 for the plumb cuts:
5885.1.

**`house`, step by step**

| Nr. | Work | Line | Goal |
|---|---|---|---|
| 1 | Erste Wand | `wand 0;0;0 x6000 höhe=2500` | from 0;0 along x, 6000 long, 2500 high: `front` |
| 2 | Drei weitere Wände | `wand 6000;0;0 y4000 höhe=2500`, `wand 6000;4000;0 x-6000 höhe=2500`, `wand 0;4000;0 y-4000 höhe=2500` | `right`, `back`, `left` |
| 3 | Tür | `tür {front} 1000` | a door in `front`, 1000 from its start: `door` |
| 4 | Fenster | `fenster {front} 3000` | a window opening in `front` at 3000: `window` |
| 5 | Decke | `decke alle` | a floor on the walls at 2500: `floor` |
| 6 | Dach | `dach alle 40` | a gable roof, 40 degrees: `roof` |
| 7 | Giebel | `wandauf` | two walls that stand on the floor, over the middle of the short sides |
| 8 | Steiler | `dachdaten {roof} dachneigung=45` | 45 degrees |
| 9 | Fenster versetzen | `öffnung öffnung={window} position=3500` | the window at 3500 |
| 10 | Länger | `wanddaten {right} anfangspunkt=6300;0 endpunkt=6300;4000 mitnehmen=ja` | the three walls end at 6300, floor, roof and gable go with them |

What it teaches: points and directions (`x4000` counts from the last point, `0;0;0` is a fixed one), on which side of its line a
wall lies, that a roof has values of its own and the walls below it follow, and that a house can be changed as a whole.

If floor, roof and gable were left behind in step 10, the card brings them along one by one. It does not offer `nachziehen`: that
only knows what stayed behind a wall, and changes nothing where floor or roof were moved themselves.

By hand, with the walls and floors as delivered: the lines are the inner faces, so the room is 6300 x 4000. Outside of them lie 15 of sheathing and 160 of studs: 175 on
each side, so the frame is 6650 x 4350. The floor has joists of 240 and 22 of boards on the walls: 2500 + 262 = 2762. The ridge:
on the floor lies a plate of 120, above it 160 of the rafter are left square to it, which is 160 / cos 45° = 226.3 plumb. From
there it rises over half of the 4350, at 45 degrees by the same 2175: 2762 + 120 + 226.3 + 2175 = 5283.3.

## 5. Never out of date

One test plays every lesson in the real window on the real session, in both languages. For each step: the goal does
not hold before; the line is typed as it stands; the goal holds; the goals of all earlier steps still hold; the button
of the step exists and can be reached in the usual layout. The end state is compared with figures derived by hand.
A second pass takes "Zeig es mir" instead of typing, leaves after each step and goes on from nothing.
A third one presses the button of each step and clicks what its text names. One table of near misses has a wrong way for each
goal (too short, wrong section, beside, moved, across, twice, one inside another, one tenon too many; for what is built: one too
many, wrong place, wrong kind, changed afterwards) and checks the sentence,
"Rückgängig", and that "Zeig es mir" mends it without leaving anything over. A second table has states that no single
value shows (moved up, turned, a timber gone, floor and roof left behind) and follows only the offered lines to the end. The table of the
test names every lesson there is. The lessons for built things are played once
more with other usual walls, floors and posts in the settings.

## 6. Limits

- The words of a step are not fitted to keys or buttons that somebody has changed; the shown button and key are.
- One lesson at a time, in one window.
- No points, no badges, no reminders.
