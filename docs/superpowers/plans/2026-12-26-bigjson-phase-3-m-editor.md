# Phase 3, package m: the JSON editor and Rename

Files: `web/src/recordeditor.ts`, `web/src/styles/recordeditor.css`, `web/test/recordeditor.test.ts`, `web/e2e/recordeditor.spec.ts` (new), the area `record_editor` of the catalogue (`texts/record_editor.toml` and what `cargo texts` writes from it).

## Decisions left to the package

- **Height.** The text area is as high as the draft has lines, at least 5 and at most 22 lines of 22 px; above that it scrolls. It does not wrap a long line (`wrap="off"`): a record of one line of 1 MiB is shown without a layout of thousands of lines.
- **The rest of the form.** Below the text area a bar: the status at the left, `Cancel` and `Apply` at the right. A refusal of the server stands below the bar until the text changes. A new record has the word `new` in the number column.
- **One element.** `element()` is the same one for the life of the page. Its content is taken from `place.editor` whenever the editor changes.
- **The text.** A valid record is indented by two from its tokens, never from parsed values. What is sent is the draft without the space outside its strings: the server does the spacing, and the indent of the page does not count against the limit. A text that would grow to more than four times the limit by its indent stays as it is.
- **Nothing changed.** An existing record whose draft is the one it was opened with is closed without a request. So a change of another tab is not undone by an `Apply` that changes nothing.
- **Limits.** A record above `rawEdit` is refused before it is asked for. A draft above it (without its indent) turns `Apply` off.
- **Rename.** A popover beside the line, with a field that holds the name, and `Cancel` and `Rename`. `Enter` renames, `Esc` closes. A field that holds what it held at first sends nothing.
- **Focus.** After `Cancel`, `Esc` or `Apply` the focus is on the data view and the record is the current line.

## Tasks, test first (`recordeditor.test.ts`)

1. **The editor opens** on a record of the file, one with changes, a broken one; indented; focus in the text. Large records: 1 MiB opens, one byte more is refused before it is asked for. Deeply nested text stays as it is.
2. **Status and Apply:** invalid and valid; `Ctrl Enter`, the button; only spacing; one byte above 1 MiB; a refusal keeps the draft; `Esc` and `Cancel`.
3. **Byte for byte:** numbers above 2^53, `1.0`, `1e400`, `-0`, lone surrogates, hostile names and values.
4. **Insert:** below, above the first, into an empty list and an empty file.
5. **The draft survives:** scroll, another file, another tab (change, delete, save, discard), a lost connection, a reload.
6. **Rename:** a member, a record of an object, a name that is there, an empty one, `Esc`, doubled names, a name with a line break, the record goes away.
7. Browser steps in `e2e/recordeditor.spec.ts`, on the demo page.

Commits: `feat: edit a record as JSON`, `feat: insert a record`, `feat: rename a key`, `test: the JSON editor in the browser`.

## After the review

- **Lines.** A text is indented to at most 10,000 lines. One that would have more stays as it is, and one that has more already is shown in one line. Measured in headless Chromium on the demo page, 4 cores; the record is `{"a":[…]}` of equal texts in quotes; open is from `Enter` to the frame with the focus in the text, a key from typing one letter to the next frame.

| Record | Lines shown | Open | Key |
|---|---|---|---|
| 9,999 lines, 40 KB | 9,999 | 146 to 232 ms | 11 to 15 ms |
| 1 MiB in 9,999 lines (10 runs) | 9,999 | median 303 ms, 277 to 473 ms | 28 ms |
| 1 MiB in 5,004 lines (10 runs) | 5,004 | median 209 ms, up to 318 ms | 22 ms |
| 10,002 lines if indented | 1 | 36 ms | 14 ms |
| 1 MiB, 260,000 items | 1 | 253 to 292 ms | 29 ms |
| 1 MiB in one line | 1 | 181 to 193 ms | 11 ms |

- In further runs of the 1 MiB record of 9,999 lines, 2 of 8 took 503 and 540 ms. The median is below 0.4 s, so the limit stays at 10,000.
