# Settings, recent files, recovery after a crash

Our own words. Public sources: what any Windows program does with its profile folders (Known Folder
API, `%APPDATA%` for what the user would carry along, `%LOCALAPPDATA%` for what belongs to this machine)
and the usual behaviour of "recent files", "save changes?" and "restore after a crash" in office and
drawing programs. Code: `crates/fratocad/src/{settings,recovery,options}.rs`, the list and the dialog in
`crates/frato-ui/src/comfort.rs`, the copy and the template in `frato-session`, the `.bak` in
`frato-io-native`.

## 1. Settings of the user

`%APPDATA%\FratoCAD\settings.json`, one JSON object. Read at the start, written when something changed
(after a second without further change and with no mouse button down), and once at a normal end. Written
atomically (temporary file, flush, rename), so the file is always the old or the new one.

| Key | Meaning |
|---|---|
| `language`, `shade` | language of the window, light or dark |
| `keeps_shade` | `false`: the shade is the one of Windows and follows it while the program runs, the usual value of a new profile. `true`: somebody has chosen, with the row in the settings, `window.shade` or `--light`/`--dark`. A file without this key is from before 0.9.0 and keeps its shade |
| `layout`, `list_tab`, `defaults` | open panels and their places, the list shown, defaults for new elements |
| `lists` | what the window remembers of the part lists: the list shown last, stock lengths, saw kerf and trims of the cutting plan, sizes and saw kerf of the boards as typed |
| `own_lists` | the lists that the user made (`lists.md`, section 1): an array of layouts, at most 100; one that makes no sense is left out |
| `recent` | the ten files opened or saved last, newest first |
| `lessons` | how far somebody has come in each lesson, see [lessons.md](lessons.md) |
| `folders` | folder last used for each kind of file (`model`, `step`, `ifc`, `dxf`, `table`, `materials`, `logo` and so on) |
| `frame` | window `size` (inner, points), `position` (top left of the frame), `maximized` |
| `mouse` | mouse set, `carpenter` or `classic` |
| `graphics` | the graphics interface of the window: `automatic`, `dx12` or `vulkan` |
| `keys` | the key set and what is different from it, see `keys.md` |
| `snaps` | snap kinds that are on or off, by name; a kind not named has its usual state |
| `look` | how much the 3D view does for its looks: `corners` (darker corners) and `ground` (shadow on the ground), each true or false, and `grain` (how strongly one sees what things are made of, 0 to 100), `edges` (lines on solid bodies) and `hidden` (hidden edges dashed instead of left out), both true or false; the key is missing as long as nobody has chosen |
| `axes` | the axes in the 3D view (`viewport.md`, "Axes"): `set` (`usual`, `green_yellow_blue` or `own`), `x`, `y` and `z` (the own colours as `#rrggbb`, kept while another set is chosen) and `of_part` (whether the chosen part shows its axes) |
| `hides_view_tabs` | no tabs for the saved views below the model |
| `buttons` | what the tools show: `both` (picture and word), `words` or `pictures` |
| `changing` | what a length and a section typed in the properties do: `end` that moves (`start` or `end`) and `keep`, what stays (`axis`, `top` and so on) |
| `sides_parallel` | views from one side are parallel; false leaves the projection as it is |
| `takes_along` | true if moving or lengthening a wall, or giving it thicker studs, takes along what lies on it (`floor.md`, section 7) when the command does not say so; false at first. A `take_along` in the command goes before |
| `joist_joint` | how the pieces of a joist meet in a new floor (`floor.md`, section 2): `butt` at first, `beside` or `scarf`. A floor that is there keeps its own |
| `timber_framed_wall` | what a new timber-framed wall is made of (`timber-frame-wall.md`, section 1), by the names of the parameters and `material`; only what differs from the program's own; a value that makes no sense is left out |
| `new_walls` | what a new wall is made of (`wall.md`, section 8): `details` (name of the group of details), `layers`, `stud_width`, `spacing`; kept like `carport` |
| `new_floors` | what a new floor is made of (`floor.md`, section 2): `joist_width`, `joist_height`, `spacing`, `above`, `material`; kept like `carport` |
| `new_roofs` | what a new roof is made of (`roof.md`, "Defaults"): `rafter_width`, `rafter_height`, `spacing`, `birdsmouth`, `plate_width`, `plate_height`, `purlin_width`, `purlin_height`, `overhang`, `verge`; kept like `carport` |
| `elements` | the largest element (`elements.md`, section 1): `wall_longest`, `wall_heaviest`, and for floors and roofs `widest`, `longest`, `heaviest`; 0 is for any; kept like `carport` |
| `new_materials` | the material of a new single `timber` or `panel`, kept like `carport`; an empty name leaves the material unassigned |
| `new_tenons` | sizes for new loose joints, kept like `carport`: `thickness`, `length`, `play`, and the wooden peg's `diameter` |
| `new_braces` | sizes for new single braces, kept like `carport`: `width`, `height` and `leg` |
| `new_stairs` | what a new stair is made of (`stair.md`), kept like `carport`: `width`, `tread_thickness`, `string_thickness`, `housing`, `nosing`, `rail_height` |
| `new_railings` | what a new guardrail is made of (`railing.md`), kept like `carport`: `rail_height`, `post`, `spacing`, `baluster`, `baluster_gap` |
| `new_fasteners` | diameters of new single fasteners, kept like `carport`: `bolt`, `dowel`, `screw` |
| `new_panels` | `thickness` of new single panels, kept like `carport` |
| `asked_file_type` | true once somebody was asked whether Windows is to open `.frato` files with this program |
| `knows_purpose` | true once somebody pressed "Got it" on the message of the first start |
| `looks_for_versions` | false if the program is not to look for a newer version once a day (`updates.md`) |
| `looked_for_versions` | when it did that by itself last, in seconds since 1970 |
| `skipped_version` | the highest skipped version, like `0.9.0`; the program mentions nothing up to it by itself |
| `display` | the way the model is shown: `wireframe`, `hidden_lines`, `colour` or `material` (`viewport.md`); paper is not kept |
| `template` | a `.frato` file that `file.new` starts from |
| `catalogue` | the folder of the catalogue (`catalogue.md`), an absolute path; the key is missing as long as it is the usual one |
| `stock_lengths` | stock of the cutting plan in the form of the command, `6000 13000` or `5x8000` |
| `lorries` | the vehicles of the load plan in the form of `load.plan`, the usual one first; the key is missing as long as the delivered ones count |
| `windows` | what new windows get where nobody says it (`windows.create`): glass, type of the bars, bars |
| `work_area` | the working area whose tools the window shows |
| `carport` | what a new carport or terrace roof is made of (`canopy.md`, section 2), by the names of the parameters and `material`; only what differs from the program's own; a value that makes no sense is left out |
| `materials` | the user's own rows of the list of materials (`docs/specs/materials.md`): an array of objects, one row each; a row that makes no sense is dropped and the others stay; at most 1000; the key is missing as long as there is none |
| `sheets` | what the sheets of all drawings have in common (`part-sheets.md`, "Title block"): `firm`, `address` (lines), `title` (name of the title block in use, empty for the delivered one), `punch` (`none`, `left` or `top`), `permit` (whether every plan gets the foot for a building permit) and `titles`, the user's own title blocks, at most 50; one that cannot be drawn is dropped, one with the name of a delivered block gets another name; the key is missing as long as nothing was set |

