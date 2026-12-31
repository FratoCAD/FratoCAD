# One catalogue folder across versions

Workshop request, part A. This extends [parts](catalogue.md), [materials](materials.md),
[stock](material-stock.md), [details](details.md) and [settings](settings.md). The four-source
order below replaces the three-source wording there. No new drawing keys, file version,
index on disk, shipped items or migration.

## Where to look

Keep the profile's `catalogue` folder or the absolute folder chosen with `catalog.folder`.
Parts and pictures stay at the root or in their groups. Make only the place needed, on
first write. These **first** path components are reserved in both languages, ignoring case:

| Kind | Relative file for an entry called N | Contents |
|---|---|---|
| `materials` | `Materialien/N.csv` | Existing materials CSV, UTF-8, German on writing; read either language |
| `details` | `Details/N.fratodetails` | Native detail file, one group with its id and state |
| `presets` | `Vorgaben/N.json` | Hand-on JSON, `fratocad_presets: 1`, presets by command and name |
| `template` | `Zeichnungsvorlagen/.N.frato` | Whole native drawing, including plans and presets; the leading dot belongs to the file, not N |

Exclude those trees from **all** part operations, including preview creation. Refuse a
reserved destination in save or edit. Leave old parts alone. Look for ordinary part names
there within the part scan limits and give the move note below, including for nested parts.
`Frames/Details` remains legal. **0.7.0** scans these directories as groups but lists only
parts: it ignores the other endings and rejects a stem beginning with a dot. Thus it sees
no new parts or groups, but still sees old `Details/Post.frato`. An undotted drawing in the
templates directory would be a part to 0.7.0; it is **not** a catalogue template.

Read on installing or changing the root, explicit refresh, return to the catalogue and
after a successful transfer. Replace the folder view, not profile data. For equal matches
use **drawing → profile → folder → shipped**. Keep exact material before word before
pattern, stock aliases and the separate price lookup. For detail names keep the existing
drawing/profile state and Undo rules for the same id; a folder state never displaces
either. Using a group in a wall copies it into the drawing. Within the folder read files
in case-insensitive name order (literal spelling breaks ties); first file wins duplicate
material names or group names/ids, name both files in a note. Explicit Get addresses
the file, not the winner. Ignore unchanged shipped CSV rows on read too. Presets and templates are offers only. Nothing writes on loading.

Save the winning used profile **or folder** material with the drawing and with parts taken
out, without its price. Never silently omit a needed copy at the row limit. Do not change
prices deliberately entered in the drawing on ordinary Save.

The drawing owns the material rows it carries. Take the folder value on first use,
not again on refresh or save. An offline, broken, changed or newer catalogue cannot
replace or remove a carried row. This applies before the first save and across undo.
Opening, listing the catalogue and saving report disagreements by material and both
values. Only an explicit change such as `material.set` or `file.import_materials`
takes over new values. The window, its agent, standard input and command line weigh
the same drawing alike, even when the agent cannot see the catalogue paths.
If flattening the layers would change a material, refuse ordinary save and say how
to give the ambiguous name its own row. Still write crash copies, retaining the
drawing and a warning with the external winners separately in the recovery archive.
This does not change model.json or the drawing version.

## Commands

All go through `Session::execute`, without dialogs. Words below are German / English.
Keep ordinary file exchange separate: its paths are not catalogue names, material export
includes shipped rows and the material and detail file imports target the drawing.

| Id | Words | Parameters and effect |
|---|---|---|
| `catalog.list` | katalogliste / cataloglist | Keep optional `search` and `{folder,parts,groups}`; add `entries:[{kind,name}]` for the four places, same substring search. Optional `kind` and `name` together inspect one unfiltered target and add `revision` (null if absent). |
| `catalog.put_materials` | materialienablegen / putmaterials | `name`, [`revision`], [`prices`]: all own profile rows, including hidden ones, never unchanged shipped copies. Write completed values, not the flattened list. |
| `catalog.get_materials` | materialienholen / getmaterials | `name`, [`prices`]: add the file's own rows to profile settings, not the drawing. |
| `catalog.put_details` | detailsablegen / putdetails | `name`, `group`, [`revision`]: one profile group by name. |
| `catalog.get_details` | detailsholen / getdetails | `name`: keep that group in the profile's `details` folder. |
| `catalog.put_presets` | vorgabenablegen / putpresets | `name`, [`revision`]: all presets of the current drawing. |
| `catalog.get_presets` | vorgabenholen / getpresets | `name`: run the preset import on that bundle. Skip unknown command kinds with count; name replacements by command and preset. One undo step if changed. |
| `catalog.put_template` | vorlageablegen / puttemplate | `name`, [`revision`]: write the current drawing, not the selection; omit material prices in the copy. Do not change its working path or saved state. |
| `file.new` | neu / new | Add optional `catalog` (N) alongside `discard` (false). Use that template once; keep the usual template setting. Guard unsaved work, load before replacing, reset project and energy, start unnamed. Explicit failure leaves the old drawing, not a blank one. Without `catalog` unchanged. |

