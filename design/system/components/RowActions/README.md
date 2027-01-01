# RowActions

The actions of a line appear at its right end when it is the current line or under the pointer.

- Search in the field of this value, copy, filter by this value, and `More` with the rest. Edit is in `More`; `Enter` and a double click edit, too. `Edit record as JSON` is there only where `Edit` does something else. A deleted record has `Restore` in place of filter, and no search. The tooltip of the search names the field, `Search in colour`; on a whole record it is `Search`.
- They lie on `bg-float` with a border and without a shadow, since they belong to the line.
- They cover the end of the line, never its beginning.
- `Tab` from the records reaches them.
