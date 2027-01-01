# Library

The Library window brings ready-made items into your model. Open it from **File > Library**, press `Ctrl+Shift+L` (`⌘⇧L` on a Mac), or click the Library button at the end of the Camera toolbar.
The Materials, Components and Stock windows each have a Browse the Library... button that opens it on the matching tab.
It has three kinds of item, one per tab: Components are whole ready-made models, Materials are
colors and textures, and Stock is the boards and sheets your parts are cut from; trim items come
with their profile. The items come from the official library, which is run by Drydock's
publisher. You can browse it by category or search it by name.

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
any component import. Some components arrive with a finish; click the component with the paint
bucket to change it. You can also double-click a component card to do the same thing. For a
material, click **Apply** to paint your current selection with it or **Add to Model** to keep it
for later without painting anything. For a stock item, click **Add to Model** to put it in the
model's stock list. Items are copied into the model, so the saved file opens correctly on another
computer even when the library is not reachable.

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

## Signed items

The official library signs every version of every item it publishes. Drydock checks that
signature before it adds anything to your model, and again whenever it reads an item from its
cache. If an item has no signature, is signed with a key this version of Drydock does not know,
or its signature does not match, the item is refused and the window says why. Searching,
thumbnails and descriptions work regardless.

Items stored by an earlier version of Drydock have to be fetched once while online before they
work offline again.

## Offline

The Library keeps what it has seen in a local cache on this computer. When there is no network,
the window shows the stored results in the results pane and says that it is offline, so you can
still find and insert items you used before. If nothing for the search is stored yet, it tells
you that too. The buttons keep working for items that are stored and pass the signature check,
so you are never stuck when the connection drops.
