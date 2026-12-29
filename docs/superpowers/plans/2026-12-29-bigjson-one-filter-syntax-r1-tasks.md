# One filter syntax, package r1: task list

**Package:** section 4 of `2026-12-29-bigjson-one-filter-syntax.md`, with the seam of 2.1 and the texts of 2.3. Branch `claude/syn-r1`. "D" and a number is a section of the design.

Work is test-first: the tests of a task, see them fail, the code, see them pass, the commit.

## Decisions

- **The beginning of a path** is a part of the tree: the item, the record, a name of a query, or the result of `json`. `$record` outside of the four functions is read as `.`, so everything that looks at a condition sees the path that it knows already.
- **What begins at the record is picked with it, once,** also when it stands inside of `any`. So a list of many items reads the record once.
- **A value that `json` makes** holds its text by a count of who uses it. A text without an escape is not copied: its value lies in the record.
- **`json(…)` with steps is a path** in every rule about paths, also that of broken records (Conditions, 11). Without steps it is a function, and `exists(json(a))` is an error as `exists(len(a))` is.
- **`number` leaves out white space around the text,** and a text whose number would be infinite is missing: both as `Number` does.
- **`$index` over an object** is the place among its members, each name once.
- **The seam counts places in bytes** of the whole query, as the lexer of queries does. The error becomes UTF-16 where that of the query does. Otherwise each of 10,000 filters would count the text before it.
- **What a condition of a query reads** of the record, of its value and of the names is said as paths. The caller hands in what they lead to, or lets it be picked. So a method over many items follows `r.limit` once.

## Tasks

- [ ] The texts of both references
- [ ] The seam: cut, read, test; the reader of the new forms; the test of a record
- [ ] What looks at a condition without testing it: needs, facts, columns, chains, highlights, and what the program makes of them
- [ ] The slow evaluator and its generator
- [ ] Completion and colours, also for a condition of a query
- [ ] Speed, all checks, the report
