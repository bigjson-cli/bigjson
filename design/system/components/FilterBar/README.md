# FilterBar

The filter bar holds the one field that the page is for, and what can be done with the records it finds.

- **At rest** the placeholder shows a real filter.
- **While typing** the words take the colours of the data: fields as keys, texts as strings, numbers as numbers. `Enter to apply` stands in the field until the draft is applied.
- **Counting:** the field says how many so far, a 2px line in `accent` below the bar how far it is. The first records show at once; the page never waits for the end.
- **Not understood:** the border turns to `danger`, a wavy line marks the place, and one line below says what is wrong and at which column. The records stay as they were.
- `Bulk edit` cannot be used without a filter, and its tooltip says so.
