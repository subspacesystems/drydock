# m14-library-thumb-request: Library thumbnails load without any input

## Problem
Open Tools > Library with the mouse outside the dialog: the thumbnail boxes stay empty until the
mouse is clicked. The app is reactive (a frame only runs after a repaint request). In
`library_ui`'s results loop the picture request is guarded by `ui.ctx().cumulative_frame_nr() >= 8`;
the dialog stops repainting before its 8th frame, so no request is made, no worker starts and
nothing asks for a repaint.

## Change
- In `library_ui` (`crates/drydock/src/library_panel.rs`, the results loop) drop the
  `cumulative_frame_nr() >= 8` condition. Keep `ui.is_rect_visible(rect)`: the request is made on
  the first frame that shows the row.
- Jobs beyond `MAX_THUMB_JOBS` are queued and started only by `ThumbCache::poll`. Each finished job
  already calls `request_library_repaint`, which makes a frame, and that frame's `poll` starts the
  next queued job. Keep that chain intact (a test below checks it); if you find a case where a job
  is queued with nothing running and no repaint coming, make `request` or `poll` ask for one.
- Do not add timers or constant repaints.

## Tests (already on the branch; do not edit)
- New `tests/library_thumb_request.rs`: frames are driven like the real app (one step, then another
  only after a repaint request, recorded with `set_request_repaint_callback`); every row with a
  picture must end with `Thumbnail: <title>`, also with more rows than `MAX_THUMB_JOBS`. Both fail
  on today's main.
- `tests/library_thumbs.rs`: `a_row_shows_a_placeholder_and_then_its_thumbnail` no longer expects a
  placeholder after the first `step` (a picture may arrive within it); that was the only test that
  relied on the frame guard.

## Where to look
`library_ui`, `request_library_repaint`, `library_repaint_ids` (library_panel.rs);
`ThumbCache::{request, poll, spawn}`, `MAX_THUMB_JOBS` (library_thumbs.rs);
tests: `fresh_harness`, `listed`, `run_like_the_app` in tests/library_thumb_request.rs; `world`,
`png` in tests/library_common; tests/library_repaint.rs for the callback pattern.
