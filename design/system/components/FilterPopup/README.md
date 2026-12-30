# FilterPopup

The filter opens as a popup, with more room to read and edit it. It was approved in a working preview and is not built yet; its rules are in the design documents of the filter popup and of the simple view.

- `Code` and `Tree` show the same draft. `Code` has one test in each line. `Tree` has levels of `and` and `or`, and one field, one comparison and one value in each row.
- A row stays on one line, also in a narrow window. Only for a finger it has two.
- Lines in `border-strong` join the rows of a level. The chosen word of a level has the accent.
- At the right are `Suggested`, `Recent` and `Syntax`, 320px wide. The strip of suggestions outside goes away with it. At 720px and less they stand below the editor.
- The foot says how the draft stands. Nothing changes in the records before `Apply`.
- In Release 2 the export window holds the same editor, without `Apply`, and with the fields that are written.
