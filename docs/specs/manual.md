# The manual and its test

The pages in `docs/handbuch/*.md` are German, their translations lie in `docs/handbuch/en` (see the end). A test (`crates/frato-ui/tests/manual.rs`, run with
`cargo test -p frato-ui --test manual`) types every line the reader is told to type into the real
window on the real session, page by page, in reading order, and fails with `page:line: message`.
Markings are HTML comments, which the manual build drops, so the reader never sees them.

- A fenced block without a language is typed, line by line. A block with a language (`json`, `text`) is not.
- All blocks of a page go on in one drawing. `<!-- frato: new -->` starts an empty drawing from here on;
  `<!-- frato: drawing name -->` goes back to (or starts) the drawing of that name on this page.
- `<!-- frato: pattern -->` before a block: not typed, it is a pattern. `window`: needs the mouse, the
  window or a file of somebody else. `refused`: the program must refuse it. The test counts `pattern`
  and `window` lines (`PATTERN_LINES`, `WINDOW_LINES`); a new one fails until the number is changed.
- One marking can pick lines of a block: `<!-- frato: pattern=2,4-5 window=3 refused=6 -->`.
- A table is typed only if marked: `<!-- frato: table 1 -->` takes the code in column 1 of every row;
  the same words (`pattern=2`, ...) count rows. A single piece of code in running text:
  `` `nummern`<!-- frato: run --> `` (or `pattern`, `window`, `refused`) right behind it.
- A result is checked after a line: `<!-- frato: expect 2 "Balken: 1 neu" -->` (the text is
  shown in the window after line 2 of the block, row 2 of the table) or `expect 3 elements=7`.
- Paths such as `C:\Dir\a.csv` go to a temporary folder; relative names land in it, too.
- Every command in the session's table must be typed by some line, or stand in `WITHOUT_EXAMPLE`
  in the test with its reason.
- Code in a table cell or in running text that begins with the word of a command and has a value behind
  it, and that carries no marking, makes the test fail with its page and line. The author says `run`,
  `pattern` or `window` (a table: before it, or `table N`). A table marked as a whole counts its lines.
- `<!-- frato: given a | b -->` types lines first that the reader does not see; `given @name` takes the
  lines of `docs/handbuch/dateien/name.txt`. Other files that pages read, such as `plan.dxf`, lie in the
  same folder and are copied into the temporary folder.

## Pictures

Every picture in `docs/handbuch/bilder/` is made by `python tools/manual-pictures.py fratocad.exe` (all of them, or the
names behind it) from the recipes below, with the program that is given. So they can all be taken again when the
program looks different. Nothing is taken from the screen, and no recipe uses the clipboard.

- The first line of a recipe has the name of the picture and its size in pixels. The window has the same size in points, or
  the one behind `window=`. On a screen of 125 % the program draws finer, and the script scales down: the picture is the
  same on every machine.
- The other lines are typed as in the command line, each with Enter. `{click x y}` (in points) and `{key L}` stand on lines of their own,
  `> bal` is typed without Enter. `{again Haus}` saves the drawing as `Haus.frato` and opens it in a new window, so that no messages lie over the model.
  `{settings {...}}` are the settings that the program finds in the folder of its own that it gets. A run that takes a picture reads
  them and changes nothing in them: so the height of the lists and the firm on the sheets have to stand there. `= name` stands for the lines of another
  recipe, `= carport.md 1-5` for the first five examples of that page, `@binder` for a file in `docs/handbuch/dateien/`.
- `crop=x,y,width,height` cuts a part out, in points. `sheet=file.svg` shows a sheet that the recipe wrote. `-- Words` begins one
  of four views with that heading, each after the lines above the first.
- A picture has at most 300 kB. The script reduces it to 256 colours, or to fewer if that is not enough.
- A run that takes a picture writes no small pictures of catalogue parts. The script takes them itself, and they show the grid, which
  those of the program do not.
- `dach-masse.png` and `bezugsecke.svg` are drawings, not pictures of the program. SVG pictures may be used on a page like PNG.

