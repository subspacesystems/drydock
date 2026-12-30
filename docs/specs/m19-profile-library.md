# m19-profile-library: the library client reads stock profiles

Lumber in a library may carry a `profile` attribute, the cross-section of a trim moulding.
`StockItem::profile` (`m19-profile-stock`) keeps it and the Board tool draws it
(`m19-profile-board`). This task reads it from the library and documents it.

## Reading (`library_source.rs`, `read_stock`)
- `profile` absent or JSON `null` (as `present` treats every attribute): `profile: None`, as now.
- Otherwise it must be a list whose every entry is a list of exactly two numbers. Store the
  points as given, `[x, y]` as `DVec2`, in order: no rounding, clamping or reordering.
- A bad value refuses the **whole item**, like every other bad stock attribute: one line that
  names the title. Never drop the profile and add a plain box. That covers a value of the wrong
  shape and, through the existing `stock_item_is_good` call, a bad outline and a profile on
  sheet goods. Don't repeat the kernel's checks in the app.

No change to the cache (it keeps every attribute), to the Details pane, or to the protocol
version. An item already in a model is still not updated when added again.

## The sample server (`drydock-library/examples/test_server/sample.rs`)
Add a third stock item, `BASEBOARD` (the constant is there; drop its `allow`): a 1x4 pine
baseboard. Title `1x4 pine baseboard`, category `Trim`, tags including `trim` and `baseboard`,
region `us`, the same lengths, `default_material` and kind of thumbnail as the 1x4 pine board,
`width_m` 3.5 inches, `thickness_m` 0.5625 inches, and a `profile`: a flat back at `y = 0`,
a flat bottom edge and a moulded (stepped and chamfered) top of the face, more than 4 points,
following the rules below. Add it to `ALL_IDS` (now eleven, in id order: it comes last).

## `docs/library-protocol.md` (an additive key, no new protocol version)
In the **stock** bullet of "What each kind carries", add the key, and no longer say every stock
item is a box. The page must contain these phrases (tests read them with whitespace collapsed):
- "`profile` is optional and for lumber only" (a stock item with `lengths_m`);
- a list of "3 to 128 `[x, y]` points in meters": `x` from 0 to `width_m`, `y` from 0 to
  `thickness_m`, where "`y = 0` is the back face";
- "counter-clockwise", implicitly closed: "the first point is not repeated at the end";
- simple (no crossing or touching), and it "reaches all four sides" of the width by thickness
  rectangle;
- neighbouring points, and edges that don't share a point, are "more than 1e-5 m apart".

Also say: a client refuses an item whose profile breaks these rules or sits on sheet goods, and
a client older than this key ignores it and draws the box. Add the row
"`stock/us/trim/1x4-pine-baseboard`" (kind stock, category `Trim`) to the sample table.

## Guide and README
- `docs/guide/stock.md`: a short part on trim: a stock item from the library can carry a
  profile (its cross-section); boards of it are that outline drawn along the line, miter and
  bevel cuts included; Rip width and Planed thickness are off for it, and the Stock form's
  Thickness and Width are fixed. There is no profile editor, and the Board tool's preview is
  the bounding box. Use the word "trim", and the American spelling "miter".
- `docs/guide/library.md`: with stock, say trim items come with their profile.
- `README.md`: in the woodworking or library bullet, say trim stock draws with its
  cross-section.

## Tests
`drydock/tests/library_profile.rs`, `drydock-library/tests/{test_server,protocol_doc}.rs`,
`drydock-guide/tests/profile_guide.rs`:
`run-tests -p drydock --test it t_library_profile::`,
`run-tests -p drydock-library --test test_server --test protocol_doc`,
`run-tests -p drydock-guide`.

## Where to look
- `LibrarySource::read_stock`, `present`, `number_list` (`library_source.rs`)
- `StockItem`, `stock_item_is_good`, `profile_is_good` (`stock_items.rs`)
- `sample.rs`: the `PINE_1X4` block (`board`, `add_files`, `stock_thumb`, `add_item`),
  `ALL_IDS`, `BASEBOARD`
- tests: `world_with`, `lumber`, `outline` in `library_profile.rs`;
  `stock_has_trim_with_a_shaped_profile` in `test_server.rs`
