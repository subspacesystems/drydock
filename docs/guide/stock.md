# Stock

Stock is the lumber and sheet goods your parts are cut from. A model can hold a list of the stock items you buy, and each part can say which item it is made from. Sizes are shown in the model's own units, so change the units first if you prefer another system.

## The Stock window

Open the window with Tools > Stock. The table lists every item by name, with its type, sizes, grain, material and how many parts use it. Add Board... opens a form for a board item: give it a name, a nominal trade size, its thickness and width, and any standard lengths you can buy. A board with no lengths listed means any length. Add Sheet... opens a form for a sheet item: its thickness, sheet length and width. Both forms also set the grain direction and a default material, and every change you save is one undo step.

Pick a row to select an item. Edit... changes the selected item and Remove deletes it. Removing an item also clears "made from" on the parts that used it, and one undo brings both the item and those links back.

## Made from

In Entity Info, select exactly one group or component that is a solid. Its Made from row sets the stock item the part is cut from, and None clears it. The row is greyed for anything that isn't a solid, because only a finished solid can be cut from stock. The panel shows the current item by name.

The Cut List uses this link: it names the stock each part is made from and warns when a part is bigger than its item (see [cut-list](cut-list.md)). The stock's default material also fills in parts that have no material of their own.

## The Board tool

The Board tool makes a board of one of your stock items. Pick it with Tools > Board, the Board button in the Drawing toolbar, or the `W` key. A small Board window opens with a Stock dropdown that lists the board items in the model; the one you used last stays picked. If the model has no board stock, the window says so and points you to Tools > Stock.

To place a board, click its start point, then either click its end point or type a length and press Enter. The end point finds the same inferences the Line tool does (endpoints, midpoints, axis directions), and the status bar's measurement box shows the length as you move. A typed length goes from the start point towards the pointer. Esc drops the board you were placing. Each board is one undo step, and the new board is selected, ready for Entity Info.

The board's length runs along the line you drew, and its cross-section is the stock item's thickness and width. The board's start corner sits on the start point, and the width lies to the left of the line as seen along it. Which way is up for the thickness depends on where you started:

- If the start point is on a face, the board lies on that face: its thickness stands out of the face, towards you, and its width lies in the face. If the line points straight out of the face, the face can't decide, and the rule below is used instead.
- Otherwise the board lies flat: its thickness points up, along the blue axis, and its width is horizontal. A line that goes straight up or down makes a standing board whose thickness points along the red axis.

Boards with the same stock, length and cross-section share one definition, so they are copies of one component and show as one row, with a quantity, in the Cut List. Changing one of a set of boards later makes it a board of its own without touching the others.