**Writing.** More than one window can be open, also one of an older version. So a window writes only what it has changed since it last read or wrote: the file is read again, and
every key that this window has not touched stays as it is there. In a table (`snaps`, `folders`, `keys`, `lessons`) that goes entry by entry, in `sheets` value by value, in its `titles`, in `own_lists` and in `materials` by the name of the
title block, list or row, and `recent` keeps the new files of both. `layout` and `frame` make sense as a whole only. If two windows change the same value, the later one counts. That is one function for the whole file (`merged`).
Settings of more than 1 MiB are not written, because they could not be read again, and the window says so.

**First start.** Without a file the language is the display language of Windows: German if that is German of any country, else English. That counts only for a window
with a person before it; pictures, typed runs and agents begin in German as before. An empty drawing offers both languages below its cards.

Reading never stops the program:

- A file that is missing, too large (over 1 MiB), not JSON or not an object gives the usual settings. A
  file that exists but cannot be read is kept as `settings.json.broken` before the first write replaces it.
- A wrong value is replaced by the usual one, key by key: a bad `shade` does not cost the `language`, whatever stands there and whichever key it is. In
  lists and tables an entry that makes no sense is left out. A window size outside 400 to 8000 points, or a
  position far from any screen (x from -4000 to 8000, y from -20 to 4000), is not taken.
