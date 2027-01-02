# Stock

Stock is the lumber and sheet goods your parts are cut from. A model can hold a list of the stock items you buy, and each part can say which item it is made from. Sizes are shown in the model's own units, so change the units first if you prefer another system.

## The Stock window

Open the window with Make > Stock. Browse the Library... at the top opens the Library on its
Stock section, where items can be added to the model. The table lists every item by name, with its type, sizes, grain, material and how many parts use it. Add Board... opens a form for a board item: give it a name, a nominal trade size, its thickness and width, and any standard lengths you can buy. A board with no lengths listed means any length. Add Sheet... opens a form for a sheet item: its thickness, sheet length and width. Both forms also set the grain direction and a default material, and every change you save is one undo step.

Pick a row to select an item. Edit... changes the selected item and Remove deletes it. Removing an item also clears "made from" on the parts that used it, and one undo brings both the item and those links back.

## Made from

In Entity Info, select exactly one group or component that is a solid. Its Made from row sets the stock item the part is cut from, and None clears it. The row is greyed for anything that isn't a solid, because only a finished solid can be cut from stock. The panel shows the current item by name.

The Cut List uses this link: it names the stock each part is made from and warns when a part is bigger than its item, and its materials list counts the parts made from a sheet item in sheets of that item (see [cut-list](cut-list.md)). The stock's default material also fills in parts that have no material of their own.

## The Board tool

The Board tool makes a board of one of your stock items. Pick it with Tools > Board, the Board button in the Drawing toolbar, or the `W` key. A small Board window opens with a Stock dropdown that lists the board items in the model; the one you used last stays picked. If the model has no board stock, the window says so and points you to Make > Stock. The window also has Flat and On edge choices for how the board lies; the one you picked stays picked between boards.

To place a board, click its start point, then either click its end point or type a length and press Enter. The end point finds the same inferences the Line tool does (endpoints, midpoints, axis directions), and the status bar's measurement box shows the length as you move. The first click's start and the end point both snap to the red, green and blue axes through the start point like the Line tool, showing its dotted guide, and the arrow keys lock to an axis while Shift locks the current direction; the locks end with the board. A typed length goes from the start point towards the pointer. Esc drops the board you were placing. Each board is one undo step, and the new board is selected, ready for Entity Info.

The board's length runs along the line you drew, and its cross-section is the stock item's thickness and width. The board's start corner sits on the start point. With Flat, the default, the width lies to the left of the line as seen along it, and which way is up for the thickness depends on where you started:

- If the start point is on a face, the board lies on that face: its thickness stands out of the face, towards you, and its width lies in the face. If the line points straight out of the face, the face can't decide, and the rule below is used instead.
- Otherwise the board lies flat: its thickness points up, along the blue axis, and its width is horizontal. A line that goes straight up or down makes a standing board whose thickness points along the red axis.

With On edge, the width takes the place the thickness has in Flat and the thickness takes the place of the width: on the ground the width stands up and the thickness extends to the right of the line; on a face the width stands out of the face and the thickness lies in it.

Boards with the same stock, length and cross-section share one definition, so they are copies of one component and show as one row, with a quantity, in the Cut List. Changing one of a set of boards later makes it a board of its own without touching the others.

## Trim profiles

A stock item from the library can carry a profile, its cross-section. Trim boards of it are that outline drawn along the line, miter and bevel cuts included. Rip width and Planed thickness are off for trim, and the Stock form's Thickness and Width are fixed. There is no profile editor, and the Board tool's preview is the bounding box.

## The Panel tool

The Panel tool turns a rectangle into a panel of a sheet stock item. Pick it with Tools > Panel, the Panel button in the Drawing toolbar, or `Shift+W`. A small Panel window opens with a Sheet dropdown that lists the sheet items in the model; the one you used last stays picked. If the model has no sheet stock, the window says so and points you to Make > Stock.

