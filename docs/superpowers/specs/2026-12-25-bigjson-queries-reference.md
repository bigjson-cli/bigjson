# Queries: language reference

Date: 2026-12-25. Test cases: [2026-12-25-bigjson-queries-cases.json](2026-12-25-bigjson-queries-cases.json), described in section 17. Everything that is not the language (which records an export takes, the dialog, the command `bigjson export`, the protocol) is in [2026-12-23-bigjson-design.md](2026-12-23-bigjson-design.md), section 11a. The language of the filter bar is Conditions: [2026-12-23-bigjson-conditions-reference.md](2026-12-23-bigjson-conditions-reference.md), called "Conditions reference" here. Since 2026-12-29, by the owner's decision on [one filter syntax](2026-12-29-bigjson-one-filter-syntax-design.md), it is a part of this language too: wherever a query asks whether to keep a record or an item, a condition stands (6.2 to 6.4).

How to read this document:

- All of it is normative. Two programs are built on it, the server in Rust and the demo server in TypeScript, and both must give the same bytes and the same errors.
- The language looks like JavaScript and mostly does the same. Section 16 lists every difference in one table.
- "Record" is one line of a JSONL file, one item of an array, or one member of an object. "Text" is a JSON string.

| Word | Meaning |
|---|---|
| query | The text `$…`, and what is read from it |
| step | `.filter(c)`, `.map(f)` or `.flatMap(f)` behind the `$` |
| condition | The text in the `( )` of `filter`, `some`, `every` and `find`, in the language of the Conditions reference |
| output | What a query makes: one line of a JSONL file, one item of an array, one row of a table |
| not there | The value `undefined`: what a member, an item or a calculation gives that does not exist |
| made value | A list, an object, a text or a number that the query has built. The others are handed on as they are written in the file |

## 1. Overview

A query says what an export makes of each record. `$` stands for the records of the view; behind it come steps. A `map` or a `flatMap` has a function that gets one record, or what the step before made of it; a `filter` has a condition that is tested on it. A query never changes data, and a query that can be read runs over every record: what cannot be answered is *not there*, never an error.

The record of these examples is

```json
{"id":7,"ts":"2026-12-15T08:30:00Z","level":"error","user":{"id":"u-1","name":null},"latency_ms":1520,"items":[{"sku":"A1","qty":2,"price":9.5},{"sku":"B2","qty":1,"price":120}],"tags":["api","eu"],"path":"/v1/orders?page=2"}
```

| # | Query | Output |
|---|---|---|
| 1 | `$.map(r => r.id)` | `7` |
| 2 | `$.map(r => ({time: r.ts, who: r.user.id}))` | `{"time":"2026-12-15T08:30:00Z","who":"u-1"}` |
| 3 | `$.filter(level == "error").map(r => r.user.name ?? "unknown")` | `"unknown"` |
| 4 | `$.flatMap(r => r.tags)` | `"api"` and `"eu"`, two outputs |
| 5 | `$.flatMap(r => r.items.map(i => ({id: r.id, sku: i.sku, sum: i.qty * i.price})))` | `{"id":7,"sku":"A1","sum":19}` and `{"id":7,"sku":"B2","sum":120}` |
| 6 | `$.map(r => r.items.reduce((sum, i) => sum + i.qty * i.price, 0))` | `139` |
| 7 | ``$.map(r => `${r.user.id} took ${r.latency_ms} ms`)`` | `"u-1 took 1520 ms"` |
| 8 | `$.map(r => ({...r.user, path: r.path.split("?")[0]}))` | `{"id":"u-1","name":null,"path":"/v1/orders"}` |
| 9 | `$.filter(any(items, price > 100)).map(r => r.items.length)` | `2` |
| 10 | `$.map(r => ({line: $line, ok: is(r.ts, "date-time") && /^\/v1\//.test(r.path)}))` | `{"line":1,"ok":true}` |
| 11 | `$.map(r => ({id: r.id, dear: r.items.filter(price > 100).map(i => i.sku)}))` | `{"id":7,"dear":["B2"]}` |

`$` alone, an empty text and a text of comments only are no query: the export then writes the records themselves (section 10).

## 2. Text

This section is about the text outside of conditions. Inside of one the text is read as the Conditions reference, 2, says; 6.3 tells where it begins and ends.

- A query is UTF-8 text of at most 256 KiB. Positions count UTF-16 units from 0, as in Conditions. For the user a place is a line and a column, both from 1; a line ends with `\n`, and the `\r` before it belongs to the line. Every message is shown as `MESSAGE (line 2, column 14)`, in the page and in the terminal, also for a text of one line.
- White space is that of Conditions (`\s` of JavaScript). It separates tokens and means nothing else; a line break too.
- Comments: `// …` to the end of the line, and `/* … */`. Outside of a text, a template and a pattern `//` always starts a comment, so there is no empty pattern.
- The longest symbol wins. `/` divides when the token before it ends a value (a name, `$` and a `$` name, a literal, `)`, `]`, `}`; not `in`, `typeof`, `instanceof` and a word of a statement, unless a `.` stands before it), and otherwise starts a regular expression, as in the Conditions reference, 14.1.

### 2.1 Tokens

