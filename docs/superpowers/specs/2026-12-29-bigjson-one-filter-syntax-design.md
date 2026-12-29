# One filter syntax: design

Date: 2026-12-29. **Approved by the owner on that day**, from a table of examples. **Built** in the program and in the demo by the [plan](../plans/2026-12-29-bigjson-one-filter-syntax.md) of the same date. The points marked **[filled in]** settle what the examples left open. It replaces the decision "Beside the filter bar" of the [design document](2026-12-23-bigjson-design.md), section 11a.

"Conditions" is the [Conditions reference](2026-12-23-bigjson-conditions-reference.md), "Queries" the [Queries reference](2026-12-25-bigjson-queries-reference.md). Package `ref` of the [plan](../plans/2026-12-29-bigjson-one-filter-syntax.md) has written these rules into both. What had to be settled on the way is in section 7.

## 1. What it is

There is one language that decides whether a record or an item is kept: Conditions. It stands in the filter bar, in stages, in bulk changes, behind `--filter`, **and now inside of a query**, wherever a query asks a question about each record or item:

```
level == "error" and latency_ms > 500
$.filter(level == "error" and latency_ms > 500).map(r => ({id: r.id}))
$.map(r => ({id: r.id, dear: r.items.filter(price > 100).map(i => i.sku)}))
```

`r => …` stays for shaping: `map`, `flatMap` and `reduce`. The same text means the same in every place, and one set of cases proves it in both engines.

## 2. What Conditions learn

These rules hold in every place where a condition stands.

### 2.1 `$record`

The record that is tested. Path steps follow it as they follow a name: `$record.user.id`, `$record."user-agent"`, `$record.tags[0]`, `$record.items[*].sku`. Outside of `any`, `all`, `count` and `sum` it is the same as `.`.

- Its use is inside of them, where every other path begins at the item: `any(items, owner == $record.user)`.
- It is a path in every rule about paths: `exists($record.user)` is allowed, and a test with it is unknown on a broken record.
- In a stage it is the record of the list that the stage is about, not the one around it. In a query it is the record of the file in every step, as `$line` is.

### 2.2 `$index` and `$name` **[filled in]**

Inside of `any`, `all`, `count` and `sum`, for the innermost of them:

| Name | Value |
|---|---|
| `$index` | the position of the item, from 0, as in `items[0]` |
| `$name` | over an object: the name of the member, as text. Over a list it is missing |

- For a path with `[*]` as the first argument the position is that of the value in the fan.
- Outside, also in the first argument of the outermost call, they are errors at the name: `"$index" stands only inside any, all, count and sum`, and the same with `"$name"`.
- They are values like `$line`: no steps, and not for `exists` and `missing`.
- `$key` stays the name of the record in its container.

### 2.3 `any`, `all`, `count` over an object

They go over the values of its members: `any(prices, . > 100)`. A name that occurs twice counts once, at its first place, with its last value. `{}` is as `[]`: `all` is true, `count` is 0. Before, an object was "not an array"; for every other value that rule stays. `[*]` still opens lists only.

### 2.4 `sum(array, value)`

`sum(items, price * qty) > 1000`. The second argument is a value of the item, not a condition.

- The values are added from left to right by the rules of `+` (Conditions, 14.1), starting at 0. When the value is a fan, each of its values is added.
- One value that is missing or no number makes the whole sum "no number", so every test on it is false. A sum that left it out would look right and be wrong.
- An empty list or object: 0. Neither a list nor an object: missing, as for `count`.

### 2.5 `number(value)`, `text(value)`, `json(value)`

| Function | Result | Otherwise |
|---|---|---|
| `number` | as `Number` in Queries, 9: a number as it is; a text of the format `numeric` as that number; `true` is 1, `false` is 0 | missing |
| `text` | as `String` in Queries, 9: a text as it is; a number as it is written; `"true"`, `"false"`, `"null"`; a list or an object as its compact JSON | missing for missing |
| `json` | the value of a text that is valid JSON | missing |

- Path steps can touch the `)` of `json`, and of no other function: `json(payload).status == 500`, `any(json(payload).items, qty > 1)`, `json(payload)[0]`. Such a path is one for `exists` and `missing` too: `missing(json(payload).status)` is true when `payload` is missing, is no JSON, or has no such member.
- On a fan each gives a new fan, as `len` does. "No number" goes through all three.
- A regular expression or a date literal as the argument counts as missing, as in Conditions, 14.6.

### 2.6 Steps behind `.` **[filled in]**

`.[0]`, `.[-1]` and `.[*]` are allowed. `[0]` at the start stays an error.

### 2.7 What else changes with it

