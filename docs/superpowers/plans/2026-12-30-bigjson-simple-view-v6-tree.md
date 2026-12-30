# bigjson simple view, package v6: task list

**Package:** "Package v6: Tree" in [the plan](2026-12-30-bigjson-simple-view.md). Branch `claude/v6-tree`. Files: `web/src/filtertree.ts`, `web/src/styles/tree.css`, `web/test/filtertree.test.ts`, and the page `web/test/filtertree.html` that shows the tree until the popup of v5 is there.

- [x] 1. The tree is drawn: levels, rows, code, the states without a tree; a row is drawn anew only when its own node has changed
- [x] 2. It is edited: boxes, switch, `not`, adding, wrapping, removing, a click on a field; the focus is never lost
- [x] 3. The lists under the boxes, by pointer and by keyboard
- [x] 4. A wrong row is marked
- [x] 5. The styles, wide, narrow and for a finger; pictures beside those of the preview; the time for 300 rows
- [x] 6. The parts of v4a and v3a in place of the stand-ins; all checks

## Decisions

- **What the part needs of the popup** stands in `filtertree.ts` as an interface of its own, which `PopupHost` of v5 fits. So neither waits for the other.
- **A view is found by its node.** Nodes never change, so the same node is the same drawing. A changed node takes the drawing at its place.
- **An empty top** is drawn with one empty row, which is no part of the draft until something is typed.
- **`Enter` on a chosen entry stays in the box,** `Tab` goes on to the next one, as Popup 9 says. The preview went on for both. No entry is chosen when a list opens under a box, so `Enter` still applies.
- **What Conditions offers and the list of Code leaves out:** `icontains` stands where `startswith` is offered, `not in` beside `in`, `is not` beside `is`, `not contains` beside `contains`. `== null` is no comparison: `null` is a value. `exists` and `missing` are always there.
- **From another comparison to `is`** the value goes, from a list to one value the first stays, to and from `matches` the words are read anew. A field at the right goes when the comparison takes none.
- **In the sixth level** nothing can make a level below it: it would only be drawn as code.
- **A regular expression with a line break in it** is drawn as code, in a box that can hold it. Other line breaks and signs that turn the direction are shown as escapes.
- **Turning a level** leaves the focus on the pressed button.
- **Which box is wrong** the draft of v4a says, so the tree looks for no place in the text.
- **An error that is still being typed** waits 800 ms before its row says it, as in Code.
