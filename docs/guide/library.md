# Library

The Library window brings ready-made items into your model. Open it from **Tools > Library**.
It has three kinds of item, one per tab: Components are whole ready-made models, Materials are
colors and textures, and Stock is the boards and sheets your parts are cut from. The items come
from the official library, which is run by Drydock's publisher. You can browse it by category or
search it by name.

The window reads from left to right in three panes. **Categories** lists the categories for the
current tab, with a count beside each one and All at the top. **Details** shows the item you have
selected and the buttons that act on it. Between them, the results pane holds the matching items
as cards, under a header that says what is listed and how many items were found, such as
`All components: 5 items` or `Search "oak": 1 item`.

## Searching

Type what you are looking for in the **Search** field and press Enter or click the **Search**
button. The header over the results names the tab, the chosen category, the search text and the
number of matches. The cards below it each show a square thumbnail with the item's title under
it. A grey square stands in while the thumbnail loads or when the item has none; thumbnails you
have seen before also show without a network. Click a category to see only the items in it, or
click All to see everything again. The count beside each category tells you how many items it
holds, including the ones in the smaller categories below it. Switching between the Components,
Materials and Stock tabs starts a new search of that kind and keeps the text you typed. While a
search or a fetch is running the window shows a small spinner so you know it is still working.

## Putting items in your model

Click a card to select it; the Details pane then shows its title, picture and tags, and once the
details arrive, its description and values. For a component, those values are just its
description. For a material, the details show the texture size (or that it has no texture), the
species, the cut and the finish. For a stock item, they show the nominal size, the thickness,
the width of a board or the size of a sheet, the available lengths and the grain direction.

Use the buttons at the bottom of the Details pane to act on the selected item. For a component,
click **Insert**; Drydock copies it into the model and starts placing it, just as it does after
any component import. You can also double-click a component card to do the same thing. For a
material, click **Apply** to paint your current selection with it or **Add to Model** to keep it
for later without painting anything. For a stock item, click **Add to Model** to put it in the
model's stock list. Items are copied into the model, so the saved file opens correctly on another
computer even when the library is not reachable.

## Offline

The Library keeps what it has seen in a local cache on this computer. When there is no network,
the window shows the stored results in the results pane and says that it is offline, so you can
still find and insert items you used before. If nothing for the search is stored yet, it tells
you that too. The buttons keep working for anything cached, so you are never stuck when the
connection drops.
