# m20-cutplan-print-fit: the saved cut layout fits a Letter page

The page from `cutplan_html::cut_layout_html` (`docs/specs/m20-cutplan-export.md`) draws diagrams
up to `PAGE_WIDTH_MM` (250 mm) wide. US Letter landscape with the page's 10 mm margins has
279.4 - 20 = 259.4 mm of printable width. The page sets no `body` or `figure` margins, so the
browser's defaults apply (8 px and 40 px on each side) and push a full-width diagram past the
right edge of the paper.

## Change
Only the `<style>` block in `cut_layout_html`:
- `body` has no margin (`margin: 0`) when printed.
- `figure` has no left or right margin, and keeps some space above and below (for example
  `margin: 1em 0`).

Everything else stays: `PAGE_WIDTH_MM`, `PAGE_HEIGHT_MM`, the `@page` rule, the page break between
stock items, `break-inside: avoid`, the colours and all the markup.

Optional: a margin for reading on screen, only inside `@media screen { ... }`, written after the
rules above so that it wins on screen. Outside that block, don't use other `@media` rules.

The block is in a `writeln!` format string, so braces are doubled (`{{` and `}}`).

## Not in scope
The guide and README (unchanged), portrait printing, other paper sizes.

## Tests
`run-tests -p drydock --test it t_cutplan_html`
(`a_full_width_diagram_fits_a_letter_page`).

## Where to look
- `cutplan_html.rs`: `cut_layout_html`, `PAGE_WIDTH_MM`
- `tests/cutplan_html.rs`: `page`, `view`, `printed_margins`
