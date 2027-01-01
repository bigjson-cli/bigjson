# Drawer

A drawer holds a list that is worked through beside the records: the changes, the indexes, later the schema.

- 380px at the right edge, on `bg-raised` with a border and no shadow. Header and footer are 44px high.
- When the window is 1200px or wider the records move aside; below that it lies over them.
- Only one drawer is open. `Esc` closes it when the focus is inside.
- In `Changes` each entry shows the value before (edge in `deleted`, struck through) and after (edge in `added`). The title goes to the record; the arrow takes this one change back.
- With several files in view the changes of each file stand below its name: in `text`, 600 and 13px, as it is written and cut with `…`, with the full path as its tooltip. Their number stands at the right in `text-muted`. The name stays at the top while its changes scroll. The last line, in `text-muted` and 12px, tells of changes in files that are out of view.
