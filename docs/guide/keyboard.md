# Keys and screen readers

[Open files](files.md) · [filters](filter.md) · [edit and save](edit.md)

The key `?`, or the button **Keyboard shortcuts** in the top bar, lists the keys in the page. A letter or a sign does nothing while you type in a field. On a Mac, ⌘ stands where this page says Ctrl, and ⇧ stands for Shift in the keys with ⌘.

## Search and filter

| Key | What it does |
|---|---|
| `/` | Go to the search |
| `Enter` | In the search: go to the records |
| `Esc`, `Backspace` | In the empty search: search everywhere again, and not one field |
| `F` | Open the filter |
| `Ctrl Enter` | In the filter popup: apply the filter |
| `Tab` | Accept a completion |
| `↓`, `Ctrl Space` | Open completion |
| `↑ ↓ Enter` | Move in the completion list, accept |

## Move

| Key | What it does |
|---|---|
| `↑ ↓` | Previous, next line |
| `. ,` | Next, previous value of a closed record |
| `Space` | Page down, with Shift up |
| `PgUp PgDn` | Page up, down |
| `Home End` | First, last record |
| `G` | Go to a record or a percentage |
| `Backspace` | Back to the list that holds this one |

## Collapse and expand

| Key | What it does |
|---|---|
| `→ ←` | Expand, collapse |
| `Shift →` | Expand a record fully |
| `Alt click`, `⌥ click` | The same with the mouse |

With the mouse, a click on a line that has an arrow expands it, or collapses it when it is expanded. A click on a value of a closed record expands the record and goes to the line of that value, when it is on the screen. A click on a line without an arrow makes it the current one. Selecting text with the mouse expands nothing, and neither does the click that ends a selection.

In a long list the first line can be far above the screen. Move the mouse to the vertical line at the left of the values: it gets stronger, and an arrow stands on it. A click on that arrow collapses the list, the object or the record that the line belongs to.

## Edit

| Key | What it does |
|---|---|
| `Enter` | Edit the current value |
| `Double-click` | Edit a value; in a closed record this expands the record, too |
| `Enter` | In the field of a value: apply it |
| `Esc` | In the field of a value: leave it as it was |
| `Ctrl Enter` | In the JSON editor: apply the record |
| `Esc` | In the JSON editor: leave the record as it was |
| `Ctrl Z` | Undo |
| `Ctrl Shift Z`, `Ctrl Y` | Redo |
| `Ctrl S` | Save |

While several files are shown, there is no editing: show one file to edit its records.

## General

| Key | What it does |
|---|---|
| `Ctrl O` | Open files |
| `Ctrl Enter` | In the export dialog: export |
| `Shift S` | All sessions |
| `I` | Indexes of the list on screen |
| `?` | This list |
| `Shift click`, `Shift Enter` | On a filter in a list: add it with `and` |
| `Esc` | Close a menu, a dialog or a card |
| `↑ ↓ Home End` | Move in a menu or the list of files |
| `→ ←` | Into the card of a field and back |

## In the list of files

↑ and ↓ move along the names or along the boxes. Enter or Space on a name shows only that file. Space on a box adds the file to the files in view or removes it from them, and Ctrl A (⌘ A on a Mac) puts all files in view. With one open file there is no box, and Ctrl A does nothing.

## In the filter popup

Ctrl Z and Ctrl Shift Z undo and redo what you did in the popup, not the changes of your file. In the box of a `Tree` line, Enter applies the filter.

## What a screen reader is told

- The count of a search is said when it is complete, not at each step.
- The popup is a dialog with the name **Filter**. `Code` and `Tree` are tabs, and so are **Suggested**, **Recent** and **Syntax**. The line that says how the filter stands is announced when it changes.
- The buttons of a line in `Tree` say what they act on, such as `Remove the filter on level`.
- A line with a change says `new record`, `deleted` or `changed`, and a record that was changed and no longer matches says so.
- After **Undo** and **Redo** it says that the step is done.

## What was tried

The keys, the names and the contrast are checked by automated tests in Chromium. Firefox, Safari and a screen reader in use by a person were not tried.
