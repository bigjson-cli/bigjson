# bigjson UI reference: what the approved preview does

Since 2026-12-29 the look (colors, fonts, sizes, radii) comes from the [design system](https://claude.ai/artifact/PyHhyjR1LNxfrgBbT8yS8q) and the [screens](https://claude.ai/artifact/BkpAq8uHuNcy2LQ3dNJ2pE). Both are the owner's and may ask for a sign-in. The same design is in the repository, in [`design/`](../../../design/README.md), and is always up to date. `web/src/styles/tokens.css` holds the values. The mock-up stays the reference for layout and behavior.

Date: 2026-12-23. Source: `design/mockup/` (`index.html`, `css/`, the non-test modules in `js/`).

This document describes the preview as built. It is for the people who port it to TypeScript and the people who test the port. The words are those of the product, from the catalogue in `crates/bigjson-text/texts/`; the preview still has some older ones. Data in the preview is simulated; section 12 lists what must not be ported as product behavior. `(not confirmed)` marks a behavior that depends on the browser and was not settled by reading the code. **[product]** marks what the preview does not have and the product adds.

Run: `node design/mockup/serve.mjs`, then open `http://localhost:4173`. Tests: `npm test` in `design/mockup` (222 tests pass).

Contents: 1 Layout · 2 Tokens · 3 Controls · 4 Data view · 5 Filter bar · 6 Schema check · 7 Editing · 8 Files · 9 Status bar · 10 Keyboard · 11 Wording · 12 Simulation · 13 Accessibility · 14 Modules · 15 Sessions · 16 Indexes · 17 Storage · 18 Keyboard, narrow windows, wording and roles of 15 to 17 · 19 Export with a query · 20 Stages · 21 Editing in the product · 23 The simple view. Section 23 replaces parts of the earlier ones.

---

## 1. Layout

The page is a grid of three rows: top bar 40px, main area (the rest), status bar 26px. The page itself never scrolls. The browser tab title is `bigjson · preview`.

| Region | Size and position | Notes |
|---|---|---|
| Top bar | 40px high, padding 0 8px, gap 8px, raised background, bottom border | Sidebar toggle, wordmark, divider, folder + file name, format badge, spacer, `Open…`, help, theme |
| Main area | Columns: sidebar 252px, content the rest | With the sidebar closed: one column |
| Sidebar | 252px, raised background, right border | Files head 34px; file rows 42px each; drop hint (dashed box, margin 8px 12px 4px); Fields head 34px with top border and 8px margin above; field search 26px; field list takes the rest and scrolls; field rows 24px |
| Content | Column: filter bar, suggestion strip, view bar, data view, pending bar | |
| Filter bar | Min height 44px, padding 7px 8px, raised background | One row, controls 28px high: mode switch, query box (fills) or schema bar, `Bulk edit`. Error line below the row, 12px, left margin 146px. A 2px accent progress line runs along the bottom edge while counting |
| Suggestion strip | 34px; 22px when collapsed | Label, chips (scroll sideways, no scrollbar, right 32px fade out), collapse button |
| View bar | 32px, 12px text | Breadcrumb, spacer, collapse all, expand all, depth buttons, divider, `Colors`, `Wrap` |
| Data view | Fills the rest, clips its content | Rows end 14px from the right edge; the scrollbar is in that strip |
| Gutter | Width: (digits × 1ch) + 38px; padding right 6px | `digits` = the larger of 3 and the length of the formatted record total (commas counted). Holds change bar (3px, left edge), dot of a record that does not fit (6px, at left 7px, top 8px), record number, expand arrow (18px wide) |
| Scrollbar | 14px wide track with a left border | Thumb inset 2px each side, radius 4px, at least 28px high. Density canvas 3px wide at the right edge |
| Pending bar | 36px, top border, raised background | Hidden when nothing is pending. 2px progress line on its top edge while saving |
| Status bar | 26px, 12px muted text, no wrapping, overflow hidden | Section 9 |
| Empty state | Replaces the content when no file is open | Centered dashed box, padding 48px 64px, radius 8px, gap 12px |
| Drawer | 380px (never more than 100%), absolute at the right of the main area, above the content | Header 44px, body padding 8px and scrolls, optional footer 44px |
| Popovers and menus | Fixed; radius 8px; padding 6px; max width viewport − 16px; max height the smaller of 560px and viewport − 16px | 4px from their anchor, 8px from window edges; flip above the anchor when there is no room below |
| Menus | Min width 200px; items min 26px high | |
| Completion list | 420px wide, max height 222px, rows 26px | 5px below the input, lined up with the word at the caret |
| Popover widths | Recent filters 420px; filter syntax 680px (2 columns); all suggestions 640px (2 columns); Go to 280px; field card 300px | |
| Dialogs | 480px (`wide` and file browser 560px), max width the smaller of 560px and viewport − 32px, max height viewport − 64px | Modal, backdrop black 40% |
| Open-files dialog body | Box 300px high, columns 150px (Recent) and rest | |
| Bulk preview | Max height 260px, scrolls | |
| Toast | Fixed, bottom 40px, centered, above everything | One at a time, 3.5s |
| Drop overlay | Covers the window, dashed accent frame inset 12px | Does not take pointer events |

Stacking order (low to high): data notes (2), scrollbar (3), row actions (4), inline-edit note (5), drawer (15), narrow sidebar (20), popovers (40), drop overlay (60), toast (70). Dialogs are native modal dialogs.

### Width breakpoints

| Window width | Change |
|---|---|
| 1200px and more | An open drawer pushes the content left by 380px (the content narrows; nothing is covered) |
| Under 1200px | The drawer covers the right of the content |
| 1100px and less | The folder part of the file path in the top bar is hidden |
| 900px and less | The sidebar overlays the data (252px, shadow) instead of taking a column. It starts closed. Opening a file from the list closes it |
| Crossing 900px | The sidebar closes on getting narrow and opens on getting wide, whatever it was before |

With no file open, these are hidden: top-bar file name and badge, filter bar, suggestion strip, view bar, data view, pending bar, status bar groups, field list, Fields head and field search. The sidebar keeps the Files head and the drop hint. The status bar keeps only `Preview · sample data`.

---

## 2. Design tokens

The theme is `data-theme="dark"` or `"light"` on the root element. On load: the stored choice (`localStorage` key `bigjson-theme`), else `light` if the system prefers light, else `dark`. It is set before the first paint.

The values are in `web/src/styles/tokens.css`, which has both themes. A change of the look is made in the design first, then in `tokens.css`.

| Tokens | What they are for |
|---|---|
| `--bg*` | backgrounds: the page, raised bars, floating boxes, a hovered and an active row, fields |
| `--border*` | lines between parts, stronger lines, and the edge of a field |
| `--text*` | words: normal, muted and faint |
| `--accent*`, `--focus` | the accent, its hover, the words on it, its soft tint, and the focus outline |
| `--syn-*` | the colors of keys and values in data |
| `--added`, `--modified`, `--deleted` | the marks of pending changes |
| `--danger`, `--warn` | errors and warnings |
| `--mark-*` | found text and its line |
| `--shadow-float`, `--scroll-thumb*` | the shadow of floating boxes, and the thumb of the scrollbar |
| `--font-*` | the fonts of the interface, of sentences to be read, and of data |

**[product]** The colors in use, from `web/src/styles/tokens.css`. They differ from the preview's where those do not reach the contrast that section 13 asks for.

| Token | What it is for | Dark | Light |
|---|---|---|---|
| `--bg` | the page and the records | `#141413` | `#faf9f5` |
| `--bg-raised` | bars, the sidebar, dialogs | `#1c1b19` | `#f3f1ea` |
| `--bg-float` | popovers and menus | `#22201d` | `#ffffff` |
| `--bg-hover` | a row under the pointer, the current line | `#282622` | `#efede4` |
| `--bg-active` | an active row, a pressed segment | `#2d2b27` | `#e8e6dc` |
| `--bg-input` | inside of a field | `#0f0f0e` | `#ffffff` |
| `--border` | lines between parts | `#302e2a` | `#e8e6dc` |
| `--border-strong` | stronger lines | `#4a4842` | `#cbc8bb` |
| `--border-field` | the edge of a field | `#74726a` | `#85837a` |
| `--text` | words | `#e9e5da` | `#141413` |
| `--text-muted` | muted words | `#b0aea5` | `#5a5850` |
| `--text-faint` | faint words | `#9c9a90` | `#605e56` |
| `--accent` | the accent | `#d97757` | `#a84a2c` |
| `--accent-hover` | the accent under the pointer | `#e08b6e` | `#903e24` |
| `--accent-fg` | words on the accent | `#141413` | `#ffffff` |
| `--accent-soft` | the tint of a chosen row | `rgba(217, 119, 87, 0.14)` | `rgba(217, 119, 87, 0.16)` |
| `--focus` | the focus outline | `#d97757` | `#a84a2c` |
| `--syn-key` | keys | `#cb9783` | `#2b5f93` |
| `--syn-string` | texts | `#cfc1a5` | `#506437` |
| `--syn-number` | numbers | `#d0a865` | `#7d5600` |
| `--syn-bool` | `true`, `false` | `#bd99c3` | `#82458c` |
| `--syn-null` | `null` | `#9c9a90` | `#605e56` |
| `--syn-punct` | brackets, commas | `#9c9a90` | `#605e56` |
| `--added` | a new record | `#7ba65c` | `#4b6b2a` |
| `--modified` | a changed value | `#d0a850` | `#805800` |
| `--deleted` | a deleted record | `#e4777e` | `#b3123f` |
| `--danger` | errors | `#e4777e` | `#b3123f` |
| `--warn` | warnings | `#d0a850` | `#805800` |
| `--mark-bg` | found text | `rgba(240, 200, 110, 0.22)` | `#fdeebb` |
| `--mark-line` | the line of found text | `rgba(240, 200, 110, 0.5)` | `#dcb43c` |
| `--scroll-thumb` | the thumb of the scrollbar | `rgba(176, 174, 165, 0.55)` | `rgba(90, 88, 80, 0.7)` |
| `--scroll-thumb-hover` | the same under the pointer | `rgba(176, 174, 165, 0.75)` | `rgba(90, 88, 80, 0.85)` |

`color-scheme` is set to match the theme.

Other variables:

| Name | Value |
|---|---|
| `--line` | `22px` (the same value is `LINE` in `js/scroller.js`) |
| `--digits` | set on the data view from the record total; CSS fallback 9 |
| `--d` | nesting depth of a line, set per line |
| `--mode-width` | never set, so the fallback 146px applies |

### Fonts, sizes, line heights

| Use | Font / size / line height |
|---|---|
| Page text | UI 13px / 1.4, antialiased |
| Data view | data 13px / 22px, ligatures off |
| Filter input | data 13px / 26px, ligatures off |
| Inline value input | data 13px / 18px, 20px high |
| JSON editor | data 13px / 22px, tab size 2; button bar UI 13px / 1.4 |
| `code` elements | data 12px / 18px |
| Schema text | data 12px / 18px, tab size 2 |
| Wordmark | data 14px / 1, weight 600, the `b` in accent |
| Sidebar headings | 11px, weight 600, uppercase, letter spacing 0.04em |
| Badge | 11px / 16px |
| Field type badge, completion kind | 11px (type badge in data font) |
| Small text (hints, summary, notes, view bar, status bar, file info) | 12px |
| Row reason `.why` | UI 12px / 22px |
| `no longer matches` | UI 11px / 22px |
| Dialog heading | 14px, weight 600 |
| Empty-state headline | text font 17px |
| Sentences of the dialogs | text font 14px / 1.5 (`code` inside them keeps the data font) |
| Drop overlay headline | 18px, weight 600 |
| `kbd` | 12px |

Radii: 2px (marks), 3px (small buttons, badges), 5px (controls), 8px (popovers, dialogs, toast). Icons are 16px line icons, stroke 1.5 (12px inside `.btn` and in expand arrows). Disabled buttons are 45% opacity. Keyboard focus: 2px `--focus` outline, offset 1px. Fade-in animation 110–120ms; with reduced motion, no animation.

Toggle buttons (`Colors`, `Wrap`) show a 6px dot before the label: hollow when off, filled accent when on. Pressed segments use `--bg-active`. Primary buttons are accent-filled; destructive buttons have a danger border and text.

---

## 3. Controls, region by region

`⌘X` on a Mac is `Ctrl X` elsewhere (Mac means `navigator.platform` matches Mac, iPhone or iPad).

### Top bar

| Control | What it does | Keyboard / states |
|---|---|---|
| Sidebar toggle | Opens or closes the sidebar | `aria-expanded` tells the state; no visual pressed state |
| `bigjson` wordmark | Nothing | |
| Folder, name, format badge (`JSONL`, `JSON`) | Show the active file. Not clickable | |
| `Open…` with `⌘O` / `Ctrl O` | Opens the Open files dialog | `⌘O` / `Ctrl O` |
| `?` icon | Opens the shortcuts dialog | `?` |
| Theme | Switches theme, stores it, redraws the density marks. Shows a sun in dark, a moon in light | |

### Sidebar

| Control | What it does | Keyboard / states |
|---|---|---|
| `+` | Opens the Open files dialog | |
| File row | Makes the file active. Tooltip is the full path | Active row: accent bar at left, active background, `aria-current="true"` |
| `Find a file` **[product]** | Shows only the files whose name contains the text (section 8) | Search input; only with more than 20 files |
| `Close N files` **[product]** | Closes the files that are listed (section 8) | Only while `Find a file` holds a text and something is found |
| File `More` (icon `i-more`), before the `×` **[product]** | Opens the file's menu (section 8) | Shown like the `×`: invisible until the row is hovered or has focus; still reachable by Tab |
| File `×` | Closes the file (section 8) | Invisible until the row is hovered or has focus; still reachable by Tab |
| `Find a field` | Filters the field list by a case-insensitive substring of the path. The field count stays the total. The text stays when the file changes | Search input |
| Field row | In a list: puts the path into the filter input at the caret, adding a space on either side where needed. In an object container: jumps to that key and makes its line current | Hover or keyboard focus opens the field card (list only) |

Field row: path (data font), type badge (`str`, `num`, `int`, `bool`, `arr`, `obj`, `null`, or `mix` in the warning color when more than one type besides null was seen), and, only when the field is not in every record, its share (`≈3.1%`). A field holding both whole and fraction numbers is `num`. Empty list: `No matching field`, or `Reading a sample…` before the profile arrives.

In schema mode the filter input is hidden. A click on a field still writes the path into the hidden filter text, with no visible effect until you return to the filter (not confirmed: depends on how the browser treats a hidden input).

**Field card.** Opens after 350ms of rest (80ms when a card is already open), to the right of the field; closes 200ms after the pointer leaves both, when the field list scrolls, or when the list is rebuilt. From a focused field: `→` moves into the card, `Esc` closes. In the card: `Esc` or `←` returns to the field and closes. Sections, each left out when empty:

| Section | Content |
|---|---|
| Heading | the path |
| `Types seen` | each type (`string`, `number`, `integer`, `boolean`, `array`, `object`, `null`) with its share |
| `In numbers` | `minimum`, `median`, `p95`, `maximum`; and `≈N% look like FORMAT` (`≈N% of the strings look like FORMAT` when not all values are strings) |
| `Top values` | up to 6 buttons `path == value` with share |
| `Filters` | up to 4 suggestions for this field (values excluded) with estimates. If there are fewer than 2, two more are added: `exists(path)` (for a field inside an array: `path is not null`) and `missing(path)`, without one that is a suggestion already |

A click on a card button applies its filter; Shift click adds it with `and`.

### Filter bar

| Control | What it does | Disabled / hidden |
|---|---|---|
| `Filter` / `Schema check` | Mode switch; one is pressed | Disabled in an object container |
| Filter input | Section 5 | Disabled in an object container |
| Result summary | Section 5 | |
| Clear `×` | Empties the input and removes the filter | Hidden when there is no text and no applied filter |
| Recent filters (clock) | History popover | Disabled in an object container |
| Filter syntax (`?`) | Cheat sheet | Disabled in an object container |
| `Bulk edit ▾` | Menu (section 7) | Enabled only in filter mode with an applied filter whose count is above 0 so far. Hidden in schema mode |

### Suggestion strip

| Control | What it does |
|---|---|
| Chip `filter ≈N%` | Click: apply as the filter. Shift click: add with `and` |
| `More…` | Popover with every suggestion, grouped. Same click rules |
| Collapse button | Collapses or expands the strip (one setting for all files). Tooltip `Hide suggestions` / `Show suggestions`; `aria-expanded`; the arrow turns over |
| Object container chips `name N items · Zoom in` | Zooms into that list. As built there are no chips: the button `Zoom` of the view bar has a menu |

### View bar

| Control | What it does | States |
|---|---|---|
| Breadcrumb `file` (and `› list` when zoomed) | The file name returns to the root. The last crumb has `aria-current` and does nothing | `Backspace` also returns |
| `Zoom` (tooltip `Zoom into a list`) | A menu of the lists and objects in an object, a list with `N items` and an object with `N keys`. A click zooms in | Only in an object that has them |
| Collapse all | Closes every record to one line | |
| Expand all | Opens every record **to the selected depth** | |
| Depth `1` `2` `3` `All` | Opens every record to that depth | The button for the current depth is pressed. At start `2` is pressed while records are collapsed |
| `Colors` | Syntax colors on or off | Pressed at start |
| `Wrap` | Wraps long lines | Not pressed at start |

### Data view and drawers, dialogs

See sections 4, 6, 7, 8. Every drawer and dialog has a `×` (label and tooltip `Close`). A drawer closes with `Esc` when the focus is inside it. A dialog closes with `Esc`, `×`, or a press on the backdrop. `Enter` in a dialog's text field presses the primary button.

### Popovers and menus (all)

One popover is open at a time. It closes on `Esc` and on a press outside; pressing the button that opened it closes it. `Esc` gives the focus back to where it was. On opening, the focus goes to the first autofocus element, input or enabled button. In menus, Recent filters, `More…` and the file list, `↑` `↓` move (wrapping) and `Home` `End` jump.

---

## 4. The data view

### Records, ids, containers

A **container** is what the view shows as rows: a list (a JSONL file or an array) or the members of an object. An object container cannot be filtered or counted. A large list inside an object is one row (`[…]` `250,000 items`) that you zoom into. Each container of each file keeps its own scroll place, current line, collapsed and expanded lines, filter, schema, count and JSON editor. `Colors`, `Wrap`, the collapsed strip and the filter history are global.

### Scrolling

There is no tall scrolling element. The position is one value:

`anchor = { id, line, px }`: the record at the top of the view, the line within that record, and how many pixels of that line are scrolled past.

- A frame starts at the anchor and takes lines downwards until the view plus 66px (3 lines) is full.
- Scrolling walks the anchor over line heights. A line is 22px; wrapped lines are measured; a JSON editor has its own height.
- The anchor names a record, never a pixel offset or a rank among matches.
- The view never scrolls past the last line: a gap at the bottom is filled from above.
- Wheel: line-mode deltas count 22px each, page-mode deltas the view height. Events with Ctrl (pinch) or no vertical part are ignored. Wheel over a text area or popover scrolls that instead. Scrolling cancels a jump in progress, but waits for a re-filter to finish.
- A page is the view height minus one line.
- There is no sideways scrolling: long lines are cut with an ellipsis (collapsed records fade out over the last 56px).

### What stays in place

| Event | What happens |
|---|---|
| Collapse or expand one line, by its arrow or by a click on the line | The line that was acted on keeps its screen position |
| Collapse at a guide line | The first line of the parent keeps its screen position if all of it is on screen; else the collapsed line takes the place that was clicked, as far as there are enough lines above it. It becomes the current line, and the focus stays in the records |
| `Show more` | The line keeps its screen position |
| Collapse all, expand all, depth | The top line stays; if it is hidden now, its nearest visible ancestor takes its place (offset reset to 0). All per-record hand toggles are dropped |
| `Wrap`, `Colors` | The top line stays |
| Window resize | The top line stays. A width change re-measures wrapped heights. An offset larger than the new line height resets to 0 |
| Apply or clear a filter, change schema | The top record stays at the top. If it is now hidden, the next visible record takes its place (from its first line); if there is none after it, the nearest before |
| `Show in context` | The record keeps its screen position and flashes for 900ms |
| Inline edit, JSON apply, insert, duplicate, delete | The edited record's line keeps its screen position |
| Bulk edit, undo, redo, revert, discard, save | The top line stays |
| Switch file or zoom | Leaving stores the place; coming back restores the top record, line, offset and current line |

After any change, the current line follows to the same line or its nearest ancestor; it is dropped if the record no longer exists.

### Scrollbar

- The place is counted in one of two ways, never in both at once. The status bar shows the same number.
  - The length of the list alone decides, and never what the page has read of it, or where the user was. A **short** list has at most 400 records (two windows); several files in view together, and at most 24 files. With a filter or a search the matches count, once they are counted; until then the list is long. The same text searched in another field is another list. While the length is not known for a moment, as after an edit, a reload or an added line, what was decided last holds. A list that grows past 400 goes over to bytes once, and is short again only at 200.
  - **Lines** in a short list, which the page reads as a whole at once: lines above the view ÷ (all lines − lines of one screen). 0 at the first line, 1 when the last line is on the screen. A collapsed record is one line, however large it is; with `Wrap` a line counts as one, whatever its height; the JSON editor counts as the lines whose room it takes. Expanding and collapsing change the place at once. Of an expanded record whose text is not read yet, the lines are estimated: its bytes times the lines per byte of the expanded records of its file that were read, or from its own start while none was. A record that is not here yet is one line. While the user scrolls, a better estimate never moves the thumb, and lines that are added to the file move it by their own share only: it stays, and the way that is left is spread evenly over the bar that is left, so each step moves it the way of the step. All else sets it to the true place: a jump, a drag, a press on the bar, folding, an edit, `Wrap`, another height of the window, another filter or search, and a reload. While records of the list are on their way, the thumb and the percentage stay as they were; when they cannot be read, the records that are here count.
  - **Bytes** in every other list: (start of the top record + its bytes × line ÷ lines of that record) ÷ bytes of the list. The number of records is not known while a large file is indexed, and the server looks a place up by its bytes. At the end of the list the thumb is at the bottom. A filter does not move it.
  - Several files in view: their lines, or the bytes of all files, one after the other.
- Thumb height: track height × the part of the lines, or of the bytes, that is on the screen, at least 28px.
- Hidden when everything fits (at the very start, with the last record drawn).
- Drag: a tip beside the thumb reads `Record N · P%`. The view follows while dragging to the line at that place, also inside of an expanded record; between two records of a list in bytes to the first visible record after it. Dragging to the very bottom goes to the end. The thumb stays under the pointer until release, and where it was let go after it. A percentage in **Go to** leads to the same place.
- Press on the track outside the thumb: one page up or down.
- **Density marks**: only when a count exists (filter applied, or schema mode) and has reported, and only while the place is counted in bytes: they are places in the bytes. The file is cut into 400 equal parts; each part with hits gets a 3px accent tick, opacity = the larger of 0.12 and 0.55 × hits ÷ most hits in any part.

### Line kinds, collapse and expand, depth

| Kind | Shows |
|---|---|
| compact | a whole record on one line, as compact JSON. This is how records start |
| open / close | brackets on their own lines, members one per line between |
| folded | `name: […]` or `{…}` plus `N items` / `N keys` (`1 item`, `1 key`) |
| value | a scalar, or an empty `[]` / `{}` |
| lazy | `name: […]` plus `N items` (a list to zoom into) |
| raw | a line that is not valid JSON, as its text, with reason `not valid JSON` |
| editor | the JSON editor in place of the record |

- Only the first line of a record has a number (file position, or `new` for a new record). In object containers the number is the member's position.
- The record's expand arrow is in the gutter; nested arrows sit left of their line. Vertical guide lines mark depth.
- Each guide line belongs to one parent: the record, or an open list or object. With the mouse on it, or up to 1ch beside it, the line of that parent gets stronger (`--text-faint`) on every row on screen, and a button with an open arrow stands on it at the row of the pointer: 18px, `--bg-float`, border `--border-strong`, radius 5px, the arrow 12px in `--text`; with the pointer on the button, border and arrow are `--accent`. Its tooltip names the parent: `Collapse tags`, `Collapse [0]`, `Collapse record 5`; `Collapse record` while the number is not exact; `Collapse new record`.
- A click on that arrow collapses the parent, also when its first line is far above the screen. `Alt` changes nothing, and the rest of a double click does nothing, whatever has come under the pointer: no other value is chosen, selected or edited. The arrow is never over the text, and moves nothing. When rows move under a pointer that stands still, it follows what is under the pointer. On a row with an arrow of its own, the innermost guide line gives way to that arrow. With `Wrap` it stands beside the line of text at the pointer.
- It is for the mouse alone: no stop for `Tab`, hidden from screen readers, and not there on touch, where a tap is one on the row. `←` does the same with the keyboard.
- A click on an arrow or on `[…]` / `{…}` toggles. On a lazy line it zooms in.
- **A click anywhere on a line with an arrow does the same (the owner, 2027-01-01):** "when I click on row, it should expand instead of edit mode". It makes the line current, too. More about it below, in "Current line and pointer".
- Depth: the default is 2 with records collapsed. Opening one record by hand opens it to the selected depth (depth 2: the record and its direct containers).
- `⌥ click` (`Alt click`) on a record's own arrow opens it fully; it does not close it. On a nested arrow it acts as a normal click. Beside an arrow, `Alt` with a click expands nothing: it makes the line current, and picks a value of a collapsed record.
- Strings over 400 characters on an expanded line are cut: `… +N KB` and a `Show more` button. A record stays shown in full after `Show more`, also after depth changes.
- A collapsed record is cut at about 700 characters (6,000 with `Wrap`), ending in `…`.

### Wrap and colors

- `Wrap`: lines break anywhere, continuation lines indented 2ch further, no fade on collapsed records. Heights are measured once per line.
- Colors: keys, strings, numbers, booleans, null (italic), punctuation, raw text (muted).
- `Colors` off: values and keys use the text color, punctuation muted. Marks stay.
- Filter marks: text searched by the applied filter (`contains` / `icontains` with a string, `matches`, a bare `"text"` or `/regex/`) is highlighted inside values and raw lines, on their JSON text. Keys are not marked. `icontains` marks ignore case. No marks in schema mode.

### Current line and pointer

- Hover tints a row. The current line has the hover background and a brighter record number. The focused view has a 1px frame.
- A click on a line makes it current. When it has an arrow, the click also does what the arrow does. The arrow is then in `--text` while the pointer is anywhere on the line.
- A click on a value of a collapsed record expands the record, and the line of that value becomes current. When that line is not on the screen, or is inside of something that stays collapsed, the first line of the record is current. Nothing is scrolled for it.
- **A double click edits (the owner, 2027-01-01):** "double click can open expand and edit". The first click expands a collapsed record. The second one opens the field for the value that was under the pointer at the first click, in its own line: what is around the value is expanded, and the line is brought on the screen. Whatever stands under the pointer by then does not matter. When the first click was on no value, a double click is one click. Further clicks of the series do nothing.
- Selecting text by dragging toggles nothing, and neither does the click that ends a selection: that one only makes the line current. A finger that has moved or stopped the rows toggles nothing either.
- `.` and `,` **pick** a value of a collapsed record (accent outline). Row actions then act on that value, until another line is current or the container changes.

### States

| State | What the user sees |
|---|---|
| Indexing | Sidebar row: `indexing N%` and a 2px progress bar. Status: `indexing N%` and a growing record count. The data view is fully usable |
| Searching (sparse filter) | A note at the top of the view: `Searching…` or `Searching… N records checked`. The same at the bottom when rows below are still being looked for |
| Search slow (150ms) | The old rows dim to 35% and ignore the pointer; line keys and row actions are off |
| Filter text refused | Rows stay, dimmed to 60%, until you type again |
| Schema text invalid | Rows dimmed to 60%; the last good schema stays in use |
| Nothing matches | Full-view message with one button. Filter: `No record matches the filter`, button `Clear the filter`. Schema: `Every record fits the schema` or `No record fits the schema`, button `Back to the filter` |
| Search limit | Note `no match in the next 2,000,000 records (preview limit)`. If nothing at all was found either way, the full-view message gains ` within 2,000,000 records of here (preview limit)` |
| Counting finished with 0 matches | The message shows without searching, unless edited or deleted records may still be listed |
| Object container | Members numbered 1, 2, 3. Filter bar disabled, placeholder `Zoom into a list to filter its records`. Strip offers zoom chips. Status `1 key` / `N keys`. No count |
| Zoomed container | Breadcrumb `file › orders`; its own filter, collapsed lines and count; `Backspace` or the file crumb returns. Going back to a file later restores the zoomed container |

A search tries the direction it was asked for, then the other way.

---

## 5. The filter bar

### Draft and applied

- Typing only checks and completes. The view changes on `Enter` (or by a chip, history entry, cheat-sheet example, field card, `Filter by this`, or Clear).
- While the trimmed text differs from the applied filter, the summary reads `Enter to apply`.
- `Enter`: if the text has an error, the old results stay (dimmed) and nothing enters history. Otherwise the text is added to history and applied. Applying the same filter again keeps the count and re-tidies the list (records that no longer match and deleted ones leave as their state requires).
- `Enter` on empty text removes the filter.
- Clear `×`: empties the input (the browser's undo can bring it back) and removes the filter.
- Placeholder: `Filter records, such as level == "error" and latency_ms > 500`.

### Order of Esc in the input

1. Completion list open: close it.
2. Else, text differs from the applied filter: put the applied text back (empty if none).
3. Else: move the focus to the data view.

### Error display

The text is checked on every key.

- The wavy underline under the wrong part appears **at once**. An error at the very end underlines the last word.
- The message `MESSAGE (column N)` and the red box border appear at once, **except** when the error is at the very end of the text (an unfinished filter) and the input has the focus. Then they wait 800ms, and wait again while the completion list is open.
- They also appear at once on `Enter` and when the input loses focus.
- While waiting, an earlier message stays on screen.

### Result summary

| Situation | Text |
|---|---|
| Draft differs | `Enter to apply` |
| Counting | `N so far` |
| Done | `1 match · P%` / `N matches · P%` (share of records visited, up to 2 decimals) |
| Stopped, or no filter | empty |

Percentages never round a rare share to `0%` or `100%`; they show `<0.01%` or `>99.99%` (with 1 decimal elsewhere: `<0.1%`, `>99.9%`).

### Completion

- Opens while typing (text not blank), on a click in a non-empty input, on `←` `→` `Home` `End` release, and, also on an empty input, with `↓` or `Ctrl Space`. Closes on blur, container change, or when nothing fits. Needs a field profile and no text selection.
- Keys when open: `↑` `↓` (wrapping), `Tab` or `Enter` accept, `Esc` close. With Shift held, none of these are taken. A click on a row accepts and keeps the focus.
- Row: kind badge (`field`, `fn`, `$`, `op`, `val`, `type`), label, detail at right.

| Caret position | Offered |
|---|---|
| Start, after `and` `or` `not` `(` `,` | fields (path or a path segment starts with the typed text; path-start matches first; detail `TYPE · SHARE`), functions (`len(value)` etc.), `$line` `$bytes` `$valid` `$raw` |
| After a field or a `len`/`type`/`lower`/`upper`/`count` call | operators fitting the field's types: `==` `!=`; numbers `>` `>=` `<` `<=`; strings or arrays `contains`; strings `startswith` `endswith` `matches`; strings or numbers `in`; `is`; `== null` |
| The caret touches a complete field name with no other field to offer | the same operators, inserted with a space before |
| After an operator or `in` / `in [` | the field's top values with shares; a numeric field without top values: `minimum`, `median`, `p95`, `maximum` (only before typing); `$valid`: `false` (`broken records`), `true` (`readable records`). Nothing after `matches`. Accepting right after `in` wraps the value as `[value]` |
| After `is` / `is not` | type and format names |
| After a finished test, once something is typed | `and` (`both must pass`), `or` (`either may pass`) |

Inside `any(`, `all(`, `count(` after the comma, fields are those of the item, written relative to it. Inserted words get a trailing space (not directly inside a call). Typing a space right after that is swallowed.

Operator details: `equals`, `is not`, `greater than`, `at least`, `less than`, `at most`, `is one of`, `holds`, `begins with`, `ends with`, `regular expression`, `type or format`, `is null`. Function details: `the field is present`, `the field is absent`, `length of text, array, object`, `JSON type name`, `text in lower case`, `text in upper case`, `some item passes`, `every item passes`, `how many items pass`. `$` details: `record number`, `size of the record`, `false for broken records`, `the raw text`.

### History and stars

Held in memory, one list for all files, newest first, no duplicates, no size limit, not persisted. A filter enters when applied without error. The popover lists starred entries first. Each row: the text (click applies, Shift click adds with `and`) and a star button (label `Add star`, tooltip `Keep at the top`; with a star `Remove star`). Empty: `Filters you use appear here`.

### Cheat sheet

Buttons; click uses, Shift click adds with `and` (tooltip `Click to use it. Shift click to add it with "and".`).

| Group | Example → meaning |
|---|---|
| Compare | `level == "error"` equals · `status != 200` is not, or is missing · `latency_ms > 500` also >= < <= · `ts >= 2026-12-15` dates need no quotes |
| Text | `msg contains "timed out"` icontains ignores case · `path startswith "/v1/orders"` also endswith · `msg matches /time(d)? ?out/i` regular expression · `"connection reset"` anywhere in the record |
| Sets | `status in [500, 502, 503]` one of these · `service not in ["auth"]` none of these |
| Existence and types | `missing(trace_id)` also exists(…) · `user.plan == null` present, but null · `latency_ms is string` type of the value · `type(tags) == "array"` type as text |
| Formats | `not (user.email is email)` also uuid, date-time, url · `trace_id is not uuid` also ipv4, json, int |
| Arrays | `items[*].price > 100` any item · `any(items, price > 100 and qty >= 2)` one item, both · `count(items, qty > 1) >= 2` how many items · `tags contains "beta"` holds this value · `len(tags) == 0` length |
| Combine | `level == "warn" or level == "error"` either · `not (level == "info")` opposite · `(status >= 500 or latency_ms > 5000) and service == "api"` group |
| Record info | `$line > 500000` record number · `$bytes > 900` size of the record · `$valid == false` broken records · `$raw contains "retry"` the raw text |

### Language rules a tester needs

- Keywords are case-insensitive. `&&`, `||`, `!` mean `and`, `or`, `not`; `=` means `==`. `not` binds tightest, then `and`, then `or`.
- Strings in `"` or `'`. Dates unquoted ISO (`2026-12-15`, optionally with time and zone; no zone means UTC). Regex `/…/flags`; flags `g` and `y` are ignored.
- Paths: `a.b`, `a."x y"`, `items[0]`, `items[-1]` (from the end), `items[]` or `items[*]` (every item; one passing item is enough), `.` (the record or item itself).
- `<` `>` compare two numbers, two strings, or dates only; anything else is false. `==` compares deeply. A missing field is not equal to anything, so `!=` is true for it.
- A value alone is true unless missing, `null` or `false`.
- `contains` on an array tests membership. `len` counts characters (code points), items or keys.
- `is` kinds: `string number integer boolean null array object email uuid date-time date ipv4 url json int numeric empty unique`.
- A bare `"text"` or `/regex/` searches the raw record text (inside `any`/`all`/`count`: the item).
- A broken record has no fields: any test that reads a field is unknown, also through `not`. Only a filter true without it matches (for example `$valid == false`, `$raw contains "x"`).
- Evaluation errors count as false.

### Suggestions

The strip holds at most 14, taken one from each group in turn. `More…` lists all under these headings, in this order. Fields inside arrays get none.

| Group | Rule | Filter |
|---|---|---|
| Values | field has 2 to 12 distinct values; up to 4, rarest first; null and `""` left out | `path == value` |
| Missing fields | field present in more than 0.5% and less than 99.5% | `missing(path)` |
| Type outliers | each type other than the most common (null aside) | `path is TYPE` |
| Format outliers | one non-null type, and 90% or more but not all strings fit a format | `not (path is FORMAT)` |
| Numbers | numeric field with more than 50 distinct values, name not `id` or ending `_id` | `path > p95`, `path == 0`, `path < 0` (only those that occur) |
| Nulls and empties | where they occur | `path == null`, `len(path) == 0` or `path == ""` |
| Broken records | the sample has broken records | `$valid == false` |
| Large records | sample over 100 records | `$bytes > N` (99th percentile; shown with 1%) |

The estimate is `≈N%`, or a count `≈N` when the share is under 0.1%. Before the profile arrives the strip reads `Reading a sample…`.

### Adding a filter with "and"

With no applied filter the new one becomes the filter. Otherwise: `APPLIED and NEW`; `APPLIED` is put in parentheses if it contains `or` or `||`. It builds on the applied filter, not on unapplied draft text.

### Filter by this

A row action. It opens a menu titled `Click to use it. Shift click to add it with "and".` with filters for the line's value (or the picked value):

| Value | Filters |
|---|---|
| Broken record | `$valid == false` |
| Whole record (object) | `key == value` for the first 8 members that are short scalars (up to 60 characters) or null |
| Array | `len(p) == n`, `len(p) > n`, `exists(p)`, `missing(p)` |
| Object | `exists(p)`, `missing(p)` |
| Item of an array | `list contains v`, `not (list contains v)`, `exists(list)`, `missing(list)` |
| Scalar | `p == v`, `p != v`; numbers also `p > v`, `p < v`; non-empty strings also `p contains v`; then `exists(p)`, `missing(p)` |
| String over 60 characters | `p startswith "first 60"`, `exists(p)`, `missing(p)` |

Array positions in `p` are written `[]`. In an object container it shows the toast `Zoom into a list to filter its records`. From schema mode, applying one returns to filter mode.

### Show in context

In the `More` menu when a filter is applied or schema mode has a schema; hint `clears the filter`. Removes the filter (and any draft), keeps the record at the same screen position and flashes it. From schema mode it switches to filter mode with **no** filter, dropping the earlier applied one too.

### Counting

Runs in the background after a filter or schema view is set, and reports as it goes. `Cancel` in the status bar stops it, keeping the partial figures. Returning later to that container starts it again (also after a stop).

---

## 6. Schema check

Choosing `Schema check` replaces the query box with the schema bar, hides `Bulk edit` and the suggestion strip, and turns off filter marks. History, syntax help and Clear go with the query box. `/` does nothing. Fields, row actions, editing and the pending bar stay. Choosing `Filter` closes the schema drawer and re-applies the earlier filter.

The first time, the schema is inferred from the field profile. Until the profile arrives the bar reads `Reading a sample…` and all records are listed. The schema is kept per container, in memory.

### Schema bar

| Part | Behavior |
|---|---|
| Name | `Inferred schema · N fields` or `Edited schema · N fields` |
| `Does not fit` / `Fits` | Which records are listed; `Does not fit` at first. Neither is pressed while one kind is chosen. Pressing one clears the kind |
| Kind tag | The chosen kind with `×` (`Show every kind`) |
| Summary | `1 record does not fit · P%` / `N records do not fit · P%`, `1 record fits · P%` / `N records fit · P%`, or `N so far`; empty when stopped |
| `Edit schema` | Opens or closes the drawer |

### Reasons beside records

- A record that does not fit has a red dot in the gutter on its first line.
- The reason is at the right of a line, in the danger color, at most 45% of the width, cut with an ellipsis:
  - collapsed record: `path: message` of the first reason;
  - collapsed container: the first reason inside it;
  - other lines: messages of the reasons at exactly that line, joined with `; ` (a missing required key is reported on its owner's line);
  - closing brackets: none;
  - broken record: `not valid JSON` (also outside schema mode).

| Keyword | Message |
|---|---|
| type | `expected T` (or `T or U`)`, got ACTUAL` (no other rule is checked for that value) |
| enum | `not one of A, B, C, D, E` (`, …` when more than 5) |
| const | `expected V` |
| format (`email`, `uuid`, `date-time`) | `does not fit the format FORMAT` |
| minLength / maxLength | `shorter than N characters` / `longer than N characters` |
| pattern | `does not match the regular expression PATTERN` (one that is not valid fails every string) |
| minimum / maximum | `less than N` / `more than N` |
| required | `missing key "name"` |

Unknown keywords are ignored.

### Inference

From the profile: a type shared by 99% or more stands alone, otherwise all seen types; `enum` for up to 8 distinct values (not for booleans); else `format` (`email`, `uuid`, `date-time`) when 99% or more fit; `properties`, `required` (in 99% or more of the parents), `items`; `$schema` is draft 2020-12.

### Drawer

Drawer label `Schema`. A switch in the header (`Schema` | `Does not fit`) replaces the title; the chosen tab is remembered. Opening puts the focus on the first button.

- **Schema tab**: text area with the schema (no wrapping). A change applies 300ms after the last key. Status: `Valid schema`, or `Not valid JSON: MESSAGE` (first 80 characters; a non-object gives `A schema is a JSON object`). Invalid text keeps the last good schema. A valid edit marks the schema `Edited` and clears the chosen kind. Button `Reset to inferred`. Footnote `Preview supports: type, required, properties, items, enum, const, format, minimum, maximum, minLength, maxLength, pattern`.
- **Does not fit tab**: one button per kind, `field · keyword` (or `not valid JSON`), with the number of records, most first; array positions are left out of `field`. A record counts once per kind. Click narrows the list to that kind (pressed); click again shows all. Empty: `Counting…` while running, else `Every record counted so far fits the schema`. The list updates as the count climbs and keeps the focused row.

---

## 7. Editing

**[product]** The dialogs and messages as they are built, and what is different from this section: section 21.

Every edit is a **pending change** laid over the file; the file is untouched until Save. One change log per file, across its containers.

### Inline value

- Starts by: double-click on a scalar value (in a collapsed record it expands the record first, and the field stands in the line of the value); `Enter` on a current line whose value is a scalar; `Edit` in the `More` menu of a line on a scalar. On an object, array, closing bracket or broken record, `Enter` / `Edit` open the JSON editor instead. A double-click on brackets does nothing.
- The value becomes an input holding its JSON text (strings keep their quotes), 8 to 80 characters wide, all selected.
- `Enter` commits valid JSON. Invalid: red border and the note `Not valid JSON. Text needs double quotes, as in "warn".` below, updated while typing.
- `Esc` cancels. Leaving the field commits a valid value and drops an invalid one.
- An unchanged value makes no change.
- Refused with a toast while a save runs (`Wait until the save is done`) or on a deleted record (`Restore the record before editing it`).
- A value beyond the cut of a collapsed record is not on screen, so nothing happens.

### Row actions

A small floating group at the right of the hovered row, else of the current line. Hidden while the wheel scrolls (back 140ms after), while a slow search runs, and on the JSON editor. It sits left of the reason and `no longer matches` text.

| Button | Does |
|---|---|
| `Search in colour`, or `Search` on a whole record | Puts the field of the line's (or picked) value into the search: see "The bar" |
| `Copy value` | Copies the line's (or picked) value: strings as they are, others as indented JSON, a broken record as its text. Toast `Copied` / `The browser did not allow copying`; on a lazy list `Zoom in to copy from this list` |
| `Filter by this` | Section 5 |
| `Restore` | Shown only on deleted records; then only `Copy value`, `Restore`, `More` show |
| `More` | Menu below |

`More` menu:

| Item | Disabled when |
|---|---|
| `Copy path` (hint: the path) | no path (the record itself in a list) |
| `Copy record as JSON` | lazy list |
| (divider) | |
| `Edit` (hint `Enter`): inline or JSON editor; on a lazy list `Zoom in to edit this list` | a save runs (hint `wait until the save is done`). Not shown on a deleted record |
| `Edit record as JSON` | a save runs. Shown only where `Edit` opens a field in the line, or where that is not known yet because the text is cut; not where `Edit` opens the JSON editor itself or says to zoom in, and not on a deleted record |
| `Insert record below` | object container |
| `Duplicate record` | object container, or broken record |
| `Delete record` (danger) or `Restore record` | Delete: object container |
| (divider, only if an item follows) | |
| `Zoom in` | shown only on a lazy list |
| `Show in context` (hint `clears the filter`) | shown only when a filter or schema view is on |

In an object container the path starts with the key.

### JSON editor

- Replaces the record with a text area of 5 to 22 lines (height = lines × 22px + 48px), a status (`Valid JSON`, or `Not valid JSON: MESSAGE`, first line, 90 characters), `Cancel` and `Apply`.
- `Apply` is disabled while invalid. `⌘Enter` / `Ctrl Enter` applies; `Esc` cancels.
- A broken record opens with its raw text. Applying an unchanged value does nothing.
- One editor per container; opening another drops the first without asking. The draft survives scrolling and switching files. The record stays listed while edited, whatever the filter says. Closing the file discards it without asking.
- Opening brings the record into view and focuses the text.

### Insert, duplicate, delete, restore

- **Insert record below**: opens an editor on a new row (`new`) holding `{`, an indented blank line, `}` (valid, so `Apply` is enabled). Nothing is pending until Apply.
- **Duplicate record**: adds a copy below; toast `Duplicated below`.
- **Delete record**: on a new record, the insert is taken back (with its later edits). Otherwise the record stays listed, struck through, and is no longer counted.
- **Restore**: takes back the delete change (itself undoable). If a bulk change deleted it: toast `A bulk change deletes this record. Revert it in Changes.`.

As built, a running save blocks inline edit, `Edit record as JSON`, undo, redo and the bar and drawer-footer buttons, but **not** insert, duplicate, delete, restore, bulk edit or the drawer's per-change revert.

### Row styles and badges

There are no text badges for edited, inserted or deleted.

| State | Look | Appears | Goes |
|---|---|---|---|
| Edited | yellow bar on the record's first line and on each line at or under a changed path | a set or bulk set/remove/rename change applies | revert, undo, discard, save |
| Inserted | green bar on all its lines; number `new` | insert or duplicate | revert, undo, discard (row goes); save (bar goes) |
| Deleted | red bar on all lines; content struck through at 55% | delete or bulk delete | restore, revert, undo, discard; save removes the row |
| `no longer matches` (tooltip `Stays listed until the filter is applied again`) | muted text on the first line | a filter or schema view is on, the record was changed (or changed back) since that view was last set, and it does not pass it. A new inserted record that does not pass gets it too | the filter is applied again (`Enter`, also unchanged), filter, mode, schema or Does not fit/Fits/kind changes, filter cleared, Save, Discard all, or the record passes again |

Such strays are not counted. They stay listed across file switches. After a change, counts and density adjust at once without a new pass; after a bulk change (or undoing or reverting one) the count runs again.

### Pending bar

Text `1 pending change` / `N pending changes`. Buttons:

| Button | Does | Disabled |
|---|---|---|
| `Changes` | Opens or closes the Changes drawer | while saving |
| `Undo` | Undoes the last step (add, revert or discard all) | nothing to undo, or saving |
| `Redo` | Redoes it. A new change clears redo | nothing to redo, or saving |
| `Discard all` | Asks first | while saving |
| `Save ⌘S` / `Save Ctrl S` | Saves | while saving |

The bar is hidden when nothing is pending, so after undoing the only change, redo is by keyboard.

**Discard confirmation**: title `Discard all changes?`; text `This discards 1 pending change to FILE. The file on the disk stays as it is.` / `This discards N pending changes to FILE. The file on the disk stays as it is.`; buttons `Cancel`, `Discard all` (destructive). `Discard all` can be undone.

**Save**: progress text `Writing a new copy… N%` with a progress line; then toast `Saved (preview: nothing was written)`. Saved changes stop being pending, state bars go, deleted records leave the list, undo and redo are emptied. A save continues if you switch files.

### Changes drawer

Title `Changes`. Newest first. Empty: `No pending changes. Double-click a value to edit it.`

| Change | Title | Lines below |
|---|---|---|
| set | `Record N · path` (or `Record N · whole record`) | before (struck, red edge), after (green edge) |
| set on a new record | `New record after N · path` | before, after |
| insert | `New record after N` | after |
| delete | `Record N · deleted` | |
| bulk delete | `Delete N records where` | the filter |
| bulk set | `Set path to VALUE in N records where` | the filter |
| bulk remove | `Remove path from N records where` | the filter |
| bulk rename | `Rename path to NAME in N records where` | the filter |

`1 record` in the singular; `≈` before a projected number. The number is fixed when the change was added. Values are cut at 400 characters. In object containers the wording is still `Record N`.

A title of a non-bulk change in the current container is a button (`Go to this record`): the record moves to a third of the way down and becomes current. Each entry has a revert button (`Revert this change`, tooltip `Revert`); reverting an insert also drops later edits to that record.

Footer: `Writing a new copy… N%` while saving (else blank), `Discard all`, `Save`; both disabled when nothing is pending or while saving.

### Bulk edit

Menu: `Set a field…`, `Remove a field…`, `Rename a field…`, `Delete matching records…` (danger), divider, `Export matching records…`.

The four change dialogs share this layout: `Where FILTER`; the fields; an error line; the count line (`N records affected`, `≈` while projected from the records counted so far, plus `, still counting` while counting; updates live); heading `The record` or `First N records`; preview of up to 3 matching records from the start of the file, each `Record N`; buttons `Cancel` and `Add to pending changes`.

| Dialog title | Fields (placeholder) | Preview |
|---|---|---|
| `Delete matching records` | none | the record, struck through |
| `Set a field` | `Field` (`user.plan`, with field-name suggestions), `Value as JSON` (`"pro", 12, true, null`) | value before and after; `(missing)` where absent |
| `Remove a field` | `Field` | `path: value` struck through |
| `Rename a field` | `Field`, `New name` (`tier`) | `path: value` then `newpath: value` |

- `Add to pending changes` is disabled until all fields parse. Errors (shown only when every field is filled): `Expected a field path such as user.email`, `The new name is one word, without dots or brackets`, `The value must be JSON: text needs double quotes`, or a filter-language message.
- Before the fields parse, the preview shows whole records. Preview values are cut at 160 characters.
- A path with `[]` applies to every item; the preview then shows the whole array.
- Adding shows the toast `Added to pending changes`.
- Effect: applies to records matching the filter as earlier changes left them, leaving out deleted records. Set creates a missing member when its owner exists. Remove deletes object members only, not array positions. Rename replaces an existing member of the new name.

**Export** dialog `Export matching records`: `Where FILTER`; `Write to` (default folder + file name without extension + `.filtered.jsonl`); `Format` (`JSONL, one record per line`, `JSON array`; changes the extension); `N records to export` (not live); `Cancel`, `Export` → toast `Preview only: no file was written`. **[product]** The dialog has a query, four formats and a preview, and opens for every list: section 19.

### Toasts

All toast texts are in section 11. A toast raised while a dialog is open is placed inside that dialog, so it goes when the dialog closes. As built, this means three toasts are never seen, because the dialog closes right after raising them: `Added to pending changes`, `Preview only: no file was written`, and `Preview only: just the sample files can be opened` from the Open button or `Enter` (after a double-click it is raised once the dialog is closed, so it shows).

---

## 8. Files

### Sidebar list

- Head `Files` with the number of open files.
- Row: name; info `FORMAT · N records · SIZE` or `FORMAT · indexing N%`. A billion or more is written `1.2 billion`. The record figure is the file's own, not changed by pending edits.
- A 6px yellow dot (tooltip `Has pending changes`) marks a file with pending changes.
- **The file's menu [product]**: opened by `More` in the file's row in the sidebar. Its first entry shows the file in its folder (`file.show`), in the words of the system on which bigjson runs: `Show in Finder`, `Show in Explorer` or `Open the folder`, with a divider below it. It is left out when the server does not offer it (`showsFile` in `hello`) and for a copy that bigjson keeps. For a JSONL file the menu has `Reopen as JSON`, for a document `Reopen as JSONL`. The entry reloads the file as the other kind (`file.reload` with `as`). The menu behaves like every other menu (section 3, "Popovers and menus"): `↑` `↓` move, `Esc` closes it and gives the focus back to the button. Below a divider, `Close the others` closes all other files. It is left out when there are none. Phase 2x adds `Indexes…` as its last entry, after a divider: it makes the file active and opens the panel of section 16 for the file itself.
- **Many files [product]**: with more than 20 open files, a search input `Find a file` stands above the list (like `Find a field`). The list then shows the files whose name contains the text, without regard to case, or `No matching file`; the number in the head stays the total. While there is a text and something is found, the button `Close N files` below the list closes the files that are listed. With 20 files or fewer the input is gone and its text is dropped. The list takes at most 45% of the sidebar and scrolls; a file that becomes active is scrolled into view. When a row that has the focus is closed, the focus goes to the row of the active file; if the search hides that one, to the next listed row, or the last one, or else to the search input.
- **Closing piped data [product]**: it stands in the list as `stdin`, and is closed only after a question, because it cannot be opened again: title `Close stdin?`, text `bigjson stops reading the piped data.` (only while more can arrive) and `The copy of stdin is deleted. The piped data cannot be opened again.`, buttons `Cancel`, `Close and delete`. When other files are to be closed with it: title `Close stdin and N other files?`, and the further line `The other files stay on the disk as they are` (for one: `The other file stays on the disk as it is`).
- **Close**: with no pending changes, at once. Otherwise: title `Close FILE?`, text `It has 1 pending change. It will be lost. The file on the disk stays as it is.` / `It has N pending changes. They will be lost. The file on the disk stays as it is.`, buttons `Cancel`, `Close without saving`. Closing the active file activates the file now at that position (or the last). Closing drops all state of the file.

### Open files dialog

- Path input (with completion of folders and files, up to 20), a `Recent` column (4 files; click goes to the folder and selects that file), a folder breadcrumb, a select `JSON files` / `All files` (`.json`, `.jsonl`, `.ndjson`; default JSON), and the list: folders, or files with size and date.
- Click a folder: enter it. Click a file: toggle selection (several allowed; a check replaces the file icon; selection survives folder changes). Double-click: open (not confirmed in a browser: the row is rebuilt between the two clicks).
- Typing a folder path shows it; typing a full file path selects that file only.
- Buttons `Cancel` and `Open file` / `Open N files` (disabled with no selection).
- Opening an already open file activates it. With several, the last one opened stays active.
- The dialog starts fresh each time.

### Drop

Dragging files over the window shows `Drop to open` / `JSON, JSONL, NDJSON · any size`. Any file type is accepted. Drops of non-files are ignored. Dropping opens a dialog titled `Opening the dropped file` or `Opening N dropped files`; each file: name, size, `Locating NAME on the disk…`, then either:

- `Found: ` and a path, or
- `This file cannot be found. Browsers do not reveal where a dropped file lives.`, an input `Paste its full path`, and `Open a copy (needs SIZE free)`.

Footnote `Preview only: nothing was opened.`; button `Done`. Nothing is added to the list.

### Empty state

`Drop JSON or JSONL files here`, button `Open files…`, `Or run: npx @bigjson/cli big.jsonl`. Any open drawer closes.

### Switching files

Restores the file's container, scroll place, current line, collapsed lines, filter, mode, schema and editor. Indexing starts at a file's first activation. An open popover is not tied to the file. A new field profile is read on the first visit to a container.

---

## 9. Status bar and Go to

| Segment (left to right) | Content |
|---|---|
| Format | `JSONL` / `JSON` |
| Count | `N records` (grows while indexing) or `1 key` / `N keys` |
| Size | for example `560 MB` |
| Index | `indexing N%` or `indexed` |
| Filter group | only when a count exists: see below, then `Cancel` while running |
| (space) | |
| Position | button `Record N · P%` or `Key number N · P%` (the top record and the scrollbar position). Tooltip `Go to a record` |
| Label | `Preview · sample data` |

| Count state | Text |
|---|---|
| Running | `Counting… N%` |
| Stopped | `Counting stopped at N%` |
| Done | `1 match · P% · counted in S s` / `N matches · P% · counted in S s` (`record does not fit` / `records do not fit` instead of `match` / `matches` in schema mode while `Does not fit` is chosen; `1 record fits · P% · counted in S s` / `N records fit · P% · counted in S s` while `Fits` is chosen) |
| Done at the limit | `N matches · P% · counted first 1,000,000 (preview limit)` |

**Go to**: opened by the position button or `G`. Popover `Go to`: input (placeholder `1204331, 60%, first or last`) and note `A record number up to N, a percentage, first or last`. `Enter` goes; bad input shows `Enter a number, a percentage, first or last` in red.

| Input | Result |
|---|---|
| number | that record at the top, current. Commas, spaces and underscores ignored; out of range is clamped |
| `N%` (decimals allowed, up to 100) | the record at that share |
| `first` | first record, current |
| `last` or `100%` | end of the file (current line not changed) |

Under a filter it lands on the first visible record at or after the target (else before). Focus moves to the data view.

---

## 10. Keyboard shortcuts **[product]**

As the product has them. "Dialog" says whether the shortcuts dialog lists the key. Global keys do nothing while a modal dialog is open (the browser's own `⌘S` / `⌘O` then applies). Those without `⌘` or `Ctrl` do nothing while the focus is in an input, text area, select or editable element; those of a list need an open file.

| Key | Where | Action | Dialog |
|---|---|---|---|
| `/` | global | Go to the search, and select its text | yes |
| `F` or `f` | global | Open the filter popup | yes |
| `?` | global | Shortcuts dialog | yes |
| `G` or `g` | global | Go to | yes |
| `Backspace` | global, when zoomed | Back to the parent list | yes |
| `I` or `i` | global | Indexes of the list on the screen, or closes the panel | yes |
| `Shift S` | global, also without a file | All sessions | yes |
| `⌘O` / `Ctrl O` | global, also while typing | Open files | yes |
| `⌘S` / `Ctrl S` | global, also while typing | Save | yes |
| `⌘Z` / `Ctrl Z` | global, not while typing | Undo | yes |
| `⇧⌘Z` / `Ctrl Shift Z` | global, not while typing | Redo | yes |
| `⌘Y` / `Ctrl Y` | global, not while typing | Redo | yes |
| `↑` `↓` | data view | Previous / next line. With none current or current off screen: first line on screen | yes |
| `PgUp` `PgDn` | data view | Page up / down | yes |
| `Space` / `Shift Space` | data view | Page down / up | yes |
| `Home` `End` | data view | First record / end of file | yes |
| `→` | data view, current line | Expand (on a lazy list: zoom in) | yes |
| `←` | data view, current line | Collapse an open line; else go to the line that holds it; nothing on a collapsed record | yes |
| `Shift →` | data view, current line | Expand the record fully | yes |
| `.` `,` | data view, a collapsed record | Next, previous value of the record; the actions of the line are about it | yes |
| `Enter` | data view, current line | Edit the value, or the record; a picked value | yes |
| `Shift F10`, the menu key | data view, current line | The menu of the line | no |
| `⌥ click` / `Alt click` | expand arrow of a record | Expand fully | yes |
| Click | a line with an arrow | Expand or collapse | no |
| Double-click | value | Edit it; a collapsed record is expanded for it | yes |
| `Enter` | search | Look at once, and go to the records | yes |
| `Esc` | search | Empty it; when it is empty, take its field away, and without one go to the records | no |
| `Backspace` | the empty search | Take its field away | no |
| `⌘Enter` / `Ctrl Enter` | filter popup | Apply | yes |
| `Enter` | a box of `Tree` | Apply; with an entry of its list chosen: accept that | no |
| `Tab` | completion | Accept | yes |
| `↓` | `Code`, on its last line | Open completion | yes |
| `Ctrl Space` | `Code` | Open completion | yes |
| `↑` `↓`, `Enter` | completion | Move, accept | yes |
| `⌘Z`, `⇧⌘Z` / `Ctrl Z`, `Ctrl Shift Z` | filter popup | Undo, redo the draft; never the pending changes | no |
| `Esc` | filter popup | Close the list of completions; else the popup, which keeps the draft | partly (`Close a menu, dialog or card`) |
| Shift click, `Shift Enter` | suggested and recent filters, the syntax, the card of a field, `Filter by this` | Add with `and` | yes |
| `Enter`, `Esc` | the field of a value | Apply the new value; leave the value as it is | yes |
| `⌘Enter` / `Ctrl Enter`, `Esc` | JSON editor | Apply the new JSON; leave the record as it is | yes |
| `⌘Enter` / `Ctrl Enter` | export dialog | Export | yes |
| `Esc` | popover, menu, dialog, drawer (focus inside), field card | Close | yes |
| `↑` `↓` `Home` `End` | menus, recent queries, the list of the Open dialog | Move | yes |
| `↑` `↓` | the list of files | Move along the names, or along the boxes | no |
| `Enter`, `Space` | the name of a file | View only this file | no |
| `Space` | the box of a file | Add it or take it out | no |
| `⌘A` / `Ctrl A` | the list of files | View all files | no |
| `→` / `←` | field / field card | Enter / leave the card | yes |

The line keys ignore any pressed with `⌘`, `Ctrl` or `Alt`. Every shortcut the dialog lists is handled by the code.

Shortcuts dialog (title `Keyboard shortcuts`, button `Close`, 2 columns), with the words of the product:

| Section | Entries (meaning: key) |
|---|---|
| Filter | Go to the search: `/` · Go to the records: `Enter` · In the empty search: take its field away: `Esc` · In the empty search: take its field away: `Backspace` · Open the filter: `F` · Apply the filter: `⌘Enter` / `Ctrl Enter` · Accept a completion: `Tab` · Open completion: `↓` · Open completion: `Ctrl Space` · Move in the completion list, accept: `↑ ↓ Enter` |
| Move | Previous, next line: `↑ ↓` · Next, previous value of a record: `. ,` · Page down (Shift: up): `Space` · Page up, down: `PgUp PgDn` · First, last record: `Home End` · Go to a record or percentage: `G` · Back to the parent list: `Backspace` |
| Collapse and expand | Expand, collapse: `→ ←` · Expand a record fully: `Shift →` · Expand a record fully: `⌥ click` / `Alt click` |
| Edit | Edit the current value: `Enter` · Edit a value: `Double-click` · Apply the new value: `Enter` · Leave the value as it is: `Esc` · Apply the new JSON of a record: `⌘Enter` / `Ctrl Enter` · Leave the record as it is: `Esc` · Undo: `⌘Z` / `Ctrl Z` · Redo: `⇧⌘Z` / `Ctrl Shift Z` · Redo: `⌘Y` / `Ctrl Y` · Save: `⌘S` / `Ctrl S` |
| General | Open files: `⌘O` / `Ctrl O` · Export, in the export dialog: `⌘Enter` / `Ctrl Enter` · All sessions: `Shift S` · Indexes of the list on screen: `I` · This list: `?` · Add a filter with "and": `Shift click` · Add a filter with "and": `Shift Enter` · Close a menu, dialog or card: `Esc` · Move in a menu or the file list: `↑ ↓ Home End` · Into the card of a field and back: `→ ←` |

Below them stand four sentences about writing a filter inside of a query.

---

## 11. Wording

`N`, `P`, `FILE`, `NAME`, `FILTER` stand for values. Messages already tabled in sections 5 (cheat sheet, completion details) and 6 (reasons) are not repeated.

**Page and top bar**: `bigjson · preview` · `Toggle sidebar` · `Open…` · `Keyboard shortcuts` · `Switch theme`

**Sidebar**: `Files` · `Open files` · `Drop files anywhere to open` · `Fields` · `Find a field` · `No matching field` · `Reading a sample…` · `Has pending changes` · `More`, `Show in Finder`, `Show in Explorer`, `Open the folder`, `Reopen as JSON`, `Reopen as JSONL`, `Close the others`, `Find a file`, `No matching file`, `Close N files` (all ten **[product]**) · `Close` · `Close FILE` · `indexing N%` · `records` · `billion` · `Types seen` · `In numbers` · `Top values` · `Filters` · `minimum` · `median` · `p95` · `maximum` · `≈P look like FORMAT` · `of the strings ` · `About PATH` (card label)

**Filter bar**: `Filter` · `Schema check` · `Filter records, such as level == "error" and latency_ms > 500` · `Zoom into a list to filter its records` · `Enter to apply` · `N so far` · `1 match · P`, `N matches · P` · `Clear the filter` · `Clear` · `Recent filters` · `Filter syntax` · `Bulk edit` · `Filters you use appear here` · `Add star` · `Keep at the top` · `Remove star` · `Click to use it. Shift click to add it with "and".` · `MESSAGE (column N)`

**Filter errors**: `Missing closing quote` · `This text has an escape that JSON does not allow` · `Missing closing "/"` · `This regular expression is not valid` · `Unexpected "c"` · `This ")" has no matching "("` · `Unknown operator "x"` (or `Unknown operator "x". Did you mean "y"?`) · `Expected "and" or "or" before x` · `"matches" needs a regular expression such as /time ?out/i` · `"OP" needs a text. Use "matches" for a regular expression.` · `Expected a type or format after "is"` (or `"is not"`) · `Unknown type "x"` (+ suggestion) · `Expected a list such as ["a", "b"] after "in"` · `Expected a value in the list` · `Missing "x"` · `Expected a value after "x"` · `Expected a field or a value` · `"x" is not a real date` · `Unknown field "$x". Use $line, $bytes, $valid, $raw.` · `Unknown function "x"` (+ suggestion) · `"NAME" is written NAME(args)` · `"NAME" needs a field name` · `Expected a field name after "."` · `Expected a position such as [0], or [*]` · `Expected a field path such as user.email`

**Suggestion strip**: `Suggested` · `More…` · `All suggestions` · `Show or hide suggestions` · `Hide suggestions` · `Show suggestions` · `Reading a sample…` · `N items · Zoom in` · `Values` · `Missing fields` · `Type outliers` · `Format outliers` · `Numbers` · `Nulls and empties` · `Broken records` · `Large records`

**View bar**: `Collapse all` · `Expand all` · `1` `2` `3` `All` · `Colors` · `Wrap`

**Data view**: `Searching…` · `Searching… N records checked` · `no match in the next 2,000,000 records (preview limit)` · `No record matches the filter` · `Every record fits the schema` · `No record fits the schema` · ` within 2,000,000 records of here (preview limit)` · `Clear the filter` · `Back to the filter` · `not valid JSON` · `no longer matches` · `Stays listed until the filter is applied again` · `Show more` · `… +SIZE` · `N items` · `N keys` · `new`

**Row actions**: `Search in …` · `Search` · `Copy value` · `Filter by this` · `Restore` · `More` · `Copy path` · `Copy record as JSON` · `Edit` · `Edit record as JSON` · `Insert record below` · `Duplicate record` · `Delete record` · `Restore record` · `Zoom in` · `Show in context` · `clears the filter`

**Editors**: `New value as JSON` · `Not valid JSON. Text needs double quotes, as in "warn".` · `Record as JSON` · `Valid JSON` · `Not valid JSON: MESSAGE` · `Cancel` · `Apply`

**Pending bar, confirmation, drawer**: `1 pending change` · `N pending changes` · `Changes` · `Undo` · `Redo` · `Discard all` · `Save` · `Writing a new copy… N%` · `Discard all changes?` · `This discards 1 pending change to FILE. The file on the disk stays as it is.` · `This discards N pending changes to FILE. The file on the disk stays as it is.` · `Changes` · `No pending changes. Double-click a value to edit it.` · `Go to this record` · `Revert this change` · `Revert` · `whole record` · `deleted`

**Bulk edit and export**: `Set a field…` · `Remove a field…` · `Rename a field…` · `Delete matching records…` · `Export matching records…` · `Delete matching records` · `Set a field` · `Remove a field` · `Rename a field` · `Export matching records` · `Where ` · `Field` · `Value as JSON` · `New name` · `N records affected` · `, still counting` · `N records to export` · `The record` · `First N records` · `Record N` · `(missing)` · `Add to pending changes` · `The new name is one word, without dots or brackets` · `The value must be JSON: text needs double quotes` · `Write to` · `Format` · `JSONL, one record per line` · `JSON array` · `Export`

**Schema**: `Inferred schema · N fields` · `Edited schema · N fields` · `Reading a sample…` · `Does not fit` · `Fits` · `Show every kind` · `Edit schema` · `1 record does not fit` · `N records do not fit` · `1 record fits` · `N records fit` · `Schema` · `Valid schema` · `Not valid JSON: MESSAGE` · `A schema is a JSON object` · `Reset to inferred` · `Preview supports: …` · `Counting…` · `Every record counted so far fits the schema`

**Files**: `Open files` · `Path` · `Recent` · `JSON files` · `All files` · `Which files` · `Folder` · `Open file` · `Open N files` · `Cancel` · `Close FILE?` · `It has 1 pending change. It will be lost. The file on the disk stays as it is.` · `It has N pending changes. They will be lost. The file on the disk stays as it is.` · `Close without saving` · `Close stdin?`, `Close stdin and N other files?`, `bigjson stops reading the piped data.`, `The copy of stdin is deleted. The piped data cannot be opened again.`, `The other files stay on the disk as they are`, `Close and delete` (all **[product]**) · `Drop to open` · `JSON, JSONL, NDJSON · any size` · `Opening the dropped file` · `Opening N dropped files` · `Locating NAME on the disk…` · `Found: ` · `This file cannot be found. Browsers do not reveal where a dropped file lives.` · `Paste its full path` · `Full path` · `Open a copy (needs SIZE free)` · `Preview only: nothing was opened.` · `Done` · `Drop JSON or JSONL files here` · `Open files…` · `Or run: npx @bigjson/cli big.jsonl`

**Status bar and Go to**: `indexed` · `indexing N%` · `N records` · `1 key` · `N keys` · `Counting… N%` · `Counting stopped at N%` · `counted in S s` · `counted first N (preview limit)` · `Cancel` · `Go to a record` · `Record N · P` · `Key number N · P` · `Preview · sample data` · `Go to` · `Go to record` (input label) · `1204331, 60%, first or last` · `A record number up to N, a percentage, first or last` · `Enter a number, a percentage, first or last`

**Toasts**: `Copied` · `The browser did not allow copying` · `Zoom in to copy from this list` · `Zoom in to edit this list` · `Zoom into a list to filter its records` · `Wait until the save is done` · `Restore the record before editing it` · `Duplicated below` · `A bulk change deletes this record. Revert it in Changes.` · `Added to pending changes` · `Saved (preview: nothing was written)` · `Preview only: no file was written` · `Preview only: just the sample files can be opened` · `Preview only: nothing was copied`

Sizes use decimal units `B KB MB GB TB` (1,000 steps); counts use `en-US` grouping.

---

## 12. What is simulated (do not port as product behavior)

`Preview · sample data` in the status bar marks the preview. No file is read or written. Copying to the clipboard and storing the theme are real.

### Sample files

All four are listed at start; the first is active. Records are generated from the record number, the same every time.

| File (folder) | Format, size label | Records | Oddities |
|---|---|---|---|
| `events-2026-12.jsonl` (`/var/log/shop/`) | JSONL, `560 MB` | 1,000,000 | Log events in time order. Levels about info 91.4%, warn 5.4%, error 3.1%, debug 0.1%. `latency_ms` is a string in 0.3%; `user.id` missing in 1.2%; `user.email` invalid or empty in 0.4%; `user.plan` often null; `trace_id` missing in 17%; `items` only on order events (10%); `error` only on errors; 0.05% of lines cut off (broken) |
| `orders.json` (`/data/exports/`) | JSON, `312 MB` | 250,000 | The root is an object: `generated_at`, `meta`, `orders` (the lazy list). `notes` mostly null, sometimes very long (tests `Show more`) |
| `users.jsonl` (`/data/exports/`) | JSONL, `19 MB` | 48,210 | `last_seen` null in 11%; `logins` 0 in 6%; `referrer` present in 40% |
| `clickstream-2026.jsonl` (`/mnt/archive/`) | JSONL, `412 GB` | 1,200,000,000 | `user_id` null in 38%; `event` mostly `view`, `purchase` rare. Exceeds the count limit |

Sample e-mail addresses use `example.com`, `example.org`, `mail.example.net`, `shop.example`.

### Simulated behavior and timings

| Thing | In the preview |
|---|---|
| Indexing | 2.5s of progress after a file's first activation, refreshed every 80ms; affects only the sidebar and status text |
| Save | 2s of progress (60ms steps); changes are then kept in memory and no longer called pending |
| Export | a toast only |
| Open dialog | a made-up folder tree (under `/data`, `/mnt`, `/var`, `/Users`), with a made-up recent list. Only the four sample files open |
| Drop | answers after 1,000ms + 350ms per file; files alternate "found" (first, third, …; in the made-up Downloads folder of a user called `you`) and "not found" |
| Sizes, dates, folder paths | fixed labels |

### Preview limits

| Limit | Value |
|---|---|
| Records one counting pass visits | 1,000,000 |
| Records one search passes | 2,000,000 |
| Field profile sample | the first 20,000 records plus 20,000 spread over the rest (all, if 40,000 or fewer) |
| Schema keywords | the list in the drawer |
| Bulk preview search | 250ms, 3 records |

### Internal tuning (implementation values, not behavior to specify)

Search slice 12ms per frame; counting reports about every 120ms, checks for newer requests every 40ms; 400 row elements pooled; 3,000 records of lines cached; blocks of 512 records, at most 40,000 cached. New records have fractional ids.

Interface timings that are behavior: stale dimming 150ms; error delay 800ms; schema apply 300ms; field card 350/80/200ms; row actions return 140ms; flash 900ms; toast 3.5s.

---

## 13. Accessibility as built **[product]**

This section says what the product does, for the whole page. The schema check is not in it. Sections 18, 19, 21 and 23 have the roles of their parts; here stands what holds everywhere, and what they leave out.

### Roles and names

| Element | Roles and attributes |
|---|---|
| Page | `lang="en"`; a hidden `h1` `bigjson`; the icon sprite, the wordmark, the scrollbar with its marks, and the colored copies behind the code fields are `aria-hidden` |
| Buttons with a sign alone | `aria-label`, and the same words as `title` |
| Sidebar | `aside`, label `Files and fields`; its button `Toggle sidebar` has `aria-expanded` |
| List of files | `ul`, label `Files`; the name of a file is a button, with `aria-current` when that file is in view alone |
| Box of a file | `role="checkbox"`, `aria-checked`, label `NAME in view`; that of `All files` says `All files in view` and can be `mixed` |
| `More` of a file | `aria-haspopup="menu"`, named by itself and the file: `More NAME`. `×` is `Close NAME`. Unsaved changes are an image with a name |
| Main part | `main`; without a file its label is `No open files` |
| Bar above the records | `role="search"`; `Filter` has `aria-haspopup="dialog"`, `More` `aria-haspopup="menu"`, both with `aria-expanded` |
| Breadcrumb | `nav`, label `Place in the file`; the last part has `aria-current` |
| Records | `role="region"`, label `Records`, `tabindex="0"`; the rows are a `role="list"` of `listitem`, and the current line has `aria-current="true"` |
| Buttons of a line | `role="group"`, label `Actions for this line`; `Search in …` or `Search`, `Copy value`, `Filter by this`, `More` |
| Bar of a changed line | an image with the name `New record`, `Changed` or `Deleted` |
| Popovers, field card | `role="dialog"` with a label, not modal |
| Menus | `role="menu"`, with `menuitem`, `menuitemradio` or `menuitemcheckbox`. In `More` above the records an entry that is off has `aria-disabled`, stays in reach of the keys, and shows its reason. |
| Dialogs | a native modal `dialog`, `aria-label` its title, `aria-describedby` the sentences with which it begins |
| Drawer | `aside`, labeled with its panel: `Changes`, `Indexes`; not modal |
| Stars | `aria-pressed`, named `Add star` or `Remove star` |
| Filter as a tree | each level is a `role="group"` named by what it asks for: `all must pass`, `one is enough`, `not all pass`, `none passes`. The boxes are `combobox` with the names `Field`, `Comparison`, `Value` |
| Completion | `role="listbox"`, label `Completions`; rows `role="option"` with `aria-selected`; the field names the row in `aria-activedescendant` |
| Files in the Open dialog | `role="listbox"`, `aria-multiselectable`, rows `option` with `aria-selected`; breadcrumb `Folder` |

### What is said without being asked

| What | How |
|---|---|
| The line to which a key has moved; a value that `.` or `,` has picked | a hidden `role="status"` in the records. Of keys that come fast, only the last one is heard. A pointer says nothing |
| The count of a search | `role="status"`, with `aria-busy` until it is complete |
| Notes at the lower edge, `Undo is done`, `Redo is done`, the number of pending changes, the state of the filter popup, what a jump is waiting for, no match | `role="status"` |
| A wrong value, a refused filter or query, what a dialog could not do | `role="alert"`; the field has `aria-invalid` where it is one value |
| The file on the disk has changed, a program writes to the old file, the connection is lost | a banner with `role="alert"` |
| The file has changed since the session was used, files that were not opened | a banner with `role="status"` |

`Home` and `Go to record` say the record they lead to. `Page Up`, `Page Down`, `Space` and `End` make no line the current one, and say nothing.

### The sentence of a line

It begins with what the line is. Texts of the file are cut and stand on one line.

| Line | Sentence |
|---|---|
| A collapsed record, list or object | `Record 5, collapsed, 3 keys`; `tags, collapsed, 2 items`; without the number while it is not known |
| An expanded one, and its last line | `Record 5, expanded, 3 keys`; `Record 5, end` |
| A value | `level: "error"` |
| A long text that is not read yet | `NAME, a text of SIZE` |
| A broken record | `Record 5, not valid JSON: REASON` |
| A number that is an estimate, or none | `About record 5`; `Record` |
| A record that is a key of an object | `Record 5, KEY, collapsed` |
| With pending changes | `, new record`, `, deleted`, `, changed`; then `, no longer matches` |
| With several files in view, on the first line of a file and on the first one after another file | `NAME, ` before the sentence |

### Where the focus is

- `Tab` goes through the page in the order in which it stands there. The records are one stop; the buttons of the current line come behind it.
- A menu, a popover and the filter popup give the focus back on `Esc` to where it was; `Tab` closes a menu. The field card gives it back to its field, and a drawer to what had it before, else to the records.
- A dialog keeps the focus inside. After it the focus is where it was; if that is gone, on the records, or on `Open files…` when no file is open.
- After an edit, a rename, and most entries of the menu of a line the focus is on the records. A file, a star or a change that goes gives the focus to the next one.
- The arrows, `[…]`, `{…}` and `Show more` in the records are no stops: `→` and `←` do their work, and `Enter` opens the full value.

### Keys

Everything can be done by keyboard: sections 10 and 23 list the keys. Two things have another way there: the scrollbar (`PgUp PgDn Home End`, and `G` with a percentage), and dropping a file (`Open…` with its path). Letters and signs do nothing while a field has the focus, and no global key does while a modal dialog is open.

### Contrast, focus and movement

- Every color of words, of data and of marks reaches 4.5 to 1 on every background of section 2, in both themes; muted words also on a chosen row. A button that is off may be fainter.
- The edges of fields and the thumb of the scrollbar reach 3 to 1, and so does the outline of what has the focus: 2px, or 1px around a field and around the records.
- No state is told by color alone: a changed line has its bar with a name, a broken record its reason, an error its sentence.
- With reduced motion nothing is animated. Where the system sets the colors (`forced-colors`), old rows and an old preview are gray, and a choice keeps the arrow of the system.
- The buttons of the bar and of the popup are large enough for WCAG 2.2, target size, at 1280, 700 and 390px.

**Not tried:** a screen reader in use, Firefox and Safari with this version, and a finger on a real screen.

---

## 14. Module map

All in `design/mockup/js/`. "Logic" means no DOM or UI code.

| Module | What it does | Kind |
|---|---|---|
| `app.js` | Entry point; wires panels; top bar, breadcrumb, view bar, nothing-matches message, theme, sidebar | UI |
| `session.js` | Page state and all actions; topics for panels; talks to the worker and the scroller | Controller (no direct DOM; uses `Worker` and `Scroller`) |
| `files.js` | Per-file and per-container state, line and error caches, simulated indexing | Logic |
| `view.js` | Visible records of a container under a filter and edits; neighbor search with time and count limits | Logic |
| `lines.js` | Record to display lines; which are expanded | Logic |
| `scroller.js` | Virtual scroller: anchor, drawing, current line, line keys | UI |
| `scrollbar.js` | Custom scrollbar and density marks | UI |
| `render.js` | Display line to element; syntax colors, marks, reasons | UI |
| `rowactions.js` | Clicks and keys in the data view; row action group and menus | UI |
| `editing.js` | Inline edit, JSON editor, insert, duplicate, delete, restore | UI |
| `changes.js` | Change log, overlay, undo/redo, bulk effect, change wording | Logic |
| `pending.js` | Pending bar, discard confirmation, Changes drawer | UI |
| `bulk.js` | Bulk edit and export dialogs | UI |
| `filterbar.js` | Filter input coloring, errors, summary, history, cheat sheet | UI |
| `completion.js` | Completion list | UI |
| `query.js` | Compiles a filter to a test; public entry of the language | Logic |
| `query-parse.js` | Tokenizer, parser, path reading and writing, error messages | Logic |
| `query-complete.js` | What may come next at the caret; type badge | Logic |
| `conditions.js` | Filters for `Filter by this` | Logic |
| `predicate.js` | Filter or schema description to a record test | Logic |
| `profile.js` | Sampled field profile and suggestions | Logic |
| `schema.js` | Schema inference and validation | Logic |
| `schemapanel.js` | Schema bar and drawer | UI |
| `suggestbar.js` | Suggestion strip and popover | UI |
| `sidebar.js` | File list, field list, field card | UI |
| `openfiles.js` | Simulated file browser and drop | UI (simulation) |
| `statusbar.js` | Status bar, density feed, Go to | UI |
| `help.js` | Global shortcuts and their dialog | UI |
| `drawers.js` | The one right-hand drawer | UI |
| `layers.js` | Popovers, menus, dialogs, toasts | UI |
| `dom.js` | Element helpers and key labels | UI helper |
| `formats.js` | String formats, type names, deep equality | Logic |
| `format.js` | Number, percent, size and time formatting | Logic |
| `record.js` | Record object and `$` fields | Logic |
| `recount.js` | Adjusts a count after edits without a new pass | Logic |
| `data.js` | Generated sample files | Logic (simulation) |
| `worker.js` | Web Worker: counting pass and field profile | Logic |

---

## 15. Sessions **[product]**

The preview has no sessions. Everything in sections 15 to 18 is **[product]**, for phase 2x. It uses the controls of section 3 and adds no new kind. Rules: the design document, section 14a. "Browser tab" is written in full here, because a file is sometimes called a tab too.

### The session button

In the top bar, after the wordmark and before the divider.

```text
[=] bigjson  [ api errors v ] |  ~/logs/ events.jsonl  JSONL          Open…  ?  o
[=] bigjson  [ No session v ] |  ~/logs/ events.jsonl  JSONL          Open…  ?  o
```

- Shows the name of the open session, or `No session` in the muted color. At most 180px wide, cut with an ellipsis; the tooltip has the full name.
- A click opens a menu. With a session: `Rename…`, `Duplicate…`, `Leave the session`, divider, the five other sessions that were used last, divider, `New session…`, `All sessions…`, `Storage…`. Without one: `Save as session…` (only when a file is open), divider, the five sessions, divider, and the same three.
- In the menu, a session that is open elsewhere is disabled, with the hint `open elsewhere`.

### The dialog `Sessions`

`All sessions…`, or `Shift S`. A dialog of 560px (section 1, "Dialogs").

```text
+ Sessions ------------------------------------------------ x +
|  Find a session                                             |
|                                                             |
|  > api errors                    open      3 files          |
|    events.jsonl, users.jsonl, …      1.2 GB   Now       ... |
|                                                             |
|    march import                            212 files        |
|    part-0001.jsonl, part-0002.jsonl, …  96 MB   2 days  ... |
|                                                             |
|    old audit                 open elsewhere  1 file         |
|    audit.json                         4 MB   3 weeks    ... |
|                                                             |
|    broken-one-11aa22bb       cannot be read                 |
|                                                             |
|  In ~/work/shop/sessions                                    |
|                          [ New session… ] [ Open ]          |
+-------------------------------------------------------------+
```

- A list (`role="listbox"`), the one used last first. Each row: name; its state, when it has one (`open`, `open elsewhere`, `cannot be read`); number of files; the first three file names; size on the disk; last use (`Now`, `5 minutes`, `2 days`, then the date).
- `↑` `↓` `Home` `End` move, `Enter` or a double-click opens. `Open` is disabled for the open session and for one that is open elsewhere or cannot be read.
- `More` in a row: `Open`, `Rename…`, `Duplicate…`, divider, `Delete…` (danger). For the open session, `Delete…` is disabled with the hint `Leave it first`. For one that cannot be read, only `Delete…`.
- `Find a session` filters by a substring of the name or of the three file names, in any case. It is there from eight sessions on.
- Below the list: `In FOLDER`, the folder of the sessions.
- Without sessions: `No sessions yet. A session remembers files, filters, places and indexes.` and `New session…`.
- The dialog stays open after a rename, a duplicate or a delete, and the focus goes to the changed row, or to the next one after a delete.

### New, rename, duplicate, delete

| Dialog | Content | Buttons |
|---|---|---|
| `New session` | `Name`; when files are open, two choices: `Keep the N open files` (chosen) and `Start empty` | `Cancel`, `Create` |
| `Save as session` | `Name`, with the name of the active file without its extension, selected; `Remembers the open files, their filters and places`. While copies are being copied: `Copying N files…`. While piped data still arrives: `Piped data is still arriving. Save without it?` with `Save without it` | `Cancel`, `Save` |
| `Rename session` | `Name`, selected | `Cancel`, `Rename` |
| `Duplicate session` | `Name`, with `NAME copy`; `Indexes are built again when it is opened` | `Cancel`, `Duplicate` |
| `Delete NAME?` | `This deletes the session, its filters, indexes and copies (SIZE). Your files stay as they are.` When it has copies of piped data: `It also deletes N copies of piped data. There is no other copy.` | `Cancel`, `Delete` (destructive) |

An error stands below the field at once when `Enter` or the button is pressed: `A name has 1 to 64 characters, without / and \` · `There is a session NAME already`.

### Switching

- Opening another session closes all files. The button in the top bar shows the new name at once, and the data view shows `Opening NAME…` until the first file is there.
- When something would be lost or cut off, one dialog asks. Its text is the sentence of the server, which names every reason, such as `An export is running. Stop it and switch?` or `The piped data is in no session. Delete it and switch?`. Title `Switch anyway?`, buttons `Cancel`, `Switch anyway`. With pending changes, and while a file is saved, title and button are those of section 21, "Questions before changes are lost".
- Every browser tab follows. One in which nobody asked for it shows the toast `Session NAME was opened in another tab`.
- `Leave the session` closes all files and shows the empty screen. Toast: `You left NAME. Everything in it is saved.`

### Restoring

- The active file comes first, at its place and with its filter. The filter counts again. Other files restore when they are activated, as on a change of files (section 8).
- When the file has changed: a banner like that of a changed file, but quiet: `This file changed since the session was used. The place can differ.` with `×`.
- A filter that no longer compiles stays in the input as a draft, with its error; all records are shown.

### Files that are not there

They stay in the file list, below the open ones, in the muted color. They cannot be made active.

```text
  Files 3
  | events.jsonl
  |   JSONL · 2,953,052 records · 1 GB
    users.jsonl                         ...
      Not found
    prices.json                         ...
      Not opened: somebody else made this session
```

- The second line has the reason: `Not found` · `You are not allowed to read it` · `Not opened: somebody else made this session` · otherwise the message. The tooltip has the full path.
- A click, `Enter`, or `More` opens a menu: `Try again` (or `Open` for one that was not opened on sight), `Find it…` (the Open dialog, which picks one file), divider, `Remove from the session`.
- When files were not opened on sight, a banner above the data view: `This session was made by somebody else. N files were not opened.` with `Show them` (a dialog with their full paths) and `Open them all`. Files inside the project are open already (design document, section 14a, "What is trusted").
- With all files missing, the content shows `None of the files of this session can be opened`, with the list in the sidebar.

### The empty screen

```text
        Drop JSON or JSONL files here
               [ Open files… ]
        Or run: npx @bigjson/cli big.jsonl

        Continue with
        api errors          3 files     2 days
        march import      212 files     3 weeks
        All sessions…
```

- `Continue with` lists at most five sessions, the one used last first, as buttons. It is left out when there are none.
- With an open session that has no file: `NAME has no files yet` in place of the first line, and no list.

### Closing a file

With a session, closing a file removes it from the session. When it has indexes on fields, bigjson asks: title `Remove FILE from the session?`, text `Its N indexes (SIZE) are deleted. The file stays as it is.`, buttons `Cancel`, `Remove`. For the copy of a dropped file the text ends with `The copy is deleted too, and the file that you dropped stays as it is.`

For piped data, the question of section 8 comes instead (`Close stdin?`, `Close stdin and N other files?`), with the sentence about the indexes added. A session can hold several of them. When more than one is to be closed: title `Close N files with piped data?`, or `Close N files with piped data and M other files?`, and the text `Their copies are deleted. The piped data cannot be opened again.` The sentence that bigjson stops reading comes first when one of them is still arriving. `Close the others` and `Close N files` ask once for all files together: `Remove N files from the session?`, `The indexes of M of them (SIZE) are deleted. The files stay as they are.`

### bigjson has stopped

With a session, the command in the message of a lost connection has `--session=NAME` in place of the list of files, and `--session-dir=FOLDER` before it when the sessions lie in a folder that was given with `--session-dir`.

The command is pasted into a shell, and somebody else may have chosen the name. The folder is quoted as the paths of files are. The name stands bare when it has only letters, digits and `_ . / : -`, and otherwise in double quotes, which every shell reads. It cannot be quoted safely when it has a control character, a curly quote or one of `` $ ` % ! " \ ``. When the name or the folder cannot be quoted safely, there is no command, and the message says `Start it again with this session`.

---

## 16. The panel `Indexes` **[product]**

A drawer (section 1, "Drawer") for the container on the screen. Opened by `Indexes…` in the file's `More` menu, by `Index this field` in the field card, by the hint in the status bar, or by `I`.

```text
+ Indexes ----------------------------------------- x +
|  events.jsonl                                       |
|                                                     |
|  RECORDS                                            |
|  Where each record starts                           |
|  ready · 185 kB · today, 14:02                      |
|                                                     |
|  FIELDS                                     2 of 16 |
|  level                                          ... |
|  ready · 3 MB · today, 14:02                        |
|  ts                                             ... |
|  building 40% · 38 MB                               |
|  [=========>                ]                       |
|                                                     |
|  [ Field to index                      v ] [ Add ]  |
|                                                     |
|  An index makes filters on its field fast, also     |
|  when the file is larger than your memory. Filters  |
|  that search the whole record do not use it.        |
|-----------------------------------------------------|
|  [ Rebuild all… ]                                   |
|  41 MB of 50 GB used                     Storage…   |
+-----------------------------------------------------+
```

| State | Second line |
|---|---|
| `building` | `building N% · SIZE` with a 2px progress bar; `More` has `Stop` |
| `ready` | `ready · SIZE · TIME` |
| `stopped` | `stopped at N% · SIZE. The built part is used.` |
| `failed` | the message in the danger color, for example `There is not enough space for the index` |

- `More` on a field: `Stop` (only while it builds; it stops every index of this list that is being built), `Continue` (only when it is stopped or has failed), divider, `Delete` (danger, without a question: it can be built again).
- `Rebuild all…`, only with a session, reads the file again and builds all its indexes anew. It asks first: title `Rebuild the indexes of FILE?`, text `bigjson reads the whole file again. Do this when the file was changed and its records or counts look wrong.`, buttons `Cancel`, `Rebuild`. The place on the screen stays, as after a reload.
- Adding: an input with the field names of the profile, those of the applied filter first. `Enter` or `Add`. For a field inside a list, a note below the input: `items is indexed: items[].price is a part of it`. Several can be added one after the other.
- After a delete the focus goes to the next row, or to the input.
- Why nothing can be added, in the place of the input:

| Reason | Text |
|---|---|
| no session | `Indexes are kept in a session` with the button `Save as session…` |
| small | `This file is small: filters on it are fast without an index` |
| inside a line | `A list inside a record cannot be indexed. Go back to the file.` |
| 16 fields | `16 fields are indexed. Delete one to add another.` |

**In the field card** (section 3), below the filters: `Index this field`, or `Indexed`, or `Indexing N%`. Not shown for a small file, and not without a session.

**In the sidebar** a file whose indexes on fields are being built has the line `indexing level 40%` in place of its records, and its progress bar. The index of the records comes first.

### In the status bar

- When indexes answered at least half of the file: `N matches · P% · counted in S s · index`. The tooltip of `index`: `Answered from the indexes on level, ts`.
- When a count took longer than one second, and the filter reads fields without an index that could have one: a button at the end of the group, `Index level`, or `Index 2 fields`. A click opens the panel and adds them. Without a session it opens `Save as session…` first. It is shown once for each filter, and never for a small file. This is the only suggestion of an index.

---

## 17. The dialog `Storage` **[product]**

`Storage…` in the menu of the session button. 560px.

```text
+ Storage ------------------------------------------------- x +
|  SESSIONS                                          1.3 GB   |
|  api errors    open     Indexes 1.2 GB   Copies –           |
|  march import           Indexes 96 MB    Copies –       ... |
|  old audit              Indexes –        Copies 4 MB    ... |
|                                                             |
|  Indexes not used for 30 days            96 MB   [ Clear ]  |
|  Index cache of files without a session  310 MB  [ Clear ]  |
|  Copies outside of sessions              12 MB   [ Clear ]  |
|                                                             |
|  Indexes on fields: 1.2 GB of 50 GB                         |
|  In ~/.local/share/bigjson                                  |
|                                                  [ Close ]  |
+-------------------------------------------------------------+
```

- The sessions, the largest first. `More`: `Open`, `Delete…`, as in the dialog `Sessions`.
- `Clear` works at once and without a question: everything that it clears is built again when it is needed. Only for copies it asks: `Delete the copies (SIZE)?`, `Copies of dropped files are deleted. Your own files stay as they are.` A button is disabled when there is nothing to clear.
- While it works: `Clearing…`. Then the row shows `0 B`, and a toast says `Freed SIZE`.
- Before the sizes are there: `Adding up…`.

---

## 18. Sessions and indexes: keyboard, narrow windows, wording, roles **[product]**

**Keyboard**

| Key | Where | Action | Dialog |
|---|---|---|---|
| `Shift S` | global, not while typing | All sessions | yes |
| `I` or `i` | global, not while typing | Indexes of the list on the screen, or closes the panel | yes |

They stand in the shortcuts dialog under `General`, after `Open files`. Every other control here is a button, a menu, a list or an input, and works by the rules of section 3. All of it can be done without a pointer.

**Narrow windows.** At 900px and less the session button shows only its icon (`i-layers`) and the arrow; its label for screen readers stays the full text. At 380px every dialog is as wide as the window minus 32px, the rows of `Sessions` and `Storage` put their figures on a second line, and the drawer `Indexes` covers the content.

**Words that are not above**: `Session` (label of the button for screen readers: `Session: NAME`, `Session: none`) · `Save as session…` · `New session…` · `All sessions…` · `Leave the session` · `Opening NAME…` · `The session cannot be saved: REASON` (toast, once) · `The session NAME is open in another bigjson` · `The session NAME cannot be read: REASON` · `Session NAME was saved` · `Renamed to NAME` · `Deleted NAME` · `Index this field` · `Indexed` · `Continue` · `Rebuild all…` · `Remove from the session`.

**Roles**

| Element | Roles and attributes |
|---|---|
| Session button | `aria-haspopup="menu"`, `aria-expanded` |
| List in `Sessions` | `role="listbox"`, rows `role="option"` with `aria-selected`; the state of a row is a part of its text |
| A file that is not there | a button with the name and the reason; not `aria-disabled`, because it opens a menu |
| Progress of an index | `role="progressbar"` with `aria-valuenow`, labeled with the field. Changes are not announced; the end is, through one `role="status"` for the panel: `level is indexed` |
| Errors in the dialogs | `role="alert"` |

**What the demo server shows.** Three sessions, kept in memory: `api errors` with the samples `events` and `users`, `march import` with `orders`, and `old audit`, which is open elsewhere. Indexes are built in the steps of the option `indexing`, and never change a result. Sizes are made up, and stable.

---

## 19. Export with a query **[product]**

The dialog that the button `Export…` opens. What a query is and what the formats are: [design document](2026-12-23-bigjson-design.md), section 11a.

```text
+ Export matching records ---------------------------------------- x +
|  Where level == "error"                                            |
|                                                                    |
|  Query                         [ Start from the fields ] [ clock ] |
|  +--------------------------------------------------------------+  |
|  | $.map(r => ({                                                |  |
|  |   time: r.ts,                                                |  |
|  |   who: { id: r.user.id }                                     |  |
|  | }))                                                          |  |
|  +--------------------------------------------------------------+  |
|  Unknown name "x". (line 2, column 9)                              |
|                                                                    |
|  Format [ CSV, a table with commas  v ]                            |
|  Values that are not there [ Leave them out  v ] [           ]     |
|  [ ] Write texts as they are     [ ] For Excel                     |
|                                                                    |
|  Preview                                                           |
|  +--------------------------------------------------------------+  |
|  | time,who.id                                                  |  |
|  | 2026-12-15T08:30:00Z,u-1                                     |  |
|  +--------------------------------------------------------------+  |
|  The first 20 outputs of 34 records                                |
|  1,204 records to export                                           |
|                                                                    |
|  Write to [ ~/logs/events.filtered.csv                          ]  |
|                              [ Cancel ] [ Download ] [ Export ]    |
+--------------------------------------------------------------------+
```

### The button and the title

- **The button `Export…`** is there for every list, also without a filter. This holds in place of the condition in section 3, which stays for the other entries of `Bulk edit`. With a filter that matches nothing it is disabled, as today. The title is `Export matching records` with a filter and `Export records` without; the line `Where …` is then `All records`. In a stage ([design document](2026-12-23-bigjson-design.md), section 8b) the line `In <chain>` stands above it, and the line `Where …` is left out while the filter bar is empty.

### The query

- **Query.** A field of 6 lines that grows up to 14, in the font of the data. Its placeholder is `Optional: what to make of each record, such as $.filter(level == "error").map(r => r.id)`. It starts with the draft of this container, else with the query of its last export. Colors, errors and the completion list are those of the filter bar (section 5); the language is that of the [Queries reference](2026-12-25-bigjson-queries-reference.md). An error at the end of the text waits 800 ms, as there. `Enter` starts a new line; `Tab` accepts a completion and otherwise leaves the field; `Ctrl Space` opens the list, and `↓` only on the last line; `Esc` closes the list and otherwise the dialog, whose draft stays. `Ctrl Enter` / `⌘ Enter` presses `Export`.
- **`Start from the fields`** is enabled as soon as the profile of the container on the screen knows a field of the record itself. A click asks the server for the query: `query.analyze` with an empty text. The empty text is asked for only here and when `Ctrl Space` is pressed in an empty field, which shows its offers. When the answer is there, its completion `query` is put into the field. Meanwhile the button is disabled. A key that the user presses in the field before the answer wins: nothing is put in then. When the answer has no such completion, the field says `These records have too many fields for this, or too long names. Write a query with those that you want.`
- **The clock** opens the queries that were used, as the history of filters does: click puts one into the field, the star keeps it, `Clear history`. Empty: `Queries you use appear here`.

### Format, name and settings

- **Format:** `JSONL, one record per line` · `JSON array` · `CSV, a table with commas` · `TSV, a table with tabs`. It changes the ending of `Write to`. An ending that the user has typed and that is none of `.jsonl` `.ndjson` `.json` `.csv` `.tsv` stays.
- **The name** of the new file and of a download is that of the file without its last ending, then `.filtered` when the view has a filter and `.export` when it has none, then the ending of the format: `events.filtered.csv`, `events.export.jsonl`. So an export never has the name of the file that it was made from.
- **Values that are not there:** `Leave them out` · `Write null` · `Write this value`, which shows an input for JSON, with the message `The value must be JSON: text needs double quotes`. Shown only with a query or for a table.
- **`Write texts as they are`**, with the note `Texts that begin with = + - @ or a tab can run as formulas in a spreadsheet`, and **`For Excel`** are shown only for tables.

| | `Values that are not there` | `Write texts as they are`, `For Excel` |
|---|---|---|
| JSONL or JSON, no query | hidden | hidden |
| JSONL or JSON, a query | shown | hidden |
| CSV or TSV, with and without a query | shown | shown |

### The preview

- **Preview.** 300 ms after the last change, and not while the query has an error: the last good one stays then, dimmed. Below it `The first N outputs of M records`, or `All N outputs of M records` when `end` is `all`; `None of the first 1,000 records gives an output`; when `end` is `time`, `N outputs so far, still looking for matching records`, and the preview is asked for again when the count of the view has moved, at most once in 2 seconds; with left out ones ` · 3 broken left out · 1 not finished`. For a table without a query the columns are those of the profile as it is at that moment; the preview is asked for again when the profile changes. It is text in a `<pre>`, with `white-space: pre`, at most 10 lines high, and scrolls both ways.

| `end` in the answer | Line below the preview |
|---|---|
| `limit` | `The first 20 outputs of 34 records` |
| `all` | `All 7 outputs of 7 records` |
| `limit`, no output | `None of the first 1,000 records gives an output` |
| `time` | `3 outputs so far, still looking for matching records` |
| any, with records left out | behind it ` · 3 broken left out · 1 not finished` |

### Notes, amount and the end

- **Notes.** With `whole`: `This query needs whole records and is slower`. For a table without a query: `The columns are the fields of the records. Start from the fields to choose them.`, and when the sample is not whole ` They come from a sample. A field that only few records have can be missing.`
- **Amount.** `N records to export`, as before; with a query `N records go into the query`. Broken ones: `N broken records are left out` for JSON, for tables and with a query.
- **At the end:** `Exported 1,204 records to PATH, 3 broken records left out, 1 not finished: the first is record 17`.

### Keyboard, narrow windows, wording, roles

| Key | Where | Action | Dialog |
|---|---|---|---|
| `Ctrl Enter` / `⌘Enter` | the export dialog | `Export`; nothing while the button is disabled | yes |
| `Enter` | query field | A new line; with the completion list open: accept | **no** |
| `Tab` | query field | Accept a completion; else to the next control | yes, as for the filter |
| `Ctrl Space`; `↓` on the last line | query field | Open completion | yes, as for the filter |
| `Esc` | query field | Close completion; else close the dialog. The draft stays | **no** |

"Dialog" says whether the shortcuts dialog lists the key, as in section 10. All of the dialog can be used without a pointer.

**Narrow windows.** At 480px and less the two selects stand below their labels; the field and the preview keep their height; the dialog scrolls.

**Words of the dialog**: `Export…` · `Export matching records` · `Export records` · `Where ` · `All records` · `Query` · `Optional: what to make of each record, such as $.filter(level == "error").map(r => r.id)` · `Start from the fields` · `These records have too many fields for this, or too long names. Write a query with those that you want.` · `Clear history` · `Queries you use appear here` · `Format` · `JSONL, one record per line` · `JSON array` · `CSV, a table with commas` · `TSV, a table with tabs` · `Values that are not there` · `Leave them out` · `Write null` · `Write this value` · `The value must be JSON: text needs double quotes` · `Write texts as they are` · `Texts that begin with = + - @ or a tab can run as formulas in a spreadsheet` · `For Excel` · `Preview` · `Write to` · `Cancel` · `Download` · `Export`. An error of the query is `MESSAGE (line N, column N)`, always with both numbers; the messages are in the Queries reference, section 11.

**Roles**

| Element | Roles and attributes |
|---|---|
| Query field | `textarea`, label `Query`, with `aria-haspopup="listbox"`, `aria-controls` and `aria-autocomplete="list"`: ARIA has no `combobox` with several lines; the colored copy is `aria-hidden` |
| Error of the query | `role="alert"` |
| Preview | `role="region"`, label `Preview`; it can be focused |
| Line below the preview | `role="status"` |

**What the demo server shows.** It runs queries itself, by the same reference and the same cases as the program. The preview and the numbers are those of the samples. An export writes no file, as before; it answers with the numbers of outputs, of broken records and of those that were not finished. The queries that were used are kept in memory, by the rules of the filters.

---

## 20. Stages **[product]**

Filters on filters, as a tree. What a stage and its rest are: [design document](2026-12-23-bigjson-design.md), section 8b. Where a container has no stage, nothing is new but the button `Next stage`: the chain and the panel come with the first stage and go with the last one.

```text
| STAGES 5                  | All records 2,000 › level == "error" 62 › api 29                 |
| v All records       2,000 | [ filter bar                  29 matches ] [Next stage] [Export…] |
|   v level == "error"   62 |
|     v api              29 |
|         latency_ms > … … |
|         the rest        … |
|       service == "auth" … |
```

### The chain

- A row above the filter bar: `All records`, then each stage down to the one on the screen, with `›` between them. Each part is a button with a label and a count, 22px high; its tooltip is the whole filter, or `The rest of FILTER`, at most 1,000 characters of it. The last one is marked. A label is cut with `…` at 180px.
- **A count** that is not known shows `…`. It is known when the stage was on the screen with an empty bar and was counted to the end. That of `All records` is the number of records of the container, once that is indexed. A count is forgotten when the file changes, and when a filter of its chain does.
- **When there is no room,** the parts between go into one button `…`, whose menu `Stages between` has their labels and counts; the top and the last two stay.
- A click on a part shows that stage at the place where it was left, with an empty bar. A click on the last part empties the bar.
- **While a stage is edited**, `Editing LABEL · Enter changes it, Esc leaves it` stands behind the chain, or below it when there is no room.

### Next stage

- The button stands between the filter and `Export…`, with the tooltip `Make this filter a stage (N)`. It is disabled while the bar is blank and while a stage is edited.
- It makes what stands in the bar a stage below the one on the screen. A text that was not applied yet is applied first, and when that is refused nothing more happens. Then the bar is empty. The records stay where they are, because they are the same ones.
- When there is a stage with this filter already, that one is shown.

### The tree

- A section `Stages` with their number, in the sidebar between the files and the fields. At most 35% of the height of the sidebar, then it scrolls. Rows of 26px, indented by 14px for each level, up to 6 levels.
- The first row is `All records`. A rest stands directly behind its counterpart. The stage on the screen has a mark at the left edge.
- **The label** is the name, else the filter; for a rest without a name `the rest`, when it stands beside its counterpart. Everywhere else, and when the counterpart is gone, it is `the rest of LABEL`. At most 200 characters of it stand on the page, cut between two signs and never inside one. Tabs and line ends are shown as spaces, and other control characters and the signs that turn or isolate a direction as `�`. A name with nothing to see, of spaces or marks alone, is kept, and the filter is shown for it. Where a label stands in a sentence, its direction stays its own.
- All rows are open at first. What the user closes stays closed as long as the page is open. When another stage comes on the screen, the rows above it open.
- A click shows the stage. `More` at the right, which is seen when the pointer or the focus is in the row, opens a menu: `Show` · `Rename…` · `Edit the filter` · `The rest` | `Copy as one filter` | `Delete…`. `All records` has only `Show`. A menu or a dialog about a stage closes when that stage, or one above it, is changed or deleted.
- **`Rename…`** opens a dialog. An empty name takes the name away. What the server refuses stands in the dialog.
- **`Edit the filter`** shows the stage and puts its filter into the bar, which has the focus then. `Enter` changes the stage, its rest and everything below both; `Esc` and the `×` of the bar leave it as it was. A filter that is refused is told under the bar.
- **`The rest`** shows the rest of the stage, and makes it when there is none. On a rest it leads to the counterpart.
- **`Copy as one filter`** writes the chain down to the stage as one filter with the same records.
- **`Delete…`** asks only when there are stages below. The rest of a deleted stage stays. When the stage on the screen goes, the nearest one above it is shown.

### An empty stage

In place of the records: `No records are left at this stage`, with the button `Back to LABEL` for the stage above. With a filter in the bar it is `No record matches the filter`, as before.

### What else is different in a stage

- `Show in context` in the menu of a line empties the bar and stays in the stage. With an empty bar it shows the record in the stage above, and its hint is `shows the stage above`.
- The export dialog has the line `In All records › LABEL › LABEL` above `Where FILTER`, which is left out when the bar is empty. The labels are those of the chain. Of the filter, at most 200 characters are shown, by the same rules as a label.
- The field list and the suggested filters stay those of the container.

### Keyboard

| Key | Where | Action | Dialog |
|---|---|---|---|
| `N` or `n` | global, not while typing | Next stage | yes |
| `Ctrl Enter` / `⌘Enter` | filter bar | Apply, and make it a stage. With the completion list open: accept, as `Enter` does | yes |
| `T` or `t` | global, not while typing | Go to the tree; nothing without a stage | yes |
| `↑ ↓ Home End` | tree | Move | **no** |
| `→` | tree | Open the row; when it is open, to the first row in it | **no** |
| `←` | tree | Close the row; when it is closed or has none in it, to the row above it | **no** |
| `Enter`, `Space` | tree | Show the stage | **no** |
| `F2` | tree | `Rename…` | **no** |
| `E` or `e` | tree | `Edit the filter` | **no** |
| `Delete` | tree | `Delete…` | **no** |
| `Shift F10`, the menu key | tree | Open the menu of the row | **no** |
| `Esc` | tree, narrow window | Close the sidebar | **no** |

A key that is held changes something only once. When a row with the focus goes, the next row that stays has it, else the one above; with the last stage it goes to the records.

### Narrow windows

At 900px and less the tree lies over the records with the sidebar: `T` opens the sidebar, and showing or editing a stage closes it. At 380px the chain keeps its top and its last two parts, with shorter labels.

### A list that is not there yet

When a session comes back to a list inside a document that the index has not reached, the page stays there and says `This part is shown as soon as the file has been read so far`. The list is opened as it was left, with its stage and its filter, when the index has come to it. When the whole file is read and has no such list, it is gone, as in section 4. The page says the same when a list deep in a large one takes longer than a second to be found.

### Another tab

The tree is the same in all tabs, and each has its own stage on the screen. A stage that another tab adds or renames is there at once. When another tab edits a stage of the chain, the records are read again.

### Words that are not above

`Stages` · `N more stages` (label of the `…` in the chain) · `All stages` · `Make the filter a stage` · `Apply and make it a stage` (shortcuts dialog) · `Rename the stage` · `Name` · `Without a name it is shown by its filter` · `Cancel` · `Rename` · `Delete LABEL?` · `The stage below it is deleted too. The file stays as it is.` · `The N stages below it are deleted too. The file stays as it is.` · `Delete`. As toasts: `The stage LABEL was deleted in another tab` · `The stage that was shown here was deleted in another tab` (when the page was not told its label) · `The filter of this stage was changed in another tab` · `The stages of this list are gone: the file has changed` · `This stage is no longer there` · `The session has no room for the stages of N lists in FILE. They are gone when you close the file, leave the session or end bigjson.`

### Roles

| Element | Roles and attributes |
|---|---|
| Chain | `nav` with the label `Stages`; the last part has `aria-current="true"`; `›` is `aria-hidden` |
| `…` in the chain | `aria-haspopup="menu"` |
| Line while a stage is edited | `role="status"` |
| Tree | `role="tree"`, labeled by its heading; rows `role="treeitem"` with `aria-level`, `aria-posinset`, `aria-setsize`, `aria-expanded` where there are rows in it, `aria-current="true"` on the stage on the screen, and a label such as `errors, 62 records` or `errors, count not known`. One row is in the tab order; `More` is not |
| What a rename is refused for | `role="alert"` |

**What the demo server shows.** It keeps trees by the rules of the program and answers with the same codes; the filters of a chain are tested one after the other. It knows no `$key`.

---

## 21. Editing in the product **[product]**

What pending changes are and what Save does: [design document](2026-12-23-bigjson-design.md), sections 10 and 11. This section has the dialogs, the questions and the messages as they are built. Where it says nothing, section 7 holds.

### Where section 7 no longer holds

| Section 7 says | As built |
|---|---|
| The value becomes an input | The field stands over the row and is no part of it. When its row leaves the screen it keeps the text and the focus, and the first letter brings the row back |
| `Enter` edits the value of the line | On a closed record it edits the value that `.` or `,` has picked, else it opens the JSON editor. A value of which the line shows several, because a name comes twice, opens the JSON editor |
| Leaving the field commits a valid value | The same. When the server refuses it then, a toast says why |
| `More` has no `Rename key…` and no `Insert record above` | Both are there: `Rename key…` for a key, `Insert record above` for the first record of a list |
| `Delete record` is off in an object | It is on. Off there: insert and duplicate |
| `Zoom in` only on a lazy list | On every list or object with something in it. `Expand fully` stands before it for a record |
| The record stays listed while it is edited, whatever the filter says | A filter that the record does not match hides the JSON editor. Its text stays, and it is back with the list in which the record stands. Save says that this text is not in the file |
| `Not valid JSON: MESSAGE`, the first line | The whole message on one line, 90 characters |
| Records above some size open in the editor | Up to 1 MiB. A larger one: `This record has SIZE, and the limit is LIMIT. Edit single values.` |
| Deleted: struck through at 55% | Struck through in the muted color, for the contrast. The bars also have words for screen readers: `New record`, `Deleted`, `Changed` |
| A running save blocks some actions and not others | It blocks all of them: `Wait until the save is done` |
| After a bulk change the count runs again | Only the records of its set are tested again |
| `Save` and `Discard all` while a save runs | A save of this tab has `Stop` in the place of `Discard all`. One of another tab cannot be stopped here |
| The toast after Save | `Saved` |
| The drawer shows all changes | The newest 1,000, and `Show older` |
| A title is a button for a change of the list on the screen | For each change of a record. It opens the other list first. When the record is not there: `This record is gone, or it does not match the filter` |
| Titles of changes | Also `Record N · PATH renamed`, `Record N · renamed` and `New record at the start`. A duplicate is a new record. A change whose value is gone has the line `Its value or record is gone. Save leaves this change out.` |
| `≈` before a projected number; preview values cut at 160 characters | Neither is built. While the count runs the number is that of now, with `, still counting`. Values are cut at 1,000 characters |
| Three toasts that are never seen | They are: a toast stays when its dialog closes |

### A list without a record

Below `This file has no records`, and the same for a list, stands the button `Insert record`. It opens the JSON editor on a new record. An object has no such button, because a new value there needs a key, and a filter without a match has `Clear the filter` instead.

### Rename key

A popover beside the line, with the name in a field that is selected as a whole, `Cancel` and `Rename`. `Enter` renames, `Esc` closes. The line stays the current one under its new name. The name that is there already: `This object has this key already`. While the record is read again, `Rename` is off after `Enter`, and the name is sent as soon as the record is there. When the record has changed meanwhile: `The record may have changed, and your text for the new name is lost`, or, without the key, `The value that you were editing is gone. Your text for it is lost.`

### Bulk edit

The button `Bulk edit` stands beside `Export…`, with a filter alone: without one it is off, with the tooltip `Apply a filter first`. The four dialogs, each with `Cancel` and `Add to pending changes`:

| Dialog | Fields | Lines that the others do not have |
|---|---|---|
| `Set a field` | `Field`, `Value as JSON` | |
| `Remove a field` | `Field` | |
| `Rename a field` | `Field`, `New name` | `Where a record has both fields, the one that had the new name before is removed` |
| `Delete matching records` | none; the focus is on `Cancel` | |

- In all of them: `Where FILTER`, with the stage as in section 20; `N records affected`, or `N records affected, still counting`; `The record` or `First N records`, and below it the records.
- In all but the delete: `N broken records stay as they are` and `N records above 64 MiB stay as they are`, when there are such records.
- `Add to pending changes` says `Still counting` until the count is done, and is off as long as the preview does not show what the fields say. A stopped count: `The count was stopped. Apply the filter again.`
- Errors at the fields: `The new name is one word, without dots or brackets`, `The value must be JSON: text needs double quotes`, or the sentence of the server about the path.
- Afterwards the toast `Added to pending changes`.

### Save

`Ctrl S` or `⌘S`, also while typing. A value in a field is committed first; when it is not valid, nothing is saved and its note stays. The text of the JSON editor is never applied by a save:

| | Toast |
|---|---|
| Saved | `Saved`; for another file than that on the screen its name stands before it |
| Saved, or saved under another name, while the JSON editor has a text that was not applied | `Saved, but not the record that you are editing. Apply it and save again.` |
| The same, and nothing else was pending | `Nothing was saved. First apply the record that you are editing.` |
| Nothing was pending | none |

**When Save cannot do it** a dialog opens:

| Why | Title | Text | Buttons |
|---|---|---|---|
| The file grows | `Save FILE anyway?` | `FILE is still being written to. What is added after the save is lost if that program keeps the file open.` | `Cancel`, `Save anyway` |
| Another program has changed it | `FILE was not saved` | the reason | `Cancel`, `Save as…` as long as the bytes of before can be read, `Export pending changes`, `Reload` |
| Writing failed | `FILE was not saved` | the reason of the system, `Your file is unchanged and your changes are still pending` | `Close` |
| No space, another program holds the file, it cannot be replaced, it is a copy | `Save as` | the reason | those of `Save as` |

**`Save as`** has the field `Path`, `Cancel` and `Save`. While it writes, `Writing a new copy… N%` and `Stop`. An empty path: `Type a path`. A file that is there: `FILE exists. Replace it?`, and the button says `Replace`. Closing the dialog lets the save go on. Afterwards `Saved as FILE`.

For piped data it also says what becomes of it. While data arrives: `What is added while the file is saved, or after that, is lost. bigjson stops reading the piped data.` After that: `After the save, bigjson deletes its copy of the piped data`.

**A warning above the records** when another program has written to the old file after a save: `Another program still writes to the old FILE. What it writes is not in the saved file.`, with `Close`. It names the file as it was called when it was saved, and stays until the user closes it, also after another save and when the file is closed.

**The dialogs of a bulk change and of an export** close when another tab saves the file or reads it again: `The file was saved or read again. Open the dialog again.` When the records were opened again for another reason, such as a lost connection: `The records were opened again. Open the dialog again.` An export that runs continues. When its file is closed or read again, or the connection is lost: `The export was stopped. Start it again.`

### Questions before changes are lost

Each has `Cancel` first. The number of the changes is that of the moment; when another tab makes one meanwhile, the question comes again.

| When | Title | Text | Button |
|---|---|---|---|
| `Discard all` | `Discard all changes?` | `This discards N pending changes to FILE. The file on the disk stays as it is.` | `Discard all`. It can be undone |
| Closing a file | `Close FILE?` | `It has N pending changes. They will be lost. The file on the disk stays as it is.` The last sentence, here and below, only when no file was deleted on the disk | `Close without saving` |
| Closing several | `Close N files?` | `N pending changes in N files will be lost`, the names of the first three, `and N more`, `The files on the disk stay as they are` | `Close without saving` |
| `Reload`, `Reopen as …`, building an index again | `Read FILE again?` | `It has N pending changes. They will be lost.` | `Discard changes and reload` |
| Opening, making or leaving a session | `Discard the changes and switch?` | the sentence of the server, such as `FILE has pending changes. Discard them and switch?` | `Discard changes and switch` |
| The same while a file is saved | `Stop the save and switch?` | `FILE is being saved. Stop the save, discard the changes and switch?` | `Stop the save and switch` |
| Leaving the page | | the browser asks, in its own words | |

In the terminal the first Ctrl+C asks: `FILE has pending changes. Press Ctrl+C again to end bigjson without saving them.`

### What another tab, a save or a reload does to a text that is not applied

| | Toast |
|---|---|
| The record was deleted or taken back | `The record that you were editing is gone, and your text for it is lost` |
| The value is gone | `The value that you were editing is gone. Your text for it is lost.` |
| Nobody knows where the record is now | `The file was saved or read again, and your text for a record is lost` |
| Another list was opened over a field | `Another list was opened, and your text for a record is lost` |
| bigjson has stopped | `Pending changes are lost` |
| A menu was opened before the file was read again | `This menu is out of date. Open it again.` |

### Roles

| Element | Roles and attributes |
|---|---|
| Dialog | `aria-describedby` names the sentences with which it begins, up to the first field or list |
| Field of a value | label `New value as JSON`; `aria-invalid`; the note below it is its description and has `role="alert"` |
| JSON editor | label `Record as JSON`; `Valid JSON` and what is wrong have `role="status"`, a refusal `role="alert"` |
| Field for a new name | label `New key`; `aria-busy` while it waits for the record |
| Pending bar | `role="group"`, `Pending changes`; its number has `role="status"` |
| Lines | the sentence of a line ends with `new record`, `deleted`, `changed` or `no longer matches` |

---

## 23. The simple view **[product]**

What it is and why: the designs of the [simple view](2026-12-30-bigjson-simple-view-design.md) and of the [filter popup](2026-12-30-bigjson-filter-popup-design.md). This section says what of this reference no longer holds, and names what is on the screen. The schema check is not part of Release 1: there is no button `Schema`.

### What it replaces

| Earlier | Now |
|---|---|
| Section 3, "Filter bar", "Suggestion strip" and "View bar" | One bar above the records: the search, `Filter` and `More`. The records start below it |
| Section 5, the filter bar: the input, the order of `Esc`, the history and the cheat sheet | The filter popup, with `Recent` and `Syntax`. The language, the colors, the errors and the completion list are those of section 5 |
| Section 5, the suggestions below the bar | `Suggested` in the popup |
| Section 19, the button `Export…` beside `Bulk edit` | The entries of `More` |
| Section 20, stages | Gone. A session that has stages opens with their filters joined, and says so |
| Section 21, the button `Bulk edit` | The entry of `More` |
| Section 8, "Sidebar list" and "Switching files", and section 15 as far as it says that a filter belongs to one list | The files in view, below |

### The bar

| Part | What it does |
|---|---|
| Search | `Search the records`, in any letter case, 300 ms after the last key; `Enter` at once, and goes to the records; `Esc` empties it, and then goes to the records. `Search the keys and values` when only objects are in view; in an object what is found is marked in the key too. Looks in one field after the button of a row, below |
| Count, in the field | `N match · P%`, or `N so far` while bigjson reads. `Clear the search` beside it |
| `Filter` | Opens the popup. It has the accent while a filter is applied |
| `More` | The menu below |

**Search in one field.** The first button of a row, `Search in colour`, puts the field of its value into the search, as a part of its own before the text: `colour ×`. A text that stands there stays, is selected, and is looked for in the field at once.

- The field is the path of the value. An item of a list stands for its list (`tags`), and a field inside an item for that field of every item (`items[*].title`). In a closed row the picked value counts. The line of a whole record has no field: the button says `Search`. In an object the line of a key is that key alone, by its name. A name that is no word stands in quotes, `"a.b"`, so that it is not taken for a path.
- Only the value of the field is searched and marked: not its own name, but the keys inside its value. Of a name that stands twice in an object the last value counts. A broken record has no fields.
- The empty search says `Search in colour`. A name takes at most 45 % of the search, is cut with `…`, and its tooltip has all of it. At 480px and less the count is not shown beside a field; a screen reader still has it.
- `Search everywhere`, the `×` of the field, looks for the text everywhere again. So do `Backspace` and `Esc` in the empty search; a `Backspace` that is held down stops at the field. `Clear the search` empties the text and keeps the field.
- The field belongs to the search: all open files share it, and an object or a list inside of a file has its own. Without a text it narrows nothing. A session keeps it together with the text. `Show in context` and `Show all records` end both.
- The dialogs of an export and of a bulk change, and the list of changes, say `Search in colour: red`.

A search and a filter narrow the list together. The applied filter stands on a second line, `Filter`, with `Remove the filter`; a click on it opens the popup. `Changes not applied` says that the draft of the popup differs.

### The popup

`Code` or `Tree`, then `Tidy up` (only in `Code`) and `Close`; the lists `Suggested`, `Recent` and `Syntax`; a line with the state (`Applied`, `No filter`, `Not applied yet`, or what is wrong), `Clear` and `Apply`. It opens with `Filter`, `F`, a click on the applied filter, or a click on a field of the sidebar, which adds a row for it. `Esc`, `Close` and a press outside close it and keep the draft. The first time it opens as `Tree`; then as the view that was used last. A click in `Suggested` or `Syntax` adds with `and`; a click in `Recent` replaces the draft, `Shift click` adds with `and`.

### The menu `More`

| Entry | What it does |
|---|---|
| `Export…`, or `Export N records…` | Opens the dialog of section 19 |
| `Bulk edit`, or `Bulk edit N records` | Opens below it `Set a field…`, `Remove a field…`, `Rename a field…`, `Delete matching records…`. Off without a search or a filter (`search or filter first`) and while the count runs (`still counting`) |
| `Expand levels` | `1`, `2`, `3`, `All` |
| `Collapse all` | The menu stays open |
| `Colors`, `Wrap long lines` | On or off |

### The files in view

When two or more files are open, the sidebar list begins with `All files`, and each file has a box, a list or one object. A click on a name views only that file, however often; `Shift`, `Ctrl` and `⌘` make no difference on a name. A box adds its file or takes it out, and one file always stays in view (`One file always stays in view`); `Shift click` on a box adds every file from the last clicked one. The name `All files` views all; its box does so too, and once more goes back to the files before. A zoom into a list leaves only that file. A file that becomes one object, or a list again, when it is read again stays in view. With one open file the head `File` stands there instead, there is no box, and `Ctrl A` / `⌘A` does nothing.

The records of the files in view stand in one list, in the order of the sidebar, with a thin line between two files. Those of a file that is one object are its keys, with their own numbers. The title says `2 files` or `All 5 files`; the status bar names file and record (`exports.json · record 5`, `redirects.json · key number 2`); the sums are records when one of the files is a list, else keys; the fields are headed `Fields of 2 files`. One search and one filter count for all open files, also for one that is one object; a list inside of a file has its own. Each row of the sidebar has its matches and their size while something narrows, and `All files` the sums. With nothing to see the list says `No record matches in …`, with `Look in all files, N match`. A part that cannot be read has `Try again`.

Everything about a record works as with one file: editing, expanding, copying, zooming in, `Go to record`. `Expand levels` and `Collapse all` act on all files in view. `Bulk edit` and `Export…` are about one file: with several in view the menu has neither of them, nor the line below them.

### Editing several files

The owner asked for it on 2027-01-01: "should also support edit when select mutltiple file, because it only mutate the original file". With one file in view all is as before. With two or more:

| Part | What it does |
|---|---|
| A change | It goes to the file of its record. Records of two files can have the same id |
| The bar | `4 changes in 2 files`, or `3 changes in users.jsonl` when one file has them all. Files out of view that have changes: ` · 2 out of view` behind it. Only such: `2 changes in files out of view`, and `Undo`, `Redo`, `Discard all` and `Save` are off. A text that is cut has all of it in its tooltip |
| `Changes` | The changes of each file in view stand under its name and their number, in the order of the sidebar. The name stays at the top while its changes scroll, and has the path as its tooltip. At the end `2 more changes in files out of view`. A click on a change goes to its record, and the files stay in view. The changes of a file are asked for when its part of the drawer is seen |
| `Undo`, `Redo` | The newest step of this tab, in whichever file in view it was. A step in a file out of view is passed over and stays. Steps whose order this tab does not know, those of another tab or from before the page was loaded, come after its own: the first file in view that has one. One that another tab has made on top of an own one goes before that one |
| `Save` | Every file in view that has changes, one after the other, in the order of the sidebar. One that leaves the view meanwhile is not written. The progress is that of all of them, by their bytes. A value or a name that is being typed is applied first. Until a file is written nothing can be changed in it: `Wait until the save is done`. A draft in the JSON editor stays open |
| `Stop` | Ends the save. Files that are done stay saved |
| After a save | `users.jsonl: Saved` or `Saved 2 files`. Then the questions about files that were not written, one after the other: each is as with one file, and names its file, with a folder when two open files have the same name: `one/users.jsonl` |
| `Discard all` | `This discards N pending changes in N files. The files on the disk stay as they are.`; with changes in one file the sentence of one file. Only what was asked about: when more has come, it asks again. It is one step in each file |


### Keyboard, narrow windows, roles

| Key | Where | Action |
|---|---|---|
| `/` | global | Go to the search, and select its text |
| `Esc` | search | Empty it; then take the field away; then go to the records |
| `Backspace` | the empty search | Take the field away |
| `F` | global | Open the popup |
| `Ctrl Enter` / `⌘Enter` | popup | Apply |
| `Enter` | `Code` | A new line; with the completion list open: accept |
| `Enter` | a box of `Tree` | Apply |
| `Ctrl Z`, `Ctrl Shift Z` | popup | Undo, redo the draft; never the pending changes |
| `↑` `↓` | the list of files | Move along the names, or along the boxes |
| `Enter`, `Space` | the name of a file | View only this file |
| `Space` | the box of a file | Add it or take it out |
| `Ctrl A` / `⌘A` | the list of files | View all files |

At 720px and less the lists of the popup stand below the editor. At 640px and less the rows of `Tree` grow narrower. At 520px and less `Filter` shows only its icon.

| Element | Roles and attributes |
|---|---|
| Search | `searchbox`, label `Search the records`, or `Search the keys and values` when only objects are in view; its count has `role="status"`, and `aria-busy` while it climbs. With a field, the description `Search in colour`, and before it the button `Search everywhere` |
| Popup | `dialog`, label `Filter`, not modal; `Code` and `Tree` are a `tablist`, and so are the three lists; the state has `role="status"` |
| Text of `Code` | `textarea`, label `Filter as code`, `aria-multiline="true"` |
| Menu | `menu`, label `More`; its entries `menuitem`, `menuitemradio`, `menuitemcheckbox` |
