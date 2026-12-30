# DataRows

A record is one line until it is expanded; then it has one line for each value.

- Each line is 22px (`line`), in the data font at 13px. Ligatures are off.
- The gutter holds the number of the record and the arrow, in `text-faint`. The number of the current line is in `text`.
- **Collapsed:** the whole record on one line, faded over the last 56px. **Expanded:** two characters for each level, with a hairline in `border` for each. A collapsed value shows `{…}` or `[…]` and how much it holds.
- **A long text** ends at the edge of the view. Behind it, never cut: how much is missing (`… +100 B`, in `text-faint`) and the link `Show more`, or `Copy value`. With `Wrap long lines` they stand after the text. A line stays one line.
- The five kinds of values have five colours (`syn-string`, `syn-number`, `syn-bool`, `syn-null`, and `syn-key` for keys); brackets are quieter (`syn-punct`). `null` is also in italics.
- The row under the pointer has a light `bg-hover`, the current one the full `bg-hover`. A row that was looked up has `accent-soft`.
- The file is shown as it is: same order, same spelling of numbers and texts.