Draw the rectangle as you would with the Rectangle tool: click one corner and the opposite corner, or click the first corner and type two lengths separated by a comma, such as `600,400`, and press Enter. The first length goes along the first drawing direction of the plane, the second along the other, and the pointer decides which way each one runs. The rectangle lies in the plane under your first click: the face you click on, or the ground. Esc drops the panel you were placing.

The panel's thickness is the sheet's, and it grows along the plane's normal: out of the face towards you when you draw on a face, and up when you draw on the ground. The panel's length is the rectangle's longer side, because the grain of a sheet runs along its length. Its width is the shorter side.

A panel can't be bigger than the sheet. If the rectangle's longer side is over the sheet's length, or its shorter side over the sheet's width, nothing is placed and the status bar says it is bigger than the sheet; the first corner stays, so you can click another opposite corner. A typed size over the sheet is refused the same way.

Each panel is one undo step, and the new panel is selected, ready for Entity Info. Panels with the same sheet, length and width share one definition, so they show as one row, with a quantity, in the Cut List.

## Editing a board or panel

Select one board or panel and open Entity Info. A board shows its Stock item, its Length, its Rip width and its Planed thickness, and a miter and a bevel for each end. A panel shows its Stock item, its Length and its Width. The Stock dropdown lists the board items for a board and the sheet items for a panel, so picking a different item changes what the part is cut from.

A blank Rip width or Planed thickness means the stock item's full width or thickness, so a board starts out blank in both fields. Neither can be larger than the stock item, and a panel can't be longer or wider than its sheet. A part that was stretched by hand shows its real size in these fields, and typing a size there gives the part that size. Lengths are read in the model's units; you can also type a unit, such as `2 m`.

Each accepted change is one undo step, and the board or panel is regenerated at the same place. Boards or panels with the same values still share one definition, so changing one of a set that matches another joins the two. If a value is wrong, the message appears under the fields and nothing changes until the values are valid. Escape puts every field back as it was.

The first time a geometry tool is used inside a board or panel, it asks "Make this board freeform? It keeps its stock but loses its parameters." Extrude, Offset, Move, Follow Me and the Eraser ask when you click the part, and Delete asks when something is selected inside it. Scale and Flip inside a board or panel ask first like the other geometry tools: Scale asks when a click would grab the box's handle, and Flip asks before flipping the selection. Choose Make Freeform to turn the part into an ordinary component that keeps its stock and then let the tool go ahead, or Cancel to leave it as a board or panel and drop the action. Turning it freeform affects every copy of the same definition, because they are all the same component. Make > Grow by Clearance and Shrink by Clearance ask too, when a selected part is a board or panel, once for the whole selection, and Cancel changes nothing.

## Resizing with the Scale tool

Select one board or panel and choose the Scale tool. Instead of the box, a board shows a handle at each end of its length, and a panel also shows a handle at each end of its width. Drag a handle to change the stored length or width; the other end stays where it is. While you drag, the end snaps to corners, midpoints, intersections and edges, and the measurement box shows how much longer or shorter the part will be and its new size.

Type a length and press `Enter` to add or take off that amount instead of using the pointer; for example type `1.5` to add an inch and a half, or a negative number to go the other way. With `Ctrl` the part resizes about its centre, so both ends move and the amount you type is the total change. A panel can't be longer or wider than its sheet.

Select several boards or panels and the Scale tool shows a handle on each side where all their ends line up. Dragging a handle or typing an amount changes each part by the same amount, and the other ends stay where they are. If the ends don't line up, or something else is selected too, you get the usual box.

Entity Info and the Cut List follow the stored resize, so the new size is the same everywhere.

When the Scale tool shows the box instead, scaling it gives the selected boards their new length and panels their new length and width, so Entity Info and the Cut List follow too; end cuts keep their angle. Scaling across a board's width, or through the thickness of a board or panel, stretches the part as before and leaves its stored values. A board at an angle to the box leans with it, with its stored length now its long edge. If a panel would outgrow its sheet, or a board be too short for its cuts, nothing is scaled and the status bar says why. Lines you drew on a board go when it gets a new length. Boards or panels inside a selected group are stretched with the group as a whole and keep their stored values; open the group to scale them there.
