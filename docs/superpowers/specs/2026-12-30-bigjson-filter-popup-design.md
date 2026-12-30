# The filter as a popup: design

Date: 2026-12-30. **Approved by the owner on that day**, from a working preview: `design/parts/SimpleView.html`. **Not built.** It is built after the first release. The points marked **[filled in]** settle what the preview left open.

When it is built, it replaces these parts of the [UI reference](2026-12-23-bigjson-ui-reference.md): "Filter bar" and "Suggestion strip" in section 3, most of section 5, and the row `Ctrl Enter` in section 20. The language does not change: it stays that of the [Conditions reference](2026-12-23-bigjson-conditions-reference.md), called "Conditions" here.

## 1. What it is

- A click on the filter opens a popup. In it the filter can be read and edited with more room.
- The popup shows the filter in one of two ways. **Code** is a text area with one test per line. **Tree** has levels of `and` and `or`, and each test is a row with one field, one comparison and one value.
- Both edit the same draft. Nothing changes in the records before `Apply`.
- The suggestions move from the strip outside into the popup. The strip goes away, and the records get its 34px.

## 2. What opens it

The button `Filter` of the [simple view](2026-12-30-bigjson-simple-view-design.md), its key `F`, the applied filter in the second line, and a click on a field in the sidebar.

- On one line, every run of white space between two tokens is one space. Text in quotes stays as it is.
- The buttons `Recent filters` and `Filter syntax` of today's bar move into the popup.

## 3. The popup

It stands below the bar, at its right edge. It is 920px wide at most, and leaves 8px at each side and 10px at the bottom of the content.

| Part | Content |
|---|---|
| Head | `Code` and `Tree`, then `Tidy up` (only in Code), then `×` |
| Left | The editor of the chosen view |
| Right, 320px | `Suggested`, `Recent`, `Syntax`: one of them at a time |
| Foot | The state of the draft, then `Clear`, then `Apply` with its key |

- It opens in the view that was used last. This is a setting that is kept between runs. The first time it is Tree.
- **State of the draft:** `Applied`, `No filter`, `Not applied yet`, or what is wrong. `Apply` is off while something is wrong or missing.
- `Apply` closes the popup, and the focus goes back to the button `Filter`. **[filled in]** If the server refuses the filter, the popup stays open and the foot says why.
- `×`, `Esc` and a press outside close it. The draft stays, also a row that is not finished, as long as the page is open.
- `Clear` empties the draft. It does not apply that.
- It is no modal dialog. Like every popover it closes when another one opens.

## 4. Code

- Opening the view lays the text out: one test per line, `and` or `or` at the start of the line, the content of a group in parentheses two spaces further in. In Conditions line breaks are white space, so the meaning does not change.

```
level == "error"
and latency_ms > timeout_ms
and (
  service == "api"
  or path startswith "/v1/orders"
)
```

- While the user types, the layout is theirs. `Tidy up` lays the text out again. **[filled in]** A text with an error is never laid out: it is shown as it was typed.
- **[filled in]** The layout moves white space only. It takes away no parentheses and changes no word.
- Colours, errors and the completion list are those of today's filter bar. An error says its line and column. One at the very end waits 800ms, as today.
- `Enter` starts a new line, with the indentation of the line before. `Ctrl Enter` / `⌘ Enter` applies. This is how the query of the export dialog and the JSON editor work already.
- A text above 20,000 characters is neither coloured nor laid out, as today.

## 5. Tree

### Levels

- The top is one level. A level joins its rows and levels with `and` or `or`, which a switch at its head changes. Beside it stand `not`, which turns the result of the level around, and a short hint: `all must pass` or `one is enough`.
- At the end of each level: `+ Filter` adds a row, `+ and/or level` adds a level with two empty rows. The new level joins with the other word.
- A button on a row puts the row into a new level of its own. A button on a row or a level removes it. A level that becomes empty goes too, except the top.
- **[filled in]** Six levels are shown. What lies deeper is a row of code.

### Rows

One row is one test: a field, a comparison, and a value.

