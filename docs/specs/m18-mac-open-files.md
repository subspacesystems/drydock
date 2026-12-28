# m18-mac-open-files: open files that macOS asks the running program to open

On a Mac, a double-clicked file, Open With and a file dropped on the Dock icon do not arrive as
a command-line argument. The system sends the program an event, either while it starts or at any
time later. winit 0.30.13 does not pass that event on. This task makes such a file open like
File > Open, with the unsaved-changes question.

Declaring the file type in the bundle, and testing the real event on a Mac, are other tasks.

You may edit `app/vendor/winit` for part 2. All `unsafe` stays there: our own crates forbid it.

## 1. The queue: `app/crates/drydock/src/open_files.rs`

The skeleton is in place; fill in the bodies and give `OpenFiles` its private fields (clones
share one state, for example an `Arc<Mutex<..>>`). The doc comments are the rules. In short:

- `add` keeps the first non-empty path of a request, replacing a file still waiting.
- `next` gives `Raise`, then `Open(path)` on a later call. Nothing while `busy`; after that it
  starts again with `Raise`. A replaced file also starts again with `Raise`.
- A file that is already the open document gives only `Raise` and is then forgotten.
- `same_file` compares the paths, then their `std::fs::canonicalize` results.

Why "already open" only raises: it is what Mac programs do, it can't discard work, and it
covers a trap. AppKit also turns command-line arguments into open events, so
`drydock model.drydock` in a terminal gets the file twice: once from `main.rs`, once as an event.

## 2. The vendored winit

- `src/platform/macos.rs`: a public, safe, documented function

  ```rust
  pub fn set_open_files_handler(handler: impl Fn(Vec<PathBuf>) + Send + 'static)
  ```

  It replaces any earlier handler. Requests that came before the first handler was set are kept
  and handed to it, in order, before the function returns. (At launch the event normally comes
  before the app has been created.) Don't hold a lock or a `RefCell` borrow that would panic or
  deadlock if the handler itself calls the function.
- `src/platform_impl/macos/app_state.rs`: `ApplicationDelegate` also implements
  `#[method(application:openURLs:)]`, taking `&NSApplication` and `&NSArray<NSURL>`. The example
  at the top of `src/platform/macos.rs` shows the declaration. Keep only file URLs
  (`isFileURL`), turn each into a path with `path`, and pass the list on as one request. Drop a
  request that has no file URL. Do not go through winit's event handler: the event can arrive
  before the event loop is running.
- `Cargo.toml`: add `NSURL` to the **macOS** `objc2-foundation` features.
- Mark each change in the source with `Local patch (Drydock, PATCHES.md)`.
- `PATCHES.md`: add a group for this **at the end**, naming the function, both source files and
  the `NSURL` feature. The intro's "Five groups of changes: ..." sentence is out of date; replace
  it with one that gives no count. Don't write "macOS" in the intro: `mac_platform.rs` checks the
  first place that word appears.

## 3. The app: `app/crates/drydock/src/app.rs`

- `App` gets an `open_files: OpenFiles` field on every platform (off the Mac it stays empty).
- In `App::new`, on macOS only, register a handler that calls `add` on a clone of the queue and
  then `ctx.request_repaint()`. Reach the function as
  `egui_winit::winit::platform::macos::set_open_files_handler`, as `main.rs` does for
  `EventLoopBuilderExtMacOS`.
- Implement `eframe::App::logic` and handle the queue there, **not** in `ui`. eframe does not
  call `ui` while the window is minimized or covered, and a file can be double-clicked then.
  `logic` runs before every `ui`, and also while the window is hidden. It may not draw.
- Each `logic` call asks `open_files.next(busy, current)` once:
  - `Raise`: send `ViewportCommand::Minimized(false)`, then `ViewportCommand::Focus`.
  - `Open(path)`: `self.request(PendingAction::Open(Some(path)), ctx, frame)`, as for dropped
    files. It asks about unsaved changes, and about units for a mesh file.

  They are separate frames on purpose: raising the window in the frame that opens the
  unsaved-changes question would put the window over the question.
- While a file is still waiting afterwards, call `ctx.request_repaint_after` with 100 ms, so it
  goes on once the question is answered.
- `current` is the open document's `path`, or `None` when there is no document or it is
  `untitled`.
- `busy` is true when any of these holds. `request` would otherwise drop the file or replace the
  question being asked:
  - one of our modal questions is open: move the `modal_open` expression in `ui` unchanged into
    a method `fn modal_open(&self) -> bool`, and use it in both places;
  - `self.picker.is_busy()`;
  - `self.loading.is_some()`;
  - `self.after_save.is_some()`;
  - `self.allow_close`.

So a file that arrives during a question waits for the answer, then opens (asking about unsaved
changes if there still are any). Cancel in the question about that file drops it, as for File >
Open. Leave `dialog_open`, dropped files, the native menu and `main.rs` as they are.
`app.rs` must stay under 2200 lines.

## Acceptance

- `run-tests -p drydock --test it t_mac_open_files::` passes. The file is already listed in
  `tests/it.rs`.
- `run-tests -p drydock --test it t_mac_platform::` still passes.
- The macOS code compiles without warnings. Linux tests can't reach it, so check it, in `app/`:

  ```
  env CC_aarch64_apple_darwin=true AR_aarch64_apple_darwin=true \
    cargo clippy --target aarch64-apple-darwin -p drydock --offline -- -D warnings
  ```

## Where to look

- `OpenFiles`, `Step`, `same_file` in `open_files.rs`; the tests in `tests/mac_open_files.rs`
- `App::new`, `App::request`, `App::perform`, `PendingAction`, `App::global_input` (dropped
  files) and `impl eframe::App for App` in `app.rs`
- `Picker::is_busy` in `picker.rs`; `Document` (`path`, `untitled`) in `document.rs`
- `app_menu_mac::install`: the same pattern, a callback that fills a shared queue and asks for a
  repaint
- `ApplicationDelegate` in winit's `src/platform_impl/macos/app_state.rs`; `application_openURLs`
  in `objc2-app-kit`; `NSURL` in `objc2-foundation`
- `the_app_reads_the_queue_in_logic` and `the_winit_patch_is_marked_and_listed`: what the tests
  check in the source text
