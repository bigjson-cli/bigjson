# ChangedRows

A record with a pending change is marked in the gutter, not in the text.

| Change | Bar in the gutter | Also |
|---|---|---|
| Changed | `modified` | |
| New | `added` | `new` in place of a number |
| Deleted | `deleted` | struck through, in `text-muted` |

- The bar is 3px wide at the left edge and has a label for screen readers, so the colour is never the only sign.
- A deleted record keeps its place until the file is saved, with `Restore` among its actions.
- The value that an action is about has a 1px outline in `accent`.
