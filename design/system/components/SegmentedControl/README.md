# SegmentedControl

A segmented control chooses one of a few values that all stay in sight.

- Two to four parts. More than four: a menu.
- The chosen part has `bg-active` and `text`; the others `text-muted`. No accent: the accent is for actions and positions.
- Each part is a button with `aria-pressed`; the group has a name.
- Parts have `radius-small` inside a frame with `radius-control`.
