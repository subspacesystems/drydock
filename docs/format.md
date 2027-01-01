# Native model file, version 13

The native file stores a whole `Model` (`drydock-kernel`, `src/model.rs`): materials,
definitions, and for the root and every definition its geometry (vertices, edges, faces,
curves),
face materials, instances and guides, plus the model's tags and which instances carry them, where library items came from, the attributes of definitions, the default finish of definitions, its stock items (including a board's cross-section profile) and which definitions are made from them, its geolocation, shadow settings, length format and background. Code: `drydock_kernel::format`. Owner: orchestrator.

Design goals: exact round trip (ids and every number come back bit for bit), readable and
diffable, no dependencies, easy to extend. Lengths are meters.

## Text
- UTF-8, one record per line. Lines end with `\n` (a `\r\n` ending is read the same).
- A line is a list of tokens separated by spaces or tabs. A token is either bare (no spaces,
  tabs or `"`) or a quoted string.
- Quoted string: `"` ... `"`, followed by a space, a tab or the end of the line. Inside,
  `\\` is a backslash, `\"` a quote, `\n` `\r` `\t` the usual control characters, and
  `\u{H}` the character with hex code `H` (1 to 6 hex digits). Any other `\` sequence is an
  error. Every other character stands for itself. Writers escape `\`, `"`, newline,
  carriage return and tab as above, and the other characters U+0000 to U+001F and U+007F
  as `\u{h}` (lowercase hex, no leading zeros).
- Blank lines (only spaces or tabs) and lines whose first non-blank character is `#` are
  ignored everywhere except the first line.
