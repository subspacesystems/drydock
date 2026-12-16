# Cut List

The Cut List counts what the model needs: its parts and the materials to buy. Open it with Tools > Cut List. The window is made again as the model changes, so it follows edits and the selection. Set which stock item a part is cut from in the Stock window (Tools > Stock); see [stock](stock.md).

## Parts

A part is a group or component that has faces of its own. One that only holds other parts is an assembly, not a part; the cut list looks inside it and counts its parts. Each part's size is its bounding box: length, width and thickness, largest to smallest. Parts with the same name, material and size share one row, with a quantity.

The table has eight columns: Qty, Name, Stock, Length, Width, Thickness, Material and Ends. The Stock column names the stock item the part is cut from; boards and panels made with the Board and Panel tools show it right under their stock item, and a part with no stock item leaves the cell blank. The Ends column shows the part's end cuts, such as `45° miter one end`, and is blank when both ends are square.

A part that is bigger than the stock item it is made from is drawn in the warning colour, and a line under the table names the parts: `Bigger than its stock: <names>`. The CSV file gets a ninth Warning column that says `Bigger than its stock` for each such part.

Tick Selection only to count just what is selected. The box needs something selected; with nothing selected it is disabled. Save as CSV... writes the two tables to a file: the parts first, then a blank line, then the materials.

## Materials

The materials list says what to buy. Its table has six columns: Material, Stock, Thickness, Sheet size, Amount and Unit.

Parts made from a sheet stock item are counted in sheets of that item, one row per sheet item, whatever the parts are painted: the row shows the item's material, its name, its thickness and its sheet size. The count is the parts' total area divided by the sheet's area, rounded up. That count is a minimum, not a layout; it does not pack the parts onto sheets.

Every other part, made from a board stock item or from no stock item at all, is counted in board feet of its modeled size, one row per material, so no allowance is made for waste. Parts with no material are counted under No material.

If a part is larger than its sheet in both orientations, it is left out of the count and a warning row names it.

A material is only a look: it has no Board or Sheet setting, so one material can be used for boards and sheets alike. Whether a part is counted in sheets comes from the stock item it is made from; see [stock](stock.md). Files saved by earlier versions, where a material could be set to Sheet, open as before, but that setting is ignored: make the parts from a sheet stock item to count them in sheets.
