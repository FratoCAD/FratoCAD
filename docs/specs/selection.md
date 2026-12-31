# Select by attribute

Accepted on 29.12.2026. Built in two pull requests: the command and the session first, then the panel. In one round, values of one attribute are OR; different attributes are AND. Rounds run in order. Never infer the next operation from conflicting values.

## Command and rounds

Extend `edit.select` (`select` / `wählen`; `crates/frato-session/src/specs.rs`). The same session evaluator serves the line, CLI, MCP and panel. Only Apply changes the selection in the panel. Share value extraction and matching in `crates/frato-session/src/by_value.rs` `VALUE`, `with_value` with `edit.show` (`show` / `zeigen`; `specs.rs`). Keep its `by`/`value` contract, all-drawing scope and legacy kind words (`views.rs` `matches`, `commands.rs` `show`; `docs/specs/commands.md`). Reuse extraction behind `edit.select_like` (`alike` / `gleiche`; `specs.rs`, `modelling.rs`), not its reference-part search. Short Rust references are relative to `crates/frato-session/src/` unless another crate is clear from the paragraph.

| Parameter (EN / DE) | Type, limits and meaning |
|---|---|
| `elements` / `hölzer` | Legacy: 1–1,000,000 existing element IDs in JSON; line e.g. `#17`. Omitted uses the current selection. |
| `storey` / `geschoss`, `name` / `name` | Legacy: strings up to 4,000 characters; exact storey name and case-insensitive name substring as before. |
| `mode` / `wie` | `replace`, `add`, `remove`, `all`, `none`, `last` (Auswahl ersetzen, Zur Auswahl hinzufügen, Aus der Auswahl nehmen, Alles wählen, Nichts wählen, Vorige Auswahl); default `replace`. New value `narrow` (Nur davon wählen), only with `filter`; `all`, `none`, `last` are refused with it. The line also takes the short German words `ersetzen`, `dazu`, `nur davon`, `weg davon`. The start is the live selection `S`. |
| `filter` / `nach` | One nonempty filter string, max 4,000 characters (the line still has its 4,096-byte limit). Works with `mode`, not with the other parameters. Example: `wählen nach="material=C24; breite=60,160; geschoss=EG" wie=dazu`. |
| `rounds` / `runden` | JSON object only: `{"items":[{"how":"add","where":{"kind":["timber"],"width":[60,160,{"min":180,"max":200}]}}]}`. First item must be `add`; the others take `add`, `narrow`, `remove`. Start empty and replace once. Stands alone. |

Keep the legacy shape unchanged (`specs.rs` `ELEMENTS`, `SELECT_MODES`; `params.rs` `MAX_TEXT`, `read`; `commands.rs` `select`; `docs/specs/commands.md`). Refuse any other mix of parameters. The new line arguments are named only. JSON uses canonical English keys. Legacy callers and explicit hidden IDs still work. New forms report `value: {"selected": N}` and the changed IDs via the usual outcome. If any selected parts are hidden, a note gives their count. Replace uses drawing order; direct add/narrow/remove retain surviving order, appending new IDs in drawing order (`selection.rs`).

