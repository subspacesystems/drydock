# Cut List

The Cut List counts what the model needs: its parts and the materials to buy. Open it with Tools > Cut List. The window is made again as the model changes, so it follows edits and the selection. Set which stock item a part is cut from in the Stock window (Tools > Stock); see [stock](stock.md).

## Parts

A part is a group or component that has faces of its own. One that only holds other parts is an assembly, not a part; the cut list looks inside it and counts its parts. Each part's size is its bounding box: length, width and thickness, largest to smallest. Parts with the same name, material and size share one row, with a quantity.

The table has eight columns: Qty, Name, Stock, Length, Width, Thickness, Material and Ends. The Stock column names the stock item the part is cut from; boards and panels made with the Board and Panel tools show it right under their stock item, and a part with no stock item leaves the cell blank. The Ends column shows the part's end cuts, such as `45° miter one end`, and is blank when both ends are square.

A part that is bigger than the stock item it is made from is drawn in the warning colour, and a line under the table names the parts: `Bigger than its stock: <names>`. The CSV file gets a ninth Warning column that says `Bigger than its stock` for each such part.

Tick Selection only to count just what is selected. The box needs something selected; with nothing selected it is disabled. Save as CSV... writes the two tables to a file: the parts first, then a blank line, then the materials.

## Materials

Materials with Board stock are listed in board feet of their modeled sizes, so no allowance is made for waste. Board stock is bought by volume, sheet stock by the sheet. Sheets are counted by material and thickness: the parts' total area divided by the sheet's area, rounded up. That count is a minimum, not a layout; it does not pack the parts onto sheets.

If a part is larger than its sheet in both orientations, it is left out of the count and a warning row names it.

The material's Stock field (Board or Sheet) is set in Edit... of the Materials panel; see [materials](materials.md) for the panel.
