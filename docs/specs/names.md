# Names that carry settings, own fields, oversize

Rows 14, 27 and 28 of the gap table in `workflows.md` (section 5), in our own words. Public sources are those of
`workflows.md` sections 3.7 (attributes and naming), 3.9 (lists) and 4.2 (attributes). It lives in
`crates/frato-session/src/names.rs` as document data: undone with the model and saved in the file
(`model.json`: `names`, an object with `rows`, `fields` and `parts`, left out when empty; an older file without it
opens as before; an item that cannot be read is dropped).

## 1. Table of names

In timber work the name of a part says how it is treated. A row holds a name or a pattern (`*` stands for any
text, case does not matter) and:

| Setting | Values | Effect |
|---|---|---|
| role | `production`, `auxiliary` | auxiliary parts are in no list, no numbering, no IFC file; what somebody said of a part by hand (`auxiliary` or `bought` of `edit.attributes`) goes before its name, both ways |
| IFC class | `auto`, `beam`, `column`, `member`, `plate`, `covering` | `file.export_ifc` writes this class; `auto` is the rule by direction (level bar beam, upright column, else member) |
| lists | `production`, `order`, `sheets`, `material`, `cutting` | the part appears only in these lists; left out, in all |
| colour | `#rrggbb` or a usual name | the colour of the part in the wireframes, in `view.colour` and in an IFC file, unless the part has one of its own (4) |
| oversize | length, width, height, `round_to` | for the order list and the cutting plan, see 3 |

Nothing is written into the parts. A row is looked up whenever a list, an IFC file, the 3D view or the element list needs it,
so a new name on a part, or a new row for a name, works at once and undo takes it back.

**Which row counts.** The user's rows come before the built-in ones. Among the rows that fit a name: an exact name
beats a pattern, a pattern with more fixed letters beats one with fewer, an earlier row beats a later one. The best
row decides everything it sets, oversize included. Only the IFC class falls back to the built-in table if the row
leaves it open (`auto` stops that).

**Built-in table.** Trade words in German and English from `workflows.md` section 6 (Sparren, Schifter, rafter:
member; Pfette, Schwelle, Rähm, Sturz, purlin, lintel: beam; Stütze, Pfosten, Ständer, stud, post: column; Riegel,
Strebe, Zange, Lattung, Anschlagholz, brace, batten: member; Platte, OSB: plate; Schalung, sheathing: covering). It sets the IFC
class only. Role, lists and oversize depend on the house and the yard, so they are the user's to say; therefore a
file without a table gives the same lists and cutting plans as before. It can be read with `names()`
(`built_in: true`); its rows cannot be deleted, a row of the user's own overrides them.

Commands: `name.set` (replaces the row of the same name; at most 500 rows), `name.delete` (the user's row only).

## 2. Own fields

`field.set` gives an attribute key (the keys of `ElementView::user`) a title in English and German, a kind (`text`
or `number`) and optionally the values it may take (`values`, separated by `;`). Without a title the key is the
title. `field.value` sets the field on elements, or takes it away without a value; a field with a list takes only
those values, a number field only numbers (a comma or a point). `field.delete` removes title and list, not the
values on the parts. `fields()` gives each field with `allowed` and `used` (the values in the drawing now, sorted,
at most 200), which is what a window offers as choices. At most 999 fields.

The lists `production` and `order` get one column per field, headed with the title in the language of the list,
after the usual columns. Summaries get none.

### Fields that fill themselves

`fill` is a text with words in braces, such as `{material} {width}x{height}`. A field with it takes its value from
what is known of the part, and nobody types one (source: `workflows.md` 3.7, an attribute filled from other data is
read only). In our own form it is a text with gaps and no script, so that a drawing from elsewhere runs nothing.

- Words: `name`, `group`, `subgroup`, `storey`, `material`, `comment`, `width`, `height` (of the blank, in mm with at
  most one decimal), `number` and `order_number` (the part numbers), each also in German, and the keys of own fields
  that are typed. An own field with the key of a word goes before the word. Capitals do not matter for the words, the
  file has the English ones.
- The value is looked up when it is read and is not stored on the part, so it follows every change at once, also undo.
  It stands wherever own fields do: in the properties, the lists and their own layouts, the IFC and the BTLx file and
  the answers to the AI interface.
- What is missing is left out, and several blanks in a row become one. If nothing at all is known, there is no value.
- Refused, with the drawing unchanged: a brace too many or too few, an unknown word, a text without a word, more than
  200 characters, `values` together with `fill`, a field that is filled by itself or by another filled one, and
  `field.value` for such a field. So no two fields can wait for each other.
- Values typed before are hidden, not lost: `field.set` without `fill`, or `field.delete`, shows them again.
- Equal parts are found by their shape. A filled field never changes a number.
- With parts that go to another drawing the typed values go along, not the rule: each drawing says itself which of its
  fields fill themselves.

### Labels at the parts

`view.labels` writes a few words at every visible part in the view, or with `selected` only at the selected ones. The
text is one like that of a field that fills itself, with the same words and refusals, and it may also name fields that
fill themselves. It is one setting for the drawing (source: `workflows.md` 3.7, labels are configured once): saved with
it, undone like every change. Without a text the labels go away. Parts that are taken to another drawing do not take it
along.

- A label stands level at the middle of the part, before it as seen from the eye, and is hidden by what stands before
  the part. It keeps its size on the screen. A part that looks shorter than its text gets none, so that from far away
  only the big parts have theirs and the others come while the view gets closer.
- A part of which nothing is known that the text asks for has none.
- They are only lettering: nothing snaps to them and a click goes to the part.

### As a file

`file.export_names` writes the user's rows and the own fields, `file.import_names` takes them into another drawing (source:
`workflows.md` 3.15, attribute lists are kept for all drawings). Not in the file: the built-in rows, the oversize of
single parts and the values on the parts.