- Keys this version does not know stay unchanged, so a newer version's file survives a start of
  an older one.

Not read, not written: a run that takes a picture (`--picture`) uses and leaves no settings of the user.
Groups of construction details that are kept for all drawings lie beside it in `details` (`details.md`, section 1), the logo of the
firm as `logo.png`; one that cannot be read is no logo and stays where it is.
`--profile-folder PATH` puts `settings.json`, `details` and `recovery` into that folder instead. With it, with `--type` and with `--picture` a file without its place goes to the working folder while the drawing has no file, not to the documents of the user; a picture run reads
settings and details there and writes nothing. It leaves `recovery` alone, offers no copies and opens no
dialog. Tests build their own folders.

The snap switches are named `end`, `mid`, `intersection`, `perpendicular`, `edge` and `axis`; all are on as
long as the file does not say otherwise. They stand in the status line. `view.mouse` changes the mouse set.
`view.look` changes the looks. All take effect at once and are written like every other change. Keys: `keys.md`.

### The dialog

The dialog "Einstellungen" (`window.settings`, Ctrl+comma) has the groups at the left, the settings of one group at the
right and a search above both. The groups: general, picture, mouse and snapping, drawing, carport, timber framing, walls floors and roofs, lists and cutting, firm and
sheets, files, keys, about.

- Every setting is one row of a table (`SettingRow` in `crates/frato-ui/src/settings/table.rs`): id, group, name, one
  sentence, more words for the search, control, value, usual value, and who takes a new one. Pages, search, marks and
  putting back all read that table. The rows of the window stand there, those of the program in
  `crates/fratocad/src/preferences.rs` and `file_type.rs`; the program hands them over for every frame. `settings.json`
  stays the only store.
- A row of the program or of the session names a command, so the dialog can do nothing there that a command cannot. The
  window keeps language, colours, buttons, the presets of new timbers, saw kerfs and the key set itself, as it did before.
- What is typed with no field in hand goes into the search; on the page of the keys it goes into their filter. The search
  looks at name, sentence, further words, answers, group and command word in both languages. It shows the rows that
  match the most of the words, under the names of their groups.
- A change counts at once; a field counts with Enter or when it is left. A text that cannot be taken stays with the
  reason below it, also when a command refuses it. The session checks what is meant for the plans
  (`CommandHost::check_cutting`), and what is typed for the lorries and the bars of windows (`CommandHost::check_text`), so the reason is the one of the command. A value from the file that does not count is
  shown with the reason too. Other answers of commands are said at the foot; while the dialog is
  open no message of the window lies over it.
- A blue dot marks what differs from the usual value, and "put back" beside the name restores it. Resetting a page asks
  first and names what goes. Language, firm, address and logo have no usual value and are never reset that way.
- Two or three answers stand side by side, more, or those without room, are a list. Below the width for both the control
  stands under its words, and in a narrow window the groups are a list above the page. The page scrolls; search and
  "Fertig" stay. The dialog grows with the window up to 920 x 680 points.

`settings.template` (`vorlage`) sets the template, `settings.keys_save` and `settings.keys_load` (`tastensichern`,
`tastenholen`) write and read the keys as a file of their own. `settings.stock` (`stocklengths`, `lagerlängen`) sets `stock_lengths`;
without a value those of the material count again. `settings.lorries` (`lorries`, `lkwarten`) sets `lorries`, the vehicles of `load.plan`, in the same way.
`settings.canopy` (`usualcarport`, `carportüblich`)
takes one or more measures of `canopy.create` for every new carport; one that is out of its limits is refused with them. `settings.timberwall` (`usualtimberframe`, `fachwerküblich`)
does the same with those of `timberwall.create` for every new timber-framed wall. `settings.walls` (`usualwall`, `wandüblich`),
`settings.floors` (`usualfloor`, `deckeüblich`), `settings.roofs` (`usualroof`, `dachüblich`) and `settings.elements` (`usualelement`, `elementüblich`) do it
for new walls, floors and roofs and for the largest element, see below. `settings.folder` (`einstellungsordner`) and `settings.licences`
(`lizenzen`) open the folder of the settings and the notices beside the program, `settings.catalogue_usual`
(`katalogüblich`) takes the catalogue folder of the profile again.

