# Cut List

The Cut List counts what the model needs: its parts and the materials to buy. Open it with Tools > Cut List. The window is made again as the model changes, so it follows edits and the selection. Set which stock item a part is cut from in the Stock window (Tools > Stock); see [stock](stock.md).

## Parts

A part is a group or component that has faces of its own. One that only holds other parts is an assembly, not a part; the cut list looks inside it and counts its parts. Each part's size is its bounding box: length, width and thickness, largest to smallest. Parts with the same name, material and size share one row, with a quantity.

The table has eight columns: Qty, Name, Stock, Length, Width, Thickness, Material and Ends. The Stock column names the stock item the part is cut from; boards and panels made with the Board and Panel tools show it right under their stock item, and a part with no stock item leaves the cell blank. The Ends column shows the part's end cuts, such as `45° miter one end`, and is blank when both ends are square.

A part that is bigger than the stock item it is made from is drawn in the warning colour, and a line under the table names the parts: `Bigger than its stock: <names>`. The CSV file gets a ninth Warning column that says `Bigger than its stock` for each such part.

Tick Selection only to count just what is selected. The box needs something selected; with nothing selected it is disabled. Save as CSV... writes the two tables to a file: the parts first, then a blank line, then the materials.

## Materials

The materials list says what to buy. Its table has six columns: Material, Stock, Thickness, Sheet size, Amount and Unit.

Parts made from a sheet stock item are counted in sheets of that item, one row per sheet item, whatever the parts are painted: the row shows the item's material, its name, its thickness and its sheet size. The count is the parts' total area divided by the sheet's area, rounded up. That count is only an area minimum; Cut layout is where the parts are packed onto boards and sheets.

Every other part, made from a board stock item or from no stock item at all, is counted in board feet of its modeled size, one row per material, so no allowance is made for waste. Parts with no material are counted under No material.

If a part is larger than its sheet in both orientations, it is left out of the count and a warning row names it.

A material is only a look: it has no Board or Sheet setting, so one material can be used for boards and sheets alike. Whether a part is counted in sheets comes from the stock item it is made from; see [stock](stock.md). Files saved by earlier versions, where a material could be set to Sheet, open as before, but that setting is ignored: make the parts from a sheet stock item to count them in sheets.

## Cut layout

Press Cut layout... in the Cut List window to open the Cut Layout window. The Cut Layout window stays above the Cut List and closes with it. It shows the cut list as a diagram of every board and sheet, with the parts drawn to scale on each one, what to buy for every stock item, how much of the stock is waste (`Waste: N%`), and the parts that have no place under `Not placed`. Narrow boards are drawn wider than to scale so that part names can be read; lengths along the board and whole sheets are to scale. A board item sold in lengths says how many boards to buy and at what length; a board item with no lengths says the total length to buy; a sheet item lists each sheet size and how many to buy.

Boards are only crosscut: parts sit along the board's length, one after another. Sheets use edge-to-edge cuts: parts are packed into rectangles on the sheet and follow its grain; a panel's longer side counts as its grain direction. Parts that cannot be placed are listed with a reason: no stock item, thicker than its stock, only fits across the grain, no room after the edge trim, or bigger than its stock. The layout buys the least total length of board, and on equal totals the fewest boards. Boards of 12 ft or less are preferred: 14 and 16 ft ones are used when they save about a tenth or a part needs them, and longer ones only for parts that fit nothing shorter.

The Saw kerf and Edge trim boxes at the top of the window set the saw cut width and the amount trimmed from the edges before cutting. They are kept by the app, not in the model file, so they do not change the model's format. Enter a length and press Enter or click away to apply it.

Press Save as HTML... at the top of the Cut Layout window to save the layout as one self-contained HTML file. Open the file in a browser to make a paper copy, choosing landscape orientation. The page lists the same boards, sheets, parts, what to buy, waste, and parts not placed as the window, with each board and sheet drawn as a diagram, and it shows the saw kerf and edge trim used.
