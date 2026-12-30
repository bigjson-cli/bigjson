bigjson opens JSON files of any size in the browser, on your own computer, and lets you filter, read and edit them. The interface is quiet so that the data stands out: small text, thin lines, one accent, no decoration.

## The look

Warm greys, one orange accent, Poppins for the interface and Lora for sentences to be read. The owner chose it on 2026-12-29. Two themes have the same names and the same parts.

- **Dark** is made for work at night: the text is a soft white, keys are clay, strings are sand and numbers are amber. Nothing in it glares, and little of it is blue. The grounds are warm greys (red above green above blue), the bulk of the text stays between 7 and 11 : 1 on `bg`, and no colour of text is strongly saturated. A colour that is added keeps to that.
- **Light** has a paper ground in place of a full white.

Where the values come from:

| | Source |
|---|---|
| `#141413`, `#faf9f5`, `#b0aea5`, `#e8e6dc`, `#d97757`; Poppins for headings, Lora for text | Anthropic's published brand guidelines (`anthropics/skills`, `brand-guidelines`) |
| All other values | Derived from these for bigjson. They are not Anthropic's |

- The orange `#d97757` is the accent in the dark theme. On the light ground it reaches only 3.0 : 1, so the light theme has `#a84a2c`, the lightest step of it that can be read as text on every ground.
- Orange stands near red. Errors and loss are therefore a cooler red, and an action that loses data keeps its border and its words.
- The colours and fonts are a style only. The name, the logo and the drawings of Claude are not used.

## Principles

1. **The data comes first.** The records get the most room and nearly all of the colour. Around them there are greys, one orange, and red only for errors and loss.
2. **Dense, but in order.** 13px text and 22px lines. Room comes from alignment and hairlines, not from boxes and empty space.
3. **Nothing waits, nothing jumps.** Records show at once, counts climb beside them, and a line on the screen stays where it is.
4. **Say what is known.** `≈` before an estimate, `so far` while it counts, `…` until a number is there. Never a bare spinner.
5. **Built for the keyboard.** A new action has a key, or a place in a menu or a dialog that keys can reach.
6. **The file is safe.** Changes are pending until `Save`. What loses data asks first, and says what stays.

## Colour

Both themes have the same names, so a part is styled once. Never write a colour as a value; use a token.

- **Grounds** go from the records outwards: `bg` for the records, `bg-raised` for bars and panels, `bg-float` for layers. `bg-hover` and `bg-active` are states, not areas. `bg-input` is the inside of a field.
- **Text** has three steps: `text` for what is read first, `text-muted` for labels and facts, `text-faint` for numbers of lines, placeholders and estimates.
- **`accent`** is for the primary button, links, the mark of what is active, progress and focus. Not for headings, badges or decoration. Text on it is `accent-fg`.
- **`added`, `modified`, `deleted`** tell of pending changes and of nothing else. **`danger`** is for errors and loss, **`warn`** for what needs a look.
- **`syn-…`** colours belong to JSON and to the filter field, which speaks about the same things.
- **Borders:** `border` and `border-strong` are decoration. A field needs `border-field`, which can be seen by everybody.

A colour is never the only sign: `null` is in italics, a deleted record is struck through, a match has a line, a chosen stage is bold, an error has words.

## Type

Three families. Poppins and Lora are open (SIL Open Font License) and come with the program, so the page works without a network. The data font is that of the system.

- **Interface font** (`ui`, Poppins) for words of the product.
- **Text font** (`text`, Lora) for sentences to be read: the text of a question in a dialog, the line of the empty screen. Not for labels, lists or notes.
- **Data font** (`data`) for everything that comes from the file or is typed into a filter: records, paths, values, conditions. Ligatures are off, so `==` stays two characters.

13px is the usual size and 12px the small one. 11px is only for badges, types and headings of the sidebar. Weight is 400, and 600 for titles and for what is current; there is no other. Digits that change have one width (`tabular-nums`).

## Space, corners, lines

- Gaps and padding are 2, 4, 6, 8, 12 or 16px. `space-8` is the usual one.
- Corners grow with the thing: `radius-small` inside a control, `radius-control` for a control, `radius-float` for a layer. Bars and panels have none.
- Areas are parted by one hairline in `border`. Only layers have a shadow, and all have the same: `shadow-float`.
- No cards inside the page, no gradients, no pictures.

## States

| State | How it looks |
|---|---|
| Pointer on it | `bg-hover`; a button also gets `border-strong` |
| Pressed, chosen, current | `bg-active`; in a list also a 2px edge in `accent` |
| Focus from the keyboard | ring of 2px in `focus`, 1px outside; inside a list 2px inside |
| Cannot be used | opacity `disabled`, at its place, with a tooltip that says why |
| Wrong | border in `danger`, and words |
| On its way | the place is kept; a 2px line in `accent` shows how far it is |

## Motion

Layers fade in within 110 to 120ms. A row that was looked up flashes once in `accent-soft`, 900ms. Nothing slides, bounces or turns by itself. With reduced motion there is none at all.

## Words

Short, plain sentences in American English, with a capital only at the start. The name is `bigjson`, the reader is `you`.

- A button is a verb: `Export…`, `Discard all`. `…` means that a dialog follows.
- An error says what happened, why, and what to do: `Port 4200 is in use. Choose another with --port.`
- `cannot`, not `could not` or `failed to`. No `please`, no `sorry`, no exclamation mark.
- A question names the thing: `Discard all changes?` The button repeats the verb; the other one is `Cancel`.
- One sentence alone has no full stop.
- Numbers have commas and a unit: `1,204 records`, `41.3 MB`.

## Icons

One set of 22, 16px, one line of 1.5px with round ends, in the colour of the text beside them. See `Icons`. No emoji.
