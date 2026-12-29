# One filter syntax, package r2: task list

**Package:** section 5 of `2026-12-29-bigjson-one-filter-syntax.md`. Branch `claude/syn-r2`. The rules are those of the Queries reference, 6.2 to 6.4, 11, 14 and 15, and of the Conditions reference, 14.9 to 14.14 and 17.1.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit.

## Decisions

- **A condition is one token of the query,** behind the `(` of the call and before its `)`, also when it is empty. It holds what `cond::inside::cut` has cut. So all that counts brackets, commas and arrows in a query never looks into a condition.
- **The old form is a token of its own** at the beginning of the condition, from its first name to the end of the `=>`. It has the colour of what cannot be read, and the condition goes on behind it with the colours of conditions.
- **The patterns are counted by the lexer of the query,** in the order of the text. It hands them to the condition, and keeps them beside it, because no record has to pay for their first search.
- **The editor's memory of patterns** becomes a compiler that the lexer is given. The text in which cheap patterns stood for the real ones goes: a pattern inside of a condition would have needed a second way into it.
- **What a condition reads of the record is picked with the rest of the query** in one walk, also in the steps behind a `map`, where `$record` is still that of the file. So is what it reads of the name of a step while that is the record.
- **The values of the names** are found once for each call of a method, and only those that the condition uses. A made list or object is written as JSON once for each call, however many paths go into it.
- **A made number** is looked at as its JSON says it, without writing it: it is what adding 0 to it gives.
- **`==` with the word `undefined`** is decided by the tree: only the word itself is such a node.

## Tasks

- [ ] The cut: conditions as tokens, the old form, the leftmost bad token, the patterns of query and conditions together
- [ ] The reader and the tree: conditions in a step and in the four methods, the levels, the names around, the new messages
- [ ] The run: conditions on records, on values of steps and on items; what is picked; the work; `==` and `!=`
- [ ] `whole`, `needs_number`, columns
- [ ] The analysis: colours, structure, patterns that are remembered, completion
- [ ] The cases and the numbers; random conditions as filter, step and method; the queries in the tests, benches and texts of both crates
- [ ] Speed against `1376606b36`, the guards, all checks, the report