- **Functions**, in the order of messages, hints and completion: `exists missing len type lower upper any all count sum number text json`.
- **`$` names**, in the same places: `$line $bytes $valid $raw $key $record $index $name`. The message for an unknown one lists all eight.
- **Completion** offers `$record.`, `$index` and, over an object, `$name` only inside of the four functions. Behind `$record.` come the fields of the record, behind `json(…).` nothing. Over an object the fields of its members are offered as those of the items of a list are.
- **Details in completion:** `$record` "the whole record", `$index` "position, from 0", `$name` "name of the member", `sum` "a value of each item, added", `number` "a text as a number", `text` "a value as text", `json` "the JSON inside a text".
- **Speed.** A filter that uses none of this is as fast as before. What reads fields ahead of the test has to know that `$record.user` reads `user` of the record. Where a field index cannot answer one of the new forms, the record is read.

Everything else in Conditions stays, among it the three rules that the owner has approved for both places: a missing value equals nothing, not even another missing one; a value alone means "there, and not null or false"; a calculation without a result fails every test on it.

## 3. Conditions inside of a query

### 3.1 Where

| Place | Takes |
|---|---|
| the step `.filter(…)` | a condition |
| the methods `.filter(…)`, `.some(…)`, `.every(…)`, `.find(…)` of a list | a condition |
| the steps `.map(…)`, `.flatMap(…)`, and the methods `map`, `flatMap`, `reduce` | a function, as before |

They keep what the condition is true for. What the methods give for a value that is no list does not change.

### 3.2 Its text

- It begins behind the `(` and ends at the `)` that closes it. In between, the text is read as Conditions, 2, does: its texts, dates, patterns and `$` names, and no comments. There is no `,` behind it.
- The place is known from the tokens alone: a word `filter`, `some`, `every` or `find` behind a `.` or `?.` and before a `(`.
- `=>` tells the old form. When the text begins with a name, or with names in `( )`, and `=>` follows, the error is `Write only the filter, such as .filter(level == "error")`, with the word that was typed in place of `filter`. When only one name stands there, also in `( )`, the error is `Write only the filter, without r =>: level for r.level, and . for r`, with that name. The span runs from the first name, or from the `(` around the names, to the end of the `=>`. It counts as an error of a token at that place, so it goes before what is wrong behind it.
- Every other error has the message of Conditions, with its place counted in the whole query. Of all tokens that cannot be read, in the query and in its conditions, the leftmost is the error, as before.
- What the reader of a condition finds "at the end" it finds at the `)` here: `$.filter(a >)` is `Expected a value after ">"` at the `)`. A quote or a pattern that is not closed takes the rest of the query with it. Without the `)` the error is `Missing ")"` at the end of the query.
- `$.filter()` is `Expected a field or a value` at the `)`.
- Two messages of Queries, 11, change with it: one is now `A function can stand only in map, flatMap and reduce`, and `Expected a function such as r => r.id` holds for these three alone.

### 3.3 What it looks at

| In | `.` and the paths | Text search (a bare string or pattern) |
|---|---|---|
| a step `filter`, when every step before it is `filter` | the record, as in the filter bar | the text of the record |
| a step `filter` behind another step | what that step gave | as in an item of `any` (Conditions, 9) |
| a method | the item of the list | the same |

- A value that a query has made is looked at as the JSON that `JSON.stringify` writes of it, as `is` does already. A value that is not there is missing.
- `$record`, `$line`, `$bytes`, `$key` and `$raw` are those of the record of the file, in every step. `$valid` is always true: a broken record never enters a query.
- `$index` is allowed in a condition of a method, also outside of `any` and the others, and is there the position in the list. In a step it is an error. `$name` is missing in a method.
- **Names of the functions around it.** In `$.map(r => r.items.filter(price > r.limit))` the `r` is that of the `map`: a path that begins with a name that holds there begins at its value. `.r` is the member `r` of the item. An inner name hides an outer one of the same name. A word that is a keyword or a value in Conditions (`in`, `is`, `and`, `true` …) stays one, and a name before a `(` stays a function. The names hold everywhere in the condition, also inside of `any`.

### 3.4 `==` in the rest of a query

One rule for "not there" in both places: `a == b` is false and `a != b` is true when one of them is not there. The word `undefined` on one side asks for just that: `r.a == undefined` is true when `r.a` is not there, and `undefined == undefined` is true. Parentheses around the word change nothing.

Nothing else changes: inside of lists and objects and in `includes`, values that are not there equal each other as before, `null` is a value, and `? :`, `&&`, `||`, `!` and `??` choose a value and do not keep or drop a record.

### 3.5 Limits

- A condition has its own 200 levels; the whole call counts as one level of the query. Its patterns count among the 16 of the query.
- The work of a condition counts among the 10,000,000 steps of a record, by the units of `Watch`. Writing a made value as JSON counts as making a text does.
- `whole` (Queries, 14.3) is not set by the condition of a step. A condition of a method sets it when a name of the record stands in it alone, without a step behind it.
- `$line` in a condition needs the number of the record, as elsewhere.

