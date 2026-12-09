# Stock

Stock is the lumber and sheet goods your parts are cut from. A model can hold a list of the stock items you buy, and each part can say which item it is made from. Sizes are shown in the model's own units, so change the units first if you prefer another system.

## The Stock window

Open the window with Tools > Stock. The table lists every item by name, with its type, sizes, grain, material and how many parts use it. Add Board... opens a form for a board item: give it a name, a nominal trade size, its thickness and width, and any standard lengths you can buy. A board with no lengths listed means any length. Add Sheet... opens a form for a sheet item: its thickness, sheet length and width. Both forms also set the grain direction and a default material, and every change you save is one undo step.

Pick a row to select an item. Edit... changes the selected item and Remove deletes it. Removing an item also clears "made from" on the parts that used it, and one undo brings both the item and those links back.

## Made from

In Entity Info, select exactly one group or component that is a solid. Its Made from row sets the stock item the part is cut from, and None clears it. The row is greyed for anything that isn't a solid, because only a finished solid can be cut from stock. The panel shows the current item by name.

The Cut List uses this link: it names the stock each part is made from and warns when a part is bigger than its item (see [cut-list](cut-list.md)). The stock's default material also fills in parts that have no material of their own.