```picture fenster 1280x800
@binder
{again Binder}
```

```picture befehlszeile 1280x800
= fenster
wählen #2,#3
> bal
```

```picture carport 1280x800
= carport.md 4-8
{again Carport}
```

```picture darstellung 1280x1198 window=1280x800 crop=152,75,810,632
= carport.md 4-8
attribute #1,#2 farbe=gelb
attribute #3-8 farbe=blau
attribute #9-16 farbe=grün
attribute #17-28 farbe=rot
{again Carport}
-- Drahtmodell
drahtmodell
-- Sichtkanten
sichtkanten
-- Farbig
farbig
-- Textur
textur
```

```picture winkelmessen 1280x800
balken 0;0;0 5000;0;0 100x200 name=Balken
balken 0;0;100 4000;0;3100 100x200 name=Sparren
{again Sparren}
vorne
alles
{key Alt+Shift+M}
{click 560 345}
{click 700 601}
```

```picture wand 1280x800
wand 0;0;0 6000;0;0
fensteröffnung 1 1500 1200 1200
tür 1 3700
```

```picture haus 1280x800
wand 0;0 8000;0
wand 8000;0 8000;5000
wand 8000;5000 0;5000
wand 0;5000 0;0
decke alle
wandauf
decke alle
dach alle
wandauf
{again Haus}
```

```picture dach 1280x900
wand 0;0 8000;0
wand 8000;0 8000;6000
wand 8000;6000 0;6000
wand 0;6000 0;0
fensteröffnung 2 2000 1200 1200
tür 1 3000
walmdach alle 35
{again Walmdach}
{key F4}
{click 434 524}
```

```picture gaube 1280x800
dach 0;0;0 8000;0;0 8000;6000;0 0;6000;0 height=2500
gaube side=1
{again Gaube}
```

```picture gauben 1280x800
wand 0;0 10000;0
wand 10000;0 10000;8000
wand 10000;8000 0;8000
wand 0;8000 0;0
dach alle 45
gaube side=1 position=1200 up=1500 width=1800
gaube side=1 position=4200 up=1500 width=1800 kind=satteldach
gaube side=1 position=7200 up=1500 width=1800 kind=walm
dachaufbau tiles
{again Dach}
```

```picture nebendach 1280x800
dach 0;0;0 10000;0;0 10000;8000;0 0;8000;0 height=2500 pitch=42
dach 3000;-5000;0 7000;-5000;0 7000;0;0 3000;0;0 height=2500 pitch=42
dachverschneiden roof=2 main=1
{again Nebendach}
```

```picture dachaufbau 1280x800
wand 0;0 8000;0
wand 8000;0 8000;5000
wand 8000;5000 0;5000
wand 0;5000 0;0
dach alle
dachfenster side=1 position=4500 up=1500
dachaufbau tiles
{again Dach}
```

```picture dachaufbau-gaube 1280x800
dach 0;0;0 10000;0;0 10000;8000;0 0;8000;0 height=2500 pitch=42
dach 5500;-4000;0 9500;-4000;0 9500;0;0 5500;0;0 height=2500 pitch=42
dachverschneiden roof=2 main=1
gaube roof=1 side=1 position=1500 up=1500 width=1800
dachaufbau roof=1 build_up=tiles
dachaufbau roof=2 build_up=tiles
{again Dach}
```

```picture dachelemente 1280x811
= dachaufbau
dachelemente alle
wählen "Dach 1 / 2"
schieben auswahl @0;-1200;1500
{again Dachelemente}
```

```picture decke 1280x800
wand 0;0 8000;0
wand 8000;0 8000;5000
wand 8000;5000 0;5000
wand 0;5000 0;0
decke alle
treppenloch 3000;1000 4000;4000
schornstein at=6500;2500
{again Decke}
{click 1120 89}
```

```picture deckenelemente 1280x811
wand 0;0 8000;0
wand 8000;0 8000;5000
wand 8000;5000 0;5000
wand 0;5000 0;0
decke alle
deckenelemente alle
wählen "Decke 1 / 2"
schieben auswahl @0;0;1500
{again Deckenelemente}
```