| Input | Rule |
|---|---|
| Filter text | `clause (';' clause)*`; `clause = key '=' term (',' term)*`; `term = atom`, or `atom '..' atom` for a measure. Merge repeated keys (including aliases) as OR. Trim around tokens; keys and built-in words ignore case. An unquoted atom is nonempty and contains no `; , = ' "` or backslash. Quote with single quotes (e.g. `name='A;B,C=D'`); inside, `''` is an apostrophe, `\\` a backslash and `\u0022` a double quote. No other escapes or raw double quotes. Use outer double quotes on the command line (`crates/frato-ui/src/input/args.rs` `split`, `input/value.rs` `unquoted`). `field.<key>` / `feld.<key>` ignores case in the prefix only; quote the exact own-field key if needed. |
| Measures | Finite decimal, no exponent or thousands separator, from 0 to 20,000,000 mm (a panel outline can span twice `MAX_DIMENSION`; `crates/frato-timber/src/element.rs`). Bare lengths use model drawing units (mm; not sheet label units, `docs/specs/commands.md`); suffix `mm`, `cm`, `m` may follow either endpoint. Outside quotes a comma **always** separates values: `60,160` is two widths, `'60,5'` is one. `width='6,05 cm'..70mm` is inclusive at both ends after rounding the part and both bounds to tenths of a millimetre. Only width, height/thickness and length take ranges; both bounds are required and ordered. |
| Structured values | `where` maps canonical attribute keys to nonempty arrays. Use mm numbers for measures, positive u32 for production numbers, booleans for flags, strings for other values, and `{"min": n, "max": n}` for measure ranges. `null` (text: `''`) matches missing. Reject extra object keys, deeper nesting or implicit conversions. |
| Limits and refusal | Both forms: max 32 rounds, 128 clauses and 1,024 terms per call; max 4,000 characters per string, max 256 KiB of string data in `rounds`. Reject controls (except tab/CR/LF inside structured value strings), missing tokens, empty filters/arrays, bad types, bad escapes, bad ranges and excess input. Name the unreadable clause (the key for structured input), or say that a clause is empty. General refusal: `Invalid selection filter.` / `Ungültiger Auswahlfilter.` No partial selection. |
| Unknown attribute | Detail: `Unknown selection attribute “{key}”.` / `Unbekanntes Auswahlattribut „{key}“.` Keep the spelling of the key as typed. Use `params.rs` `shorten` for substitutions here and below. An own-field key is known if defined or stored on any part, including older files. |
| Value nobody has | Validate each alternative against the whole visible pool before intersecting, even for remove or narrow. Detail: `No visible part has the value “{value}” for “{attribute}”.` / `Kein sichtbares Teil hat für „{attribute}“ den Wert „{value}“.` If a refused list of numbers such as `width=60,5` reads as one decimal number that a visible part has, add: `For 60.5 write '60,5'.` / `Für 60,5 schreiben: '60,5'.` Use decoded input (localized “No value” / “Ohne Wert” for missing) and the attribute word for the message language. If all alternatives exist but the combination has no match, succeed with an empty match. |

| Round | Result, with current accumulated IDs `S` |
|---|---|
| Replace / Ersetzen (direct only) | `M`. `M` is all visible parts satisfying the round, expanded to their joined units. |
| Add / Dazu | `S ∪ M`. Never deduce a narrowing from a new attribute. |
| Only these / Nur davon | `(S − T) ∪ (S ∩ M)`. With a `kind` clause, `T` is all joined units reached from visible parts of those kinds, regardless of other clauses; without it `T = S`. This preserves unrelated kinds, even if they came from the same earlier round, without tracking which round chose a part. |
| Take out / Weg davon | `S − M`. A match outside `S` is harmless. |

Visible means not explicitly hidden by the session (`session.rs`, `visibility.rs` `is_hidden`), not necessarily on screen. Legacy `select` name/storey can search hidden parts (`commands.rs` `with_name_like`, `storey_names.rs` `parts_of_storey`); do not change it. For new filters only visible parts can be seeds. With Join on, expand each seed to the entire outermost joined assembly, including its hidden members, as legacy picking does. With Join off, a unit is one part (`commands.rs` `select`, `joined.rs` `expand_joined`, `assemblies.rs` `expand_joined`). Thus a joined steel companion can leave with a timber; an unrelated steel part cannot. Narrowing or removal never adds members to an existing partial selection.

| IDs | Kind | Colour | W × H (mm) | Storey | Profile |
|---|---|---|---|---|---|
| 1, 2 | timber | yellow | 60×160, 60×120 | EG | — |
| 3, 4 | timber | yellow | 160×160, 160×200 | EG | — |
| 5 | timber | yellow | 80×160 | EG | — |
| 6 | timber | red | 60×160 | EG | — |
| 7 | timber | yellow | 60×160 | 1. OG | — |
| 8, 9 | steel | grey | 100×200, 82×160 | 1. OG | IPE 200, IPE 160 |
| 10 | steel | grey | 100×200 | EG | IPE 200 |

