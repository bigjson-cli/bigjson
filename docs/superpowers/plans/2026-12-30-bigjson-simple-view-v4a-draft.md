# bigjson simple view, part v4a: task list

**Part:** task 1 of "Package v4: Seams in the page, words" in [the plan](2026-12-30-bigjson-simple-view.md), without the words, and the limits of the page. Branch `claude/v4-draft`.

- [x] 1. `filtertext.ts`: text from the tree, the layout, one line, `test/filtertext.test.ts`
- [x] 2. `filtervalue.ts`: what a box says, `test/filtervalue.test.ts`
- [x] 3. `limits.ts`: the three limits of the page, `test/limits.test.ts`
- [x] 4. `filterdraft.ts` and `wanted.ts`: the draft, its steps, decisions 7 and 8, `test/filterdraft.test.ts`, `test/wanted.test.ts`
- [ ] 5. `claude/simple` and the parts that this one takes from merged, all checks

## Decisions

- **Two values of a list never look the same.** A text keeps its quotes when another value is written like its plain text: `"1", 1`. So an item says by itself which value it was, whatever else is edited or removed.
- **Decision 7, which rows are compared.** Of each finished row the field and the text of each value (with that also their number), in the order of the text, without white space, which the layout moves; and whether the program reads a field where the switch says `field`. Without the text of the values, `b or c == 1` in the box at the right would mark the row behind it.
- **An error is looked for in the rows that are not known to be right.** The place that the program gives can lie in another row: `len(a` in one box is an error at the next `and`. So each row that was not in the last right tree is asked about alone, the first wrong one is marked, and then the field of that row is asked about alone. The same is done when the program reads a whole row as code: `a == b + 1` is wrong at its right. After a key in one box that are two small requests, and only while something is wrong.
- **Decision 8, which boxes of code get parentheses.** `setTree` sees it: code that the tree before it did not have was typed. The tree module writes `{ ...node, code }` and has to know nothing of it. What a box says alone is asked once and kept.
- **`wrong` says which box it is:** `box` has the node of the tree and `field`, `right` or `code`. It is `null` for a text that was typed in Code.
- **Answers are told apart by their request,** not by their text: the same text with another caret is another request.
- **`op` is not compared.** Whenever the program reads another one, the field or the text of a value differs too, and that box is the wrong one.
- **"Nothing but text"** (Popup 5, rule 4) needs a text: a field that was only ever `null` takes `200` as a number.
- **A value alone keeps its words too,** as an item of a list does, when `before` is given: `1` in a field that has only texts stays a number until something else is typed.
- **Adding to an empty draft** gives the filter that was added, also with `or` at its top (Popup 6), and not a level in a level.
- **Nothing is added while a box is wrong,** as with an error in the text.
