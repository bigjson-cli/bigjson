# Drawer

A drawer holds a list that is worked through beside the records: the changes, the indexes, later the schema.

- 380px at the right edge, on `bg-raised` with a border and no shadow. Header and footer are 44px high.
- When the window is 1200px or wider the records move aside; below that it lies over them.
- Only one drawer is open. `Esc` closes it when the focus is inside.
- In `Changes` each entry shows the value before (edge in `deleted`, struck through) and after (edge in `added`). The title goes to the record; the arrow takes this one change back.