| Round (all ten visible, no joins) | Matches | Accumulated |
|---|---|---|
| Add timber, yellow, width 60, EG | 1, 2 | 1, 2 |
| Add steel, IPE 200, 1. OG | 8 | 1, 2, 8 |
| Add timber, yellow, width 160, EG | 3, 4 | 1, 2, 3, 4, 8 |
| Only these: timber, yellow, height 160 | 1, 3, 5, 7 | 1, 3, 8 (only 1 and 3 were chosen timbers) |
| Take out timber, width 60 (extra check) | 1, 2, 6, 7 | 3, 8 |

## Values and counts

List attributes in table order. Only list values that occur in the visible pool, including No value / Ohne Wert, last, if it occurs. Missing never satisfies a positive choice or range. Text values group by trimmed Unicode lowercase: no fuzzy matching or wildcard. Use the spelling from the lowest element ID, sorted by folded text then key. Measures group by nearest tenth of a mm (half up); exact terms and both range bounds use that same key. Pairwise `<0.1 mm` likeness (`modelling.rs` `alike`) cannot partition 60.00, 60.09 and 60.18; stable bins are the cure. Sort numbers ascending, section pairs by width then height, flags No/Nein before Yes/Ja. Use session model data, not meshes.

| Attribute (EN / DE) | Value source and exceptions |
|---|---|
| `kind` / `art` | `Profile::of` (`modelling.rs`): `timber` / `holz` (rectangular beam; also `beam` / `balken`), `round` / `rundholz`, `panel` / `platte`, `steel` / `stahl` (profiled body), `body` / `körper` (other body). List in that order. |
| `material` / `material`; `name` / `name`; `group` / `gruppe`; `subgroup` / `untergruppe` | `Element::attributes` (`frato-timber/src/element.rs`; `Profile::of`, `modelling.rs`). Blank is missing. Subgroup is its own text; use group too to disambiguate. |
| `colour` / `farbe` | `Resolver::seen_colour` (`names.rs`; `docs/specs/names.md`). Own, then name, then material (including fallback); not lighting, texture or selection tint. Exact RGB. `frato-command/src/colour.rs` `name_of`, `read`: localized name or `#rrggbb` plus swatch, sort by RGB. |
| `width` / `breite`; `height` / `höhe` (also `thickness` / `dicke`); `length` / `länge` | `Profile::of` (`modelling.rs`) measures stock along local Y, Z, X. Rounds use diameter for Y and Z. Panels use outline extents (`commands.rs` `panel_extent`) and thickness for Z. Bodies use `Body::size` (`frato-timber/src/body.rs`), not the B-rep bounds used for touching. |
| `section` / `querschnitt` (also `profile` / `profil`) | `Element::profile` (`frato-timber/src/element.rs`) and the same measures. For non-profiled stock use width×height (panels: width×thickness), or diameter for a round stock section. Accept `60x160`, `d60` or an exact profile name such as `IPE 200`; section dimensions use the measure grammar and bins. Sort rectangular sections first, round second by diameter, steel last by folded profile string. |
| `storey` / `geschoss` | `Attributes::storey`, matched with `storey_names::is_same` (`storey_names.rs` `parts_of_storey`). No height inference for an unnamed part. Sort by `storeys` (`storey_names.rs`) from bottom up, ties by folded text; use lowest level when spellings group. |
| `construction` / `konstruktion` | `Constructions::owners` (`constructions/kept.rs`) gives `(construction ID, unit)`. Show `Recipe::unit_name` (`recipe.rs`), e.g. Wall 1 / Wand 1. Group by pair, show `#id/unit` alongside the label; accept that token or exact label in either language (label may match several units). Sort labels, then numeric pair. Unowned means missing. |
| `assembly` / `baugruppe` | `Assemblies::owners`, `ancestors`, `Assembly::label` (`assemblies.rs`); each containing assembly counts, as in `edit.show`, not just the innermost as in `gleiche`. Show name and prefixed number if present, plus `#id`. Group by ID; accept `#id`, exact name or prefixed number. Sort by name then numeric ID. No containing assembly means missing. Panel sends ID tokens, not labels, for both assembly and construction selections. |
| `number` / `nummer` | `Doc::number(PRODUCTION, id)` (`doc.rs`). Production number, not element ID or order number. Use assigned numbers only; no numbering on tick. |
| `field.<key>` / `feld.<key>` | Own fields by title (`names.rs` `field_title`; sort by folded title, then key), including undeclared stored keys by key. Both typed and filled values are effective strings from `Doc::own_values` (`filled_fields.rs`); blank is missing. |
| `bought` / `kaufteil`; `auxiliary` / `hilfsholz` | `Doc::bought` and `Doc::role` (`doc.rs`; `session.rs`); auxiliary is effective `Role::Auxiliary` excluding bought parts. Both are true/false (`yes`/`ja` or `no`/`nein` on the line), never missing. |

