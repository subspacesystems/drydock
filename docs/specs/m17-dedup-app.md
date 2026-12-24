# m17-dedup-app: one copy of the helpers repeated in the app crate

A refactor. Behaviour, file format and UI stay exactly as they are.

## What

Three helpers each exist twice, with identical bodies:

| Helper | Copies |
| --- | --- |
| `gdbus_output` | `src/picker.rs`, `src/portal.rs` (Linux only) |
| `name_field` | `src/entity_info.rs`, `src/board_info.rs` |
| `field_escape` | `src/entity_info.rs`, `src/board_info.rs` |

(Paths are in `app/crates/drydock`.) Keep one of each in `src/helpers.rs`, delete the copies
and make every caller use the shared one.

## The module

`src/helpers.rs` is already declared in `lib.rs`, with its signatures and doc comments.
Fill in the three `unimplemented!()` bodies by moving the existing code.

- `command_output(program, args, timeout)` (Linux only) is the body of today's
  `gdbus_output` with the program name as a parameter, so that it can be tested without a
  desktop. Same process setup (standard output piped, standard error discarded), same 10 ms
  poll, same kill and wait on timeout or error.
- `gdbus_output` calls it with `"gdbus"` (already written).
- `name_field` and `field_escape` move unchanged.

The callers' timeouts and arguments do not change. Do not merge other, merely similar code
(`geo_panel::field_row`, the portal's `gdbus monitor` watcher and so on).

## Tests

`tests/helpers.rs` (new): the field helpers driven through `egui_kittest`, the command
helper against `sh` and `sleep`, and a check that each of the three names is defined once,
in `helpers.rs`. The existing tests (`tests/entity_info.rs`, `tests/board_entity_info.rs`,
`tests/portal.rs`, `tests/picker_flow.rs`) stay green and unchanged.

## Where to look

- `gdbus_output` (in `picker.rs` and `portal.rs`), called by the picker's Linux probe and
  `read_scheme_linux`
- `name_field`, `field_escape` (in `entity_info.rs` and `board_info.rs`), called by the
  panels and their `commit_definition`, `commit_instance` and `commit_text`
- `command_output` (the skeleton in `helpers.rs`)