- Reading is one step of undo and changes no part. A row whose pattern is the same but for capitals, and a field with
  the same key, are replaced where they stand; a note names those that were different. Others are added at the end. If
  nothing is new, there is no step.
- Each row and field is checked like in a drawing's file. What cannot be used or stands there twice is left out and
  counted in a note. Refused, with nothing read: another kind of file, a newer version, a file without anything of
  use, and more rows or fields than a drawing can hold.
- No file of another kind is written over.

**Values to choose from.** While a field of the properties has the keyboard, it offers what other parts of the drawing have
there: name, group, subgroup, storey, comment and the own fields without a list. The name also offers the rows of the
drawing's table that hold no `*`. What begins with the text comes first, then what has a word beginning with it, then what
contains it, and among equals the most frequent; at most eight. As long as nothing was typed, all of them but the present
value. The list stands left of the field, so that the fields below it can be clicked. The material offers its list
(`materials.md`).

## 3. Oversize and rounding

`name.set` takes `add_length`, `add_width`, `add_height` and `round_to` (millimetres, not negative); `name.oversize`
gives the same to single parts, which beats every row (`clear` takes it away). The order size is
`round_up(finished + oversize, step)` for the length, `finished + oversize` for width and height. Hand-derived:
4650 + 50 = 4700, a multiple of 100, stays; 4651 + 50 = 4701 becomes 4800.

- The order list shows the order size, the production list the finished size, never the oversize.
- The cutting plan cuts the order length (`frato_lists::cut_groups`).
- `frato_lists::OversizeRules` has a map `parts` by element id for the single parts; the session builds the
  ordinary rules from the table, one per row, best fit first, so that the first match is the row that counts.
- Parts with an oversize of their own are forgotten with the part. At most 100 000.

## 4. Colour of a part

`edit.attributes` takes `colour`, and so do `beam.create`, `beam.round`, `panel.create` and `panel.outline`:
`#rrggbb`, or one of 14 usual names in German or English (rot, orange, gelb, hellgrün, grün, türkis, hellblau, blau,
violett, rosa, braun, weiß, grau, schwarz; `frato_command::colour`). Capitals, spaces, hyphens and `ue` for `ü` do
not matter; `lila`, `pink` and `purple` are understood. `ohne`, `none` or an empty text takes the colour away.

- **Which colour counts:** that of the part, else that of the row of its name (1), else that of its material. This is
  the colour one sees in `view.colour`, and it is also what "same colour" means for `edit.select_like` and in lists.
- **Where it is seen:** in both wireframes and in `view.colour`. With textures the material is shown as it is; when a part
  gets a colour or a new one has one there, the view says for a moment where it can be seen.
- **In the file** it is `colour` of the attributes, `#rrggbb`, left out when there is none. What is no colour,
  a wrong text or another type, counts as none. Older files read as before.
- **Constructions:** a colour given by hand to a part of a wall, roof or floor is handwork and stays when the
  construction is made again, like a name or a material (`constructions.md`).
- **Equal parts:** the colour changes no number. `edit.select_like` can choose by it (`by` with `colour`): a part that is
  red by its name is like one that was given the same red.
- **Welding** (`modify.merge`): the first colour of their own along the beams stays; a note says so if they had
  different ones.
- **Lists** show it only on request (`list.export` with `colour`, production and order list): that of the part or of its
  name, by its word if it is a usual one, else as `#rrggbb`. The cell is empty where a part only has the colour of its material. Parts of different colours then have a row each. The window's table of parts has a column
  for the colour of their own as soon as a part has one.
- **IFC:** the colour of the part or of its name is the surface style of its body (`IfcStyledItem`, one style for
  each colour). The colour of the material is the style of the `IfcMaterial` (`IfcMaterialDefinitionRepresentation`), so that a part without a colour
  of its own shows it in other programs. A part without a material has none.
  Reading a file, the colour of a body (`IfcStyledItem` on it or on what it is made of, with a shading or a rendering) becomes that of
  the part. Left out are the colour that the file gives to the material of the part as well, the one the part shows
  anyway by its name or its material in this drawing, bodies of several colours, and colours that are no numbers from 0 to 1. The STEP writer has no place for colours yet.

## 5. Handing attributes on

`edit.inherit` makes elements like another one, `from`, in the attributes that `by` names (`workflows.md`, 3.7).

- Without `by` it hands on name, group, subgroup, material and colour, each only if `from` has it: an empty group takes
  no group away from anybody. If it has none of them the command is refused.
- With `by` the elements are like `from` afterwards in exactly these, so what is empty there becomes empty.
- `section` does what `modify.section` does about the axis, with the same notes; a panel hands on its thickness. Elements of
  another kind keep their measures and a note names them; if none can take it the command is refused.
- `role` is whether the part is in lists, auxiliary or bought. `fields` are all own fields, `oversize` is the part's own, not
  that of its name.
- `sheathing` fastens sheets like `from`, whether by its own rule or that of its layer (`sheathing-fasteners.md`); one
  whose layer says the same gets no rule of its own.
- The storey is not among them, since it belongs to whole walls, floors and roofs (`storey.name`). Numbers are worked out.
- `from` among the elements is passed over. A preset keeps a list of `by` under a name.
- A part of a wall, roof or floor takes attributes as by `edit.attributes`: as a change by hand (`constructions.md`).

## 6. Open

- The user's table as the default for new drawings comes with the settings of another package; the table is plain
  data (`model.json: names`) so that it can be copied.
- The checks, the hardware list and the assembly list still read the role of the part, not of its name.
- Colours of parts are not read from cadwork files, and STEP and BTLx files carry none.