### What new constructions are made of

One pattern for the carport, the timber-framed wall, walls, floors, roofs, elements, stairs, guardrails and single parts: a table of rules in the session (`Usual` in `crates/frato-session/src/usual.rs`, the tables in `usual_buildings.rs`, `usual_stairs.rs`, `usual_workshop.rs`,
`canopy_rules.rs` and `timberwall_rules.rs`) with name, words, limits and place of every value. The command, the key in the file and the rows of the settings go by that table (`crates/fratocad/src/usual.rs`).

- **What counts**, the first that says something: the value in the command, the preset named in it, the group of details with its own values, the setting, the program's own.
  A limit in a group is its own, also in the delivered ones, which have 12 000 mm and 2000 kg. A detail for joints that `detail.rule` begins takes the limits that nobody gave from the settings; they are the group's own from then on.
  The limits that take the place of the settings are told on choosing the group, or on its first wall if not chosen for the drawing, and when giving a wall a group or dividing it explicitly.
  A group that the drawing has chosen goes before the one of the settings. `details=none` leaves both out; then layers and studs of the settings count.
- **The command bar shows** the value that will be taken before Enter (`Session::usual_answers`, `Ui::set_taken`). It is not sent with the command: there it would be the word of the user and go before a preset or a group.
  A value that depends on the kind (diameter of a fastener) goes by the kind that was said, or by the usual one.
  With a preset chosen, or where a group has its own layers, the bar shows nothing. The overhangs of a roof have always been offered and sent; what is offered comes from the setting.
- **Nothing that is built changes.** The values are copied into the construction when it is made, and the limits of elements when something is divided for the first time. No setting is looked at after that.
- **A birdsmouth** is 1 to 300 mm deep and takes no more than half of the rafter of the settings. A command can give a smaller rafter: the roof is made, and a note names both numbers.
  When changing the pitch or framing, the note appears once if a cut over a wall plate crosses the limit.
- **A group of details that is no longer there** is mentioned at the next new wall, once; layers and studs of the settings or the program's own count then. The setting stays, for the group may come back.
- The window gives the values to its session, as it does for the carport: an agent or a script that works in the window builds with them, a run without the profile of the user does not.
- The material of the joists has no question in the command; it is in the list of the parts and in the properties.

Single timbers in the window start with C24; single panels still start without a material. Use
`settings.materials` (`usualmaterial`, `materialüblich`) to change either. `none` or `ohne` leaves a part unassigned, in a
creation command or in these settings. A material supplied by the command, a preset, the New Timbers strip, or a
reference part is not replaced by the workshop setting. A brace takes the material of the New Timbers strip if one is
chosen there, then the bearing timber's, then the post's, and falls back to the setting; a material typed for a brace
does not change the strip. `none` and `ohne` also take the material away in `edit.attributes`. Without a window a
material of the settings counts if it is another one than the delivered C24, which alone gives no material there, so
that old scripts stay as they are; commands run in a window or by its connected agent use the window's settings.
The tools of agents say of each value that the settings decide that they count without it, and name no number, for these can change while an agent works.

A value in the file that cannot be used is left out, and a note at each start names it as the window does, until the
file is mended.

`settings.tenons` (`usualtenon`, `zapfenüblich`) sets 40 mm thickness, 80 mm length, no play and 20 mm peg
diameter at first. The length setting applies to straight joints and to tenons along the timber. On a slope, a
flat or square tenon still cuts a 55 mm mortise measured square to its bearing face unless the command or its
preset names a length. This keeps the established mortise depth and the form of its bottom independent of the
workshop's axial length. If the workshop has set another length than 80 and it did not count there, the answer of
`joint.tenon` and `joint.brace` says so with both numbers and the way to the other one. Carports and timber-framed walls keep their own settings.