| Token | Form |
|---|---|
| word | `[\p{L}_$][\p{L}\p{N}_$]*` after a `.` or as a name in `{…}`; elsewhere without `$`. A `$` inside of a word never ends it: `a$b` is one token, and no name |
| `$` | the start of the query, once. Behind a `.` and before a `:` in `{…}` it is a word: `r.$`, `{$: 1}` |
| `$` name | `$line`, `$key`, `$bytes`. A `$` with letters, digits, `_` or `$` behind it is one token, also `$foo` and `$$`. It is a name only behind a `.`, and in `{…}` before a `:` |
| number | `(0\|[1-9][0-9]*)(\.[0-9]+)?([eE][+-]?[0-9]+)?`. The minus is an operator. No `01`, `.5`, `5.`, `0x10`, `1_000`, `10n`. One that is too large for a double is an error. A letter, a digit, `_` or `.` that touches its end belongs to the token, with all that follow it, and makes it wrong: `1.a`, `1.5.2`, `1e+5x`; without digits behind the `e` the number ends before it, so `1e+` has the wrong number `1e`; `1 .a` is a member of 1 |
| text | `"…"` or `'…'` without a line break inside, which is `\n` alone or behind `\r`; a `\r` by itself is a character; escapes `\n \r \t \b \f \v \0 \\ \' \" \` \/ \$ \xHH \uHHHH \u{H…}`. Any other escape is an error, unlike JavaScript, and so is one above `\u{10FFFF}`. Half a surrogate pair is U+FFFD. Two halves directly behind each other in one text are one character, in whatever form they are written: `\u{D83D}\u{DE00}` is `😀`. Halves in two texts, or on two sides of a `${…}`, are not joined |
| template | `` `…${x}…` ``, the same escapes, line breaks allowed (`\r\n` counts as `\n`, a `\r` by itself stays), templates inside `${…}` allowed. A `\` before a line break is an unknown escape |
| regular expression | `/pattern/flags`, by the Conditions reference, 2.6 and 14.5: it ends at the first `/` without a `\` before it and outside of `[…]`, it may hold a line break, and the flags are the ASCII letters that touch its end |
| symbols | `. ?. ( ) [ ] { } , : ? ?? => ... + - * / % ! == != === !== < <= > >= && \|\|` |
| symbols that fit nowhere | `; = += -= *= /= %= ** ++ -- & \| ^ ~ << >>`. They are tokens, and the reader of the grammar refuses them (section 11) |

A `.` with a digit behind it is a `.` when the token before it ends a value, and else the start of a wrong number: `r.items.0` is `r.items`, `.`, `0`, and `.5` alone is an error. What follows the digit belongs to it: in `r.items.0.sku` the token behind the `.` is `0.sku`, which is no number. `?.` is always one symbol.

| Text | What it is |
|---|---|
| `r.price / 2` | a division: a name stands before the `/` |
| `(r.a) / 2`, `r.list[0] / 2` | divisions |
| `/a b/i.test(r.s)` | a regular expression |
| `r.a?.b` | `r.a`, `?.`, `b` |
| `"\u{1F600}"`, `'\x41'` | the texts `😀` and `A` |
| `"a\qb"` | an error: `\q` is no escape |

### 2.2 Colours

Inside of a condition the colours are those of Conditions. Its `(` and `)` are those of a call, `punct`.

The kind of a token follows from the tokens around it alone, also in a text that cannot be read. The first row that fits counts:

| Token | Kind in the protocol |
|---|---|
| what cannot be read | `error` |
| a comment | `comment` |
| `.` and `?.` | `dot` |
| a word behind `.` or `?.` | `func` when the next token is `(`, else `field` |
| a word whose innermost open bracket is `{`, that stands behind that `{` or a `,`, and before a `:` | `field` |
| `$`, `$line` and every other word that begins with `$` | `meta` |
| `true`, `false` · `null`, `undefined` | `bool` · `null` |
| `in`, `typeof`, `instanceof` and the words of statements in section 11 | `keyword` |
| `is Number String JSON Object Array Math` | `func` |
| any other word | `name` |
| a number · a text · a pattern with its flags | `number` · `string` · `regex` |
| each run of characters of a template, with its backquotes | `string` |
| `${` and the `}` that ends it, `( ) [ ] { } , : ;` | `punct` |
| every other symbol | `op` |

## 3. Grammar

```ebnf
query      = "$" , { "." , step } ;
step       = ( "map" | "flatMap" ) , "(" , arrow , [ "," ] , ")"
           | "filter" , "(" , CONDITION , ")" ;
arrow      = ( NAME | "(" , NAME , { "," , NAME } , ")" ) , "=>" , value ;

value      = else , [ "?" , value , ":" , value ] ;
else       = or , { "??" , or } ;
or         = and , { "||" , and } ;
and        = equality , { "&&" , equality } ;
equality   = relation , [ ( "==" | "===" | "!=" | "!==" ) , relation ] ;
relation   = sum , [ ( "<" | "<=" | ">" | ">=" | "in" ) , sum ] ;
sum        = product , { ( "+" | "-" ) , product } ;
product    = unary , { ( "*" | "/" | "%" ) , unary } ;
unary      = ( "!" | "-" ) , unary | postfix ;
postfix    = primary , { access } ;
access     = ( "." | "?." ) , WORD
           | [ "?." ] , "[" , value , "]"
           | ( "." | "?." ) , ( "filter" | "some" | "every" | "find" ) , "(" , CONDITION , ")"
           | ( "." | "?." ) , METHOD , "(" , [ argument , { "," , argument } , [ "," ] ] , ")" ;
argument   = value | arrow ;

primary    = NUMBER | TEXT | "true" | "false" | "null" | "undefined"
           | NAME | "$line" | "$key" | "$bytes"
           | list | object | template | call
           | REGEX , "." , "test" , "(" , value , [ "," ] , ")"
           | "(" , value , ")" ;
list       = "[" , [ item , { "," , item } , [ "," ] ] , "]" ;
item       = value | "..." , value ;
object     = "{" , [ member , { "," , member } , [ "," ] ] , "}" ;
member     = ( WORD | TEXT ) , ":" , value        (* {a: x, "odd name": x} *)
           | NAME                                 (* {a} is {a: a} *)
           | "..." , value ;
template   = "`" , { CHARACTERS | "${" , value , "}" } , "`" ;
call       = FUNCTION , "(" , [ value , { "," , value } , [ "," ] ] , ")" ;
```

`CONDITION` is `condition` of the Conditions reference, 3, with what 6.4 adds. No `,` can stand behind it.

Precedence, tightest first:

| Level | Operators | Grouping |
|---|---|---|
| 1 | `.` `?.` `[ ]`, calls, `( )` | left |
| 2 | `!`, unary `-` | right |
| 3 | `*` `/` `%` | left |
| 4 | `+` `-` | left |
| 5 | `<` `<=` `>` `>=` `in` | none: `a < b < c` is an error |
| 6 | `==` `===` `!=` `!==` | none: `a == b == c` is an error |
| 7 | `&&` | left |
| 8 | `\|\|` | left |
| 9 | `??` | left; not beside `&&` or `\|\|` without `( )` |
| 10 | `? :` | right |

(In a table of this document, `\|` stands for a plain `|`.)

Rules that the grammar does not show:

- **Names.** The function of a step takes exactly one name. That of the methods `map` and `flatMap` takes one or two: the item, and its position from 0. That of `reduce` takes two or three: the result so far, the item, its position. A name holds inside its arrow only, also in the conditions there (6.4); an inner one hides an outer one of the same name. These words cannot be names: `true false null undefined in is Number String JSON Object Array Math typeof instanceof`, and the words of statements in section 11.
- **What begins an arrow:** a word, `$` or a `$` name directly before `=>`, or a `(` when a `=>` stands behind the bracket that closes it. A closing bracket closes the last open one when it is of its kind, and is passed over otherwise: `(r}) =>` begins an arrow, `({a}{) =>` does not. `5 => 1` and `"a" => 1` begin none, and neither does a word behind a `.`: `r.a => 5`. This holds wherever a value can begin, also behind a `-`. There is no comma behind the last name.
- **An arrow stands only** in `map` and `flatMap`, the steps and the methods, and as the first argument of `reduce`. `filter`, `some`, `every` and `find` take a condition and no function; an arrow at its beginning has a message of its own (6.3). A `{` directly behind `=>` is an error that tells to write `({ … })`.
- **`??` beside `&&` or `||`** needs parentheses, as in JavaScript.
- **Comparisons** of one level cannot be chained: `a < b < c` and `a == b == c` are errors. `a < b == c` is allowed.
- **A regular expression** stands only before `.test(…)`, with a `.` and with its call.
- **The name of a function** with a dot, such as `Math.max`, is written with `.` and not with `?.`. Blanks around the dot change nothing, and the messages leave them out.
- **No names in `[ ]` in an object** (`{[x]: 1}`): `Object.fromEntries` makes such objects. No destructuring, no default values, no spread in a call.
- At most 200 levels of nesting, counted so: one level for each `( )` around a value, `[ ]` of a list or an access, `{ }`, `${ }`, `!`, unary `-`, and `? :`, for what stands behind its `?` and behind its `:`, so each `? :` behind the `:` of another one goes one level deeper; and one for a call of a function, a method or a step, with its brackets, its arguments and its arrow together. A condition does not count here: it has 200 levels of its own (Conditions reference, 14.6), so the whole call of `filter`, `some`, `every` and `find` is one level. The step itself is the first level. The token that goes too deep is the opening bracket, the `!`, the `-` or the `?`. A chain is no nesting, however long it is: `a + a + a`, `a && b && c`, `a ?? b ?? c`, `r.a.b.c`, `x.trim().trim()`, and steps behind each other. At most 16 regular expressions, those of the conditions among them.

| Query | What it shows |
|---|---|
| `$.map(r => r.items.map((x, i) => i + ": " + x))` | the item and its position. `i` is a number, so the calculation gives nothing here; `String(i)` or a template does |
| ``$.map(r => r.items.map((x, i) => `${i}: ${x}`))`` | the same, with a result |
| `$.map(r => r.a.map(r => r.b))` | the inner `r` hides the outer one |
| `$.map(r => (r.a ?? r.b) \|\| 0)` | parentheses around `??` |
| `$.map(r => ({a: r.a, "odd name": r.b, ...r.c}))` | an object needs `( )` around it |

## 4. Values

| Kind | Notes |
|---|---|
| not there | `undefined`. It is a value like the others: it can be compared, stand in a list and in an object, and be handed on |
| `null`, `true`, `false` | |
| number | see section 5 |
| text | A row of characters. A character is a Unicode code point, everywhere: `length`, positions, `slice`, `split("")`, `padStart` |
| list | |
| object | Members in their order, each name once |

### 4.1 Values that are handed on

- **A value of the record that is only handed on stays as it is written**: digits, escapes, the order of members, a name that occurs twice. White space outside of texts is left out. **Half a surrogate pair** in a text of the record (`"\ud800"`) is handed on as it is written; whatever looks inside the text (a method, an operator, a cell, a name, a template) finds U+FFFD there, as in Conditions. That is about the text itself: a list or an object that holds it is written with the same bytes, also in a cell and in a template. Being handed on means: through names, members, items, `?? && || ? :`, a list or an object around it, `...`, what a function of `map`, `flatMap` or `reduce` gives, `find`, `at`, `slice` of a list, `filter`, `concat`, `Object.values`, `Object.entries`, `Object.fromEntries`, `JSON.parse`, `Number` of a number, and a cell or a line of the output. **The JSON of such a value** in `JSON.stringify`, `String`, a template, `join` and a cell is the same bytes: `JSON.stringify(r)` keeps `1.0`, `"\u0041"` and a doubled name. Only what is made is written anew: a calculated number, a made text, a name in a made object. A text that a function or a method makes of another one is made, and so is the character `v[i]` of a text, also when nothing in it has changed: for `"\u0041"` in the file `String(r.s)`, `r.s.trim()`, `r.s.slice(0)` and `r.s.padStart(1)` all give `"A"`.
- **Names are no values.** `Object.keys`, `Object.entries` and `Object.fromEntries` make new texts of them: `"\u0061"` becomes `"a"`. The values beside them are handed on.
- **A name that occurs twice** in an object of the file: `r.a` gives the last one. `Object.keys`, `values`, `entries` and `...r` have each name once, at its first place, with its last value, as `JSON.parse` of JavaScript does.

### 4.2 Made values

- **A made object** keeps the order in which its names came. A later member with the same name takes the place of the earlier one. A member whose value is not there is a member: `"a" in {a: undefined}` is true, `Object.keys` lists it, and only what writes JSON leaves it out: the output, by its setting, and the JSON that `JSON.stringify`, `String`, a template and `join` make, whatever the setting.
- `...x` in an object adds the members of an object, and nothing for any other value. In a list it adds the items of a list, and nothing for any other value.

### 4.3 Examples

The record is `{"a": 1.0, "s": "\u0041", "o": {"x": 1, "y": 2, "x": 3}}`.

| `f` of `$.map(r => f)` | Gives | |
|---|---|---|
| `r.a` | `1.0` | handed on |
| `r.a + 0` | `1` | calculated |
| `[r.a, r.s]` | `[1.0,"\u0041"]` | handed on in a made list |
| `r.s + ""` | `"A"` | a made text |
| `r.o` | `{"x":1,"y":2,"x":3}` | as it is written, without the white space |
| `r.o.x` | `3` | the last one of two |
| `Object.keys(r.o)` | `["x","y"]` | each name once, at its first place |
| `({...r.o})` | `{"x":3,"y":2}` | the same for `...` |
| `({b: 1, a: 2, b: 3})` | `{"b":3,"a":2}` | a later member takes the place of the earlier one |
| `"n" in {n: r.none}` | `true` | a member whose value is not there is a member |
| `[...r.o, ...r.s, 1]` | `[1]` | only the items of a list are added to a list |
| `({...r.s, ...r.none, z: 1})` | `{"z":1}` | only the members of an object are added to an object |

## 5. Numbers

- As the Conditions reference, 14.3: a number without fractional part from −2^63 to 2^64 − 1 is an exact integer, any other one an IEEE double. The decision is made on the digits: `1.0` and `1e2` are integers.
- `+ - * / %` and unary `-` take numbers, `+` also two texts, which it joins. With any other pair the result is not there: `1 + "a"`, `r.none + 1`, `null + 1`, `true + 1`.
- **Overflow and rounding:** when both sides are exact integers and the exact result is one too, that is the result. In every other case both sides become doubles and so does the result; a calculated double without fractional part in the range is an exact integer again. So `9223372036854775807 + 1` is `9223372036854775808` exactly, and `18446744073709551615 + 1` is `18446744073709552000`. Nothing wraps around.
- A division or a remainder by zero, and a result that is infinite or no number, is not there. There is no `NaN`, no `Infinity` and no `-0`; a `-0` of the file is handed on as written and equals 0. A number of the file that is too large for a double, such as `1e400`, is handed on as written and compared as infinite; a calculation, `Number` of a text or a function of `Math` whose result would be infinite gives not there: `Number("1e400")`, `Math.floor(r.a)`, `Math.max(r.a, 1)`, while `Math.min(r.a, 1)` is 1.
- `%` has the sign of the left side.
- **How a calculated number is written:** as `JSON.stringify` of JavaScript does, but an exact integer with all its digits. A number in the text of the query counts as calculated: `1.0` there is written `1`. What it is, is still decided on its digits, in the query, in the text of `Number` and in that of `JSON.parse` alike: `9007199254740992.5` is a double and no whole number, so `is(9007199254740992.5, "integer")` is `false`, although it is written `9007199254740992`. What an operator or a function of `Math` gives is calculated, and whole when its double is: `is(Math.max(9007199254740992.5, 1), "integer")` is `true`.

The record is `{"n": 5, "big": 9223372036854775807, "s": "a", "h": 1e400}`.

| `f` of `$.map(r => f)` | Gives | |
|---|---|---|
| `r.big + 1` | `9223372036854775808` | exact |
| `r.big * 4` | `36893488147419103000` | beyond 64 bits: a double |
| `r.n / 2` | `2.5` | nothing is rounded |
| `-7 % r.n` | `-2` | the sign of the left side |
| `0.1 + 0.2` | `0.30000000000000004` | IEEE doubles |
| `1.0` | `1` | a number of the query counts as calculated |
| `1e21 + 0` | `1e+21` | as JavaScript writes it |
| `r.n + r.s` | not there | nothing is converted |
| `r.n / 0` | not there | no `Infinity` |
| `0 * -1` | `0` | no `-0` |
| `r.h` | `1e400` | handed on as written |
| `r.h - 1` | not there | the result would be infinite |

## 6. Operators

| Operator | Result |
|---|---|
| `==`, `===` | the same. True when both are of the same kind and have the same value: numbers as the Conditions reference, 14.3 (`1 == 1.0`; two exact integers exactly, any other pair as doubles, so `1e400 == 1e500` is true), texts character by character, lists item by item, objects by names and values in any order. `null == null` is true, `null == undefined` is false. **When one side is not there, `==` is false, also when both are not there**, as in Conditions. The word `undefined` on one side asks for just that: `r.a == undefined` is true when `r.a` is not there, and `undefined == undefined` is true. Parentheses around the word change nothing; a value that only turns out to be not there, such as `r.b ?? undefined`, is not the word. Never an error, never a conversion |
| `!=`, `!==` | the opposite: true when one side is not there, and `r.a != undefined` is true when `r.a` is there |
| `< <= > >=` | two numbers in the same way; two texts by code points, a prefix first. Any other pair: `false` |
| `"k" in o` | whether the object `o` has the member. `false` when `o` is no object or the left side is no text |
| `!a` | `true` when `a` is *empty*, otherwise `false` |
| `a && b` | `a` when it is empty, otherwise `b` |
| `a \|\| b` | `b` when `a` is empty, otherwise `a` |
| `c ? a : b` | `b` when `c` is empty, otherwise `a` |
| `a ?? b` | `b` when `a` is not there or `null`, otherwise `a` |

Inside of lists and objects and in `includes`, values that are not there equal each other: `[r.x] == [r.y]` is true when neither is there.

### 6.1 Empty values

**Empty** are: not there, `null`, `false`, a number that equals `0`, `""`. `!`, `&&`, `||` and `? :` ask for it, `??` does not. All five do as JavaScript does, so that `r.name || "unknown"` and `!r.deleted` mean what everybody expects.

Of `&& || ?? ? :` only the side that is needed is worked out.

### 6.2 Conditions decide

Whether a record or an item is kept is asked in the language of the filter bar. The same text means the same in both places.

| Place | Takes |
|---|---|
| the step `.filter(…)` | a condition |
| the methods `.filter(…)`, `.some(…)`, `.every(…)`, `.find(…)` of a list | a condition |
| the steps `.map(…)`, `.flatMap(…)`, and the methods `map`, `flatMap`, `reduce` | a function |

```
$.filter(level == "error" and latency_ms > 500).map(r => ({id: r.id}))
$.map(r => ({id: r.id, dear: r.items.filter(price > 100).map(i => i.sku)}))
```

They keep what the condition is true for, by the rules of the Conditions reference: a value alone means "there, and not `null` or `false`", so `$.filter(n)` keeps a record whose `n` is 0; a value that is not there equals nothing; a calculation without a result fails every test on it. What the methods give for a value that is no list is said in section 8: they do not go over the members of an object, as `any`, `all`, `count` and `sum` of a condition do.

What a condition cannot say (cut or join texts, round a number, look up a member whose name stands in another one, `? :`) a `map` before the filter can make: `$.map(r => ({r: r, day: r.ts.slice(0, 10)})).filter(day == "2026-12-15").map(x => x.r)`.

### 6.3 The text of a condition

- **Where it is.** It begins behind the `(` of a word `filter`, `some`, `every` or `find` that stands behind a `.` or `?.`, whatever stands before that; comments and white space of the query can stand between the word and the `(`. It ends at the `)` that closes this `(`. **[filled in]** That `)` is found by counting `(` and `)` alone, over the tokens of the condition: one in a text or a pattern does not count, and an open `[` does not matter.
- **How it is read.** As the Conditions reference, 2 and 3, says, with its texts, dates, patterns and `$` names. There are no comments in it: `//` is an empty pattern or a division, and `===` is `==` and `=`. There is no `,` behind it.
- **The old form.** When the text begins with a name, or with names in `( )` with `,` between them, and `=>` follows, the error is `Write only the filter, such as .filter(level == "error")`, with the word that was typed in place of `filter`. When only one name stands there, also in `( )`, the error is `Write only the filter, without r =>: level for r.level, and . for r`, with that name in place of `r`, because `r.a == 1` and `r == 1` alone are read, and ask for a field `r`. The span runs from the first name, or from the `(` around the names, to the end of the `=>`. White space can stand between them, but not inside of `=>`. **[filled in]** Every word is a name here, also `count` or `in`; a `$` name is none, and `( )` without a name is no old form.
- **Which error.** Tokens that cannot be read come before the grammar, as in section 11, and of all of them in the query and in its conditions the leftmost is the error. The old form counts as such a token, at its place. Then the first place that does not fit counts, in the query or in a condition.
- **The errors of a condition** have the messages of the Conditions reference, 12 and 14, with their places counted in the whole query.
- **At the end.** What the reader of a condition finds "at the end" it finds at the `)`: `$.filter(a >)` is `Expected a value after ">"` at the `)`, and `$.filter()` is `Expected a field or a value` there. A quote or a pattern that is not closed takes the rest of the query with it, and its span ends there.
- **Without the `)`** the condition goes on to the end of the query. **[filled in]** Its own error counts first, and is then at the end of the query as in section 11: `$.filter(a >` is `Expected a value after ">"`. When the condition is whole, the error is `Missing ")"` at that end. In a template it takes the `}` and the backquote with it, so the template is what is not closed.

| Query | Message | Start, end |
|---|---|---|
| `$.filter()` | `Expected a field or a value` | 9, 10 |
| `$.filter(a >  ).map(r => r.a)` | `Expected a value after ">"` | 14, 15 |
| `$.filter(a == 1` | `Missing ")"` | 15, 15 |
| `$.filter(a[1)` | `Missing "]"` | 12, 13 |
| `$.filter(r => r.level == "error")` | `Write only the filter, without r =>: level for r.level, and . for r` | 9, 13 |
| `$.map(r => r.l.every((x, i) => i < 3))` | `Write only the filter, such as .every(level == "error")` | 21, 30 |
| `$.filter(level == "error).map(r => r.a)` | `Missing closing quote` | 18, 39 |
| `$.filter(a == 1,)` | `Expected "and" or "or" before ","` | 15, 16 |
| `$.filter(user-agent == "curl")` | `Write ."user-agent" for a field with a hyphen in its name, or put spaces around "-" to subtract` | 9, 19 |

### 6.4 What a condition looks at

| In | `.` and the paths | Text search (a bare string or pattern) |
|---|---|---|
| a step `filter`, when every step before it is `filter` | the record, as in the filter bar | the text of the record |
| a step `filter` behind another step | what that step gave | as in an item of `any` (Conditions reference, 9): the text itself, or the compact JSON |
| a method | the item of the list | the same |

- **Made values.** A value that a query has made is looked at as the JSON that `JSON.stringify` writes of it, as `is` does (section 9): a member that is not there is no member, and in a list it is `null`. **[filled in]** That holds for the values of the names around the condition too. A value that is not there is missing, and text search in it is false.
- **The record.** `$record`, `$line`, `$bytes`, `$key` and `$raw` are those of the record of the file, in every step and in every method. Behind a `map` `$record` is therefore not the same as `.`. `$valid` is always true: a broken record never enters a query.
- **`$index`** is allowed in a condition of a method, also outside of `any` and the others, and is there the position in the list, from 0. In a step it is an error, with the message of the Conditions reference, 14.10. Inside of `any`, `all`, `count` and `sum` it is theirs.
- **`$name`** is missing in a method, and an error in a step. Inside of `any` and the others, over an object, it is the name of the member.
- **Names of the functions around it.** In `$.map(r => r.items.filter(price > r.limit))` the `r` is that of the `map`: a path that begins with a name that holds there begins at its value. The path can be the name alone. `.r` and `."r"` are the member `r` of the item. An inner name hides an outer one of the same name. The names hold everywhere in the condition, also inside of `any`. A word that is a keyword or a value in Conditions (`and`, `contains`, `matches` …) stays one, so such a name cannot be used in a condition, and a word before a `(` stays a function. A step has no function around it: no name holds in its condition.

The record is `{"limit": 10, "r": 9, "items": [{"price": 20, "r": 7}, {"price": 5, "r": 10}]}`.

| `f` of `$.map(r => f)` | Gives | |
|---|---|---|
| `r.items.filter(price > r.limit).length` | `1` | `r` is the record |
| `r.items.filter(price > $record.limit).length` | `1` | the same without the name |
| `r.items.find(.r == r.limit).price` | `5` | `.r` is the member of the item |
| `r.items.filter($index > 0).length` | `1` | the position in the list |
| `[r.none, 1].filter(missing(.)).length` | `1` | an item that is not there |

### 6.5 Examples

The record is `{"n": 0, "one": 1.0, "s": "", "nil": null, "l": [], "o": {"a": 1, "b": [2]}, "t": "b"}`.

| `f` of `$.map(r => f)` | Gives | |
|---|---|---|
| `r.one == 1` | `true` | by value |
| `r.one == "1"` | `false` | never a conversion |
| `r.o == {b: [2], a: 1}` | `true` | by content, names in any order |
| `r.x == r.y` | `false` | what is not there equals nothing |
| `r.x == undefined` | `true` | the word asks whether it is not there |
| `r.x != r.n` | `true` | one side is not there |
| `r.nil == r.x` | `false` | `null` is a value |
| `r.t > "a"` | `true` | texts by code points |
| `r.t > 1` | `false` | different kinds |
| `"a" in r.o` | `true` | a member |
| `r.s \|\| "unknown"` | `"unknown"` | an empty text is empty |
| `r.s ?? "unknown"` | `""` | but it is there |
| `r.n && 1 / r.n` | `0` | the empty side itself |
| `!r.l` | `false` | an empty list is not *empty* |
| `r.o ? "yes" : "no"` | `"yes"` | |
| `!!r.t` | `true` | a value turned into `true` or `false` |

## 7. Members and items

| Form | On an object | On a list | On a text | On anything else |
|---|---|---|---|---|
| `v.name`, `v["name"]` | the member, or not there | `length`; otherwise not there | `length`; otherwise not there | not there |
| `v[i]`, `i` a whole number | not there | the item at `i` from 0; not there outside, also for a negative `i` | the character at `i`, in the same way | not there |
| `v[x]`, `x` any other value | not there | not there | not there | not there |
| `?.` | as `.` | as `.` | as `.` | not there |

`length` of an object is its member of that name. `v["0"]` on a list is not there: nothing is converted.

The record is `{"o": {"a": 1, "0": "zero", "length": 9}, "l": [10, 20], "s": "h😀", "n": 5}`.

| `f` of `$.map(r => f)` | Gives | |
|---|---|---|
| `r.o.a` | `1` | |
| `r["o"]["a"]` | `1` | the same |
| `r.o.length` | `9` | the member of that name |
| `r.o[0]` | not there | nothing is converted |
| `r.o["0"]` | `"zero"` | |
| `r.l[1]` | `20` | |
| `r.l[-1]` | not there | `r.l.at(-1)` counts from the end |
| `r.l.length` | `2` | |
| `r.l["0"]` | not there | nothing is converted |
| `r.s[1]` | `"😀"` | a character is a code point |
| `r.s.length` | `2` | |
| `r.n.a` | not there | a number has no members |
| `r.x?.y.z` | not there | never an error |

## 8. Methods

"Not there" is the result for a receiver or an argument of another kind than the table names, unless it says something else. A whole number is one without fractional part, also one beyond 64 bits, such as `1e300`, and `1e400` of the file. So a position or a length such as `1.5` gives not there, in `at`, `slice` and `padStart`, where JavaScript cuts the fraction. An argument that is given and whose value is not there is of another kind too, and not the same as one that is left out: `slice(0, undefined)` and `join(undefined)` give not there. Where any value fits, `undefined` does too: `includes(undefined)` of a list, `concat(undefined)`, and the start of `reduce`. The number of arguments is checked when the query is read.

| Method | On a list | On a text |
|---|---|---|
| `map(f)` | a list with `f` of each item; a result that is not there stays in its place | not there |
| `filter(c)` | the items for which the condition `c` is true | not there |
| `flatMap(f)` | as `map`, but the items of a result that is a list are put in one by one, one level deep | not there |
| `some(c)` | whether `c` is true for one; `false` for an empty list | not there |
| `every(c)` | whether `c` is true for all; `true` for an empty list | not there |
| `find(c)` | the first item for which `c` is true, or not there | not there |
| `reduce(f, start)` | `f` of the result so far and each item. Without `start`, the first item is the start, and the first position that `f` gets is 1; with `start` it is 0. An empty list without `start` gives not there | not there |
| `includes(x)` | whether an item equals `x` by `==`, but a value that is not there equals another one | whether the text `x` occurs |
| `at(i)` | the item at `i`; a negative one counts from the end | the character, in the same way |
| `slice(from, to)` | the items from `from` up to `to`, without it. Both may be left out; negative ones count from the end; out of range they are cut | the characters, in the same way |
| `concat(x, …)` | the list, and behind it the items of each argument that is a list, and each other argument itself. Any number of arguments | not there |
| `join(s)` | a text: the items with the text `s` between them, `","` without an argument. A text as it is, a number and a truth value as written, `null` and not there as nothing, a list or an object as its JSON | not there |
| `length` | the number of items | the number of characters |
| `startsWith(x)`, `endsWith(x)` | not there | whether the text begins or ends with the text `x` |
| `toLowerCase()`, `toUpperCase()` | not there | the default Unicode mapping, as `lower` and `upper` in Conditions |
| `trim()` | not there | without the white space of section 2 at both ends |
| `split(s)` | not there | a list of the parts between the texts `s`. `""` gives the characters. A text without `s` gives a list with itself; an empty text gives `[""]`, and `[]` for `""` |
| `replaceAll(a, b)` | not there | every `a` replaced by `b`, from the left. `$` in `b` has no meaning, unlike JavaScript. An empty `a` puts `b` before each character and at the end |
| `padStart(n, s)` | not there | filled at the start with `s`, `" "` without it, up to `n` characters. As it is when it is long enough or `s` is empty |

On an object, a number, `true`, `false`, `null` and a value that is not there, every method gives not there.

`length` stands in the table because it is read in the same way, but it is a member and is not called.

### 8.1 Signatures

The signatures as the messages write them. `[ ]` marks what may be left out here, and is not in the message.

| | |
|---|---|
| Methods | `map(f)` `flatMap(f)` `reduce(f, start)`, `[start]` · `filter(condition)` `some(condition)` `every(condition)` `find(condition)` · `includes(x)` · `at(i)` · `slice(from, to)`, `[from] [to]` · `concat(x, …)`, none or more · `join(s)`, `[s]` · `startsWith(x)` `endsWith(x)` · `toLowerCase()` `toUpperCase()` `trim()` · `split(s)` · `replaceAll(a, b)` · `padStart(n, s)`, `[s]` |
| Functions | `Number(x)` `String(x)` · `Object.keys(o)` `Object.values(o)` `Object.entries(o)` `Object.fromEntries(l)` · `JSON.parse(s)` `JSON.stringify(x)` · `Array.isArray(x)` · `Math.floor(n)` `Math.ceil(n)` `Math.round(n)` `Math.trunc(n)` `Math.abs(n)` · `Math.min(n, …)` `Math.max(n, …)`, one or more · `is(x, "kind")` · `/…/.test(s)` |

`filter`, `some`, `every` and `find` have no message about a wrong number: what does not fit is an error of the condition (6.3). A method that takes a function and has no argument at all gives `Expected a function such as r => r.id`; every other wrong number gives `"X" is written …`, with `X` as `slice`, `Math.min`, `test`.

### 8.2 Examples

The record is `{"n": [3, 1, 2], "t": ["a", "b", "a"], "s": "Ab, cd", "p": " x ", "d": "7"}`.

| Method | On a list | Gives | On a text | Gives |
|---|---|---|---|---|
| `map` | `r.n.map((x, i) => x * i)` | `[0,1,4]` | `r.s.map(x => x)` | not there |
| `filter` | `r.n.filter(. > 1)` | `[3,2]` | `r.s.filter(true)` | not there |
| `flatMap` | `r.n.flatMap(x => [x, x])` | `[3,3,1,1,2,2]` | `r.s.flatMap(x => [x])` | not there |
| `some` | `r.n.some(. == 2)` | `true` | `r.s.some(true)` | not there |
| `every` | `r.n.every(. > 1)` | `false` | `r.s.every(true)` | not there |
| `find` | `r.n.find(. < 3)` | `1` | `r.s.find(true)` | not there |
| `reduce` | `r.n.reduce((sum, x) => sum + x, 0)` | `6` | `r.s.reduce((a, x) => x, 0)` | not there |
| `includes` | `r.t.includes("b")` | `true` | `r.s.includes("b, c")` | `true` |
| `at` | `r.n.at(-1)` | `2` | `r.s.at(-1)` | `"d"` |
| `slice` | `r.n.slice(1)` | `[1,2]` | `r.s.slice(0, 2)` | `"Ab"` |
| `concat` | `r.n.concat([4], 5)` | `[3,1,2,4,5]` | `r.s.concat("x")` | not there |
| `join` | `r.t.join("-")` | `"a-b-a"` | `r.s.join("-")` | not there |
| `length` | `r.n.length` | `3` | `r.s.length` | `6` |
| `startsWith` | `r.t.startsWith("a")` | not there | `r.s.startsWith("Ab")` | `true` |
| `endsWith` | `r.t.endsWith("a")` | not there | `r.s.endsWith("Ab")` | `false` |
| `toLowerCase` | `r.t.toLowerCase()` | not there | `r.s.toLowerCase()` | `"ab, cd"` |
| `toUpperCase` | `r.t.toUpperCase()` | not there | `r.s.toUpperCase()` | `"AB, CD"` |
| `trim` | `r.t.trim()` | not there | `r.p.trim()` | `"x"` |
| `split` | `r.t.split("a")` | not there | `r.s.split(", ")` | `["Ab","cd"]` |
| `replaceAll` | `r.t.replaceAll("a", "x")` | not there | `r.s.replaceAll(", ", "$&")` | `"Ab$&cd"` |
| `padStart` | `r.t.padStart(3)` | not there | `r.d.padStart(3, "0")` | `"007"` |

## 9. Functions

| Function | Result |
|---|---|
| `Number(x)` | a number as it is. A text, without white space around it, that has the format `numeric` of Conditions: that number, as calculated. `true` is 1, `false` is 0. Anything else, also `""` and `null`: not there |
| `String(x)` | a text as it is; a number as written; `"true"`, `"false"`, `"null"`; a list or an object as its JSON; not there stays not there |
| `` `…${x}…` `` | each `x` as by `String`. The parts are worked out from the left, and the first one that is not there ends it: the whole text is not there, and the parts behind it are not worked out; `${r.a ?? ""}` prevents that |
| `Object.keys(o)`, `Object.values(o)`, `Object.entries(o)` | for an object, lists in the order of its members; an entry is `[name, value]`. For anything else, a list too: not there |
| `Object.fromEntries(l)` | the object of a list of entries, each a list that begins with a text. A later name replaces an earlier one. Not there when `l` is no list or one entry is something else |
| `JSON.parse(s)` | the value of a text that is valid JSON; numbers keep their digits. Otherwise not there |
| `JSON.stringify(x)` | compact JSON. In an object a member that is not there is left out, in a list it is `null`, as in JavaScript; the setting of the export plays no part. Not there for a value that is not there. One argument only |
| `Array.isArray(x)` | `true` or `false` |
| `Math.floor ceil round trunc abs` | of one number. `round` goes up at a half: `Math.round(-2.5)` is `-2`. An exact integer stays exact |
| `Math.min`, `Math.max` | of one or more numbers; not there when one is no number. Of several that are equal the first one counts. The result is written as a calculated number |
| `is(x, "kind")` | `true` when `x` is of that kind (Conditions reference, 6). The kind is exactly one text in the query, without parentheses and not calculated, one of `string number integer boolean null array object email uuid date-time date ipv4 url json int numeric empty unique`, in lower case. `false` for a value that is not there. A made list or object is judged as `JSON.stringify` would write it: `is({a: undefined}, "empty")` is `true`, `is([undefined, null], "unique")` is `false` |
| `/re/.test(s)` | whether the pattern is found in the text `s`; `false` for anything else |
| `$line`, `$bytes`, `$key` | as in the Conditions reference, 8 and 14.4, of the record that is being worked on, in every step |

The signatures are in section 8.1.

### 9.1 Examples

The record is `{"n": -2.5, "s": " 12.50 ", "t": "2026-12-15", "o": {"b": 1.0, "a": null}, "j": "{\"x\": [1.0]}", "l": [3, 1]}`.

| `f` of `$.map(r => f)` | Gives | |
|---|---|---|
| `Number(r.s)` | `12.5` | |
| `Number("")` | not there | in JavaScript 0 |
| `String(r.o)` | `"{\"b\":1.0,\"a\":null}"` | JSON, with the digits of the file |
| ``` `${r.t}: ${r.n}` ``` | `"2026-12-15: -2.5"` | |
| ``` `${r.t}: ${r.none}` ``` | not there | a half text looks right and is wrong |
| `Object.keys(r.o)` | `["b","a"]` | |
| `Object.values(r.o)` | `[1.0,null]` | |
| `Object.entries(r.o)` | `[["b",1.0],["a",null]]` | |
| `Object.fromEntries([["x", 1], ["y", r.n]])` | `{"x":1,"y":-2.5}` | |
| `JSON.parse(r.j).x` | `[1.0]` | numbers keep their digits |
| `JSON.stringify({a: r.none, b: [r.none]})` | `"{\"b\":[null]}"` | |
| `Array.isArray(r.l)` | `true` | |
| `Math.floor(r.n)` | `-3` | |
| `Math.ceil(r.n)` | `-2` | |
| `Math.round(r.n)` | `-2` | up at a half |
| `Math.trunc(r.n)` | `-2` | |
| `Math.abs(r.n)` | `2.5` | |
| `Math.min(r.n, 1, 0)` | `-2.5` | |
| `Math.max(r.n, 1, r.s)` | not there | a text is no number |
| `is(r.t, "date")` | `true` | |
| `/^\d{4}-/.test(r.t)` | `true` | |
| `[$line, $bytes]` | `[1,110]` | the record as it is written has 110 bytes |
| `$key` | not there | the record is no member of an object |

## 10. Steps, and what is not there

A query is run on one record at a time, and no step sees another record.

- `$` gives the records. `.filter(c)` hands on the value for which the condition `c` is true (6.2), `.map(f)` the result of `f`, `.flatMap(f)` each item of a result that is a list, and any other result itself.
- A value that is not there goes through the steps like any other. Only at the end it matters: under "Leave it out" an output that is not there is no output, otherwise it is the chosen value.
- A record that is not one valid JSON value never enters the query; it counts in `skipped`. A record above 64 MiB counts in `failed`, also when only its beginning is known, so that nobody can say whether it is valid, and so does one that breaks a limit of section 14: then none of its outputs is written.
- An empty text, a text of white space and comments only, and `$` alone, with white space and comments around it or without, are no query, as long as they have at most 256 KiB; a longer text is the error `This query is too long`, whatever it holds. Without a query the records are written as they are, white space included, but in JSONL each line feed inside of a record becomes a blank, and the export is one of section 11 of the [design document](2026-12-23-bigjson-design.md), or, for a table, one with the query of section 12.

| Query | On `{"a": 1}` | On `{"b": [1, 2]}` |
|---|---|---|
| `$.map(r => r.a)` | `1` | no output |
| `$.map(r => r.a).map(x => x ?? 0)` | `1` | `0` |
| `$.filter(a)` | `{"a":1}`: `a` is there, and not `null` or `false` | no output |
| `$.filter(a == 1)` | `{"a":1}` | no output |
| `$.filter(a != 1)` | no output | `{"b":[1,2]}` |
| `$.map(r => r.a).filter(missing(.)).map(x => 0)` | no output | `0` |
| `$.flatMap(r => r.b)` | no output | `1` and `2` |
| `$.flatMap(r => r.b ?? [])` | no output | `1` and `2` |
| `$.flatMap(r => r.a)` | `1` | no output |

## 11. Errors

`X` is a token as typed, a text with its quotes; a template in a wrong place stands there, and is marked, with its first run of characters and the backquotes beside it: `` `x `` for `` `x${1}` ``, `` `x` `` for `` `x` ``. Its `${` and `}` are tokens for what stands inside. The quotes of a message stand around that: `Unexpected ""a""`. One error at a time, in the order of the Conditions reference, 12: the problem of a token whose place begins leftmost; otherwise the first place that does not fit; and after that, for a table, the columns. Tokens that cannot be read are those of the first six rows below, a character that starts no token (`#`, `@`, `\`, a control character), and the seventeenth pattern; and in a condition those of the Conditions reference, 12.1, and the old form (6.3). Every other message comes from the reader of the grammar. Of several problems the one that begins leftmost is the error. A text, a template, a pattern or a comment that is never closed, and a text that a line break ends, begins with its first character, so it goes before everything that is wrong inside of it: `` `a${r.b` `` without its `}` is an outer template that is not closed, and `"a\qb` without its quote a missing quote. To find the end of a template the reading goes on behind what cannot be read: behind the character, the escape or the closed literal, and at the line break that ends a text. What is never closed takes the rest of the text with it. Of one pattern there is one message, the first of these: it is the seventeenth; a flag; a repeated flag; what comes first in the pattern itself, read from the left, where a bracket that is not closed is seen at the end only. A `\` before a digit is a back-reference, also in `[…]`; one by a name, `\k<a>`, is a pattern that is not valid. "End" is the length of the text without the white space and the comments at its end.

| Message | When | Span |
|---|---|---|
| `Missing closing quote` · ``Missing closing "`"`` · `Missing closing "/"` · `Missing closing "*/"` | | from its start to the end of the whole text |
| `A text in quotes ends with its line. Write \n, or use backquotes` | a line break in `"…"`, also behind a `\` | the text up to the line break, without the `\r` of `\r\n` |
| `This text has an escape that is not known` | `"\q"`, `"\x4"`, `"\u12"`, `"\u{110000}"` | the `\` and the character behind it, which is the `\r` before a `\r\n`; a closed `\u{H…}` with at least one digit as a whole |
| the messages of the Conditions reference, 14.5 | a pattern | the literal |
| the messages of the Conditions reference, 12 and 14 | in a condition, by 6.3. For its patterns the limits of a query hold, with the messages of this table and of section 14 | as there, counted in the whole query |
| `Write only the filter, without r =>: level for r.level, and . for r` | `=>` behind one name, also in `( )`, at the beginning of a condition (6.3), with the name that was typed | from the name, or the `(` before it, to the end of the `=>` |
| `Write only the filter, such as .filter(level == "error")` | `=>` behind two or more names in `( )` at the beginning of a condition (6.3), with the word that was typed: `.some(…)` | from the `(` to the end of the `=>` |
| `"01" is not a number. Write it as JSON does: 1, 0.5, 1e3` | also `.5`, `0x10`, `1_000`, `10n`: the number as far as it can be read, and the run of letters, digits, `_` and `.` that touches it | all of it |
| `"1e400" is too large for a number` | | the number |
| `Unexpected "X"` | a character that starts no token; one of `; ** & \| ^ ~ << >>` anywhere in a function and behind the name of a step, in place of `Missing …` and `Expected a value …`; where a member of an object must begin, a token that begins none: `{5: 1}`, `{a: 1, , b: 2}`; and a token where none fits and no other message does | it |
| `Expected a query such as $.map(r => r.id)` | the first token is not `$` | it |
| `"X" is no step. The steps are filter, map and flatMap, and each works on one record by itself` | `$.sort(…)`, `$.reduce(…)`, `$.length` | the word |
| `Expected .filter(…), .map(…) or .flatMap(…)` | something other than a `.` directly behind `$`; something other than a word behind the `.` of a step | the token, or end |
| `Expected a function such as r => r.id` | the argument of `map`, `flatMap` or `reduce` is no function, or there is none. Whatever stands there, this message goes before that of the token itself: `.map(function…`, `.map(Math.pow)`, `.map(Number.max)`, `.map(Number + 1)`, `.map(;)`; the next row is the only other one | its first token, or the `)`, or end |
| `Write a function here, such as x => Number(x)` | the name of a function alone: `.map(Number)`, `.map(Math.floor)`, before `)`, `,` or the end of the text | the name |
| `A function takes plain names, such as r => r.id` | `() =>`, `({a}) =>`, `([a]) =>`, `(a = 1) =>`, `(a,) =>`, `a$b =>`, `$x =>` | the first token that does not fit |
| `"in" cannot be a name` | a word that section 3 keeps, and that is none of a statement, as a name of a function | the word |
| `This function has the name "x" twice` | `(x, x) =>` | the second one |
| `This function takes one name` · `… one or two names: the item and its position` · `… two or three names: the result so far, the item and its position` | too many or too few names | the names, from the first to the last, without the `( )` around them |
| `Put ( ) around the object: r => ({ … })` | `{` behind `=>` | the `{` |
| `A function can stand only in map, flatMap and reduce` | an arrow elsewhere, but not in a condition. It goes before what is wrong with its names | what stands for the arrow's names, in the same way; for `()` the `)` |
| `Expected a value after "X"` | nothing, or a token that begins no value, where one must stand: `r.a +`, `[1, , 2]`, `Math.max(...r.l)` | the token found there, or end |
| `Expected a name after "."` | behind `.` or `?.` of a value, not of a step; the message has the `.` for both | the `.` or `?.` |
| `Missing "X"` | a bracket, `:` or `(` that must come. In `{…}` a word is short for `a: a` only before `,` or `}` and when it can be a name, otherwise the `:` is missing: `{r.a}`, `{null}`, `{a$b}`. The name of a function in a value needs its `(`: `r => Number`. When the text ends inside of an object where a member or a `,` could come, the `}` is missing; directly behind a word that begins a member it is the `:`: `({a`. Only objects have this rule: when the text ends behind `[`, behind the `(` of a call, or behind a `,` there, a value is expected | the token found there, or end |
| `Unknown name "X".` + hint | `x.id`, `a$b`. Also: with a `-` that touches it and the member before it, so not in `r.a -b`, ` Write r["user-agent"] for a name with a hyphen` stands in place of the hint. In front stands the path as it is typed, from its first token up to the last `.` or `?.`, with its parentheses, and with the blanks and comments in it: `(r)["a-b"]`, `r ["a-b"]` for `r .a-b`, `r.items[0]["user-agent"]`, and `r["user-agent"]` for `r?.user-agent`. In the brackets stands the whole run from that member on: letters, digits, `_`, `$`, and each `-` between two of them: `x-forwarded-for` | the word |
| `Unknown method "X".` + hint | `x.foo(…)` | the word |
| `Unknown function "X".` + hint | `foo(…)`, `Math.pow(…)`, `Object.assign(…)`, `Number.isInteger(…)`: `X` with what stands before the dot. Also without a `(`: `Math.PI`, `String.raw`, and `Math` alone | the words |
| `"slice" is written slice(from, to)` | a wrong number of arguments, by the table "Signatures"; a step is a method here, `$.map(f, 1)` | the word, with what stands before its dot in a function |
| `"is" needs a type in quotes, such as "string"` · `Unknown type "X".` + hint | `is(r.a, r.b)` · `is(r.a, "strin")`: here `X` is the text without its quotes | the second argument, whole |
| `A regular expression can stand only in /…/.test(text)` | | the literal |
| `Put ( ) around one of the comparisons` | `a < b < c` | the second operator |
| `Put ( ) around "??" or around "X"` | `a ?? b \|\| c`; before a `??` the `X` is the operator nearest to it: `&&` in `a \|\| b && c ?? d` | the second operator |
| `Nothing can be set in a query. Use == to compare` | `=`, `+=`, `++` and the like, wherever they stand in a function but among its names, and behind the name of a step: `$.map = r` | the operator |
| `"X" is not part of this language: a query has no statements` | `const let var if else for while do return function class switch throw try new delete await async yield` where a value or a name is expected | the word |
| `Use is(x, "string") in place of typeof` | `typeof`, `instanceof`, also behind a value and behind the name of a step: `$.map typeof` | the word |
| `The names in an object are fixed. Use Object.fromEntries for others` | `{[x]: 1}` | the `[` |
| `Unknown field "$foo". Use $line, $key, $bytes` | outside of conditions, also `$valid`, `$raw`, `$record`, `$index`, `$name` | the word |
| `"$" stands only at the start. Inside a function use its name, such as r` | | the `$` |
| `"$line" needs a name here, such as {line: $line}` | `{$line}`, `{$key}`, `{$bytes}`; the name in the example is that of the word without its `$` | the word |
| `This query is nested too deeply` | | the token that goes too deep |
| `This query has more than 16 regular expressions` | | the one that is too many |
| `Unexpected "X" after the end of the query` | anything but a `.` behind the `)` of a step: `$.map(…);`, `$.map(…))`, `$.map(…) foo` | it |
| `This query is too long` | above 256 KiB; the text is not read | none |
| `A table needs a query that ends in {…} with fixed names.` | section 12 | the name of the step that decides by section 12, or of the last step when there are only `filter` steps |
| `Two columns have the name "X"` | section 12 | the name of the step that decides |

### 11.1 The order inside of a function

- The arguments of a call are read before they are counted, so an error inside of them comes first: `r.s.at(x, 1)` is `Unknown name "x"`. The arguments of a step are read and counted as those of a method. A condition is read whole when its place comes.
- A word before a `(` is the name of a function, also when it is a name that holds there: `r(1)` is `Unknown function "r"`. `in`, `true`, `false`, `null` and `undefined` are none, `typeof` and the words of statements keep their own messages, so `null(1)` is `Missing ")"`. `Math.` without a word is `Unknown function "Math"`. Only `Number String JSON Object Array Math is` stand before a dot in the name of a function; a name with one of them that is not known is an unknown function with or without its `(`: `Number.max`, `is.a`. But `Date.parse(…)` is `Unknown name "Date"`.
- The type of `is` is looked at after the arguments were read and counted: `is(r.a, string)` is `Unknown name "string"`, and `is(r.a, "strin", 1)` a wrong number.
- In `{…}` a `$` or a word that begins with `$` gives its own message before `,` or `}`, and is otherwise a word whose `:` is missing. For a word of a statement the `:` is missing in any case: `{delete}`.
- `Nothing can be set in a query …` goes before `Unexpected …`, `Missing …` and `Expected a value …`: `{= 1}`, `{a = 1}`. It does not go before `Expected a name after "."`: `r.= 1` asks for the name, at the dot.
- The name of a function or a method that is not known comes before its arguments: `foo(x)` is `Unknown function "foo"`.
- Of the names of a function each one is looked at first, and then how many there are: `(x, x, i) =>` has a name twice.
- What does not begin a function (section 3) is a value there, and a value is none: `$.map((r) r.a)` is `Expected a function such as r => r.id`.

### 11.2 The hint

The hint is that of the Conditions reference, 12.3. The known words, in this order: for names the names that hold there: those of the innermost function in their order, `x` before `i` in `(x, i) =>`, then those of the function around it, and so on; for methods `map filter flatMap some every find reduce includes at slice concat join startsWith endsWith toLowerCase toUpperCase trim split replaceAll padStart`; for functions `Number String Object.keys Object.values Object.entries Object.fromEntries JSON.parse JSON.stringify Array.isArray Math.floor Math.ceil Math.round Math.trunc Math.abs Math.min Math.max is`; for types the list in section 9. Case counts for all of them, but the distance is taken in lower case, and so is the comparison of the beginnings.

### 11.3 Examples

| Query | Message | Start, end |
|---|---|---|
| `$.map(r => x.id)` | `Unknown name "x".` | 11, 12 |
| `$.map(r => r.user-agent)` | `Unknown name "agent". Write r["user-agent"] for a name with a hyphen` | 18, 23 |
| `$.map(r => r.a.trimm())` | `Unknown method "trimm". Did you mean "trim"?` | 15, 20 |
| `$.map(r => {a: r.a})` | `Put ( ) around the object: r => ({ … })` | 11, 12 |
| `$.sort(r => r.a)` | `"sort" is no step. The steps are filter, map and flatMap, and each works on one record by itself` | 2, 6 |
| `$.map(r => r.a = 1)` | `Nothing can be set in a query. Use == to compare` | 15, 16 |
| `$.map(r => r.items.0)` | `Expected a name after "."` | 18, 19 |
| `$.map(r => "😀" + x)` | `Unknown name "x".` | 18, 19 |

## 12. Tables

### 12.1 Which columns

The text tells them by this rule, and by nothing else:

1. The steps are looked at from the end. `filter` steps are passed over: they hand on what they get. The last other step decides. Without one there are no columns.
2. For `map(f)`: the body of `f` must be a *fixed object*. For `flatMap(f)`: a fixed object or a *fixed list*.
3. A fixed object is `{…}`, with any parentheses around it, that has at least one member. Its members give the columns in their order. A member whose value is itself a fixed object gives the columns of that one, each with the name in front: `who.id`. Any other member gives one column. `...x` is allowed only when `x` is a fixed object; its columns come at that place. A name that comes twice keeps its first place and takes its last value, as the object does.
4. A fixed list is, with any parentheses around it, `[…]` with at least one item, or one of `l.map(f)` and `l.flatMap(f)` with a fixed object, or for `flatMap` also a fixed list, as the body of `f`; and `l.filter(c)` and `l.slice(…)` of a fixed list. `?.` is as `.` here too, and every item must be a fixed object: with a `...` or any other value among them the list is none. Where several objects stand side by side in `[…]`, all of them must give the same columns in the same order, compared by the names that lead to a value and not by the joined name: `{"a.b": 1}` and `{a: {b: 1}}` differ.
5. Two columns that would have the same name, such as `{"a.b": 1, a: {b: 2}}`, are an error.

`c ? {…} : {…}` and `x ?? {…}` give no columns: the choice belongs inside the object.

| Query | Columns |
|---|---|
| `$.map(r => ({a: r.a, b: {c: r.c}}))` | `a`, `b.c` |
| `$.map(r => ({a: r.a})).filter(a > 1)` | `a`: the `map` decides |
| `$.flatMap(r => r.items.map(i => ({id: r.id, sku: i.sku})))` | `id`, `sku` |
| `$.flatMap(r => [{a: 1, b: 2}, {a: 3, b: 4}])` | `a`, `b` |
| `$.map(r => ({a: 1, ...{b: 2, a: 3}}))` | `a`, `b`, and `a` is 3 |
| `$.map(r => r)`, `$.filter(a == 1)` | none |
| `$.map(r => ({...r, x: 1}))` | none: the text does not tell the names of `r` |
| `$.map(r => r.ok == true ? {a: 1} : {a: 2})` | none. Write `$.map(r => ({a: r.ok == true ? 1 : 2}))` |
| `$.map(r => ({"a.b": 1, a: {b: 2}}))` | an error: two columns have the name `a.b` |

### 12.2 Cells

| Value | Cell |
|---|---|
| a text | the text as it is, after the guard |
| a number | as written in the file, or as calculated |
| `true`, `false` | that word |
| `null` | empty |
| not there | under "Leave it out" and under "Write `null`" empty; under "Write this value" that value, by this table but without the guard |
| a list, an object | its JSON, as in a JSONL output (section 13): the setting for missing values holds inside |
| a whole output that is not there | "Leave it out": no row. Otherwise a row in which every cell is that of a value that is not there |

### 12.3 Lines

- **Guard.** It is on unless the export says otherwise. When it is on, a text cell that begins with `=`, `+`, `-`, `@`, a tab or a carriage return gets a `'` in front. It holds for CSV and TSV, and for the names in the first line. Numbers are never changed, so `-5` stays. The text of "Write this value" is never changed either: the user has typed it, and a `"-"` there must not become `'-` in every empty cell.
- **CSV.** UTF-8. Cells are separated by `,`, and every line, also the last one, ends with `\r\n`. A cell that holds `,`, `"`, `\r` or `\n` stands in `"…"`, with each `"` doubled. Nothing else is quoted, with one exception: when the table has one column, an empty cell is written `""`, because readers pass over an empty line. That holds for an empty name in the first line too.
- **TSV.** Cells are separated by a tab, and every line ends with `\n`. In a cell `\` becomes `\\`, a tab `\t`, a line feed `\n`, a carriage return `\r`, as two characters each. Nothing is quoted. In a table with one column an empty cell or an empty name is an empty line, and stays one: this format has no sign for it.
- **The mark for Excel** is the three bytes `EF BB BF` before the first line, for both.
- A table without a row is its line of names.

### 12.4 Without a query

The table gets the query that is made from the field profile: `$.map(r => ({a: r.a, b: r.b}))`, with every field of the record itself, in the order of the profile, and none that lies inside another one. A name that is no word is written `"user-agent": r["user-agent"]`. The query stands on one line up to three fields, and otherwise has one field on each line, indented by two blanks. Because the profile is a sample, a field that only few records have can be missing; the page and the command line say so when the sample does not hold every record. When the profile knows no field: `The fields of these records are not known. Write a query that ends in {…} with fixed names.` With more than 1,000: `These records have more than 1,000 fields. Write a query with those that you want.` When the query would be longer than `QUERY_MAX_BYTES`, because the names are long: `The names of these fields are too long for one query. Write a query with those that you want.` All three have the code `query` and no span.

## 13. JSONL and JSON

- **JSONL:** each output compact, and `\n`. **JSON:** `[`, `\n`, the outputs with `,\n` between them, `\n]\n`; without an output `[]\n`. An export without a query stands in the same form, but its records are written as they are in the file and not compact; in JSONL each line feed inside of a record becomes a blank (section 10).
- A made text is written with the escapes `\" \\ \b \f \n \r \t` and `\u00XX` in lower case for the other control characters, as `JSON.stringify` does. Everything else stands as UTF-8.
- **What is not there** inside an output, at any depth of a made list or object:

| Setting | A member of an object | An item of a list | A cell |
|---|---|---|---|
| Leave it out | is not written | `null`, so that the places stay | empty |
| Write `null` | `null` | `null` | empty |
| Write this value | the value | the value | the value |

The value is written compact, with its own digits. A text that is not one JSON value is refused before the export begins, with the code `bad_request` and the message `The value must be JSON: text needs double quotes`; the dialog says the same and does not send it. A query that cannot be read goes first. A whole output that is not there: section 10, and section 12.2.

For the record `{"a": 1}` and the query `$.map(r => ({a: r.a, b: r.b, c: [r.b]}))`:

| Setting | Output |
|---|---|
| Leave it out | `{"a":1,"c":[null]}` |
| Write `null` | `{"a":1,"b":null,"c":[null]}` |
| Write this value, `"-"` | `{"a":1,"b":"-","c":["-"]}` |

## 14. Limits

| Constant (`limits.rs`) | Value | Beyond it |
|---|---|---|
| `QUERY_MAX_BYTES` | 256 KiB | error: too long |
| `QUERY_MAX_DEPTH` | 200 | error: nested too deeply |
| `QUERY_PATTERNS_MAX` | 16 | error |
| `QUERY_PATTERN_MAX_BYTES` | 8 KiB for one pattern as written, in UTF-8, between its slashes | error: `This regular expression is too large`, at the pattern, before anything is said about its flags |
| `QUERY_COLUMNS_MAX` | 10,000 columns of a table | error: `A table can have at most 10,000 columns`, at the name of the step that decides the columns (section 12) |
| `QUERY_COLUMN_NAMES_MAX_BYTES` | 4 MiB for the names of all columns of a table together, each joined with its dots, in UTF-8; exactly 4 MiB is allowed | error: `The names of these columns are too long`, at the same place |
| `QUERY_MAX_STEPS` | 10,000,000 for each record | the record counts in `failed` |
| `QUERY_OUTPUT_MAX_BYTES` | 64 MiB for all outputs of a record, as they are written, without line ends and `,` between them | the same |
| `QUERY_VALUE_MAX_DEPTH` | 1,000 levels of made lists and objects around each other | the same |
| `QUERY_FIELDS_MAX` | 1,000 fields in a query from the profile | refused |
| `PREVIEW_RECORDS_MAX`, `PREVIEW_OUTPUTS_MAX`, `PREVIEW_TEXT_MAX_BYTES` | 1,000 records, 20 outputs, 64 KiB | the preview ends there |

A limit that a record breaks ends the work on that record only. The next one is worked on as if nothing had happened.

The columns of a table are counted in one walk in their order: a name that comes again takes the place of the first one and is one column, and several objects in a `[…]` count once. At one and the same column the number of columns speaks first, then the length of the names, then a doubled name; a doubled name counts in the length until it is reached. Objects in a `[…]` that do not have the same columns are refused before anything is counted. Without a table there are no such errors: the same query is read for JSONL.

**In a condition** these limits hold: its text is a part of the 256 KiB; it has 200 levels of its own; its patterns count among the 16, in the order of the text, and **[filled in]** each has at most 8 KiB, with the messages of this table. The limits for the text and the patterns of a filter in the bar (Conditions reference, 14.5 and 14.6) are never reached here.

### 14.1 What a step of work is

One for each part of the query that is worked out, each time it is: a literal, a name, an access, an operator, a call, a list, an object. One for each item or member that a method, a function, `...`, `==` or `in` goes over; `some`, `every`, `find` and `includes` end at the item that decides, and those behind it cost nothing. One for each KiB begun of a text or of JSON that is read through: decoding, comparing, searching, changing the case. One for each 32 bytes begun of a text that is made. A search with a regular expression counts by the units of `Watch` in `src/cond/watch.rs`; the demo counts one for each KiB. The work of a condition counts among the 10,000,000 steps of the record, by the units of `Watch`; the demo counts one for each value that is looked at, and one for each KiB. Writing a made value as JSON for a condition counts as making a text does. The program and the demo server need not agree on the exact number, so no case comes closer to the limit than a factor of 3. `JSON.parse`, `Number` of a text and the formats of `is` cost more steps in the demo, so a record that does very much of these can fail there and not in the program.

### 14.2 Memory

The values of one record take less than about 1 GiB in the worst case that a query can be written for, and about the size of the record in any usual one. Many threads must not do that at the same time: a record that has made more than 64 MiB of texts, lists and objects, counted together, goes on only when no other one is beyond that. So the worst case stays at about 1 GiB, and 64 MiB more for each thread. The demo runs one record at a time.

### 14.3 Whole records

A query that needs the record itself, and not only some of its fields, has it built in memory and is slower. The analysis says `whole` when the record itself stands in one of these places: behind `...`; on a side of a calculation or a comparison, `in` included; before `[x]` when `x` is no text and no number of the query; before a method; as an argument of a function, of a method or of `test`; in `${…}`. The record itself is the name of the function of a step, as long as all steps before it are `filter`. In every other place it is `false`: `r => r`, `{all: r}`, `r.a`, `r ?? 1`, `!r`. A record that is put into a list or an object first is not followed.

The condition of a step never sets `whole`: it is tested on the text of the record, as the filter bar is. A condition of a method sets it when a name of the record stands in it alone, without a step behind it: `r.items.filter(. == r)`. **[filled in]** `$record`, `$raw` and text search never set it. `$line` in a condition needs the number of the record, as elsewhere.

## 15. Completion

Input: the text, the cursor, and the field profile of the container. Output: `from`, `to` and a list of `{ label, insert, kind, detail }`. The span `from`–`to` is replaced by `insert`. It never fails: unfinished text is analysed too.

Only the text before the cursor counts. The typed part is the word that touches the cursor, or what stands since the last quote inside a text; it is replaced and filters the list, without regard to case: first what begins with it, then what holds it after a `_`, a `-` or a change from a small to a capital letter. An offer that equals the typed part is left out. At most 100 offers.

### 15.1 What is offered

| Place | Offers, in this order |
|---|---|
| the text is empty | `query`: the query from the fields, with the label `Start from the fields`, when there is one; `$.map(r => `, `$.filter(` |
| behind `$.` or a step and `.` | the three steps: `map(`, `filter(`, `flatMap(`, kind `method` |
| behind `x.` or `x?.` | the members of `x` that are known, kind `field`, with type and share as in the Conditions reference, 13.3; then the methods that fit its kinds, with their signature, kind `method`. For an object there are no methods |
| inside `x["` | the members |
| where a value can stand | the names that hold there, the inner ones first, kind `field`, detail `record`, `item`, `position` or `result so far`; `$line`, `$bytes`, and in an object container `$key`, kind `record`; the functions of section 9, kind `function` |
| behind `==`, `!=` and a member that is known | first the values of the profile, as in the Conditions reference, 13.3, then as above |
| the second argument of `is(` | the kinds, with quotes, kind `type` |
| the first argument of `map`, `flatMap` and `reduce`, the methods | `x => `, kind `query`, with a name that is free: `x`, `y`, `z` |
| inside a condition | 15.3 |
| inside a comment, a text, a number, a pattern | nothing |

### 15.2 What is known of a value

What is known of `x`: the name of the first step is the record of the profile; `r.a.b` its fields; the name in `r.items.map(x => …)` and in `flatMap`, and the second one in `reduce`, the items of `r.items`; behind a `.map(r => ({…}))` the members of that object, each with what is known of its value; the result of `filter`, `find`, `slice`, `at`, `concat` what is known of the receiver or its items. For anything else nothing is known: then all methods are offered and no member. A member whose name is no word is put in as `["user-agent"]`, and the `.` before it is replaced.

| Text, `\|` is the cursor | Offered first |
|---|---|
| `$.\|` | `map(`, `filter(`, `flatMap(` |
| `$.map(r => r.us\|` | the members of the record that begin with `us` |
| `$.map(r => r.items.map(x => x.\|` | the members of the items |
| `$.map(r => ({a: r.user})).map(x => x.a.\|` | the members of `user` |
| `$.filter(\|` | the fields of the record |
| `$.filter(level == \|` | the values of `level` |
| `$.map(r => r.items.filter(\|` | `r`, then the fields of the items |
| `$.map(r => r.items.filter(price > r.li\|` | the members of the record that begin with `li` |
| `$.map(r => ({a: r.user})).filter(a.\|` | the members of `user` |
| `$.map(r => is(r.ts, \|` | `"string"`, `"number"` and the other kinds |

### 15.3 Inside a condition

The completion is that of the Conditions reference, 13, with its offers, their order and their details, for the text of the condition up to the cursor. Three things are different:

- In place of the profile stands what is known of the value that the condition looks at, by 15.2: the record in a first step, what the step before gave in a later one, the items of the list in a method. When nothing is known of it, no field is offered.
- Before the fields come the names that hold there, the inner ones first, kind `field`, with the details of 15.1: `record`, `item`, `position` or `result so far`. Behind such a name and a `.` come the members that are known of its value; no methods, for a condition has none.
- **[filled in]** `$record.` is offered wherever `.` is not the record: in a method, and in a step behind a `map` or a `flatMap`. `$index` is offered everywhere in a method. Behind `$record.` come the fields of the profile.

## 16. Where it differs from JavaScript

Where this table is silent, a query gives what JavaScript gives, when `$` is the array of the parsed records and each output is written with `JSON.stringify`.

| # | About | Here | In JavaScript |
|---|---|---|---|
| 1 | `filter`, `some`, `every`, `find` | take a condition, and no function; what it says is in the Conditions reference | take a function; whatever is not empty is a yes |
| 2 | `==`, `includes`, `!=` | never convert; lists and objects by content. What is not there equals nothing, not even another value that is not there; only the word `undefined` asks for it | convert; the same object only. `undefined == undefined` and `null == undefined` are true |
| 3 | `<` and the like between different kinds | `false` | convert |
| 4 | A calculation without a result, `1 + "a"`, `1 / 0` | not there, and so left out | `NaN`, `"1a"`, `Infinity`; in JSON `null` |
| 5 | Whole numbers above 2^53 | exact | rounded |
| 6 | A character; the order of texts; `length`, `slice`, `split("")`, `v[i]` of `😀` | code points | UTF-16 units |
| 7 | `v["0"]` on a list, `v[0]` on an object | not there | converted |
| 8 | `0 in [5]`, `"length" in "ab"` | `false`: `in` asks objects only | `true`; an error |
| 9 | Names in an object that look like numbers | keep their place | come first |
| 10 | `{__proto__: x}`, and `r.__proto__` | a member like any other | sets, and gives, the prototype |
| 11 | `r.constructor`, `r.toString`, `"toString" in r` | the member of the record, or not there, `false` | what every object has |
| 12 | A method on the wrong kind of value; `v.name` of `null` | not there | an error, or converted |
| 13 | An argument of the wrong kind: `Math.floor("5")`, `"a1".includes(1)`, `[1].join(0)` | not there; for `includes` of a list, `false` | converted |
| 14 | `at(1.5)`, `slice(0, 1.5)`, `padStart(5.5)` | not there | the fraction is cut |
| 15 | `Object.keys`, `values`, `entries` of a text or a list | not there | those of its characters or items |
| 16 | `[..."ab"]`; `...` of a value that is no list | adds nothing | the characters; an error |
| 17 | `Number("")`, `Number(null)`, `Number("0x10")` | not there | 0, 0, 16 |
| 18 | `String` of a list or an object, and `join` of them | JSON | `1,2` and `[object Object]` |
| 19 | `String(undefined)`; a template with a value that is not there | not there | `undefined` in the text |
| 20 | `JSON.parse` of a text that is no JSON | not there | an error |
| 21 | `JSON.stringify` and the output of what was read | digits, escapes and doubled names stay | written anew |
| 22 | Half a surrogate pair | U+FFFD as soon as somebody looks inside | stays |
| 23 | `$` in `replaceAll` | has no meaning | `$&` and others |
| 24 | `reduce` of an empty list without `start` | not there | an error |
| 25 | Escapes in texts; a `\r` by itself in a template | an unknown one is an error; it stays | the character itself; a line feed |
| 26 | Regular expressions | Conditions reference, 14.5 | its own syntax |

Besides, the language has parts that JavaScript does not know: conditions, `$line`, `$key`, `$bytes` and `is`; and JavaScript has much that this language refuses when the query is read (section 11). An export also writes tables, has a setting for values that are not there, and leaves out broken records.

### 16.1 Patterns in the demo

The program runs patterns with the Rust crate `regex`. The demo server runs in a browser: it reads a pattern by the rules of the crate, refuses what the crate refuses, and writes it anew for the engine of the browser. Every case of section 17 passes there too. What stays different:

| About | In the program | In the demo |
|---|---|---|
| `(?-u)`, `(?R)` | allowed | `This regular expression is not valid` |
| Case ignored in one part of a pattern and not in another one where it matters: `a(?i)b`. At the start, `(?i)ab`, it is the same in both | allowed | the same message |
| Properties that the browser does not have, such as `\p{Age=6.0}` and `\p{Hyphen}` | allowed | the same message |
| Blanks inside of an escape with the flag `x`: `\x{4 1}` | allowed | the same message |
| `This regular expression is too large` | a pattern above 8 KiB as written (section 14), and above the limit of the crate for the compiled pattern | guessed, so a large pattern can be too large in one of the two only. Always too large there, though the program takes them: a pattern that the browser cannot hold (40,000 `é`, 30,000 `a*`, 120,000 `a`), `~~` in each other from 8 levels on, and more than about 500 classes in one class |
| Letters that are new or have changed in Unicode | the version of the crate | the version of the browser |
| A search that takes long | can be stopped | cannot be stopped, and holds up the page |
| A search that needs more stack than the browser has | does not occur | the record counts as `failed` |

The demo needs a browser that knows the flag `v` of regular expressions: Chrome 112, Firefox 116, Safari 17 or a later one. No case uses a form of this table, and none may: a case holds for both.

## 17. Test cases

### 17.1 The cases

[2026-12-25-bigjson-queries-cases.json](2026-12-25-bigjson-queries-cases.json) is an array of cases, one on each line. The program and the demo server load the file, and both must pass every case, error messages and positions included. A case that a JavaScript engine must agree with is marked `js`, and Node runs it too. A field that is not needed is left out.

| Field | Meaning |
|---|---|
| `query` | the text |
| `records` | raw texts, valid JSON or not: records 1, 2, … of a list, so `$key` is not there |
| `format`, `missing`, `guard`, `excel` | as in the request `export`; `jsonl` and the defaults when absent |
| `expect` | the bytes of the whole export, as text |
| `skipped`, `failed` | the numbers; 0 when absent |
| `error` | in place of `expect`: `{"message", "start", "end"}`, without the two numbers when the error is about no place |
| `columns` | the names of the columns, when the case is about them |
| `note` | what the case shows. A case that rests on a row of the table in section 16 has the words `difference N` in it, with the number of the row |
| `js` | `true`: Node gives the same |

```json
{"query": "$.map(r => r.a)", "records": ["{\"a\":1.0}", "{\"b\":2}", "{\"a\":null}"], "expect": "1.0\nnull\n", "note": "digits stay; not there gives no output", "js": false}
{"query": "$.map(r => r.name || \"unknown\")", "records": ["{\"name\":\"Ann\"}", "{\"name\":\"\"}", "{}"], "expect": "\"Ann\"\n\"unknown\"\n\"unknown\"\n", "note": "|| as in JavaScript", "js": true}
{"query": "$.filter(n > 1).map(r => r.n)", "records": ["{\"n\":1}", "{\"n\":2}"], "expect": "2\n", "note": "a condition keeps; difference 1", "js": false}
{"query": "$.map(r => ({a: r.a, b: {c: r.c}}))", "records": ["{\"a\":\"=1+1\",\"c\":\"x,\\\"y\\\"\"}", "{\"a\":-5}"], "format": "csv", "expect": "a,b.c\r\n'=1+1,\"x,\"\"y\"\"\"\r\n-5,\r\n", "columns": ["a", "b.c"], "note": "guard, quotes, an empty cell", "js": false}
{"query": "$.map(r => r.a", "records": [], "error": {"message": "Missing \")\"", "start": 14, "end": 14}, "note": "the end of the text", "js": false}
```

A case whose `query` is no query (`$`, blank, a comment only) is an export without one: whoever runs the cases asks `is_all` first and takes that way. For a text above 256 KiB `is_all` says no, and reading it gives the error.

A case with `js: true` has the format `jsonl`, the setting `omit`, no `$line`, `$key`, `$bytes`, no `is`, and none of `filter`, `some`, `every` and `find`: an engine cannot run a condition. Node runs it by `vm.runInNewContext('(' + query + '\n)', {$: records})` with the parsed records as an array, and writes each result with `JSON.stringify`, leaving out `undefined`.

| What the case gives | `js: true` | `js: false` | Total |
|---|---|---|---|
| `expect`, JSONL | 259 | 390 | 649 |
| `expect`, JSON | 0 | 9 | 9 |
| `expect`, CSV | 0 | 64 | 64 |
| `expect`, TSV | 0 | 9 | 9 |
| `error` | 0 | 350 | 350 |
| Total | 259 | 822 | 1081 |

10 cases have broken records, and 10 have a record that breaks a limit. The last two cases are texts above 256 KiB. Object containers, records with pending changes, records above 64 MiB, cancelling and tables without a query do not fit this form; they need tests of their own.

Besides, both programs run every case of the Conditions reference as `$.filter(` + the condition + `)`, by its section 17.1, which has the rule for the place of an error and what is left out; and random conditions on random records, as the filter, as the step and as the method.

### 17.2 The generated outputs

`crates/bigjson-core/tests/queries/generated.json` holds queries, records, and what Node makes of them. It is made by `web/test/queries/generate.ts`: `{"records": […], "cases": [{"query", "expect"}, …]}`, one record and one case on each line. All queries run over all records.

- A fixed seed. 40 records with fields of known types: whole numbers, fractions, texts with escapes and characters outside ASCII but none outside the first plane, truth values, `null`, lists of numbers, of texts and of objects, nested objects, and three fields that are only sometimes there.
- 400 queries: 40 written by hand, of the kind that a user writes, and 360 made at random from the grammar with one to three steps and up to four levels, typed, so that every operator, method and function of sections 6 to 9 stands in at least five of them, except `is`, `$line`, `$key` and `$bytes`, which an engine does not know.
- **Conditions.** At least 200 of the queries hold a condition, in the four places of 6.2, and each form that JavaScript can say stands in at least five. The generator makes a condition as a tree and writes it twice: as a condition into the file, and as a JavaScript function for Node alone. The two texts are made from the tree and never from each other, so Node stays the judge.
- The generator avoids each row of section 16: `==` and `includes` get numbers, texts, truth values and `null` of the same kind and never a list or an object, `in` gets objects and names that no object has by itself, a value that can be not there stands on no side of `==` and `!=`, arguments have the kind that section 8 and section 9 name, positions are whole; numbers stay below 2^53 and every calculation has a result, a field that can be missing is read with `?.` or `??`, names in objects never look like numbers. A query for which Node throws is made again.
- `web/test/query-generated.test.ts` makes the file anew and compares it, so it cannot be changed by hand.

Both implementations must give these outputs, byte for byte.