A value's count is the number of distinct visible leaves with that value passing all **other** clauses of this round. Ignore all ticks on its own attribute, including ranges. For Narrow/Take out count only leaves whose joined unit intersects `S`; for Add/Replace use the whole visible pool, even already chosen leaves. Counts are not changes to `S`; the summary total uses expanded final IDs. Show zero rows only for values that occur in the pool (except stale ticks). Example: with timber, yellow, EG, width 60, width counts 60→2, 80→1, 160→2; colour counts yellow→2, red→1. Ticking 160 keeps the width counts and changes yellow to 4.

Expose a read-only session preview query to the command host. It takes the structured draft and active attribute key; it returns occurring attributes, that attribute's ordered value keys, labels and counts, the final IDs and any refusal. In preview only, an empty last round supplies counts but contributes nothing. Apply calls `edit.select` once with the same nonempty rounds. The panel does not match or expand parts itself.

Keep it plain: one column per attribute with a small number for the value of each part, filled when the panel opens or the attribute is first asked for, and dropped for changes to the document, visibility, profile materials, join mode or language, not on the arrival of finished solids. A tick is one pass over these columns; 20,000 parts times some twenty columns need no further index. Panel outlines, seen colours and filled fields are read once for their column, never per tick, and no geometry is built. Preview and Apply use the same state of the drawing; if it changed in between, evaluate anew. Measure tick to counts **and** preview update at 20,000 parts, not just parsing.

## Panel

Put By attribute / Nach Attribut beside Select / Wählen and Select alike / Gleiche in View / Sicht (`frato-ui/src/layout.rs` `title`; `tools.rs` `show`). Dock it at the left of the model, not over it. Put the opener in the existing command palette (`keys/sets.rs` `CARPENTER`). Show operation, occurring attributes, and scrollable, virtualized values with counts and ticks. Search values by folded substring without changing ticks. Offer a From / Von and To / Bis range editor alongside discrete values. Wrap the summary: “(yellow EG timber, 60 or 160 wide) plus (IPE 200 steel, 1. OG); only timber with height 160”; DE “(gelbes Holz, EG, 60 oder 160 breit) dazu (Stahl IPE 200, 1. OG); nur davon Holz mit Höhe 160”. Use “plus/dazu”, not logical “and/und”: one timber and one steel must give two parts. For Narrow without a kind the line says “all kinds / alle Arten” from the first tick on, not only after Enter; ticking a kind replaces it. Show the final total, including hidden companions.