`settings.braces` (`usualbrace`, `kopfbandüblich`) sets 100 × 100 mm and a 700 mm leg at first. The leg is
measured along the post, from the corner to the outer edge of the brace unless the command chooses its axis.
The usual leg must leave room for the section in a square corner with a 45° brace.

A size of a tenon, a peg or a brace that was typed holds for this one alone, like all values of commands that join: the
next one starts from the settings again. Only measures of new timbers and constructions are offered again (thickness of a
panel, height of a wall, pitch and overhangs of a roof, section of axis timbers), until the settings change.

`settings.stairs` (`usualstair`, `treppeüblich`) and `settings.railings` (`usualrailing`, `umwehrungüblich`) stand on a page of their own, "Stairs and railings".

- The limits of the step rule stay the program's own. A housing leaves at least 5 mm of the string, and is at most 20 mm deep.
- Balusters and their gap are set once, with the guardrails, and count for the railing of a stair as well. Height of the handrail and posts of a stair are its own.
- A handrail below 900 mm and a gap above 120 mm are taken and told: when they are set, and by the answer of `railing.create`, `stair.create` and `stair.parts` when a railing comes from them, and of `railing.edit` when it puts balusters or rails where there were none. A size typed in the command is not told. Without balusters or rails there is no word about the gap.
- If a stair or a guardrail cannot be built with the sizes of the settings but can with the delivered ones, the reason says so.
- The line that `railing.edit` offers for the edge of a stair opening names the sizes that differ from the settings, for a new railing begins with those.

`settings.fasteners` (`usualbolt`, `bolzenüblich`) sets bolt 16, dowel 12 and screw 8 mm at first. It counts in `fastener.create` and `fastener.crossings`; rods and plain bores
follow the bolt. Groups of details, rules and screw plans keep what they say, and a fastener that is there keeps its diameter when it is edited. A carport is worked out anew at every change,
so it keeps its own bolts; its answer says so when the setting is another. Wooden pegs belong to the tenons.

`settings.panels` (`usualpanel`, `platteüblich`) sets 18 mm at first, for `panel.create`, `panel.rectangle`, `panel.outline` and `plan.outline`. `like` takes the thickness of its panel. The New Timbers strip has no thickness.

### What the program is for

At the first start a message stands in the window: the program helps with planning, and results are to be checked before anyone builds from them. It blocks nothing and does not take the keyboard. Its button runs
`settings.understood` (`gotit`, `verstanden`), which sets `knows_purpose`; closed without it, the message is there again at the next start. It does not come in runs without a person (`--picture`, `--type`, `--mcp`).
The settings have the same sentence on the page about the program, always.

### Graphics interface

`settings.graphics` (`graphics`, `grafik`) chooses between `automatic`, `dx12` and `vulkan`; it counts from the
next start, and the program says so. If the window cannot be read, `--graphics dx12` or `--graphics vulkan` on
the command line does the same for one start and is not kept. The order is: that option, the variable
`WGPU_BACKEND` as other programs with the same library read it, the setting.

- An interface that no card answers to, and a variable that names one that this program does not draw with (`gl`),
  give the automatic choice and a remark. Neither stops the program.
- If no interface works at all, a message window of Windows says so and names the two options.
- Choosing an interface, also the same one, lets the next start try the patterns of the materials again if they failed
  (`viewport.md`, "What things are made of").
- The ground of the model area is the colour that its picture begins with. The gradient is drawn over it, so a
  card on which that draw is lost shows a plain ground and not a black one. No shader works out an index, neither
  into an array nor into a vector.

`help.about` (`about`, `angaben`) shows version, graphics card, driver and interface and the notes about crashes
(section 3), as text that can be copied. The dialog of the settings says
below the choice which interface draws this time, so that it does not read like one more choice.

### Looks and slow computers

`view.look` (`picture`, `bild`; until version 0.2.0 `display`, `darstellung`, which still work) takes `level` (`fine`, `simple` or `own`), `corners`, `ground`,
`grain`, `edges` and `hidden`. `fine` is both switches and a grain of 50, `simple` is none of it. The two about edges cost no time and
stay as they are with every level. The level counts first, what is
named beside it goes before it, and what is not said stays. `fine` and `simple` say it all, so nothing more is
asked. It is no step of undo and never changes a drawing. A run that takes a picture obeys the settings it is
given and the command, and never chooses for itself: the same script gives the same picture everywhere.

