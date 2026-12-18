# m15-mac-screenshots: pictures of the Mac UI from CI

Nobody on the project has a Mac, and Tyrel judges the Mac UI only through these pictures (#55). A workflow on a
GitHub macOS runner renders a fixed set of PNGs (the main window, two open menus and the main dialogs) and uploads
them as one artifact, so the run page shows them. Builds on `m15-mac-ci` (its job and its tests are on main by then).
Once `m15-mac-shortcuts` merges, the same set shows ⌘ in the menus with no change here: rerun the workflow.

## Decision: render, don't capture

Two ways were considered: run the release binary and capture the window with `screencapture`, or render the UI
with egui_kittest's wgpu renderer. Capturing needs scripted clicks (no xdotool on a Mac; AppleScript needs
accessibility permission the hosted runner may not grant), and the dialogs are separate OS windows. Rendering
reuses what the Linux tests already do (kittest drives the same `*_ui` functions) and is deterministic. The
cost is that the pictures show egui's drawing, not the OS title bars or native file dialogs (the Open/Save
dialogs are not in the set). If the runner has no Metal adapter the example prints why, writes no PNGs and exits
0 (the Metal report of `m15-mac-ci` already says whether that happens); then there is nothing to look at until
that is solved, and the job summary says so.

## Files

1. **`crates/drydock/src/screenshots.rs`** (skeleton on the branch): `Shot`, `SHOTS` (final: names, titles, sizes
   and menu clicks are fixed; the tests read them), `shot_ui(shot, ui)` and `index_markdown()`.
   - `shot_ui` draws the picture's contents into the given `Ui`, deterministically (no clock, files, network or
     settings read from disk; use fixed sample data). Look dialogs up by name in the table below and reuse the
     real `*_ui` functions, with the same look and fonts the app installs (`look::font_definitions`, as
     `about_window` does).
   - `index_markdown()`: `# Drydock screenshots` (any heading text, starting with `# `), a blank line, then one
     `- NAME.png: TITLE` line per shot in order, ending with a newline.
2. **Sample model.** One small model shared by the shots: a cabinet of a few boards and one plywood panel (use
   what the board and panel kernels offer: stock items and `make_board`-style calls; `show` them), with two
   materials. The main window shot shows the app chrome (`chrome::menu_bar_with_toolbars`, toolbars, status
   area) around a viewport area; draw the model in it with `drydock_render::render_headless` uploaded as an
   egui texture if that is simple, otherwise fill the area with the sky colour from `look` and say so in the
   commit message. Say which in the commit.

   | Shot | Content |
   | --- | --- |
   | `01-main-window` | menu bar, toolbars, viewport area, docked panel |
   | `02-file-menu`, `03-edit-menu` | the main window with that menu open (the click list in `SHOTS`) |
   | `04-materials` | `materials_panel` with the two materials |
   | `05-entity-info` | `entity_info_panel` for a board (stock, length, rip, end cuts) |
   | `06-cut-list` | `cut_list_ui` with the cabinet's table |
   | `07-stock` | `stock_ui` with two stock items |
   | `08-print-setup` | `print_setup_ui` with its defaults |
   | `09-about` | the About window's contents (`about_lines`, lockup) |

   A panel or dialog whose function needs `&mut` state builds that state inside `shot_ui` each call (the harness
   calls it every frame; keep it cheap, or build once in a `thread_local`/`OnceCell`).
3. **`crates/drydock/examples/mac_shots.rs`**: `fn main() -> Result<(), String>` (the example may use the kittest
   dev-dependency). First argument: the output directory (created). If `drydock_render::gpu_report::probe_gpu()`
   is not usable: print `no usable graphics adapter: no screenshots` (plus its `text()`), write nothing else and
   exit 0. Otherwise, for each shot in `SHOTS`: a `Harness` of the shot's size at 2.0 pixels per point with
   `.wgpu()`, `build_ui(|ui| shot_ui(&shot, ui))`, `run()`, a `get_by_label(l).click()` plus `run()` for each
   label in `click`, then `render()` and save `NAME.png`. Then `index.md` with `index_markdown()`. A shot that
   fails to render makes the program print which one and exit non-zero after trying the rest.
