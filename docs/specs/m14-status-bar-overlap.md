# m14-status-bar-overlap: the tool hint no longer draws over the messages

Sign-off fix for M14. With the Panel tool's refusal ("That is bigger than the sheet.", red), a "Saved cabinet2.drydock" note and the tool hint ("Click the opposite corner or type two lengths and press Enter. Esc cancels.") all shown, the hint was drawn on top of the messages on the left of the status bar.

## Cause

`App::status_bar` (`app/crates/drydock/src/app.rs`) draws the left-hand messages in `ui.horizontal`, then the right-hand group in `ui.with_layout(right_to_left)`: projection, measurement box, tool name, then the tool's hint (Move's "Ctrl: copy", Follow Me, Board and Panel hints). A plain `ui.label` never shrinks, so a hint longer than the room left between the two groups spills leftwards over the messages.

## What to build

- `chrome::status_hint(ui, text) -> Response` (skeleton in `src/chrome.rs`, body `unimplemented!`): a single-line label that is cut off with an ellipsis at the width `ui` has left, never wraps, and shows the full text on hover (`on_hover_text`). The accessible label stays the full text.
- In `status_bar`, draw every tool hint (Move's "Ctrl: copy", `follow_hint`, `board_hint`, `panel_hint`) with `chrome::status_hint` instead of `ui.label`. Keep each one's `ui.separator()` before it. Leave the order in the right-to-left group as it is: the hint is the last item, so it only gets what the projection, measurement box and tool name leave.
- Nothing else in the bar changes: the left-hand messages keep their layout, and nothing is truncated when there is room.
- A hint cut to nothing must not leave a stray separator wider than the room; an empty or one-character-wide hint is fine.

## Tests (already written, do not edit)

`crates/drydock/tests/status_hint.rs` builds the same row shape as `status_bar` (file name, red refusal, Saved note, then the right-to-left group with projection, tool name and `status_hint`) in a 640 px and a 1600 px kittest harness: the cut hint's rect intersects none of the other labels, ends left of the tool name and starts right of the last message; it is narrower at 640 px than at 1600 px, stays on one line, and a short hint is not cut. The hover text is not tested (tooltips need a delay in kittest); check it by hand if cheap.

## Where to look

- `show status_hint`, `show status_measurement` in `app/crates/drydock/src/chrome.rs`
- `show App::status_bar` in `app/crates/drydock/src/app.rs` (the four `ui.label(hint)` / `ui.label("Ctrl: copy")` calls near its end)
- egui `Label::truncate` / `Label::wrap_mode(TextWrapMode::Truncate)`
- Test helpers in `tests/status_hint.rs`: `row`, `rect`; see also `tests/status.rs` (`measurement_harness`)
