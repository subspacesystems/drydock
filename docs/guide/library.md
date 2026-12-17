# Library

The Library window brings ready-made items into your model. Open it from **Tools > Library**.
It has three kinds of item, one per tab: Components are whole ready-made models, Materials are
colors and textures, and Stock is the boards and sheets your parts are cut from. The items come
from the official library, which is run by Drydock's publisher. You can browse it by category or
search it by name.

## Searching

Type what you are looking for in the **Search** field and press Enter or click the **Search**
button. The rows on the right show the matching titles and their tags. On the left is the list of
categories; click one to see only the items in it, or click All to see everything again. The
count beside each category tells you how many items it holds, including the ones in the smaller
categories below it. Switching between the Components, Materials and Stock tabs starts a new
search of that kind and keeps the text you typed. While a search or a fetch is running the window
shows a small spinner so you know it is still working. Each item shows a small thumbnail when it
has one; a grey square stands in while the thumbnail loads or when there is none, and thumbnails
you have seen before also show without a network.

## Putting items in your model

Click a row to select it, then use the buttons below the lists. For a component, click **Insert**;
Drydock copies it into the model and starts placing it, just as it does after any component
import. For a material, click **Apply** to paint your current selection with it or **Add to Model**
to keep it for later without painting anything. For a stock item, click **Add to Model** to put it
in the model's stock list. Items are copied into the model, so the saved file opens correctly on
another computer even when the library is not reachable.

## Adding several items at once

To add more than one item, choose them first. Click an item, then hold **Ctrl** (Cmd on macOS)
and click others to add or remove them one by one, or hold **Shift** and click to choose
everything between the last item you clicked and this one. **Select all** chooses every item in
the results, which is a whole category when you have clicked a category and left the search box
empty; **Select none** clears the choice. With more than one item chosen, the details pane says
how many are selected and offers one button, **Add N to Model**.

All of them are fetched in the background; the window shows how far it is ("Adding 3 of 7...")
and a **Cancel** button that stops after the item being fetched. Components go into the model's
Components panel without being placed, so nothing sticks to your pointer; materials and stock
items are added as with the single **Add to Model**. Everything that arrived goes in as one
step, so a single Undo takes it all back out again. An item already in your model from the same
library is skipped, not added a second time, and one that can't be fetched is named in the
message under the results while the others still go in.

## Offline

The Library keeps what it has seen in a local cache on this computer. When there is no network,
the window shows the stored results and says that it is offline, so you can still find and insert
items you used before. If nothing for the search is stored yet, it tells you that too. The
buttons keep working for anything cached, so you are never stuck when the connection drops.
