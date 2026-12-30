# Keyboard and access

## Contrast

- Text has at least 4.5 : 1 on every ground it stands on, in both themes. That holds for `text-faint` and every `syn-…` colour too.
- Borders of fields, the focus ring, icons and the thumb of the scrollbar have at least 3 : 1.
- `border` and `border-strong` have less. They part areas and are never the only sign of a control.
- On `accent-soft` inside a layer, use `text` or `text-muted`.

## Focus

- The ring is 2px in `focus`, 1px outside of the thing; inside lists and rows 2px inside, so that it is not cut.
- It shows for the keyboard, not for the pointer. A field shows its focus always, by its border.
- A layer that opens takes the focus. When it closes, the focus goes back to where it came from.
- `Esc` closes the topmost layer, one at a time.

## Keys that hold everywhere

| Key | What it does |
|---|---|
| `/` | To the filter |
| `G` | Go to a record |
| `?` | All shortcuts |
| `Ctrl O` | Open files |
| `Ctrl S` | Save |
| `Ctrl Z`, `Ctrl Shift Z` | Undo, redo |
| `Backspace` | Back to the parent list |

On a Mac `⌘` stands for `Ctrl`. A single letter does nothing while text is typed. A new key goes into the list of shortcuts in the same change.

## Screen readers

- A button with only an icon has the same words as label and as tooltip.
- What changes by itself is told through one quiet status line: the end of a count, not each step. A save tells its begin and its end.
- What a key has done is told too, also when what shows it goes away: `Undo is done, nothing is pending`.
- Errors that stop an action are told at once.
- The marks in the gutter have labels: `Changed`, `New record`, `Deleted`.

## Without colour and without motion

- With the colours of the system (forced colours) the marks in the gutter keep theirs, and old rows turn grey.
- With reduced motion nothing fades or flashes; a row that was looked up keeps its ground instead.