```picture kran 1280x811
wand 0;0 8000;0
wand 8000;0 8000;5000
wand 8000;5000 0;5000
wand 0;5000 0;0
decke alle
deckenelemente alle
{again Decke}
wählen "Decke 1 / 2"
```

```picture fachwerk 1280x800
= fachwerk.md 1-2
{again Fachwerk}
```

```picture treppe 1280x800
treppe 0;0 0;4000 height=2700
{again Treppe}
```

```picture treppe-aufgesattelt 1280x800
treppe 0;0 0;4000 height=2700 strings=cut
{again Treppe}
```

```picture treppe-podest 1280x800
treppe 0;0 0;4000 height=2880 form=half_landing turn=right
{again Treppe}
```

```picture treppe-gewendelt 1280x800
treppe 0;0 0;4000 height=2700 form=quarter_winding turn=left
{again Treppe}
```

```picture treppe-gelaender 1280x800
treppe 0;0 0;4000 height=2880 form=quarter_landing turn=left
geländer 1
{again Treppe}
```

```picture fenster-einbau 1280x800
wand 0;0 5000;0
fenster 1 1900
{again Fenster}
blick 90 0
schnittebene
blick 50 15
blick at=2500;-100;1500 zoom=2
{click 860 640}
```

```picture detailgruppen 1500x1000
{settings {"layout": [{"content": "lists", "side": "bottom", "size": 560, "visible": false}]}}
= detailgruppen.md 1-1
{again Haus}
{key F4}
{click 578 363}
```

```picture materialien 1500x1000
{settings {"layout": [{"content": "lists", "side": "bottom", "size": 420, "visible": false}]}}
@binder
materialzeile Buche density=700 kind=vollholz grain=glatt class=D30 sections="80x120 100x160" stock_lengths="4000 5000"
{again Binder}
{key F4}
{click 833 503}
{click 188 596}
```

```picture katalog 1500x950
{settings {"layout": [{"content": "lists", "side": "bottom", "size": 330, "visible": false}]}}
treppe 0;0 0;4000 height=2700
balken 6000;0;0 6000;0;2400 120x120 name=Pfosten
balken 9000;0;0 9000;0;2400 120x120 name=Pfosten
balken 5700;0;2400 9420;0;2400 120x200 name=Rähm
inkatalog "Tor 3 m" group=Rahmen remark="Pfosten mit Zapfen" elements=#33-35 base=6000;0;0
inkatalog Pfosten group=Rahmen elements=#33 base=6000;0;0
inkatalog "Gerade 2,70" group=Treppen elements=#1-32 base=0;0;0
{again Werkstatt}
{key F4}
{click 651 544}
```

```picture einzelteilblatt 1754x1241 sheet=teil-1.svg
@binder
projekt name="Wohnhaus am Hang"
{again Dachstuhl}
nummern produktion
einzelteil teil.svg
```

```picture schriftfeld 1158x718 window=1280x800 crop=15,12,1250,775
{settings {"sheets": {"firm": "Zimmerei Holzwurm", "address": ["Sägewerkstraße 7", "99999 Musterstadt"], "title": "Werkstatt", "titles": [{"name": "Werkstatt", "part": {"width": 138, "rows": [{"height": 14, "cells": [{"field": "logo", "width": 16}, {"field": "firm", "width": 42}, {"field": "address", "width": 42}]}, {"height": 11, "large": true, "cells": [{"field": "number", "width": 20}, {"field": "name", "width": 60}, {"field": "count", "width": 20}]}, {"height": 7, "cells": [{"field": "material", "width": 34}, {"field": "size", "width": 33}, {"field": "length", "width": 33}]}, {"height": 7, "cells": [{"field": "project", "width": 60}, {"field": "client", "width": 40}]}, {"height": 7, "cells": [{"field": "date", "width": 34}, {"field": "scale", "width": 33}, {"field": "state", "width": 33}]}]}, "plan": {"width": 138, "rows": [{"height": 14, "cells": [{"field": "logo", "width": 16}, {"field": "firm", "width": 42}, {"field": "address", "width": 42}]}, {"height": 11, "large": true, "cells": [{"field": "number", "width": 20}, {"field": "name", "width": 60}, {"field": "count", "width": 20}]}, {"height": 7, "cells": [{"field": "material", "width": 34}, {"field": "size", "width": 33}, {"field": "length", "width": 33}]}, {"height": 7, "cells": [{"field": "project", "width": 60}, {"field": "client", "width": 40}]}, {"height": 7, "cells": [{"field": "date", "width": 34}, {"field": "scale", "width": 33}, {"field": "state", "width": 33}]}]}}]}}}
@binder
projekt name="Carport Lindenallee" number=2026-114 client="Familie Beispiel" drawn_by="A. Beispiel"
{again Carport}
schriftfeld
```