- **Field:** a box to type in or to choose from. The list has the fields of the container with type and share. What is typed is a path as Conditions writes it, so a name with a space is `."user agent"`; a choice from the list is written right. The box also takes a `$` name, and one function around one path, such as `len(tags)`.
- **Comparison:** a list with the words of Conditions and their meaning. It offers what fits the types of the field, by the rules of the completion list, and always `exists` and `missing`. A new row has `==`.
- **Value or field:** the right side is a value or another field, so `latency_ms > timeout_ms` is a row. A small switch at the left of the box says which: `value` or `field`. The list offers the most frequent values first and then the fields of the same type. A choice sets the switch. It is there for `==`, `!=`, `>`, `>=`, `<`, `<=`, `contains`, `icontains`, `startswith` and `endswith`; the others take no field in Conditions.
- `exists` and `missing` have no value. `in` and `not in` take several values with commas between them, and a choice from the list adds one. `is` and `is not` offer the types and formats. `matches` takes a pattern, with or without its `/`.

### How a value is written **[filled in]**

The user types `error`, and the filter gets `"error"`. The rules, the first that fits:

1. Text in quotes is taken as it stands.
2. `null` is null.
3. A date such as `2026-12-15`, with or without a time, is a date.
4. `true`, `false` and a number are what they look like. When the sample has seen nothing but text in the field, they are text: `"200"`.
5. Everything else is text and gets quotes.

A row shows a text without its quotes, except where these rules would then read it as something else. So `code == "200"` shows `"200"` with quotes in a field that has numbers too.

### What is not one field and one value

A test such as `count(tags, . == "a") >= 2`, `price * qty > 100` or `any(items, price > 100 and qty >= 2)`, a text that is searched in the whole record, and everything else that does not fit a row stands in the tree as **one row of code**: a box with its text, which can be edited there. Nothing of a filter is ever left out of the tree.

### The tree never changes a meaning **[filled in]**

- Showing a filter in Tree changes nothing. Only an edit there writes the text anew.
- An edit changes the words of the box that was edited. Every other box keeps its words, and a row of code keeps its whole text.
- `not (tags[*] == "a")` is not made into `tags[*] != "a"`: the first asks that no item is `a`, the second that some item is not. So a `not` before a single test is shown with its comparison: `not ==`, `not contains`.
- When the tree writes the text, parentheses that change nothing go, `&&`, `||`, `!` and `=` become `and`, `or`, `not` and `==`, and the layout is that of Code.
- While the text has an error, Tree shows `The tree can show the filter once its text has no error` and a button that leads to Code.
- A row without a field or without a value is not part of the filter yet. The foot says what is missing, such as `Choose a value for status`. A row that is wholly empty counts for nothing.
- What is wrong in a row, such as a field name that cannot be read, is marked at that row.

## 6. Suggested, Recent, Syntax

| List | Content | Click | Shift-click |
|---|---|---|---|
| Suggested | All suggested filters in their groups with their share, as `More…` shows them today | Adds it with `and` | the same |
| Recent | The filters used last, starred ones first, each with its star | Replaces the draft | Adds it with `and` |
| Syntax | Every operator with a short explanation, see below | Adds its usage with `and` | the same |

- Adding works on the draft, not on the applied filter. When the top level joins with `or`, or has a `not`, it becomes a level of its own first. An empty draft becomes the filter that was added.
- While the draft has an error, nothing can be added from Suggested and Syntax. Recent works, and the help can be read.
- The three lists have the same height, up to 440px, so the popup keeps its size when the list changes.
- Nothing here applies a filter. Outside of the popup, `Filter by this` and the field card go on applying at once, and Shift-click there adds to the applied filter.

### The help in Syntax

It takes the place of today's cheat sheet. The owner asked for better groups, a search and a list that scrolls, then for "the operator with short explain" and "when hover, I can see the usage".

