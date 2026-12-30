# Layout

## The window

| Part | Size | Token |
|---|---|---|
| Top bar | 40px high | `top-bar` |
| Sidebar | 252px wide | `sidebar` |
| Filter bar | 44px high, more with a trail or an error | `filter-bar` |
| Strip of suggestions | 34px high, folded 22px | `suggestion-strip` |
| View bar | 32px high | `view-bar` |
| Records | the rest, in lines of 22px | `line` |
| Pending bar | 36px high, only with changes | `pending-bar` |
| Status bar | 26px high | `status-bar` |
| Drawer | 380px wide, over or beside the records | `drawer` |

The window itself never scrolls. The records, the list of files, the stages and the fields scroll on their own.

## When the window is narrower

| Below | What changes |
|---|---|
| 1200px | A drawer lies over the records instead of moving them |
| 1100px | The top bar leaves out the folder |
| 900px | The sidebar lies over the page and is closed at first; the session button shows only its icon |
| 600px | Cards have one column; the pending bar takes two lines; the status bar leaves out the facts of the file while a filter counts |
| 480px | The filter takes two lines; the bars lose their lines and shortcuts |

Everything can be used down to a width of 380px.

## What lies above what

From the page upwards: row actions and inline field (4, 5), drawer (`layer-drawer`), sidebar over the page (`layer-sidebar`), menu and card (`layer-popover`), banner of a lost connection (`layer-connection`), drop area (`layer-drop`), toast (`layer-toast`). A dialog is modal and lies above all but none of them opens over it.

## Heights of controls

26px is the usual height. Beside the filter field and in dialogs it is 28px, in the view bar and inside a field 24px, for chips and parts of the trail 22px. Do not add another.