As long as `look` is missing, the picture is fine, and the program chooses `simple` itself in two cases:

- The graphics adapter is a program, not a chip. That is known at the start.
- The model takes more than 66 ms to draw, four times in a row. The time is taken of every fourth picture while the
  view moves, from handing the picture over until the chip is done with it. Pictures of a view that stands still do
  not count: a chip with nothing to do slows down, and the first picture after that takes longer.

The program then says so once and writes `look`, so that it neither measures nor asks again. Whoever chooses by
the command has the last word: from then on nothing is measured.

### Small windows

The window is never smaller than 720 x 440 points, whatever `--size`, the settings or the scale of the screen
say. The system can still make it smaller for a moment, so no width or height is taken for granted: a value that has to
lie between two limits goes through `fit::within`, which cannot fail when the room is smaller than the least. An
area that is too small to be read is left empty.

It is never larger in pixels than the graphics device can draw on a side either, or drawing would end the program. The
scale of the screen is known only when the window is open: it opens with no side above 1638 points (8192 pixels at
500 %) and gets the size that is wanted, or the largest that is possible, with the first picture. The same limit holds
while it is dragged.

## 2. Recent files, title, unsaved work

- The list is next to the Open button (a small arrow). It shows the file name and its folder; a file that
  is gone is grey and cannot be chosen; "Clear the list" empties it. Opening goes through `file.open`, so
  the question about unsaved work comes first. Every file that becomes the drawing's file (open, save as,
  start with a file, drop) goes to the top.
- The window title is `NAME – FratoCAD VERSION`, with `(not saved)` after the name while there are changes. The
  title bar of the window shows the same name with a mark.
- A drawing that has no file yet, but was made from one (a plan, a cadwork or an IFC file opened into an
  empty drawing), is called after it: `haus · from haus.3d`. The dialogs offer `haus` with their ending as
  the name of the new file. New, and saving, end this.
- Close, New and Open with unsaved changes ask: Save, Do not save, Cancel. Save that needs a name asks for
  one; if that is cancelled nothing happens.
- File dialogs start in the folder of the drawing's file, or for a new drawing and for other kinds of file in
  the folder last used for that kind.

### Picture deadline

A picture gets 180 seconds for the whole call, including opening the graphics device and writing
the file. `--picture-timeout N` sets a positive number of seconds. On expiry an independent
thread reports the last stage on standard error and ends the process with code 4. No retry:
the typed commands may already have written files.

## 3. Recovery

- Ten seconds after the first change since the last save, and then every two minutes, only if the drawing has
  unsaved changes that were not copied yet, a copy is written to `%LOCALAPPDATA%\FratoCAD\recovery`, never next to the user's file. The data is taken from the
  session on the window's thread (a clone); compressing and writing happen on another thread.
- When the device fails, the first reason wakes the window. At the next frame boundary the
  program saves as on a panic and ends without submitting another frame. The same check after
  the event loop covers a failure during paint or shutdown.
- On device loss an interactive window offers Restart and Exit in a native window, independent
  of the renderer. Restart takes the same profile and language, opens its own copy as unsaved,
  then offers other abandoned copies as on an ordinary start. The new process reserves the
  copy before opening the graphics device. While the previous window still holds the main
  lock it retries for five seconds without blocking the window. If that fails the copy
  stays for the next start. Within a minute of a restart only Exit and a hint about the graphics options
  are shown. Unattended calls report the failure on standard error and exit with code 3.
- On a panic the window waits for a pending copy and saves any newer unsaved work immediately.
  Only a successful return from the event loop permits cleanup. Two names for the drawing alternate:
  the atomic replacement of the description selects the new file only after it is complete.
  Removing that copy also removes the older name if a crash left both behind.
- Each window has an id (`PID-start-nanos`) and the files `ID.frato` or `ID.reserve.frato`, `ID.json` (name, original file, time)
  and `ID.lock`. The window holds `ID.lock` locked for as long as it runs; the operating system releases it
  when the process ends in any way.