| Part | What it does |
|---|---|
| Search | Keeps the operators that have every typed word in their text, their explanation, their usage, their group, or a list of other words such as `regex` for `matches`. `×` or `Esc` clears it. Without a result: `Nothing found for “…”` |
| Groups | `Compare`, `Text`, `Dates`, `Missing and types`, `Lists`, `Combine`, `Calculate`, `The record`. A button for each scrolls to it. The group at the top of the list is marked. A group without a result is off |
| List | One line for each operator, function and special name of the language, with a short explanation, which stands behind the operator: dimmer, and brighter only on the line under the pointer or with the focus. It scrolls by itself, and the name of the group stays at its top |
| Usage | A card beside the line, shown while the pointer is on the line or on the card, or the line has the focus: a filter that uses the operator, a note where one is needed, a record that matches and one that does not. `is` and `is not` list every type and format. `$line` and `$bytes` have no records |
| Click, `Enter` | Adds the filter of the usage to the draft |
| Tap | Shows the card, which then has the button `Add to the filter` |

- `↓` in the search goes to the first line, `↑` and `↓` go from line to line, and `↑` on the first one goes back to the search. `Esc` hides the card first.
- The card stands left of the list. In a narrow window it stands at the right end of the line, and in a very narrow one below it. It never leaves the window.
- The number of lines that were found is announced, and the card describes its line.
- While the draft has an error, the card says so in place of `Click to add it to your filter`.
- The 45 lines with their words and records stand in the preview, in `SYNTAX`. Their words go into the catalogue of texts.

## 7. Undo **[filled in]**

`Ctrl Z` and `Ctrl Shift Z` in the popup undo and redo steps of the draft, in both views. They never reach the pending changes of the file while the focus is in the popup.

## 8. Stages

They go away with the simple view: search, filter and schema check narrow the list together (its section 4). So do the keys `N` and `Ctrl Enter` "apply, and make it a stage".

## 9. Keyboard

| Key | Where | Action |
|---|---|---|
| `F` | global | Open the popup, with the focus in the editor |
| `Ctrl Enter` / `⌘ Enter` | popup | Apply |
| `Enter` | Code | New line. With the completion list open: accept |
| `Enter` | a box in Tree | Apply. With a list open and a row chosen: accept |
| `↓` | a box in Tree | Open its list |
| `Tab` | a list | Accept and go on to the next box |
| `Ctrl Space` | Code | Open the completion list |
| `Esc` | popup | Close the list; else close the popup and keep the draft |
| `Ctrl Z`, `Ctrl Shift Z` | popup | Undo, redo the draft |

The step of today's `Esc` that brings the applied filter back into the input goes away. The applied filter is the first entry in Recent.

## 10. Narrow windows

- At 720px and less the lists stand below the editor, and both scroll together. Head and foot stay.
- **A row stays on one line (owner).** At 640px and less the boxes lose their arrows, the comparison is as wide as its word, the switch shows only `v` or `f`, with its whole word in the tooltip, and the field and the value share the rest by the length of their texts. The lists still open on a click and with `↓`.
- For a finger, buttons are 36px wide and 40px high at least, and text in boxes is 16px, so that the page does not zoom. Only there, at 640px and less, a row has two lines: the field with its buttons, then comparison and value.

## 11. For screen readers

- The popup is a dialog with the name `Filter`. The two views are tabs, and so are the three lists.
- A level is a group with its hint as its name. The buttons of a row name what they act on, such as `Remove the filter on latency_ms`.
- The state of the draft is announced when it changes, not on every key.

## 12. What the program has to do

**Only the program knows what a filter means.** That rule of the page stays, so the page reads no filter itself.

- **`analyze` can give the tree.** The request gets `tree?: true`, and the answer then `tree?`, which is there when the text has no error. A node is one of:

| Node | Content |
|---|---|
| level | `join` (`and`, `or`), `not`, its nodes in order |
| row | `not`, `field`, `op`, and for the right side what it is (`text`, `number`, `bool`, `null`, `date`, `pattern`, `list`, `kind`, `field`) and its text |
| code | its text |

  Each node has its place in the text (`start`, `end`), as tokens have, so that an error can be shown at its row. **[filled in]** With more than 500 nodes there is no tree, and the view says `This filter is too long for the tree`.