`material.list` (materialien / materials, `shipped` false) includes folder rows in
`rows` with `layer:"folder"`; `own` still means shipped. Part commands and answers stay
as in [§7](catalogue.md#7-commands), subject to the reserved names above.

`name` and `catalog` are one part-safe stem, 1–80 characters, never a path. Reject ambiguous case variants. Append
the indicated ending. `prices` defaults to false **both ways**: clear amount and unit,
not the column headers; answer `prices:false` and “Preise wurden weggelassen.” /
“Prices were left out.” With true retain supplied prices and answer `prices:true`.
Each transfer answers `{kind,name,count}` plus that flag for materials; count rows,
groups, known presets or one drawing. Profile Gets require a writable profile. Identical
entries count as accepted but do nothing; a differing row of the same canonical name or group of the same
name or id refuses the whole Get. Never lose a local price. Without `prices` the comparison leaves
price and unit out: a row that differs in nothing else is identical, and the local price stays. Report success only after
the profile file is written; no deferred success, no drawing Undo for external writes.

## Writing and failures

Put without a revision creates only. To replace, inspect first and pass back that
opaque revision explicitly. Bind it to the resolved root, kind, name and exact bytes
read, not a time or length. A background refresh cannot renew that consent. Reject
invalid or unreadable targets. Prepare and validate the complete output, write an
exclusive sibling, flush and sync. Immediately before committing, check reach, identity,
absence or content again against the original read (also for the profile file on Get).
Rename once, without clobbering a new arrival on create. Clean up on failure. No merge,
lock, retry or promise against a second writer between final check and replacement.

Keep part limits (4 levels, 5,000 parts, 50,000 entries). New places are flat; inspect
at most 5,000 directory entries per place, counting rejects. Report truncation at any scan limit.
Never follow links, junctions or short-name escapes, including in the chosen root; enforce catalogue and agent reach
before reading or writing, including derived paths. Keep profile restrictions for agents.
A folder kept in step by a cloud service is no link, although Windows marks it as a reparse point.
Read bounded regular files only (same limits on output):

- CSV and preset JSON: 1 MiB each; 2,000 CSV rows before validation, 1,000 accepted
  materials per layer; 1,000 presets per bundle and after import. Reject a CSV with skipped bad rows; keep line diagnostics,
  the last duplicate row and preset value checks. Limit preset JSON nesting to 64.
- Details: 8 MiB packed, 32 MiB unpacked, 100 folder groups, 20 details per situation.
  Refuse a partial group. Native files: 10,000 entries, model depth 64, ratio 200 of all
  entries together from 32 MiB; `model.json` 256 MiB, up to 1 GiB if it is at most 40 times
  as large as the archive, 1 GiB in an unpacked folder; drawings 1 GiB packed, 4 GiB unpacked. Keep native version checks.
- Bound automatic content reads to 32 MiB packed per refresh for materials and details
  together. List bundles and templates by name; validate on inspection or use, not at
  startup. Name and skip a broken file, continue with others. Direct requests fail
  rather than partly apply. Retain the root setting on failure, drop unavailable folder
  values and keep working with the profile. A missing usual root can be created on first
  write; never recreate a missing chosen share. Read-only still permits reads. On directories the Windows read-only attribute is not a write test: try the write. Cache the shelf by directory and entry modification times and sizes, not the permission to replace a file.

Use existing bilingual validation reasons. For a cutoff: “{path}: Grenze erreicht ({limit}).” / “{path}: limit reached ({limit}).” In German messages use Name, Art, Gruppe,
Vorlage, Stand, Preise, Suche and Änderungen verwerfen, not parameter keys.

| Condition | German / English |
|---|---|
| Reserved group; old parts (add second sentence only for old parts) | „{path} ist für den Katalog reserviert. Verschiebe nur die Teile in eine andere Gruppe. Lass die Katalogeinträge hier.“ / “{path} is reserved for the catalogue. Move just the parts into another group. Leave the catalogue entries here.” |
| Bad or missing input | „{field}: {reason}.“ / “{field}: {reason}.” Use “Bitte angeben” / “Required” for missing values. |
| No source or no eligible contents | „Für {name} gibt es nichts zu übernehmen.“ / “There is nothing to transfer for {name}.” |
| Occupied without revision; profile conflict | „{name} ist schon vorhanden. Nichts wurde ersetzt.“ / “{name} already exists. Nothing was replaced.” |
| Stale, deleted or appeared | „{path} hat sich geändert. Lies die Datei erneut.“ / “{path} changed. Read the file again.” |
| Offline; read-only | „{path} ist nicht erreichbar.“ / “{path} is unavailable.” · „{path} ist schreibgeschützt.“ / “{path} is read-only.” |
| No profile | „Hier lässt sich kein Profil speichern.“ / “A profile cannot be saved here.” |
| Broken or over limit; other write failure | „{path} lässt sich nicht lesen: {reason}.“ / “Cannot read {path}: {reason}.” · „{path} wurde nicht geschrieben: {reason}.“ / “Could not write {path}: {reason}.” |
| Unsaved | „Es gibt ungespeicherte Änderungen. Erst speichern oder Änderungen verwerfen.“ / “There are unsaved changes. Save or discard them first.” |

## Acceptance

Use two profiles A and B on one root. Restart B after profile Gets and remove the share.

| Case | Expected |
|---|---|
| A has Board, 610 kg/m³, 80 per m³, and an unchanged shipped copy | Default CSV and B have one row, 610, no price, omission note. Repeat with fresh B: 80 only with both flags true. |
| Solid structural timber C24 in drawing/profile/folder/shipment, densities 450/440/430/420 | For 1 m³ remove drawing and profile overrides: 450, 440, 430 kg. Save at 430; losing the folder and reopening without it both keep 430, no copied price. A new drawing with neither source starts at 420. |
| A keeps Frame, state 3, two studs; B gets it | Same id, state 3 and two studs after restart. A differing local Frame blocks Get. |
| A puts joint.tenon preset Z, play 2 mm; B has 5 | Listing leaves 5. Get gives 2 and a replacement note; Undo restores 5. |
| A puts Shed with one 3,000 mm beam; B has unsaved work | Refuse before discard; then one beam, no path. Broken template even with discard: B unchanged. |
| Inspect, change 610 to 620 keeping size and time, then replace; also delete or race a create | Refuse; other bytes or absence unchanged. Denied rename gives no success. |
| Disconnect, reconnect read-only | Path shown, profile usable, setting retained; refresh reads again, Get works, Put fails. |
| Bad CSV beside good; 1 MiB + 1 byte JSON; link outside; 5,001 entries | Good row available; name bad file, reject excess and link, report cutoff. |
| Existing Gate/Post and Details/Post; save into DETAILS; move the old part to Old | Only Gate/Post initially, warning and refusal, then both. Check 0.7.0 against all four new files and record result in PR 1. |

## Delivery (paths under each crate's src unless marked)

1. **Folder and commands.** `frato-session/{catalog,catalog_folder,lib,session,commands,specs,materials,detail_files,detail_use,details,presets,handed_on,clipboard,taking_out,bringing_in}.rs`,
   `frato-materials/{lib,csv}.rs`, `frato-io-native/atomic.rs`, `frato-command/{lib,view}.rs`,
   `fratocad/{app,settings,agents}.rs`, `frato-mcp/catalog.rs`. Cover new parameters in
   `frato-session/tests/hostile.rs`, behaviour in `tests/catalogue.rs`, update MCP schemas
   and command/manual coverage. This page and both languages of the reuse and materials manuals.
2. **Tabs after 1.** `frato-ui/lists/{mod,catalog,materials,details}.rs`,
   `frato-ui/{snapshot,texts,ui/running}.rs`, `tests/{keyboard,interface/lists}.rs`.
   Katalog / Catalogue: Teile / Parts, Materialien / Materials, Details / Details,
   Vorgaben / Presets, Zeichnungsvorlagen / Drawing templates. Show source per entry
   (Zeichnung / Drawing, Profil / Profile, Ordner / Folder, Mitgeliefert / Shipped)
   and folder trouble. Keyboard and buttons call the same commands; confirm replacement
   against the inspected revision. Keep existing lists, reuse stock1a search, no second
   editor. Check pictures through `low.py`; update both reuse manuals.