- Ids are decimal `u64`. Real numbers are decimal floating point (`f64`, colors `f32`) and
  must be finite. Writers print the shortest text that reads back as the same number
  (Rust's `Display` for `f64`/`f32`, so `1`, `0.5`, `-0`, `0.1`).
- `-` (bare) means "none" where a material or texture may be absent.

## Records
The first line is the header `drydock-model 1` (the word, one space, the version). A reader
also accepts the older word `modeler-model` with the same version, and refuses a file whose
first line is neither `drydock-model <u32>` nor `modeler-model <u32>`, or a version it
doesn't know. Writers always write `drydock-model`. The rename does not change the version
number: a model that needed version 4 before still says version 4. Native files are
`.drydock`; older `.modeler` files still open.

Then, one per line:

| Record | Meaning |
|---|---|
| `material <id> <r> <g> <b> <a> <name> <texture>` | sRGB color with straight alpha (alpha is opacity); `name` is a string; `texture` is a string (image path relative to the model file) or `-`; in version 3 a texture is followed by its width and height in meters |
| `material <id> <r> <g> <b> <a> <name> <texture> <width> <height>` | (version 3) the material's texture and the size one copy of it covers, in meters; both finite and `> 0` |
| `material <id> <r> <g> <b> <a> <name> library <sha256> <file> <width> <height>` | (version 11) a library texture (`drydock_kernel::model::TextureBlob`, `docs/specs/m14-library-texture-ref.md`): the SHA-256 of the image (64 lowercase hex digits) and its file name in the library item (not empty, at most 256 bytes, no control characters), both quoted strings, then the size as for other textures; the library and item are the material's `source material` record; this computer's copy of the image is not saved. A library component's own textures are written the same way, the material's `source` naming the component item (`docs/specs/m14-library-component-textures.md`) |
| `stock <material id> sheet <width> <height>` | (versions 9 and 10) once a material's sheet size; now read and ignored, never written (materials have no stock type since `docs/specs/m14-material-no-stock-type.md`; a part is counted in sheets by its sheet stock item); the material must already exist; at most one per material |
| `definition <id> <kind> <name>` | `kind` is `component` or `group`; the new definition's body is empty |
| `source definition <id> <library> <item> <version>` / `source material <id> <library> <item> <version>` / `source stock <id> <library> <item> <version>` | (version 10) the library item the definition, material or stock item was inserted from (`drydock_kernel::meta::Source`, `docs/specs/m14-format-source-attr.md`; for a stock item its `source` field, `docs/specs/m14-stock-items.md`): three strings, the library's stable id, the item's id in that library and its version; the definition, material or stock item must already exist; at most one per definition, material and stock item; anywhere before `end` |
| `stockitem <id> board <thickness> <width> <grain> <material> <name> <nominal> [<length>]...` | (version 10) a board stock item (`drydock_kernel::stock_items::StockItem`, `docs/specs/m14-stock-items.md`): actual thickness and width in meters; `grain` is `length`, `width` or `none`; `material` is a material id or `-`; `name` and `nominal` are strings; then zero or more lengths in meters, in the item's order; the material must already exist; anywhere before `end` |
| `stockitem <id> sheet <thickness> <length> <width> <grain> <material> <name> <nominal>` | (version 10) a sheet stock item: thickness, then one sheet's length and width, in meters; the other fields as for a board |
| `stockprofile <stock id> <x0> <y0> <x1> <y1> ...` | (version 12) a board stock item's cross-section profile (`drydock_kernel::stock_items::StockItem::profile`, `docs/specs/m19-profile-stock.md`): at least 3 and at most 128 `[x, y]` points in meters, `x` across the width and `y` through the thickness with `y = 0` the back face, counter-clockwise and implicitly closed; points are stored exactly as given; the stock item must already exist, be a board and have no profile yet; anywhere before `end` |
| `madefrom <definition id> <stock id>` | (version 10) the definition is made from the stock item; both must already exist; at most one per definition; anywhere before `end` |
| `board <definition id> <stock id> <length> <rip> <planed> [<miter 0> <bevel 0> <miter 1> <bevel 1>]` | (version 10) the definition is a board (`drydock_kernel::board::BoardParams`, `docs/specs/m14-board-kernel.md`): cut from the board stock item to `length` meters (the long-point length), ripped to `rip` meters wide and planed to `planed` meters thick, each of those two a real or `-` for the stock's own size; then, only when an end isn't square, the miter and bevel angles of end 0 and end 1 in degrees (`drydock_kernel::board::EndCut`, `docs/specs/m14-end-cuts.md`); without them both ends are square; the definition must already be made from that stock item; at most one `board` or `panel` per definition; anywhere before `end` |
| `panel <definition id> <stock id> <length> <width>` | (version 10) the definition is a panel (`drydock_kernel::board::PanelParams`) cut from the sheet stock item, `length` by `width` meters; otherwise as `board` |
| `finish <definition id> <material id>` | (version 13) the definition's default finish (`drydock_kernel::meta::MetaRecord::SetFinish`, `docs/specs/m22-library-instance-material.md`): new instances placed from it get this material; the definition and material must already exist; at most one per definition; anywhere before `end` |
| `attr <definition id> <key> <type> <value>` | (version 10) a typed attribute of the definition (`drydock_kernel::meta::AttrValue`): `key` is a string following the key grammar below; `type` is `text` (`value` a string), `number` (a real), `length` (a real, meters) or `bool` (`on` or `off`); the definition must already exist; keys are unique per definition; anywhere before `end` |
| `body root` / `body <definition id>` | the following geometry, paint and instance records belong to this body; each body appears at most once |
| `vertex <id> <x> <y> <z>` | a vertex |
| `edge <id> <v1> <v2>` | an edge from `v1` to `v2` (order kept) |
| `face <id> <loop> [\| <loop>]...` | the first loop is the outer loop, each one after a `\|` token is a hole; a loop is a list of edge uses `+<edge id>` (forward) or `-<edge id>` (reversed), possibly empty |
| `curve <id> <cx> <cy> <cz> <nx> <ny> <nz> <xx> <xy> <xz> <radius> <start> <end> <v0> <v1> ...` | (version 6) an arc or circle kept as such (`drydock_kernel::curve::Curve`, `docs/specs/m7-curves.md`): center, unit plane normal, unit x axis, radius, start and end angles in radians, then the vertex ids of its chain in order (at least 3; a circle ends with its first id again) |
| `paint <face id> <front> <back>` | the face's materials, each a material id or `-` |
| `texmap <face id> <side> <u.x> <u.y> <u.z> <u.w> <v.x> <v.y> <v.z> <v.w>` | (version 3) the texture map of one side of the face in the current body; `side` is `front` or `back`; the face must exist |
| `instance <id> <definition> <material> <m0> ... <m15> <name>` | a placed definition; `material` is an id or `-`; the 16 numbers are the transform in column-major order (`DMat4::to_cols_array`); `name` is a string |
| `guide <id> line <px> <py> <pz> <dx> <dy> <dz>` | (version 2) an infinite guide line through `p` with unit direction `d` |
| `guide <id> point <x> <y> <z>` | (version 2) a guide point |
| `geolocation <latitude> <longitude> <north angle> <utc offset>` | (version 4) where the model is (`drydock_kernel::sun::Geolocation`): degrees north, degrees east, degrees from +Y to true north clockwise seen from above, hours ahead of UTC; at most once, anywhere before `end` |
| `sun <year> <month> <day> <hour> <minute> <shadows> <sun shading> <light> <dark> <on ground>` | (version 4) the shadow settings (`ShadowSettings`): local date and time as integers, then `on`/`off`, `on`/`off`, two reals in 0..=1, `on`/`off`; at most once, anywhere before `end` |
| `units decimal <unit> <decimals>` / `units architectural <denominator>` | (version 5) the model's length format (`drydock_kernel::units::LengthFormat`, `docs/specs/m6-units.md`): `<unit>` one of `mm cm m in ft`, `<decimals>` 0 to 6; or architectural with `<denominator>` one of 1 2 4 8 16 32 64; at most once, anywhere before `end` |
| `background <r> <g> <b> <sky> <r> <g> <b> <ground> <r> <g> <b>` | (version 8) the model's background settings (`drydock_kernel::background::Background`, `docs/specs/m10-background-kernel.md`): the background color, then `on`/`off` and the color of the sky, then `on`/`off` and the color of the ground; colors are sRGB reals in 0..=1 like a `material`'s; at most once, anywhere before `end` |
| `tag <id> <visible> <name>` | (version 7) a tag (`drydock_kernel::tags::Tag`, `docs/specs/m10-tags-kernel.md`): `visible` is `on` or `off`, `name` is a string; anywhere before `end`, inside or outside a body |
| `tagged <instance id> <tag id>` | (version 7) the instance (in any body; instance ids are unique in the model) carries the tag; both must already exist; anywhere before `end` |
| `end` | last record; after it only blank lines may follow |

Every record is applied as soon as it is read, so everything it names must already exist
(the material for a paint or instance, the definition for a `body` or an instance, the
vertices of an edge, the edges of a face, the face of a paint or texmap). Ids keep their
values. A `guide` record in a version 1 file is an unknown record; a `texmap` record in a
version 1 or 2 file is too, a `geolocation` or `sun` record in a version 1 to 3 file, and a
`units` record in a version 1 to 4 file, a `curve` record in a version 1 to 5 file, and a
`tag` or `tagged` record in a version 1 to 6 file, a `background` record in a version 1 to 7
file, a `stock` record in a version 1 to 8 file, a `source`, `attr`, `stockitem`, `madefrom`,
`board` or `panel` record in a version 1 to 9 file, a `stockprofile` record in a version
1 to 11 file, and a `finish` record in a version 1 to 12 file.
A `curve` record needs at least 17 tokens, finite numbers and `u64` ids; its vertices must
exist in the current body (else it is rejected with the first missing one), and the curve
must fit them (`curve::fits`: vertices on the circle in order from `start` to `end`, each
step joined by an edge or a straight run of edges), else it is a bad field.
A `tag` record has exactly 4 tokens and a `tagged` record exactly 3, else it is a bad field;
so is a `tag` whose visibility isn't `on` or `off` or whose name isn't a quoted string, and a
second `tagged` record for the same instance. A tag id already in use, a name that is empty
or only whitespace, a `tagged` instance that doesn't exist yet and a tag that doesn't exist
yet are rejected (`IdInUse`, `BadTagName`, `UnknownInstance`, `MissingTag`).
A second `geolocation`, `sun` or `units` record is a bad field; so is a `units` record with
the wrong token count, an unknown kind or unit, or a number that isn't an unsigned integer.
A `background` record has exactly 12 tokens, its flags are `on` or `off` and its numbers
finite reals, else it is a bad field; a second one is a bad field too.
A `stock` record has exactly 5 tokens, a `u64` id, the bare word `sheet` and two finite
reals, else it is a bad field; a second `stock` record for the same material is a bad field
too. A material that doesn't exist yet is rejected (`MissingMaterial`). The two sizes are
not checked further, and the record changes nothing: the model reads as if it weren't there.
A `source` record has exactly 6 tokens: the bare word `definition`, `material` or `stock`, a
`u64` id and three quoted strings, else it is a bad field; a second `source` record for the
same definition, material or stock item is a bad field too. A definition, material or stock
item that doesn't exist yet is rejected (`MissingDefinition`, `MissingMaterial`,
`MissingStock`), and so is a field that is empty, longer than 256 bytes or holds a control
character (`BadSource`).
A `stockitem` record is `board` with at least 9 tokens or `sheet` with exactly 10; its id is a
`u64`, its sizes finite reals, its grain one of the three words, its material `-` or a `u64`,
and its name and nominal quoted strings, else it is a bad field. An id already in use, a
material that doesn't exist yet, and an item the model refuses (a name that is empty or only
whitespace, a size that isn't `> 0`, more than 64 lengths) are rejected (`IdInUse`,
`MissingMaterial`, `BadStockItem`).
A `stockprofile` record needs a `u64` stock id and an even number of coordinates forming at
least 3 pairs, each a finite real, else it is a bad field. A stock item that doesn't exist yet
is rejected (`MissingStock`), and so is an item the model refuses (a bad profile, more than
128 points, a sheet) (`BadStockItem`). A second `stockprofile` record for the same stock item
is a bad field too.
A `madefrom` record has exactly 3 tokens, both `u64` ids, else it is a bad field; a second
`madefrom` record for the same definition is a bad field too. A definition or stock item that
doesn't exist yet is rejected (`MissingDefinition`, `MissingStock`).
A `board` record has exactly 6 or 10 tokens and a `panel` record exactly 5: two `u64` ids,
then finite reals (for a board, the rip and planed values may each be the bare word `-`; the
four angles may not), else it is a bad field; a second `board` or `panel` record for the same definition is a bad field too.
A definition that doesn't exist yet is rejected (`MissingDefinition`), so is a stock item
that doesn't exist (`MissingStock`), and values that don't fit (`BadBoard`): a definition
not made from that stock item, the wrong kind of item (a `board` needs a board item, a
`panel` a sheet item), a length or width that isn't `> 0`, a rip wider or a planed value
thicker than the item (and for a board of a stock item with a profile, either rip or planed
set at all, even to the stock's own size), a panel longer or wider than the sheet (by more
than the model's tolerance, 1e-5 m; the sheet's length and width are not swapped), an end
angle past 80° either way, or end cuts that leave no more than that tolerance along one of the
board's long edges (for a board of a stock item with a profile, along each of the profile's
points). The geometry of the definition's body isn't compared with the values.
A `finish` record has exactly 3 tokens: two `u64` ids, else it is a bad field; a second
`finish` record for the same definition is a bad field too. A definition or material that
doesn't exist yet is rejected (`MissingDefinition`, `MissingMaterial`).
An `attr` record has exactly 5 tokens: a `u64` id, the key as a quoted string, the bare type
word and a value of that type (a quoted string for `text`, a finite real for `number` and
`length`, the bare word `on` or `off` for `bool`), else it is a bad field; a second `attr`
record with the same key for the same definition is a bad field too. A definition that
doesn't exist yet is rejected (`MissingDefinition`), a key outside the grammar is rejected
(`BadAttrKey`), and a text longer than 4096 bytes is rejected (`BadAttrValue`).
Key grammar: 1 to 64 bytes, one or more segments joined by single dots; a segment starts with
a lowercase ASCII letter and goes on with lowercase ASCII letters, digits, `_` or `-`
(`width`, `shop.finish`, `board.rip-width_2`). Files of version 9 and older load with no
sources, no attributes and no stock items.
Values the model refuses (out of range, an invalid date, 7 decimals, a 1/3 fraction, a
color channel below 0 or above 1) are rejected with `BadSettings`.

