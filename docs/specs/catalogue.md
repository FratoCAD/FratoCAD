# Parts from one drawing in another, and the catalogue

Our own words. Clipboard, file insertion and a store of parts are functions that every CAD program has; what is asked
of them here comes from the trade: a carport frame, a gate, a post with its foot or a stair is drawn once and used many times.
Code: `taking_out.rs`, `bringing_in.rs`, `clipboard.rs`, `catalog.rs` in `frato-session`; the tab `lists/catalog.rs` in `frato-ui`;
`hanging.rs` in `fratocad`.

One function takes out and one brings in. Clipboard, file and catalogue only differ in where the bytes come from, and the bytes
are always those of a drawing (`.frato`, `file-interop.md`). There is no second format.

## 1. Taking out

The chosen parts become a small drawing. As with copying, and by the same function (`joined.rs`), joined parts and the windows of whole walls go along.

| Goes along | When |
|---|---|
| timbers, panels, bodies | chosen |
| joints, cuts, bores, fasteners | all their timbers are chosen |
| walls, roofs, floors, stairs, windows with their values | all their parts are chosen; otherwise the chosen parts are plain parts |
| assemblies and joined groups | all their parts are chosen; without their number |
| rows of materials | a chosen part or a layer of a construction that goes along has the material; also a row that the user keeps for all drawings, then without the price |
| rows of names (role, lists, colour, oversize) | they fit the name of a chosen part |
| own fields, oversize of single parts | a chosen part has a value or an oversize |
| detail groups | a wall that goes along is built with it |

Never: part numbers, printed sheets, plans, construction aids, saved views, presets.

A joint at a timber that was split goes with the piece that carries it (`Model::joint_among`, for copying too).

What stays behind is named: joints whose other timber was not chosen, by kind and number; constructions that are plain parts now; a
wall whose roof, or a joist whose wall, was not chosen. A construction that comes along without its neighbours is worked out
without them, as a copy is. If everything is chosen, nothing is worked out again, and a roof that has no timbers goes along too.

**Base point.** The point by which a part is held. It stands in the file with a remark (`part` in `model.json`:
`{"base": [x, y, z], "remark": "…"}`; older programs keep the entry and ignore it). Without one it is the lowest corner of the box round
all parts: smallest x, y and z. When keeping parts in the catalogue from the window without giving a
base point, the window uses the drawn start of the first bar in the selection order. A catalogue entry
already saved is not changed. The session command still takes the old fallback when called without a base point.

## 2. Bringing in

The base point goes to the given point; before that everything is turned about the vertical through the base point, counter-clockwise
seen from above. Each placing is one undo step. All ids are new, also those of walls, openings, roofs and assemblies. References among
the new things (a wall that ends at its roof, a window in its opening) go to the new ones.

Nothing that is in the drawing changes. Therefore:

- **Material**: a row that the drawing has stays. If it differs, a note names the material. A row that it does not have comes in,
  unless parts of the drawing use that material already and would weigh something else then; the note says so too.
- **Names**: a row for a name or pattern that the drawing has stays. One that would fit parts of the drawing does not come in. Both are named.
- **Own fields**: a field with the same key stays, and a note names it if title, kind or values differ.
- **Detail groups**: the group with the same id stays as it is; if it differs, a note names it. A different group with the same name
  comes in as `Name (2)`.
- **Walls** that are put against walls of the drawing meet them as copied walls do.

The name of a storey stays, if the part has one, unless it is placed a metre or more higher or lower than it was drawn (as with copies).
From a whole file everything comes that stands in the model, hidden parts too, and they are shown then. Plans, aids and views do not, and a note says so if there are any.

The limits of a drawing hold for the sum: 100 000 new parts and joints in one step, 1000 assemblies, 2000 constructions.

## 3. Clipboard

`clipboard.copy` (Ctrl+C) and `clipboard.paste` (Ctrl+V). In the window the content lies in the clipboard of the system as text: a first line
`FratoCAD 1`, then the file in Base64. So it goes from one window of the program to another, and any program that keeps texts can keep it. The base
point is the point last clicked, if it belongs to the chosen parts, as with moving and copying.

In a text field Ctrl+C and Ctrl+V stay what they are: they act on the text if a field outside of the command line has the keyboard, or if something stands in
the command line. Ctrl+C copies parts only while no command is asking; Ctrl+V of parts ends a command that is. Parts never go into a text field as text.
The button and the word for pasting mean what is in the clipboard too: the window looks into it whenever somebody comes back to the window, and keeps only parts.

The content is foreign: at most 48 MB of text, then the same checks and limits as for a file (at most 256 MB unpacked). Text without the first line is
no part, and the program says that no parts are in the clipboard.

