# Button

A button does something at once, or opens a dialog that does it.

## When to use which

- **Quiet** is the usual one. A bar can hold several.
- **Primary** is what the place is for: `Save`, `Export`, `Open`. At most one in a bar, a dialog or a drawer.
- **Destructive** loses data: `Discard all`, `Delete`. It has the border and the text in `danger`, never a red ground. It asks first, in a dialog.

## Sizes

`control` (26px) everywhere; `control-filter` (28px) beside the filter field; padding `space-8`; corner `radius-control`. An icon inside is `icon-small`.

## Words

A verb, with its noun when it is not clear. `…` when a dialog follows. No full stop. Never `OK` or `Yes`. A shortcut stands behind the word in `text-faint`, in a primary button in the colour of the word.

## Do and do not

- Do keep a button that cannot be used now at its place, with `disabled` opacity and a tooltip that says why.
- Do not put two primary buttons side by side.
- Do not change the word of a button while it works. Say what goes on beside it.
