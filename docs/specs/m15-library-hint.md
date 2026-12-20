# m15-library-hint: a one-time hint that the Library exists

Issue #65. After `m15-library-toolbar`. The first time the app shows a model and the hint has never been seen, a small
notice tells the user the Library exists. It is shown once per install.

## Behaviour
- **Notice:** a small non-modal `egui::Area` anchored at the top centre of the viewport. It never blocks drawing or
  other input. Text `HINT_TEXT`; buttons `OPEN_LABEL` ("Open Library") and `DISMISS_LABEL` ("Dismiss").
- **When shown:** `LibraryHint::visible(model_shown)` is true only when unseen and a model is shown
  (`app.model.is_some()`). Draw it with `hint_ui` after `paint_overlays`, and also hide it while a modal dialog is open.
- **Open Library:** `hint_ui` returns `HintChoice::Open`; the app applies the existing open-Library action
  (`Action::Library`, or the open-api task's equivalent on the Components section default) and marks the hint seen.
- **Dismiss:** `HintChoice::Dismiss`; the app calls `mark_seen`.
- **Any other way of opening the Library** (toolbar button, menu, panel button, shortcut) also marks it seen: call
  `mark_seen` where the app handles the open-Library effect (`Effect::Library`), so every route is covered.
- **Persistence:** `mark_seen` sets the flag, then writes an empty marker file `library-hint-seen` (create its folder,
  write to a `.tmp` and rename, like `RecentFiles::save`). `LibraryHint::load(file)`: file exists means seen; `file`
  is `None` (config folder unknown) means seen for this session, so the hint is hidden. A failed write is ignored and
  the flag stays set for the session. `hint_file(var)` is `config_dir(var)` joined with `library-hint-seen`.
- **Injection:** `LibraryHint` takes its path as an argument; `App::new` builds it with
  `LibraryHint::load(hint_file(|n| std::env::var_os(n)))` into a new `App` field. Tests never touch the real config
  folder.
- **Screenshots:** the screenshot harness (`screenshots.rs`, `examples/mac_shots.rs`) never builds `App`; make sure
  neither calls `hint_ui` (or, if either does, uses `LibraryHint::seen_state()`), so existing shots don't change.

## Tests (frozen): `tests/library_hint.rs`
State (unseen/seen/marker/unknown folder/failed write), the file name, and kittest: notice shows text and buttons,
Open yields `Open`, Dismiss yields `Dismiss`, a click away from the notice yields nothing.

## Where to look
- `src/library_hint.rs`: the skeleton to fill (`LibraryHint`, `hint_file`, `hint_ui`, constants).
- `recent::config_dir`, `recent::recent_file`, `RecentFiles::save` (tmp file and rename pattern).
- `app.rs`: `App::new` (config files read near the struct literal), `save_toolbars` / `save_panels`, `Effect::Library`
  handling, `paint_overlays` call in `ui`, `library_window`.
- `viewstate.rs`: `Action::Library` mapping to `Effect::Library`.
- `tests/toolbar_ui.rs`: the kittest harness pattern (`build_ui_state`, `get_by_label`).
