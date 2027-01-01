The frozen file `app/crates/drydock-library/tests/test_server.rs` (from spec commit 59242b544f)
has a contradiction after the new `component/appliances/refrigerator` sample item is added as the
spec requires:

- `components_sit_in_three_categories` requires the component category tree to have 3 top-level
  categories: `Appliances`, `Furniture`, `Hardware`.
- `cached_items_are_still_listed_when_the_server_is_gone` still asserts that the same component
  category tree has 2 categories (lines 466 and 492).

No implementation that adds the required refrigerator category can satisfy both assertions, and
editing `test_server.rs` is forbidden because it is part of the spec commit. Should the two cached
category assertions be 3 (as the previous attempt changed them), or should this frozen file be
fixed in the spec?