- At the start the folder is scanned. A copy whose lock can be taken belongs to a window that is gone: the
  program asks, one copy at a time, with the name, the time and the original file: Restore, Delete, Later.
  A copy whose lock is held belongs to a running window and is left alone, so two windows never take each
  other's copies. While a question is open its lock is held by the asking window, so a third window does not
  ask the same.
- Restore opens the copy with all changes still unsaved and the name of the original file, so Save writes to
  the original. Later leaves the copy for the next start.
- A save, a new drawing and a normal end remove the window's copy.
- `frato-io-native` keeps the previous version of a file as `NAME.frato.bak` before the first overwrite in a
  program run. The copy is taken just before the file is replaced, and removed again if replacing fails.

### Notes about crashes

When the thread of the window breaks down, the program writes a note into `%LOCALAPPDATA%\FratoCAD\crashes`: time,
version, place in the code (file of the source and line), graphics card with driver and interface, and the reason if
it is a text that stands in the code. A message that was put together while running is left out, because it may hold the
name of a file; of an error of the graphics library only its kind is kept. The path of the source is cut so
that it does not hold the name of whoever built the program. There is nothing of the drawing in it, no file name and
no name of a person, and nothing is ever sent. A message window of Windows says that the program ends.

- A panic that is caught while the program goes on leaves no note; one of a worker thread neither.
- The next start asks once whether to show the note. It can be copied there.
- Each window writes into its lock file when it began, its version and its card. A lock without an owner and without
  a note is a run that ended without a word: a driver took it along, the power went, somebody ended it, or Windows
  shut down. That is noted, too, but nobody is asked about it, because the last of these is no fault.
- A file without what every note has is none, and is left alone.
- The ten newest notes are kept. `help.about` shows them all.

## 4. Opening files

**The file type.** The installer registers `.frato` with an icon. The portable program does it for the current user
when somebody says so: `settings.file_type` (`dateityp`, `an` or `aus`), a row in the settings, and a message with a
button that comes once, at the first start on which nobody opens these files. It writes the entries of the installer to
`HKEY_CURRENT_USER\Software\Classes` (`crates/fratocad/src/file_type.rs`) and a mark of its own, the value
`FratoCAD.Portable` with the command it has written, in `FratoCAD.Document` and in `Applications\fratocad.exe`. It changes and
removes only what bears this mark and still says the same; the entry that Windows makes itself for a program under "Open with" bears none and
stays. If `.frato` belongs to another program or to the installer, for this user, for all or by the user's choice under "Open
with" (which goes before every entry; it is read and never written), `an` is refused and the settings say why. `aus` takes back what bears the mark even then,
and says that others open the files. If the program was moved to another folder, the settings name the old one, and the same
answer enters the new one. Runs with `--picture` or `--profile-folder` have no such row and enter nothing; `--classes-key`
names a key for checks, which has to begin with `Software\FratoCAD-`. The user's choice is read from `UserChoice` below it then.

`fratocad FILE.frato` (double click once the file type is registered by the installer), dropping a file on
the window, and the same for `.ifc` (import into the drawing) and `.dxf` (a new drawing with the plan under it;
the open dialog shows these too). The name is made absolute at the start. Other endings are refused with a
message that names the known ones. The table is `OPENED` in `crates/frato-ui/src/dialogs.rs`: an ending counts as
soon as the session has the command beside it, so `.3d` goes to `file.open` once `file.import_cadwork` is there.

## 5. Templates and stock

`template` names a drawing; `file.new` starts from it. The new drawing has no file name, so saving asks for
one and never writes over the template. A template that cannot be read gives an empty drawing and a remark.
`stock_lengths` is used by the cutting plan when the command is not given `stock`. It goes before the stock lengths that ship with a material, but not before those the user
set in a material row (`lists.md`, section 3); the field above the part lists shows it.

Saw kerf, trims, sizes of the boards and saw kerf in boards (`lists`) are used by `list.cutting` and `list.boards` in the same way when the command is
not given them. The program hands them to the session (`Session::set_usual_cutting`), so a session without a window has them as well. The command line
offers none of them and no usual value in their place: it would be taken for something typed.
