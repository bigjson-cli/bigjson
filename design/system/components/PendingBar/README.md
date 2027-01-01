# PendingBar

The pending bar appears with the first change and stays until all are saved or discarded.

- It says how many changes are not on disk yet, and offers `Changes`, `Undo`, `Redo`, `Discard all` and `Save`.
- With several files in view it counts for all of them: `4 changes in 2 files`, or the name of the one file that has some. ` · 2 out of view` stands behind it when others have changes, too. The text is cut before a button is.
- `Save` is the only primary button on the page while the bar is there.
- While saving, a 2px line in `accent` at its top edge shows how far it is, and `Stop` takes the place of `Discard all`.
- For screen readers it says the number of changes when that is another one. Of a save it says the begin, and not each percent.
