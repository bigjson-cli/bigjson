# StageTree

A stage is a filter that was kept, so that the next filter looks only at its records.

- The tree in the sidebar shows every stage of the file, the trail in the filter bar only the way to the current one.
- The current stage has `bg-active` and is 600; in the tree it also has a 2px edge in `accent`.
- A stage without a name of its own shows its filter. The number of records stands at the right in `text-muted`, `…` until it is known.
- Each level of the tree is moved in by 14px.