4. **`Cargo.toml`s**: enable the `wgpu` feature of `egui_kittest` in `app/Cargo.toml` (it adds only
   `egui-wgpu`, `wgpu` and `pollster`, already in the tree or MIT/Apache); `cargo deny` must stay green (the
   `deny` gate). `image` is already a drydock dependency (`image::RgbaImage`).
5. **`.github/workflows/macos-screenshots.yml`**, a separate workflow (the `m15-mac-ci` tests insist `macos.yml`
   has one job and only actions that `ci.yml` pins, and the upload action is pinned in `release.yml`): header
   comment on what it is and why it is separate; `on: push: branches: [main]` and `workflow_dispatch`; same
   `permissions`, `concurrency` pattern (group `macos-screenshots-${{ github.ref }}`), `env`, `defaults.run`
   as `macos.yml`; one job `screenshots` on `macos-15`, `timeout-minutes: 45`. Steps: checkout, toolchain,
   rust-cache (`workspaces: app`), `cargo fetch --locked` (the same pinned SHAs and commands as `macos.yml`);
   a render step `cargo run --locked -p drydock --example mac_shots -- "$RUNNER_TEMP/shots"` that then appends
   `index.md` (when it exists) and a link text to `$GITHUB_STEP_SUMMARY`, and if there are no PNGs a line saying
   so; then `if: always()` `actions/upload-artifact` at the SHA `release.yml` uses, with `name: macos-screenshots`,
   `path: ${{ runner.temp }}/shots` (`path` points at the directory; use a step output or an `env` value), `retention-days: 14`,
   `if-no-files-found: warn`. Note in a comment that the artifact is downloaded from the run page.
6. **`packaging/macos/gpu-tests.txt`** (from `m15-mac-ci`): add `drydock/mac_screenshots`
   (alphabetical order as the file has it); `macos_workflow.rs` and `tests/mac_screenshots.rs` check it.
   The render tests skip themselves with a printed reason when `probe_gpu().usable` is false.
7. **Guide** (`docs/guide/`): nothing; this is developer tooling. Add two lines to `docs/releasing.md` or
   `CONTRIBUTING.md`, wherever the macOS job is mentioned, saying where to find the artifact.

## Acceptance

- `cargo test -p drydock --test mac_screenshots` passes on Linux (lavapipe renders all nine; the tests need the
  `wgpu` feature compiled in). `cargo run -p drydock --example mac_shots -- DIR` on Linux writes nine PNGs and
  `index.md`; read at least `01`, `03` and `06` (the Read tool shows images) and say in the commit what you saw.
- `m15-mac-ci`'s `macos_workflow` tests still pass; `macos.yml` is unchanged.
- Usual gates (fmt, clippy `-D warnings` on `--all-targets`, `deny`, the Windows clippy gate).
- Proof comes after merge: the workflow on main uploads the artifact (sign-off reads `gh run view`).

## Where to look

- `crates/drydock/src/screenshots.rs` (the skeleton), `tests/mac_screenshots.rs`.
- `chrome::menu_bar_with_toolbars`, `chrome::MenuState`, `chrome::about_window`, `chrome::about_lines`,
  `chrome::install_lockups`; `look::font_definitions`, `look::medium`.
- `cutlist_ui::cut_list_ui`, `cutlist_ui::CutListTable`; `tests/cutlist_ui_common/mod.rs` (sample table fixtures);
  `materials_panel::materials_panel`; `entity_info::entity_info_panel`; `board_info`; `stock_ui::stock_ui`,
  `stock_ui::StockDialog`; `print_setup::print_setup_ui`.
- `drydock_render::gpu_report::probe_gpu`, `drydock_render::render_headless` (from `m15-mac-ci`).
- `egui_kittest::Harness::builder`, `.wgpu()`, `.with_pixels_per_point`, `Harness::render` (`show Harness::render egui_kittest`).
- `.github/workflows/macos.yml` (steps to copy), `.github/workflows/release.yml` (the `upload-artifact` pin).