The clipboard of the computer belongs to the person before the window. A run that a script types into (`--type`), that takes a picture or that
serves an agent (`--mcp`) neither reads nor changes it; there, as for an agent in the open window, the session keeps the content itself (`clipboard.rs` in `fratocad`).

## 4. File

`file.insert` brings in a whole `.frato` drawing. The base point is that of the file. A file of a newer version, a damaged one, one
beyond the limits is refused with the reason, and the drawing stays as it is. Files of other programs have their own commands (`file.import_cadwork` …).

## 5. The catalogue

A folder with subfolders as groups, up to four deep. Usual place: `catalogue` in the profile of the user. Another one, such as a network drive of the workshop, is
set with `catalog.folder`, and the window remembers it.

- Each part is a `.frato` file. **Its name is the name of the file**; there is no second title that could say something else after somebody
  renamed the file. Remark and base point are in it. It can be opened, changed and saved as a drawing.
- A part is called `Group/Name` in commands. `Name` alone is enough if only one group has it.
- `catalog.save` puts the chosen parts in. If there is one with that name, it refuses unless `replace` is on.
- `catalog.edit` gives another name, group or remark, `catalog.delete` puts the file into the folder `.deleted` of the catalogue, with
  its picture; nothing is lost, and a name that is taken there gets a number. No recycle bin of the system: network drives have none.
- A picture `Name.png` lies beside the file, seen from the front right and above. The window makes it when a part is saved, and when
  one is missing or older than its file. Where it cannot be written, the name does.
- Others work in the same folder. It is not watched; the program looks at the times of the folder and its groups when somebody turns to the catalogue or comes back to the
  window with it, and reads it anew if one has changed. A command that does not find a part reads it anew before it says so. The first part can create the
  usual folder; a missing chosen folder is reported, not recreated (see [catalogue folder](catalogue-folder.md) for reserved names).
- No version from before (`.bak`) is kept beside a part, also not when it was opened and saved as a drawing.
- At most 5000 parts are listed. Names that begin with a dot are left out. Links that lead out of the folder are not followed.

**In the window**: the tab *Catalogue* among the lists has the groups on the left, the parts with pictures on the right, a field for the name that searches in all groups, and
buttons for saving the selection, for name and remark, for deleting and for the folder. A command that asks for a part lists them, narrowed by any piece of the name. A click on a part hangs it at the cursor. The same commands are buttons in the working area *Exchange*, group *Catalogue*.

## 6. At the cursor

While a point is asked for, the part is drawn transparent with its base point at the pointer, or at the point that is typed. All snaps
work as for moving. The angle turns it before it is placed: it is said on the first line (`einsetzen turn=90`), or its question is opened in the line, with the mouse or with Ctrl+Down. After a click it is placed, and the next one hangs at
the cursor with the same angle, until Esc or Enter on an empty line. A line that says the point itself places it once.

## 7. Commands

| Id | Words | Values |
|---|---|---|
| `clipboard.copy` | `clip`, `merken` | elements, `base` |
| `clipboard.paste` | `paste`, `einsetzen` | `to`, `turn`, `base` |
| `file.insert` | `insert`, `einfügen` | `path`, `to`, `turn`, `base` |
| `file.part` | `partdata`, `teildaten` | `base`, `remark`: of this drawing, for the next time it is inserted |
| `catalog.save` | `shelve`, `inkatalog` | `name`, `group`, `remark`, elements, `base`, `replace` |
| `catalog.insert` | `catalogpart`, `katalogteil` | `part`, `to`, `turn`, `base` |
| `catalog.edit` | `catalogedit`, `katalogändern` | `part`, `name`, `group`, `remark` |
| `catalog.delete` | `catalogdrop`, `katalogteilweg` | `part` |
| `catalog.list` | `cataloglist`, `katalogliste` | `search` |
| `catalog.folder` | `catalogfolder`, `katalogordner` | `path` |

`base` is given in the coordinates of the part's own drawing. Bringing in answers with `elements` and `joints`, the numbers of all that is new, also of parts that only came to be where it was placed. What a wall that was there gets
for a new corner is not among them.

**Agents** (MCP): paths are checked as everywhere. The commands of the catalogue work for an agent only if the folder of the catalogue lies in a
folder that the user allowed; from the open window an agent cannot choose another folder, because that is a setting of the user. With `--mcp` the catalogue is the one of the user's settings; what the agent chooses there holds for that run only.

## 8. Not in it

Parts whose measures can be changed on placing, parts that follow their catalogue file later, catalogues of makers, content that ships.