In versions 1 and 2 the material record has exactly 8 tokens and a texture's size reads as
`1` by `1` meters. In version 3 a material with a texture has exactly 10 tokens; without
one it has 8 and the texture token is `-`. In version 11 a material record has 8, 10 or 12
tokens: the 12-token form needs the bare word `library`, then two quoted strings and two
reals, and the blob must have a 64 lowercase hex digit hash and a valid file name (else it
is a bad field). Any other shape is a bad field, including an unquoted hash or file name
and a bad hash. A size the model refuses (non-finite or not positive) is rejected.

After a version 10 file is read (and only then), every material that has a `source
material` record and an own texture whose path ends in a library texture file becomes a
library texture: splitting the path on `/` and `\`, its last four parts must be `library`,
`files`, `textures` and `<hash>.<ext>`, where `<hash>` is 64 lowercase hex digits and
`<ext>` is exactly `png`, `jpg` or `jpeg`; the texture gets the blob
`TextureBlob { sha256: <hash>, file: "<hash>.<ext>" }`, keeps its path as read and its
size. Every other texture stays as it was. Saving the converted model writes version 11
without the path.

## What writers produce
Exactly this order, one space between tokens, every line ending in `\n`:
1. the header, with the lowest version that holds the model: `13` when a definition has a
   finish; else `12` when a stock item has a profile; else `11` when a material's texture
   is a library texture; else `10` when a definition or
   material has a source, a definition has an attribute, or the model has a stock item
   (`9` is never written); else `8` when the background settings differ from their defaults; else `7`
   when the model has a tag;
   else `6` when a body has a curve;
   else `5` when the length format differs from its default (inches, 2 places); else `4` when the geolocation or
   the shadow settings differ from their defaults; else `3` when a material's texture
   size isn't exactly `1` by `1`, or an existing face has a stored texture map; else `2`
   when a body has guides; else `1`;
2. `geolocation`, then `sun`, then `units`, then `background`, each only when it differs
   from its default;
3. `material` records, ascending id; in version 3 a texture also writes its width and
   height; then, for a material with a source, its `source material` record (no `stock`
   records);
4. `stockitem` records, ascending id; each is followed by its `source stock` record if it has
   a source, then its `stockprofile` record if it has a profile (reals with `f64`'s `Display`);
5. `definition` records, ascending id; each is followed by its `source definition` record if
   it has a source, then its `attr` records in ascending key order (byte order), then its
   `madefrom` record if it is made from a stock item, then its `board` or `panel` record if
   it has board or panel values (reals with `f64`'s `Display`, `-` for an unset rip or
   planed value; a board's four end angles only when one of them isn't 0), then its
   `finish` record if it has a finish;
6. `tag` records, ascending id;
7. `body root`, then `body <id>` for every definition in ascending id (written even when
   the body is empty); inside each body: `vertex` records, then `edge`, `face`, `curve`,
   `paint`, `texmap`, `instance` and `guide` records, each in ascending id; `texmap` is written for
   each existing face with a stored map, `front` before `back`;
8. `tagged` records, ascending instance id, one per tagged instance;
9. `end`.

`paint` is written only for faces that exist and have a material on either side.
`texmap` is written only for faces that exist (face material entries left behind by
removed faces are dropped, and their maps with them). No comments or blank lines.

## Saving
The writer never leaves a half-written file under the target name: it writes the whole
text to `<file name>.tmp` in the same directory, flushes it to disk, then renames it over
the target. If anything fails, the temporary file is removed and the target is untouched.

## Versions
- 1 (M1): everything here except `guide`.
- 2 (M3): adds `guide` records.
- 3 (M4): adds texture sizes to `material` records and `texmap` records.
- 4 (M5): adds `geolocation` and `sun` records.
- 5 (M6): adds the `units` record.
- 6 (M7): adds `curve` records.
- 7 (M10): adds `tag` and `tagged` records.
- 8 (M10): adds the `background` record.
- 9 (M14): adds the `stock` record (read and ignored since materials lost their stock type; no writer produces version 9 any more).
- 10 (M14): adds the `source`, `attr`, `stockitem`, `madefrom`, `board` and `panel` records.
- 11 (M14): adds library textures (the library form of the material record); version 10 files' library cache paths are read as library textures; a library component's textures are written the same way, with the material's `source` naming the component item.
- 12 (M19): adds cross-section profiles for board stock items (`stockprofile` records).
- 13 (M22): adds a definition's default finish (`finish` records).

A later version may add records; a reader for version N reads every version up to N.