| Input or state | Effect |
|---|---|
| Open / arrows / Space | Start an empty Add round with focus on attributes. Up/Down moves within the focused list; Right opens values; Left returns to attributes, then operation. Up/Down and Space select the operation; Right returns. The first round must be Add. Space ticks a value. The first value row is Search; for measures, the next rows are From and To. Right or Space edits those fields; Enter accepts and returns to values. An incomplete/invalid range blocks Apply; clear both ends to remove it. Mouse clicks perform the same operations, with buttons for Next round, Previous round and Apply. |
| Tab | Freeze a nonempty current round, start a blank Add round, return to attributes. Empty Tab adds nothing. From a blank round, Shift+Tab (Previous round / Vorige Runde) reopens the most recent frozen round. Capture Tab before egui focus traversal and command dispatch; lock Tab in panel editors, where it instead moves to the next field/row. The command bar already uses Tab to complete/advance (`frato-ui/src/bar.rs` `field`, `ui/keyboard.rs` `next_area`; `docs/specs/keys.md`). Only the focused panel owns these keys. |
| Enter / Escape | Outside an editor, Enter applies all nonempty rounds once via `edit.select rounds=…` and closes. Escape in an editor discards unaccepted input, then in values goes to attributes, then closes the panel without applying. Consume Escape there instead of clearing the real selection (`keys/sets.rs` `CHOOSE_NOTHING`). Restore opener focus on close. |
| Empty and changing data | Empty model/all hidden: “No visible parts” / “Keine sichtbaren Teile”. Empty search: “No matching values” / “Keine passenden Werte”. Neither is a tick. All-empty draft: disabled Apply, no glow. Valid rounds whose result is empty: show 0 and allow Apply. Stale ticks stay marked with zero, show the refusal and disable Apply until fixed. |
| Viewport and undo | Glow only the visible parts that would remain chosen on Enter, including visible joined companions. Distinguish preview from committed selection; don't show removed parts as still selected during preview. Reuse the temporary highlight path (`fratocad/src/scene.rs` `mark`; `frato-viewport/src/scene.rs` `Highlight`, `set_highlight`); keep it separate from finding and partner marks. Clear preview on close or drawing change. No undo or dirty flag for selection; `mode=last` and existing ordering behave as today. Model undo/redo discards the draft and prunes missing selected parts (`commands.rs` `undo_redo`; `crates/frato-session/tests/editing.rs` `the_selection_is_cleaned_after_undo_and_redo_but_is_not_undone`). |

No saved/named filters or file version change. No new picking modes, automatic round inference or changes to visibility. The manual gets the user's example in `docs/handbuch/konstruieren.md` (Auswählen) and its English copy: timber, yellow, 60 or 160 wide, plus IPE 200, only these with height 160, and one line on what “all kinds” means.

## Acceptance

| Check | Where |
|---|---|
| Assert the four round results and the subtraction above, plus the facet counts. Tab over an empty round must not add every part. Replace kind-scoped Narrow by unscoped `height=160`: from `{1,2,3,4,8}` get `{1,3}`. | `crates/frato-session/tests/editing.rs` (sets and counts); empty Tab belongs to `crates/frato-ui/tests/keys.rs`. |
| After hiding 2 and joining 1 with 2, filtering by 1's unique name must return both with Join on, only 1 with Join off. Name of hidden 2 alone must error in the filter but select by legacy explicit ID. Verify an own field filled from name, inherited yellow equal to explicit yellow, and 60.04/60.06 in separate bins: 60.04..60.06 rounds to 60.0..60.1 and finds both, 60..60 and 60.1..60.1 each find one. Twelve beams 3000 mm long at 7°, 14° … 84° all pass 3000..3500, 2500..3000 and 3000..3000. | `crates/frato-session/tests/editing.rs`, public selection/preview entry points. |
| Three parts of widths 60.5, 60, 5 mm share the name `A;B,C=D`. `name='A;B,C=D';width='60,5'` finds only the first; `width=60,5` finds the other two. Without the part of 5 mm `width=60,5` is refused and the message shows `'60,5'`. Reject unknown key, absent alternative, unclosed quote, empty term, NUL, reversed/overflowing bounds, extra object key and oversized payload; keep prior IDs and order on refusal. | `crates/frato-ui/tests/parser.rs` for outer line binding and quoting; `crates/frato-session/tests/hostile.rs` for evaluation and refusals. |
| At 20,000 parts, include many distinct names, filled fields and joined units. After the columns are filled, time 30 alternating ticks (including a range) with the long list open; each counts and updates preview under 100 ms in release mode. Report the time of filling them separately. An independent tester repeats the ten-part result by mouse and keyboard alone, checks Escape/undo and chooses steel posts by profile in a whole house. | `crates/frato-session/tests/perf.rs` for the session; the panel and the walkthrough by hand. |

## Open questions (defaults above)

- Should narrowing without a kind ask for confirmation? No; show “all kinds” in the summary and let the glow show the effect.
- Should a mixed joined unit split when a narrow filter mentions only timber? No; preserve picking parity. Turn Join off to choose leaves alone.
- Should widths just across a tenth-mm boundary be one row? No; use stable bins and offer a range across the boundary.