- **The completion list** offers fields after a comparison too, behind the values: those of the same type. Code and Tree both use it.
- **The page** writes text from the tree (section 5) in one module of its own. It asks `analyze` for everything that it writes.
- **The demo** does the same as the program. One set of cases in `2026-12-23-bigjson-conditions-cases.json` proves it for both: text, and the tree that it gives.
- **Settings:** `stripFolded` goes, `filterView` (`code`, `tree`) comes. A settings file that still has the old one is read without a complaint.

## 13. How it is proved

1. For every filter in the cases, and for 10,000 random ones: the text that the tree writes gives the same tree again, and matches the same records as the filter before, in the program and in the demo. Records with missing fields, lists and broken lines are among them.
2. For the same filters: the layout of Code changes white space only.
3. Each rule of section 5 for a value has a case in both directions, from the box to the text and back.
4. In a real browser: open with the mouse and with `F`; build the filter of section 4 in Tree with the keyboard alone; change to Code, where it reads as printed there; apply it, and see the count that the same text gives on the command line.
5. Every record in the help matches its filter, or does not, as the help says: in the program and in the demo.
6. The checks for contrast, names and focus pass in both looks, at 1280px, 700px and 390px.
7. The records on the screen do not move while the popup opens and closes.

## 14. The same editor in the export window

**Asked for by the owner on 2026-12-30, for Release 2. Not built, and not part of the packages of the simple view.** The preview shows it: menu `⋮`, `Export…`. It replaces the field `Query`, `Start from the fields` and the clock in section 19 of the [UI reference](2026-12-23-bigjson-ui-reference.md). The rest of that section stays: formats, `Write to`, `Download`, `Export` and the question before a file is replaced.

- **One editor.** The export window holds the same part as the popup: `Code` and `Tree`, `Tidy up`, `Suggested`, `Recent`, `Syntax`, the line that says how the draft stands, and `Clear`. It is not built a second time. It stands in the window itself; there is no popup over it, and no `Apply`: what is written counts at once, and the preview follows.
- **The filter of the export narrows the records of the list.** The line above says which these are: `Where` and the filter in use, or `All records`. The filter in use does not change. The suggestions and their shares are those of the listed records.
- **Fields.** Below the levels of the filter, `Tree` has the part `Fields`: `All fields`, or `Chosen fields` with one row for each field, `[field] as [name]`. `+ Field` adds a row. `+ All fields` adds every field of the records that is not there yet.
- **The name** is the last part of the field: `user.email` gives `email`. If that name is taken, it is the whole path with `_`: `user_email`. An empty name means the same.
- **Code** shows the filter alone while all fields are written, as in the popup. With chosen fields it is a query: `$.filter(…).map(r => ({…}))`, in the language of the [Queries reference](2026-12-25-bigjson-queries-reference.md). A text that begins with `$` and is no field such as `$line` is a query; every other text is a filter and is sent as `$.filter(…)`.
- **What is not one filter and a list of fields** (`flatMap`, a computed value, a second step) stands in `Tree` as one row of code with ×. Nothing is left out. The preview knows only one `.filter(…)` and one `.map(…)` with fields.
- **Recent** has the queries of earlier exports in place of the filters. **Syntax** has one more group for the queries.
- **The line of the draft** says `257 of 281 records match`, or `No filter: all 281 records`. The number comes from the same count as that of the filter, with its progress. The foot says how many records are exported.
- **Faults.** While the text has a fault, the preview keeps its last lines, dimmed, and `Download` and `Export` are off. So they are while no record matches.
- **Keys.** `Enter` in a row does not export. `Ctrl Enter` / `⌘ Enter` does. `Esc`, × and `Cancel` close the window and keep the draft for its next opening.
- **Narrow.** At 720px and less the window fills the screen, the lists stand below the editor, and the buttons stay in view.

What the program has to do for it, beyond section 12: the parts of a query (`analyze` gives the filter, the fields with their names, and the rest as text with its place), the text of a query from these parts, and the count of its first filter as a link of the chain of the list. The page never reads a query by itself.

## 15. Not in it

Rows cannot be dragged. The tree does not rename, save or share filters. The bulk changes keep their own fields.