## The English manual

`docs/handbuch/en/<same name>.md` is the English page of the German one. `xtask manual` makes `Handbuch.html` and
`Manual.html`; the ZIP and the installers carry both, and the command `manual` opens the one in the language of the
program, the German one if the English one is missing. Every German page has
an English one: the test below fails if one is missing, and so does the build if a link leads to it.
The page of all commands is made from the command table in both languages.

The test `english::the_english_pages_say_the_same_as_the_german_ones` (a second, `cargo test -p frato-ui --test manual english`)
reads each English line with the English words alone and compares it with the German one, which is the one that is run.
What it cannot see: whether a word inside a text (the name of a list or a layer, `details=`) is understood
in English, and whether the running text and the quoted messages are right.
The first of these shows `cargo test -p frato-ui --test manual english_pages_work_when_typed -- --ignored --nocapture`, which types every English line
into the window set to English; `FRATO_PAGES=waende,decken` in the environment takes these pages alone. Translators run it for their pages; it also runs before a release.
It works in a folder with the files of `docs/handbuch/dateien` (their names stay) and an empty `Catalogue` (German: `Katalog`).

What a translator has to know:

1. Copy the German page, keep its name, translate it, run the test. Mend the page, not the test.
2. Headings, blocks, table rows, pictures and links stay one for one in the same order. Pictures are `../bilder/x.png`.
3. A link names the **German** page and heading: `[Walls and roofs](waende.md#dächer)`. The build finds the heading at the same place of the English page.
4. A typed line gets the English word and the English names of the values (`balken … neigung=30`: `beam … pitch=30`). Look them up on the page
   "All commands" of `Manual.html`; the values of a choice are the keys there (`bleibt=oben`: `keep=top`). `ja` is `yes`, `alle` is `all`, `b` for the width is `w`.
5. Markings stay as they are. In `expect` leave out the text, keep `elements=`. The lines behind `given` stay German.
6. Names, groups and files may be translated, one German name always the same way, their numbers stay: `"Binder 1"`, `"Truss 1"`. A name with a space needs quotation marks.
7. Every number of a section stays in that section, written with a full stop: 481,2 becomes 481.2. The space in 12 000 stays.
8. Quote buttons and messages as the program says them: search the German text in the sources, the English one stands beside it in `Text::new("en", "de")` or `format!`.
   No German word may stand in code. Quotation marks are “ ”, keys Ctrl, Shift, Del.
9. Write plain, short British English, say "you", and not word for word. What a standard says is told in our words, never quoted.
10. Titles for links: This alpha, First steps, Design, Joints, A carport, Walls and roofs, Timber-framed walls, Windows, Detail groups, Floors, Elements and crane, Stairs, Using parts again, Lists,
    Materials, Sheets, Exchange, Assemblies and views, AI access, Keys.