### 3.6 In the editor

- **Colours:** those of Conditions inside of a condition.
- **Completion:** that of Conditions, 13, with what is known of the value that the condition looks at (Queries, 15.2) in place of the profile, and before the fields the names that hold there, with the details of Queries, 15.1.
- For an empty text `$.filter(` is offered, and behind `$.` the step `filter(`, both without a function.

## 4. One set of cases

1. **Each case of the Conditions cases runs twice in each engine:** as a condition, and as `$.filter(` + the condition + `)` on the same record. The query writes the record exactly when the case expects `true`.
2. An error has the same message, and its place is the same one plus 9. The test knows two rules of 3.2 besides: the place "at the end" is the `)`, and what is not closed runs to the end of the query.
3. Only two kinds are left out: broken records (the query skips them, which is checked), and conditions whose `( )` do not close one another.
4. **Random conditions** on random records: the filter, `$.filter(…)`, and the method on a list that holds the record give the same answer, in the program and in the demo. The method leaves out text search, and `$index` outside of the four functions.
5. **Node stays the judge of the generated queries:** the generator writes each condition a second time as JavaScript, for Node alone.
6. The Queries cases with `r => …` in these places are written anew with the same expectation. Where a rule of Conditions gives another result, the note names the rule.

## 5. What a condition still cannot say

Cutting and joining texts (`slice`, `split`, `replaceAll`, `trim`, one text made of two fields), rounding (`Math.…`), a member whose name stands in another member, and `? :`. In the filter bar `matches` and ranges cover most of it. In a query a `map` before the filter can make such a value: `$.map(r => ({r: r, day: r.ts.slice(0, 10)})).filter(day == "2026-12-15").map(x => x.r)`.

## 6. Not in this version

- A `filter` step at the start of a query does not use field indexes. The filter bar and `--filter` do.
- Old filters with `r => …` are not turned into the new form by the program. Nothing with them was ever released.

## 7. Settled while the references were written **[filled in]**

Package `ref` tried the rules against both references and the program. These points were open, or two rules could not both hold. The references have each at the place in brackets, and there they win over the sections above.

1. **What the shared run leaves out** (section 4, point 3). Two kinds more: texts that begin like the old form, because `a => 5` has a message of Conditions in the bar and one of its own in a query; and conditions beyond a limit that only queries have. (Conditions, 17.1)
2. **The places of errors** in the shared run: an error at the end stands at the `)`, and what is not closed runs to the end of the query; every other place is the same plus 9. (Conditions, 17.1)
3. **Patterns in a condition of a query** have the limits and messages of queries: 16 in the whole query and 8 KiB each. In the bar 100 stay allowed. (Queries, 11 and 14)
4. **Without the `)`** (section 3.2) the error of the condition itself counts first: `$.filter(a >` is `Expected a value after ">"`, as `$.map(r => r.a >` is. `Missing ")"` is the error when the condition is whole. (Queries, 6.3)
5. **The `)` that closes** is found by counting `( )` alone: `$.filter(a[1)` is `Missing "]"` at the `)`. (Queries, 6.3)
6. **The old form:** every word counts as a name, also a keyword; `( )` without a name is none. (Queries, 6.3)
7. **`json(…)` without steps** is a path for `exists` and `missing` too. On a broken record a test with `json` is unknown only when a path stands in its argument, so `missing(json($raw).level)` is answered. "No number" goes through the steps behind it. (Conditions, 14.13)
8. **`text` of a calculated number, a number of a `$` name and one in the condition** is written as queries write calculated numbers: `text(1.0)` is `"1"`. (Conditions, 14.13)
9. **"Inside"** for `$index` and `$name` is everything behind the first `,` of the call, and the error comes before the arguments are counted. Its message has the name in lower case, however it was typed. (Conditions, 14.10)
10. **The values of names** around a condition are looked at as JSON when they are made, as the item is. (Queries, 6.4)
11. **The word `undefined`** asks only when it stands there itself, not when a value turns out to be not there. (Queries, 6)
12. **`whole`** is not set by `$record`, `$raw` and text search. (Queries, 14.3)
13. **Completion:** `$index` has the operators of `$line`, `$name` those of `$key`; in a query `$record.` is offered wherever `.` is not the record, and `$index` everywhere in a method. (Conditions, 13; Queries, 15.3)
14. **Cases for Node:** an engine cannot run a condition, so no case with one has `js: true`. (Queries, 17.1)
15. **The words of two texts** follow the dictionary of the product: "filter" for what a person writes, and "item" for one value of a list. (Conditions, 13; Queries, 6.3)