| German | English | German | English |
|---|---|---|---|
| Abbund, Bearbeitung | cuts | Listen, Stückliste | lists, part list |
| Achsraster | building grid | Luft, Spiel | clearance, play |
| Anschlagpunkt | lifting point | Mittelpfette, Fußpfette | middle purlin, eaves purlin |
| Arbeitsebene | work plane | Mutter, Unterlegscheibe | nut, washer |
| Aufbau, Schicht | layers, layer | Nebendach | side roof |
| Aussparung, Ausklinkung | recess, notch | Ortgang, Traufe | verge, eaves |
| Balken, Deckenbalken | beam, joist | Pfette, Firstpfette | purlin, ridge purlin |
| Baugruppe | assembly | Pfosten, Stütze | post |
| Bauteile (Reiter) | Building | Platte (Holz im Modell) | panel; sheet on walls and floors |
| Bemerkung | comment | Podest, gewendelt | landing, winding |
| Binder | truss | Positionsnummer | part number |
| Blatt, Überblattung | lap | Querschnitt | section |
| Bohrung | bore | Rähm, Schwelle | top plate, bottom plate (wall) or sill |
| Dachneigung | pitch | Riegel | nogging in a wall, else rail |
| Dachüberstand | overhang | Schalung, Lattung, Konterlattung | boarding, battens, counter battens |
| Decke | floor | Schifter, Kehlbohle | jack rafter, valley board |
| Eigenschaften | properties | Schnittansicht | section view |
| Einzelteilblatt | part sheet | Schriftfeld | title block |
| Eisenteilliste | hardware list | Schwalbenschwanz | dovetail |
| Element (Wand, Dach) | element | Schwerpunkt | centre of gravity |
| fangen | snap | Senkung | countersink |
| Fensterbank, Laibung | sill, reveal | Sparren | rafter |
| Fertig (Knopf) | Finish | Ständer, Ständerwerk | stud, framing |
| First, Firstverbindung | ridge | Stirnschnitt, Kappschnitt | end cut, plane cut |
| Gaube | dormer | Strebe, Kopfband | strut, brace |
| Gefach | bay between studs | Stufe, Trittstufe, Setzstufe | step, tread, riser |
| Geländer | railing | Sturz, Brüstungsriegel | lintel, sill |
| Geschoss | storey | Unterzug | girder |
| Grat, Kehle | hip, valley | Verbindung | joint |
| Grundriss | ground plan | Verbindungsmittel | fastener |
| Hängepfosten, Zerrbalken | king post, tie beam | Versatz | step joint |
| Hilfen, Hilfslinie | aids, construction line | Vorgabe | preset; default |
| Hilfsholz, Kaufteil | auxiliary, bought part | Vorlage | template |
| Holz, Hölzer | timber, timbers; "elements" in the program | Wange | string (stair), cheek (dormer) |
| Holznagel, Stabdübel | peg, dowel | Wechsel | header |
| Kehlbalken | collar tie | Zange | tie |
| Kerve | birdsmouth | Zapfen, Zapfenloch | tenon, mortise |
| Kollision | clash | Zuschnittplan, Verschnitt | cutting plan, waste |
| Längsstoß | splice | Zwischenablage | clipboard |
| Beiholz, Hilfssparren | packing, side rafter | Kniestock, Krüppelwalm | knee wall, half hip |
| Beplankung | sheathing | Lattmaß | batten gauge |
| Blendrahmen, Flügel | frame, casement | Nagelbasis | nailing base |
| eingestemmt, aufgesattelt | closed, cut strings | Randbalken, Wechselbalken, Stichbalken | edge joist, trimmer, tail joist |
| Fußpfette eines Dachs aus `roof` | wall plate | Schleppgaube | shed dormer |
| Füllholz, Randbohle | blocking, rim | Steigung, Auftritt | rise, going |
| Sägeschnitt | saw kerf | Verschnitt | waste |
| Geschoss EG, OG (Name) | Ground, Upper | T-Stoß, Wandende | tee (in the window “Wall at a wall”), free end |
| Kämpfer, Pfosten im Fenster | transom, mullion | Treppenauge, Treppenloch | well, stairwell |
| Schieflage | out of level | Dampfbremse | vapour brake |
| Belegung (Tasten) | key set | Koppeln | join; undone by separate |
