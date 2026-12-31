# Conditions: language reference

Date: 2026-12-23. Test cases: [2026-12-23-bigjson-conditions-cases.json](2026-12-23-bigjson-conditions-cases.json), described in section 17. Everything that is not the language (how a filter runs over a file, where a record starts and ends, the UI) is in [2026-12-23-bigjson-design.md](2026-12-23-bigjson-design.md).

On 2026-12-29 the owner approved [one filter syntax](2026-12-29-bigjson-one-filter-syntax-design.md): the language learned `$record`, `$index`, `$name`, `sum`, `number`, `text`, `json`, objects in `any`, `all` and `count`, and steps behind `.` (14.9 to 14.14), and it now stands inside of queries too, by the [Queries reference](2026-12-25-bigjson-queries-reference.md), 6.2 to 6.4.

How to read this document:

- **Sections 2 to 13 describe the preview** in `design/mockup/js/`, as its code behaves. The product does the same, except where a line is marked **[product]** or section 14 says otherwise.
- **Section 14 is normative for the product** and wins over every other section. Section 15 lists all differences in one table.
- "(observed)" marks behavior that was found by running the code and that looks like an accident. The product keeps it unless section 14 changes it.
- "Record" is one line of a JSONL file, one item of an array, or one member of an object. "Text" is a JSON string. "Missing" means that a path leads to nothing.

## 1. Overview

A condition is a test on one record. bigjson shows the records for which it is true. A condition reads fields by path, compares them, and combines tests with `and`, `or` and `not`. It never changes data and evaluating it never fails: a test that cannot be answered is false.

| # | Condition | True for records where |
|---|---|---|
| 1 | `level == "error"` | `level` is the text `error` |
| 2 | `latency_ms > 500` | `latency_ms` is a number above 500 |
| 3 | `"connection reset"` | the raw text of the record contains this |
| 4 | `missing(trace_id)` | there is no `trace_id` |
| 5 | `status in [500, 502, 503]` | `status` is one of these numbers |
| 6 | `ts >= 2026-12-15 and ts < 2026-12-16` | `ts` is a moment on that day, UTC |
| 7 | `not (user.email is email)` | `user.email` is missing or is not an email address |
| 8 | `msg matches /time(d)? ?out/i` | `msg` matches the pattern, in any case |
| 9 | `any(items, price > 100 and qty >= 2)` | one item passes both tests |
| 10 | `(level == "warn" or level == "error") and count(items, qty > 1) >= 2 and $bytes > 900` | all three parts hold |
| 11 **[product]** | `any(items, owner == $record.user)` | one item has the `owner` that is the `user` of the record |
| 12 **[product]** | `sum(items, price * qty) > 1000` | the items are worth more than 1000 together |
| 13 **[product]** | `json(payload).status == 500` | the text `payload` is JSON, and `status` in it is 500 |

An empty condition is an error for the parser. The UI does not call the parser when the input holds only white space: no text means no filter.

## 2. Lexical rules

The text is cut into tokens from left to right. White space separates tokens and is otherwise ignored, except where "touching" is required below. White space is what `\s` matches in JavaScript: space, tab, line breaks, no-break space, U+FEFF and the Unicode space separators.

At each position the lexer tries these in order and takes the first that fits: string (`"` or `'`), regular expression (`/`), `$` name, date, number, word, symbol. Anything else is the error `Unexpected "…"`.

### 2.1 Words

A word is a letter or `_`, then letters, digits and `_`: `[\p{L}_][\p{L}\p{N}_]*` (Unicode letters and numbers). Its place decides what it is. The first rule that fits wins:

| Order | Place or word | Token |
|---|---|---|
| 1 | touches a `.` before it | field name, whatever the word is: `.and`, `a.is`, `x.len` |
| 2 | follows `is` or `is not`, and is not `not` itself | kind, in lower case |
| 3 | `and or not in is contains icontains startswith endswith matches` | keyword |
| 4 | is followed by `(`, white space allowed between | function, in lower case |
| 5 | `true`, `false` | boolean |
| 6 | `null` | null |
| 7 | anything else | field name |

Keywords, kinds, function names, `true`, `false`, `null` and `$` names ignore case. Field names do not.

`date-time` is read as one word everywhere, also when it is not a kind: `date-time == 3` tests a field called `date-time` (observed).

### 2.2 Paths

| Form | Meaning |
|---|---|
| `level` | the member `level` of the record |
| `.level` | the same. The leading dot is optional. It makes a keyword a field: `.and`, `.true` |
| `user.email` | the member `email` of the member `user` |
| `."user-agent"`, `headers."user-agent"` | a quoted segment, for names that are not words. The dot is required, also at the start: `"a"` alone is text |
| `items[0]` | the item at position 0 |
| `items[-1]` | counted from the end; `-1` is the last |
| `items[*]`, `items[]` | every item. Both forms are the same |
| `.` | the record itself, or the item itself inside `any`, `all`, `count`, `sum` |
| `.[0]`, `.[-1]`, `.[*]`, `.[]` **[product]** | an item of the record, or of the item, when that is a list. See 14.14 |
| `$record`, `$record.user.id`, `$record[0]` **[product]** | the record, also inside `any`, `all`, `count`, `sum`. See 14.9 |
| `json(payload).status`, `json(payload)[0]` **[product]** | steps from the value that `json` gives. See 14.13 |

- The parts of a path must touch: `a .b`, `a. b` and `a [0]` are errors. White space inside the brackets is allowed: `a[ 0 ]`.
- A quoted segment follows the rules of strings (2.3), so `'…'` works too.
- A position is a number literal without a fractional part. `a[1.0]` is `a[1]`; `a[1.5]` is an error.
- `[0]` is an error, and in the preview `.[0]` too. A record that is an array is reached with `any(., …)`, `. contains …`, `len(.)` and **[product]** `.[0]`.
- A name that starts with a digit or holds a hyphen needs quotes: `."2fa"`.

### 2.3 Strings

`"…"` or `'…'`. The two mean the same.

| Rule | `"…"` | `'…'` |
|---|---|---|
| Escapes | those of JSON: `\" \\ \/ \b \f \n \r \t \uXXXX` | the same, except `\"`, and also `\'` |
| The other quote inside | plain | plain |
| `\'` | error | a single quote |
| `\"` | a double quote | error (observed) |
| A raw tab inside | allowed | allowed |
| A raw line break or other control character inside | error | error |

A backslash and the character after it never end the string.

### 2.4 Numbers

`-?\d+(\.\d+)?([eE][+-]?\d+)?` with ASCII digits. Leading zeros are accepted (`01` is 1). `.5`, `5.`, `+5` and `0x10` are not numbers. In the preview the minus belongs to the number and must touch it. **[product]** The minus is an operator, and one that touches a letter, digit or `_` before it is an error: `10-3`. The minus of an exponent (`1e-5`) belongs to the number. See 14.1.

### 2.5 Dates

A date literal has no quotes: `2026-12-15`, `2026-12-15T08:30`, `2026-12-15T08:30:00.5`, with an optional zone `Z` or `+07:00` after a time.

```
\d{4}-\d{2}-\d{2}(T\d{2}:\d{2}(:\d{2}(\.\d+)?)?(Z|[+-]\d{2}:\d{2})?)?   ignoring case
```

It must not be followed directly by a letter, digit, `_` or `-` (ASCII). When it does not fit, the text is read as numbers instead: `2026-12-1` gives `Expected "and" or "or" before "-12"`. **[product]** It gives the message of 14.1 for a hyphen that touches a digit.

Its value is a moment in whole milliseconds; more digits of the second are cut off. No time means 00:00. No zone means UTC. Limits:

| Part | Accepted | Otherwise |
|---|---|---|
| Month | 01 to 12 | `"…" is not a real date` |
| Day | preview: 01 to 31 in every month; a day past the end of the month runs on, so `2026-02-30` is 2 March. **[product]** The day must exist in its month, see 14.7 | the same error |
| Hour and minute | 00:00 to 23:59, and 24:00 (also 24:00:00), which is the next day | the same error |
| Second | 00 to 59 | the same error |
| Zone | hours 00 to 23, minutes 00 to 59 | the same error |

### 2.6 Regular expressions

`/pattern/flags`. The pattern ends at the first `/` that is not escaped with a backslash and not inside `[…]`. The flags are all ASCII letters that touch the closing slash, so a space is needed before a keyword: `/x/ and b`. The preview uses JavaScript regular expressions, ignores the flags `g` and `y`, and accepts `i m s u v d`. **[product]** Different syntax and flags, see 14.5. `//` is an empty pattern and matches every text.

### 2.7 `$` names

`$` and ASCII letters. The known ones are in section 8. **[product]** `$record` begins a path (2.2).

### 2.8 Symbols and operators

| Token | Also written |
|---|---|
| `and` | `&&` |
| `or` | `\|\|` |
| `not` | `!` |
| `==` | `=` |
| `!=` `>` `>=` `<` `<=` | |
| `(` `)` `[` `]` `,` `.` `*` | |

The longest symbol wins: `!=` is never `!` and `=`. `!` is `not` in every place, so `a !in [1]` and `a is !string` are valid. A single `&` or `|` is an error.

**[product]** `+`, `-`, `*`, `/` and `%` are operators, see 14.1.

## 3. Grammar

EBNF. `{ }` is zero or more, `[ ]` is optional, quoted text is a token. Lines marked `(* product *)` do not exist in the preview; there, `operand` is `primary`.

```ebnf
condition  = or ;
or         = and , { "or" , and } ;
and        = not , { "and" , not } ;
not        = "not" , not | test ;
test       = operand , [ comparison | membership | text-test | kind-test ] ;
comparison = ( "==" | "!=" | ">" | ">=" | "<" | "<=" ) , operand ;
membership = [ "not" ] , "in" , list ;
text-test  = ( "contains" | "icontains" | "startswith" | "endswith" ) , operand
           | "matches" , REGEX ;
kind-test  = "is" , [ "not" ] , KIND ;

operand    = sum ;                                      (* product *)
sum        = product , { ( "+" | "-" ) , product } ;    (* product *)
product    = unary , { ( "*" | "/" | "%" ) , unary } ;  (* product *)
unary      = "-" , unary | primary ;                    (* product *)

primary    = literal | REGEX | call | META | path | "(" , or , ")" ;
literal    = STRING | NUMBER | DATE | "true" | "false" | "null" ;
list       = "[" , [ item , { "," , item } ] , "]" ;
item       = literal                                    (* preview: NUMBER may start with "-" *)
           | "-" , NUMBER ;                             (* product *)
call       = FUNCTION , "(" , [ or , { "," , or } ] , ")" ;

path       = "." | ( NAME | "." , segment ) , steps
           | "." , "[" , step , "]" , steps             (* product *)
           | "$record" , steps                          (* product *)
           | "json" , "(" , or , ")" , steps ;          (* product *)
steps      = { "." , segment | "[" , step , "]" } ;
segment    = NAME | STRING ;
step       = [ "*" ] | integer ;
integer    = [ "-" ] , NUMBER ;
```

Rules the grammar does not show:

- The number of arguments and what each may be are checked after parsing the call (section 7).
- **[product]** `json(…)` is read as any other call, with its arguments; the steps behind its `)` must touch it.
- **[product]** `$index` and `$name` stand only behind the first `,` of a call of `any`, `all`, `count` or `sum` (14.10).
- After `contains`, `icontains`, `startswith` and `endswith`, a regular expression is an error.
- A list holds literals only: no path, no regular expression, no list, no comma at the end. An empty list is allowed.

Precedence, tightest first:

| Level | Operators | Grouping |
|---|---|---|
| 1 | path steps, function calls, `( )` | |
| 2 **[product]** | unary `-` | right |
| 3 **[product]** | `*` `/` `%` | left |
| 4 **[product]** | `+` `-` | left |
| 5 | `== != > >= < <=`, `in`, `not in`, `contains`, `icontains`, `startswith`, `endswith`, `matches`, `is`, `is not` | none: `a < b < c` is an error |
| 6 | `not` | right |
| 7 | `and` | left |
| 8 | `or` | left |

So `not a == 1 and b or c` is `((not (a == 1)) and b) or c`. The right side of a comparison cannot start with `not`: write `a == (not b)`.

**Parentheses.** In the preview the content of `( )` is always turned into true or false. `(a > 1) == true` works, but `(a) == 5` is false when `a` is 5. **[product]** See 14.2.

## 4. Values

| Type | Notes |
|---|---|
| string | "text" in this document |
| number | integer is not a type of its own; `is integer` tests for it |
| boolean | |
| null | a value like any other |
| array | |
| object | the order of members never matters. When a key occurs twice, the last one counts |

**Missing is not null.** A path is missing when a step finds nothing: the member does not exist, the position is outside the array, a name step meets something that is not an object, or a position or `[*]` step meets something that is not an array. A member that holds `null` is present.

| Condition | `{"plan": null}` | `{}` |
|---|---|---|
| `exists(plan)` | true | false |
| `missing(plan)` | false | true |
| `plan == null` | true | false |
| `plan != null` | false | true |
| `plan is null` | true | false |
| `plan` | false | false |

**No conversion.** `"5"` never equals `5`, `1` never equals `true`, and `5 < "6"` is false. The one exception is a date literal, which reads text as a date (5.3).

**Equality** (`==`, `in`, `contains` on arrays, `unique`): same type and same value. Numbers by value (`1 == 1.0`, `-0 == 0`), text character by character without Unicode normalization, arrays item by item in order, objects by the same keys with equal values.

**More than one value.** A path with `[*]` gives a list of separate values, called a *fan* here. Section 7.3 says how each operator treats it.

## 5. Operators

"Missing" also covers a function without a result, such as `len(5)`.

### 5.1 `==`, `=` and `!=`

| Left and right | `==` | `!=` |
|---|---|---|
| equal values | true | false |
| values of the same type that differ | false | true |
| different types | false | true |
| one side missing | false | true |
| both sides missing | false | true |
| a date literal and text | see 5.3 | opposite of `==` |

For single values `!=` is always the opposite of `==`. With a fan it is not (7.3).

### 5.2 `>`, `>=`, `<`, `<=`

| Left and right | Result |
|---|---|
| number, number | by value |
| text, text | by code point, first difference decides, a prefix comes first. **The preview compares UTF-16 units**, see 14.3 |
| a date literal and text | see 5.3 |
| boolean, null, array or object on either side | false, also `null >= null` |
| different types | false |
| a side missing | false |

`not (a > 1)` is therefore not the same as `a <= 1`: the first is true when `a` is missing or text.

### 5.3 Date literals

When one side is a date literal, the other side is read as a moment and the two moments are compared with `== != > >= < <=`. The same holds for a date literal in a list after `in`, and for `contains` on an array with a date literal on its right.

| Other side | Read as |
|---|---|
| text in the form and within the limits of 2.5, the whole text | its moment; no zone means UTC. **[product]** Only a real date gives a moment: `"2026-02-30"` gives none, see 14.7 |
| another date literal | its moment |
| any other text, any other type, missing | no moment: `!=` is true, all others are false |

Numbers are never read as moments. Two fields, or a field and a quoted date, are compared as text.

### 5.4 `in [...]` and `not in [...]`

| Left | `in` | `not in` |
|---|---|---|
| equals an item of the list (`==`) | true | false |
| equals none | false | true |
| missing | false, even for `[null]` | true |
| any value, empty list | false | true |

`not in` is always the exact opposite of `in`, also with a fan.

### 5.5 `contains`

| Left | Right | Result |
|---|---|---|
| text | text | the right text occurs in the left one. The empty text occurs in every text |
| text | anything else | false |
| array | any value | some item equals it (`==`). Items are not searched inside: `["mobile"] contains "mob"` is false |
| anything else, or missing | anything | false |
| anything | missing | false |

### 5.6 `icontains`, `startswith`, `endswith`

Both sides must be text, otherwise the result is false. Arrays are not supported. `startswith` and `endswith` are case-sensitive. `icontains` turns both sides to lower case as `lower()` does and then looks for the right one in the left one. This is not case folding: `Straße` does not `icontains "STRASSE"`.

### 5.7 `matches`

The left side must be text, otherwise the result is false. The right side must be a regular expression literal, not in parentheses. The pattern may match anywhere; use `^` and `$` to anchor it.

### 5.8 `is` and `is not`

`x is K` is true when `x` is of kind `K` (section 6). `x is not K` is the opposite, so it is true when `x` is missing. `x is null` is false when `x` is missing.

### 5.9 `and`, `or`, `not`

Each side is turned into true or false by the rule of section 10. The result is always `true` or `false`, never the value of a side. On broken records see section 11.

## 6. Kinds after `is`

A missing value is of no kind. Kinds are written without quotes.

### 6.1 Types

| Kind | True for |
|---|---|
| `string` | text |
| `number` | every number |
| `integer` | a number without fractional part: `1`, `1.0`, `1e2`. See 14.3 for the exact rule |
| `boolean` | `true`, `false` |
| `null` | `null` |
| `array` | arrays |
| `object` | objects, not arrays, not `null` |

### 6.2 Formats

**[product]** The table shows the preview's rules. `date` and `date-time` are stricter in the product (14.7), and so is `ipv4` (14.8).

Schema check uses these same tests for the JSON Schema formats of the same name (`email`, `uuid`, `date-time`, `date`, `ipv4`), so the two modes never disagree.

A format is a test on text. Any other type gives false: `5 is int` is false, `"5" is int` is true. The whole text must fit. In these expressions `\d` is `[0-9]`, `^` and `$` are the very start and end, and "ignoring case" covers ASCII letters only. **In Rust, turn Unicode mode off or write the classes out**; the default `\d` and `(?i)` match more.

| Kind | Rule |
|---|---|
| `email` | `^[^\s@"(),:;<>[\]\\]+@[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?(?:\.[A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?)+$` |
| `uuid` | `^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$` ignoring case. Version and variant are not checked |
| `date-time` | `^\d{4}-(0[1-9]\|1[0-2])-(0[1-9]\|[12]\d\|3[01])[Tt]([01]\d\|2[0-3]):[0-5]\d:([0-5]\d\|60)(\.\d+)?([Zz]\|[+-]\d{2}:\d{2})$` |
| `date` | `^\d{4}-(0[1-9]\|1[0-2])-(0[1-9]\|[12]\d\|3[01])$` |
| `ipv4` | `^(?:(?:25[0-5]\|2[0-4]\d\|1?\d?\d)(?:\.(?!$)\|$)){4}$` |
| `url` | `^[a-z][a-z0-9+.-]*:\/\/[^\s/?#]+[^\s]*$` ignoring case |
| `int` | `^[+-]?\d+$` |
| `numeric` | `^[+-]?(\d+(\.\d*)?\|\.\d+)([eE][+-]?\d+)?$` |
| `json` | the text parses as one JSON value of any type, white space around it allowed. `"1"` is json, the empty text is not |

(In the table, `\|` stands for a plain `|`.)

Notes:

- `\s` is the JavaScript set (section 2). Unlike the Unicode property White_Space it contains U+FEFF and not U+0085.
- `ipv4` in the preview accepts one leading zero before a single digit: `01.2.3.4`. **[product]** No leading zeros; 14.8 has the expression, which also does without the look-ahead that the Rust crate lacks.
- `date` and `date-time` in the preview do not check the length of the month, nor the zone: `2026-02-31` is a date and `+99:99` fits. **[product]** Both are checked, see 14.7. In both, `date-time` needs seconds and a zone, and allows second 60.
- `date-time` is stricter than what 5.3 reads as a moment. `ts > 2026-12-15` may be true where `ts is date-time` is false.
- `json`: a parser with a depth limit must have it raised or removed here; the preview has none.

### 6.3 Others

| Kind | True for |
|---|---|
| `empty` | `""`, `[]`, `{}`. Not `null`, not numbers, not a missing value |
| `unique` | an array in which no two items are equal by `==`. The empty array is unique. Everything that is not an array is not |

The complete list, in the order in which completion offers it: `string number integer boolean null array object email uuid date-time date ipv4 url json int numeric empty unique`.

## 7. Functions

### 7.1 Arguments

A function takes exactly the arguments shown. Three kinds of argument:

| Argument | What may stand there |
|---|---|
| path | a path only (2.2), **[product]** also `$record…` and `json(…)…`. `exists($line)`, `exists((a))` and `exists("a")` are errors |
| value, array | any operand. A lone path or string is taken as a value, not as a test. A whole test is allowed and gives a boolean: `type(a > 1) == "boolean"` |
| condition | a whole condition, with `and`, `or`, `not`. A bare string is a text search (section 9) |

### 7.2 The functions

| Function | Result | On missing or wrong input |
|---|---|---|
| `exists(path)` | true when the path is present, also when it is `null` | false |
| `missing(path)` | the opposite of `exists` | true |
| `len(value)` | text: number of Unicode code points; array: number of items; object: number of members | number, boolean, null, missing: missing |
| `type(value)` | `"string"`, `"number"`, `"boolean"`, `"null"`, `"array"`, `"object"`; never `"integer"` | missing: the text `"missing"` |
| `lower(value)` | the text in lower case, full Unicode mapping, also of the final sigma | not text: missing |
| `upper(value)` | the text in upper case, full Unicode mapping (`ß` becomes `SS`) | not text: missing |
| `any(array, condition)` | true when some item passes | not an array: false. Empty: false |
| `all(array, condition)` | true when every item passes | not an array: false. **Empty: true** |
| `count(array, condition)` | the number of items that pass | not an array: missing, so `count(x, …) == 0` is **false** when `x` is missing |
| `sum(array, value)` **[product]** | the values of all items added up, see 14.12 | not an array: missing. Empty: 0 |
| `number(value)` **[product]** | the number that a text holds, see 14.13 | missing |
| `text(value)` **[product]** | the value as text, see 14.13 | missing |
| `json(value)` **[product]** | the value of the JSON that a text holds, see 14.13 | missing |

**[product]** For `any`, `all`, `count` and `sum` an object is as good as an array: they go over the values of its members (14.11).

"Missing" as a result behaves like a missing path: `len(5) != 3` is true, `len(5) == 3` is false.

**Inside `any`, `all` and `count`, and `sum` [product]:**

- Every path starts at the item. `.` is the item. The fields of the record cannot be reached in the preview; **[product]** `$record.user` reaches them (14.9).
- `$` fields are still those of the record. **[product]** `$index` and `$name` are those of the item (14.10).
- Calls can be nested; the inner one starts at the inner item.
- The condition is turned into true or false by section 10: `any(items, sku)` is true when some item has a `sku` that is not `null` or `false`.

### 7.3 What `[*]` means

A path with `[*]` gives a fan: one value for each item, in order.

- An item that lacks the rest of the path gives a missing value in the fan. It is not left out.
- Two `[*]` steps give one flat fan: `m[*][*]` on `[[1,2],[3]]` is 1, 2, 3.
- An empty array gives an empty fan.
- When the value before `[*]` is not an array or is missing, the result is one missing value, not a fan.

| Used in | Meaning | Empty fan |
|---|---|---|
| `== != > >= < <=` | some value passes. With a fan on both sides, some pair passes | false |
| `contains icontains startswith endswith matches` | some value (or pair) passes | false |
| `in` | some value is in the list | false |
| `not in` | **no** value is in the list | **true** |
| `is` | some value is of the kind | false |
| `is not` | **some** value is not of the kind | false |
| `exists` | some value is present | false |
| `missing` | no value is present | true |
| `len type lower upper`, `number text json` **[product]** | a new fan, the function applied to each value | empty fan |
| `any all count`, `sum` **[product]** | the values are the items, missing ones included | as for an empty array |
| the second argument of `sum` **[product]** | each value is added | adds nothing |
| a bare path, `and`, `or`, `not` | some value is true by section 10 | false |
| arithmetic **[product]** | a new fan, see 14.1 | empty fan |

Take care with these:

| Condition | On `{"tags":["a","b"]}` | Why |
|---|---|---|
| `tags[*] != "a"` | true | `"b"` differs |
| `not (tags[*] == "a")` | false | an item equals |
| `tags[*] not in ["a"]` | false | an item is in the list |
| `all(tags, . != "a")` | false | the clear way to say "none is" |

`tags[*] != "a"` is false for `{"tags":[]}` and true for `{}`.

`len(tags)` is the length of the array. `len(tags[*])` is the length of each item.

## 8. Meta fields

| Name | Type | Value |
|---|---|---|
| `$line` | number | position of the record in its container, from 1. In a JSONL file this is the record number |
| `$bytes` | number | size of the raw text in UTF-8 bytes |
| `$valid` | boolean | false when the record is not valid JSON |
| `$raw` | text | the raw text of the record |
| `$key` **[product]** | text | see 14.4 |
| `$index` **[product]** | number | position of the item, from 0, only inside `any`, `all`, `count`, `sum`. See 14.10 |
| `$name` **[product]** | text | the key, in the same places. See 14.10 |

They have no steps: `$raw[0]` and `$line.x` are errors. They are operands like a path, but `exists` and `missing` do not accept them. **[product]** `$record` is none of them: it begins a path (14.9). In the preview `$raw` is the compact JSON of generated records.

**[product]**

| Case | `$raw` | `$bytes` | `$line` |
|---|---|---|---|
| a record of the file | its text as it stands in the file, white space inside it included. It ends before the line break, `\n` or `\r\n` | the size of that text | its position |
| a member of an object container | the text of the member's value, without the name | the size of that text | the position of the member |
| a record with pending changes | its current text: a record is tested as it looks now | the size of that text | its number in the file |
| an inserted record | its current text | the size of that text | missing: it has no number |

For a record that is too large to test, see section 11.

## 9. Text search

A string alone where a test is expected is a text search: `"connection reset"`, `not "x"`, `"a" or /b/i`. The same goes for a regular expression alone. As soon as an operator follows, the string is a value: `"a" == level`.

| Where | Text that is searched |
|---|---|
| in the condition of a record | the raw text, the same as `$raw` |
| in `any`, `all`, `count`, the item is text | that text |
| in `any`, `all`, `count`, any other item | the compact JSON text of the item: no white space, as `JSON.stringify` writes it. `any(items, "\"qty\":2")` |
| in `any`, `all`, `count`, the item is missing (only with a fan) | the preview breaks off, see 14.6 |

- The search is case-sensitive. Use `/…/i` to ignore case.
- It is plain text: names of members, punctuation and numbers are found too.
- The raw text has JSON escapes in it. A value with a line break holds the two characters `\n`, so `"a\nb"` does not find it; `m contains "a\nb"` does.
- `"abc"` is the same as `$raw contains "abc"`, and `/abc/` the same as `$raw matches /abc/`, outside `any`, `all` and `count`.
- **[product]** Inside `sum` the item is searched in the same way, when a string stands there as a test: `sum(items, "a" or "b")`. That gives a boolean, so it is of no use there. Over an object the item is the value of the member (14.11).

**Highlighting.** Compiling also returns the texts to mark in the view (`textTerms`), in the order of the condition: every bare string (`ignoreCase: false`), every bare regular expression, the pattern of every `matches`, and the right side of `contains` (`ignoreCase: false`) and `icontains` (`ignoreCase: true`) when it is a string literal. Terms under `not` are included. `startswith` and `endswith` give none.

## 10. A bare value as a condition

| Value | As a condition |
|---|---|
| missing, `null`, `false` | false |
| everything else, also `0`, `""`, `[]`, `{}` | true |
| a fan | true when some value in it is true |

This holds for paths, `$` fields, functions, literals and parentheses. `count(items, qty > 1)` alone is true even when the count is 0; write `> 0`. A bare number or date literal is always true. A bare string is a text search. `user.plan` means "present, and not null or false"; use `exists(user.plan)` for "present".

## 11. Broken records

A record that is not valid JSON has no fields. A test that reads one cannot be answered, not even by `missing`. Its result is **unknown**.

- Unknown is decided on the text of the condition, not on the data. A test is unknown when any path stands anywhere inside it: on either side, in a function argument, in the condition of `any`, `all` or `count`, in the value of `sum`, or in parentheses. `.` is a path.
- **[product]** `$record` is a path. `json(…)` is unknown only when a path stands in its argument: `missing(json($raw).level)` is answered, and true (14.13).
- "Test" here is the smallest part between `and`, `or`, `not` and the parentheses around them.
- At the end, unknown counts as false: the record is not shown.
- **[product]** A record too large to test ([design document](2026-12-23-bigjson-design.md), section 8) has no known content. Every test on it is unknown except those on `$line`, `$bytes` and `$key`. So `$valid`, `$raw` and text search are unknown too, and so is a test that combines one of them, or a path, with `$line`, `$bytes` or `$key`. The logic below is the same.

| `not` | |
|---|---|
| true | false |
| false | true |
| unknown | unknown |

| `and` | true | false | unknown |
|---|---|---|---|
| **true** | true | false | unknown |
| **false** | false | false | false |
| **unknown** | unknown | false | unknown |

| `or` | true | false | unknown |
|---|---|---|---|
| **true** | true | true | true |
| **false** | true | false | unknown |
| **unknown** | true | unknown | unknown |

Tests that still work on a broken record, because they read no path:

| Test | Example |
|---|---|
| `$valid`, `$line`, `$bytes`, `$raw`, `$key` **[product]** with any operator | `$valid == false`, `$bytes > 900`, `$raw is not json`, `$line in [1, 2]` |
| functions on them | `len($raw) > 100`, `lower($raw) contains "err"` |
| text search | `"timeout"`, `/time ?out/i`, `not "ok"` |
| tests on literals only | `1 == 1` |

| Condition | On a broken record | Shown |
|---|---|---|
| `missing(level)`, `level != "a"`, `not (level == "a")` | unknown | no |
| `level == "a" or not (level == "a")` | unknown | no |
| `$valid == false or level == "a"` | true | yes |
| `$valid == false and level != "a"` | unknown | no |
| `not (level == "a" and $valid == true)` | true | yes |

## 12. Errors

An error has a message and a span: `start` (first character) and `end` (after the last). Offsets count UTF-16 code units from 0. The parser reports one error only.

1. The whole text is cut into tokens first. If any token is bad, the **first bad token** is the error, even when the grammar already fails before it.
2. Otherwise the parser stops at the first place that does not fit.

"End" below means that nothing is left to mark: `start` and `end` are both the length of the text without white space at its end. The UI then underlines the last word and shows `message (column start+1)`.

### 12.1 From the lexer

| Message | Trigger | Span |
|---|---|---|
| `Missing closing quote` | `level == "error` | from the quote to the end of the whole text |
| `This text has an escape that JSON does not allow` | `"a\qb"`, `"it\'s"`, a raw line break in a string | the string with its quotes |
| `Missing closing "/"` | `a matches /x` | from the slash to the end of the whole text |
| `This regular expression is not valid` | `/(/`, an unknown or repeated flag. **[product]** more messages, see 14.5 | the literal with its flags |
| `Unexpected "#"` | a character that starts no token: `#`, `;`, `{`, `&`, `\|`, `?`, `@`. In the preview also `+`, `%` and a `-` without a digit after it | that one character |
| **[product]** `Write ."user-agent" for a field with a hyphen in its name, or put spaces around "-" to subtract` | a `-` that touches a letter, digit or `_` before it, in a run that starts with a letter, `_` or `$` (14.1). The message quotes the run as typed | the whole run |
| **[product]** `"2026-12-1" is neither a date nor a number. Write a date as 2026-12-15, or put spaces around "-" to subtract.` | the same, in a run that starts with a digit (14.1) | the whole run |

### 12.2 From the parser

`X` is the text of a token as typed, unless it says "lower case".

| Message | Trigger | Span |
|---|---|---|
| `Expected a field or a value` | nothing, or something else, at the very start: empty text, `)`, `and`, `[0]` | the token, or end |
| `Expected a value after "X"` | an operand is needed after the token `X`: `a >`, `a and`, `len(`, `()`, `a == not b` | the token found there, or end |
| `Missing "X"` | `X` is `)`, `]` or `(`: `(a == 1`, `a in [1 2]`, `len(a`, `a[1` | the token found there, or end |
| `This ")" has no matching "("` | a complete condition is followed by `)` | the `)` |
| `Unknown operator "X"` + hint | a complete condition that ends in a bare value is followed by a field name: `msg contain "x"`. Not after a bare string, a bare regular expression or parentheses: `"a" foo` gives the next message | that name only, without the steps after it |
| `Expected "and" or "or" before "X"` | a complete condition is followed by anything else: `a == 1 b == 2`, `a < b < c`, `a not contains "x"`. A string is shown with its own quotes and no others: `before 'x'` | that token |
| `"matches" needs a regular expression such as /time ?out/i` | the right side of `matches` is not a regular expression | the first token of the right side |
| `"contains" needs a text. Use "matches" for a regular expression.` | the right side is a regular expression. Also with `icontains`, `startswith`, `endswith` in the place of `contains` | the regular expression |
| `Expected a type or format after "is"` | `a is`, `a is 5`, `a is "x"`. After `is not` the message ends in `"is not"` | the token found there, or end |
| `Unknown type "X"` + hint | a word after `is` that is no kind; `X` in lower case | the word |
| `Expected a list such as ["a", "b"] after "in"` | `a in 5`, `a in (1)`, `a in` | the token found there, or end |
| `Expected a value in the list` | `a in [1, ]`, `a in [b]`, `a in [/x/]`, `a in [` | the token found there, or end |
| `"X" is not a real date` | see 2.5 | the date |
| `Unknown field "X". Use $line, $bytes, $valid, $raw.` | an unknown `$` name, also `$` alone. **[product]** the list is `$line, $bytes, $valid, $raw, $key, $record, $index, $name` | the name |
| **[product]** `"$index" stands only inside any, all, count and sum` | `$index`, or `$name` with that name, in any other place (14.10) | the name |
| `Unknown function "X"` + hint | a word followed by `(` that is no function | the word |
| `"len" is written len(value)` | the wrong number of arguments. The signature is that of 7.2: `exists(path)`, `any(array, condition)`, `sum(array, value)` and so on | the function name |
| `"exists" needs a field name` | the argument of `exists` or `missing` is not a path | the function name |
| `Expected a field name after "."` | `a.`, `a. b`, `a.0` | the dot |
| `Expected a position such as [0], or [*]` | `a[x]`, `a["b"]`, `a[1.5]`, `a[` | the token in the brackets, or end |

The arguments of a call are parsed before they are counted, so an error inside them is reported first. An unknown function is reported before anything in its parentheses.

`parsePath`, which reads a lone path for other parts of the UI, has one message more: `Expected a field path such as user.email`, for the whole text.

### 12.3 The hint

The hint is `. Did you mean "Y"?`, directly behind the quote of the message, or nothing. The word, in lower case, is compared with a list of known words:

| Message | Known words, in this order |
|---|---|
| Unknown operator | `in is and or contains icontains startswith endswith matches` |
| Unknown type | the kinds in the order of section 6.3 |
| Unknown function | `exists missing len type lower upper any all count`, **[product]** and behind them `sum number text json` |

1. Find the known word with the smallest edit distance (insert, delete, replace, each 1). On a tie the earlier one wins.
2. If the distance is at most 2 and smaller than the length of the known word, that is `Y`.
3. Otherwise `Y` is the first known word of more than two letters that the typed word starts with (`lenght` starts with `len`).
4. Otherwise there is no hint.

The distance decides alone, so odd hints occur: `a is and` suggests `int` (observed).

## 13. Completion

Input: the text, the cursor, and the field profile of the container. Output: `from`, `to` and a list of `{ label, insert, kind, detail }`. The span `from`–`to` is replaced by `insert`. In the product the server computes this; the rules stay.

Only the text before the cursor counts. It never fails: unfinished text gives tokens too.

### 13.1 The typed part

The typed part is what touches the cursor. It is replaced and it filters the list.

| Before the cursor | Typed part |
|---|---|
| an open or closed string | the string, compared without its quotes |
| a number | the number |
| a word, `$` name or path | the whole path from its first token: `user.em` |
| `&&`, `\|\|`, `!`, any other symbol, white space, nothing | nothing; insert at the cursor |

### 13.2 The place

The place is found from the tokens before the typed part. The first line that fits wins.

| Tokens before | Place |
|---|---|
| none | operand |
| `is` or `is not` | kind |
| an open `in [` | value, for the path before `in` or `not in` |
| `in` | value as a list |
| a comparison, `contains`, `icontains`, `startswith`, `endswith`, `matches` | value, for the path before it |
| another keyword (`and`, `or`, `not`), `(`, `,` | operand |
| `)` that closes `len type lower upper count`, **[product]** `sum number text json` | operator |
| any other `)` | connector |
| a literal, a regular expression or a kind | connector |
| a path on the right side of a comparison | connector |
| any other path or `$` name | operator |
| anything else | connector |

### 13.3 What is offered

| Place | Offers, in this order | `insert` |
|---|---|---|
| operand | fields, functions, `$` fields | field or `$` name and a space; no space directly after the `(` of a function. Function: `len(` |
| operator | operators that fit the field (13.4) and start with the typed part | operator and a space |
| connector | nothing while nothing is typed, so that Enter applies the filter. Else `and`, `or` | word and a space |
| kind | all kinds that start with the typed part | the kind |
| value | values from the profile, **[product]** then fields | the value as JSON. As a list: `["info"]`. A field as at an operand |

Details:

- **Words.** An offer equal to the typed part is left out. Matching ignores case.
- **Fields.** A field fits when its path, or the part after any dot in it, starts with the typed text without its leading dot: `em` finds `user.email`. Paths that start with the typed text come first; otherwise the order is that of the profile. `detail` is the three-letter type and the share of records that have it: `str · ≈99%`, without the `≈` when the profile's sample holds every record. The type is `mix` when more than one type other than null was seen.
- **Functions.** They fit when the name starts with the typed text. The label is the signature.
- **`$` fields.** They fit with and without the `$`: `l` finds `$line`.
- **A finished field name.** When the typed part is a whole field and nothing else fits, the operators for it are offered at the cursor with a space on both sides: `level` offers ` == `. The typed text is not replaced.
- **Values.** Those of the profile, at most 12, most frequent first, whose text contains the typed text. `detail` is the share. After a text operator only text values. After `matches` nothing. For a number field without listed values, and only while nothing is typed: minimum, median, p95 and maximum. After `$valid ==`: `false` ("broken records"), then `true` ("readable records").
- **[product] Fields behind a comparison.** After a comparison, `contains`, `icontains`, `startswith` and `endswith` the fields come behind the values, at most 50: none in a list, after `matches` and `is`, and while a text in quotes is typed. They fit the typed text as at an operand. First come those that were seen with a type of the left side, where whole and other numbers are one type and null is none, and text after an operator on text; then all others. In each half those that start with the typed text come first, otherwise the order is that of the profile. The left side itself is left out. They are the fields that can be named at this place without `$record.` or another beginning. When the left side begins with `$record` or with a name of a query, the fields from there come too, behind the others of the same rank.
- **Inside `any`, `all`, `count`**, after the comma, only the fields of the items are offered, relative to the item: `any(items, pr` offers `price`. For `.` the values of the items are used.
- **[product]** The same holds inside `sum`, and over an object for the fields of its members. In these places, and only there, the `$` fields begin with `$record.`, `$index` and, over an object, `$name`. `$record.` is put in without a space behind it.
- **[product]** Behind `$record.` come the fields of the record. Behind `json(…).` comes nothing.

Texts in `detail`:

| Offer | Detail |
|---|---|
| `==` `!=` `>` `>=` `<` `<=` | equals, is not, greater than, at least, less than, at most |
| `in`, `contains`, `startswith`, `endswith`, `matches`, `is`, `== null` | is one of, holds, begins with, ends with, regular expression, type or format, is null |
| `and`, `or` | both must pass, either may pass |
| `exists`, `missing`, `len`, `type` | the field is present, the field is absent, length of text, array, object, JSON type name |
| `lower`, `upper` | text in lower case, text in upper case |
| `any`, `all`, `count` | some item passes, every item passes, how many items pass |
| `$line`, `$bytes`, `$valid`, `$raw` | record number, size of the record, false for broken records, the raw text |
| `sum`, `number`, `text`, `json` **[product]** | a value of each item, added; a text as a number; a value as text; the JSON inside a text |
| `$record`, `$index`, `$name` **[product]** | the whole record, position, from 0, the key, in an object |

(The detail of `len` is "length of text, array, object", that of `$index` "position, from 0", and that of `$name` "the key, in an object".)

`kind` is `field`, `function`, `record` (`$` fields), `operator`, `value` or `type`.

### 13.4 Operators by field

| Left side | Operators, in this order |
|---|---|
| `$valid` | `== !=` |
| `$line`, `$bytes` | `> >= < <= == != in` |
| `$raw` | `contains matches startswith endswith` |
| `$index` **[product]** **[filled in]** | as `$line` |
| `$name` **[product]** **[filled in]** | as `$key` (14.4) |
| `$record.…` **[product]** | as that field of the record |
| any other | `== !=`; `> >= < <=` if numbers were seen; `contains` if text or arrays were seen; `startswith endswith matches` if text was seen; `in` if text or numbers were seen; `is`; `== null` |
| a function result or an unknown field | as for a field with text and numbers |

`icontains`, `not in` and `is not` are never offered. After `x not ` the offers are those of an operand (observed).

### 13.5 Limits of the preview (observed)

- The profile writes `items[].price`, and `.[].price` for the items of a record that is a list. While `items[*].pr` is being typed no field fits; `items[].pr` works. After the finished path both work.
- In a nested call the scope is only that of the inner one: in `any(items, any(tags, ` the fields of `tags[]` are offered, not those of `items[].tags[]`.
- After a comparison, field names are not offered: `level == lev` gives nothing. **[product]** They are, see 13.3.

The product may do better here; it must not do worse.

## 14. Product rules

Everything here applies to the product only. Unmarked rules are the designer's decisions. Lines and sections marked **[filled in]** settle a point which those decisions left open and which the implementation cannot avoid. The designer accepted them on 2026-12-23, so they are as binding as the rest. Sections 14.9 to 14.14 came on 2026-12-29 with [one filter syntax](2026-12-29-bigjson-one-filter-syntax-design.md), which the owner approved; **[filled in]** marks there what that design left open.

### 14.1 Arithmetic

Operators `+ - * / %` and unary minus, on numbers only. Precedence as in section 3.

| Rule | Example |
|---|---|
| `/` does not round | `10 / 4 == 2.5` |
| `%` has the sign of the left operand and works on non-integers | `-7 % 5` is `-2`, `7 % -5` is `2`, `5.5 % 2` is `1.5` |
| `-` and `+` group to the left | `10 - 1 - 3` is `6` |
| `qty % 5 == 0` tests a multiple | |

**No number.** The result is "no number" when an operand is missing or is not a number, or when `/` or `%` has a right operand of zero. Nothing throws.

- Every test that uses "no number" is **false**, whatever its operator: also `!=`, `not in` and `is not`. This is the difference to a missing path, for which these three are true.
- `not` works as always on the result of the test: `not (a / 0 == 1)` is true.
- "No number" goes through further arithmetic. A bare calculation is false when it gives no number, otherwise true, also for 0.
- **[filled in]** It also goes through functions: `type(x + 1) == "missing"` is false when `x` is missing.
- **[filled in]** A result that is too large for a double, or is not a number in the IEEE sense, is "no number".
- A date literal, text, a boolean, `null` and a regular expression are not numbers.

**Exactness [filled in].** When both operands are 64-bit integers (14.3) and the exact result is one too, the result is that integer. In every other case both operands are turned into IEEE doubles and the result is a double.

**Fans [filled in].** With a fan on one side the calculation is done for each value. With a fan on both sides it is done for every pair, as in comparisons. A value that gives "no number" stays in the fan as such; the other values are still tested. To calculate within one item, use `any(items, price * qty > 100)`.

**Broken records.** Arithmetic on a path is unknown (section 11). `$line % 2 == 1` works.

**Lexical consequences:**

| Text | Rule |
|---|---|
| `-` that touches a letter, digit or `_` before it | an error, never a subtraction: `user-agent`, `a-b`, `a- b`, `n-1`, `$line-1`, `2026-12-1` |
| any other `-` | an operator. `a - b`, `a -1`, `(a)-1`, `len(x)-1` and `items[0]-1` are subtractions. `-5` where an operand starts is unary minus on 5. `- 5` is allowed |
| `-` inside a token | not affected: a date literal, the exponent of a number (`1e-5`), the word `date-time`, a string, a regular expression |
| `-` after `[` or `,`, before a number in a list or in `[…]` of a path | sign of the number. Nothing else can be calculated there |
| Smallest 64-bit integer | `-9223372036854775808` must stay exact: apply the minus before choosing the number type |
| `/` | division when the token before it ends an operand: a name, a literal, a regular expression, a `$` name, `]` or `)`. Otherwise it starts a regular expression |
| `*` | every item directly after the `[` of a path, otherwise multiplication |
| Dates | tried before numbers, as in the preview: `2026-12-15` is a date, `2026 - 12 - 15` is a calculation |
| `date-time` | stays one word (2.1). `date - time` is a subtraction |

**The hyphen error.** Without it, `user-agent == "curl"` would mean `user` minus `agent` and be false for every record without any message. The right form is `."user-agent" == "curl"`. Completion and "filter by this value" always write the quoted form.

It is an error of the lexer, so it follows the order of section 12: the first bad token wins. The span is the run around the hyphen, and its first character chooses the message:

- **[filled in]** The run starts at the letters, digits and `_` directly before the hyphen, with the `$` of a `$` name. After the word `date-time` it starts at `date`: `date-time-x`. It goes on over all letters, digits, `_` and `-` after them. Letters and digits are those of 2.1. A dot ends the run on both sides: in `user.first-name` it is `first-name`.

| The run starts with | Message |
|---|---|
| a letter, `_` or `$` | `Write ."user-agent" for a field with a hyphen in its name, or put spaces around "-" to subtract`, with the actual run in the quotes |
| a digit | `"2026-12-1" is neither a date nor a number. Write a date as 2026-12-15, or put spaces around "-" to subtract.`, with the actual run in the first quotes and always the same example date |

| Text | Run and span | Message for |
|---|---|---|
| `user-agent == "curl"` | `user-agent`, 0–10 | a name |
| `$line-1 == 0` | `$line-1`, 0–7 | a name |
| `ts > 2026-12-1` | `2026-12-1`, 5–14 | a digit |
| `10-3 == 7` | `10-3`, 0–4 | a digit |

`Unexpected "…"` is no longer given for `+`, `-` and `%`. A missing operand gives the messages of 12.2: `a + ` is `Expected a value after "+"`, `+5` is `Expected a field or a value`. A field name after a bare calculation gives `Unknown operator`, as after any bare value.

### 14.2 Parentheses keep the value [filled in]

Arithmetic needs `(a + b) * 2`, so parentheses cannot always give true or false as in the preview.

| Content of `( )` | Value |
|---|---|
| one operand without a test: path, literal, function, `$` name, calculation | the value of that operand: `(a) == 5` is `a == 5` |
| anything with a comparison, membership, text or kind test, `and`, `or`, `not` | true or false: `(a == 1) != (b == 1)` is "exactly one of the two" |

A string or a regular expression in parentheses that stands alone as a condition is still a text search: `("a") and b`. `exists((a))` and `a matches (/x/)` stay errors.

### 14.3 Numbers and text

- **64-bit integer:** a number without fractional part from −2^63 to 2^64 − 1 (signed or unsigned **[filled in]**). Two of them are compared exactly: `9007199254740993 == 9007199254740992` is false.
- Any other pair is compared as IEEE doubles.
- `is integer` looks at the number as written, before any rounding: `1.0`, `1e2` and `1e400` are integers, `9007199254740992.5` is not. The same rule decides whether a written number is a 64-bit integer: `1.0` is the integer 1.
- **[filled in]** A number too large for a double (`1e400`) is compared as infinity. A calculated double without fractional part is an integer.
- These rules hold wherever values are compared: `==`, order, `in`, `contains`, `unique`, and inside arrays and objects.
- Text is compared by Unicode code point, without normalization. `icontains`, `lower()` and `upper()` use the default Unicode case mapping, independent of language.
- `len` counts code points. When a key occurs twice, the last one counts, and `len` of the object counts it once.
- On a valid record `x != v` is true when `x` is missing.

### 14.4 `$key`

In a container that is an object, `$key` is the key of the member that is tested, as text: `$key startswith "user_"`. Inside `any`, `all` and `count` it is still that key.

- **[filled in]** In every other container it is missing: `$key == "a"` is false, `$key != "a"` is true.
- **[filled in]** `exists($key)` is an error, as for all `$` names. Write `$key is string`.
- **[filled in]** Completion offers it last among the `$` fields, only in an object container, with the detail "the key, in an object" and the operators `== != contains startswith endswith matches in`.

### 14.5 Regular expressions

The syntax is that of the Rust `regex` crate. Flags:

| Flag | Meaning |
|---|---|
| `i` | ignore case |
| `m` | `^` and `$` also match at line breaks |
| `s` | `.` also matches a newline |
| `x` | ignore white space in the pattern |

`matches` and the bare form search anywhere unless anchored. The span of every error below is the whole literal, as in the preview. The messages are **[filled in]**; that they name what is not supported is decided.

| Trigger | Message |
|---|---|
| a flag other than `i m s x`; the first one is named | `The flag "g" is not supported. Use i, m, s or x.` |
| `(?=` `(?!` `(?<=` `(?<!` | `Look-around such as (?=…) is not supported` |
| `\1` and the like | `Back-references such as \1 are not supported` |
| more than 100 regular expressions in one condition: the one that is too many (code `regex`) | `This filter has more than 100 regular expressions` |
| the compiled pattern is over the size limit of the crate | `This regular expression is too large` |
| anything else the crate refuses, or a repeated flag | `This regular expression is not valid` |

What this changes against the preview, besides the errors:

| Point | JavaScript (preview) | Rust `regex` (product) |
|---|---|---|
| unit | UTF-16 unit: `/^.$/` does not match `😀` | code point: it does |
| `\d \w \b` | ASCII | Unicode |
| `.` without `s` | also stops at `\r`, U+2028, U+2029 | stops at `\n` only |
| `^ $` with `m` | at `\n`, `\r`, U+2028, U+2029 | at `\n` only |
| `[^]`, `\cA`, a lone `{` | accepted | refused |
| `[a&&b]`, `[[a]b]` | plain characters | set operations |

### 14.6 Gaps in the preview [filled in]

| Point | Product rule |
|---|---|
| A regular expression used as a value: `a == /x/`, `len((/x/))`, `/x/ is object` | counts as missing. In the preview `a == /x/` is true for an empty object, and `/x/ is object` is true |
| A date literal used other than in 5.3: `2026-12-15 is object`, `len(2026-12-15)` | counts as missing. In the preview it is an object with two members. Alone as a condition it stays true |
| A regular expression alone as the argument of `len type lower upper any all count sum number text json` | counts as missing. In the preview it is a text search and gives a boolean |
| Text search in an item that is missing: `any(items[*].name, "x")` | false for that item. In the preview the bare string makes the **whole condition** false, and a bare pattern searches the text `undefined` |
| Compact JSON of an item (section 9) | members in the order of the file, numbers as written in the file. The preview reorders keys that look like numbers and writes `1.0` as `1` |
| `$raw`, `$bytes`, text search | the current text of the record, as in the table of section 8: without the line break that ends it (`\n` or `\r\n`), white space inside it included, pending changes applied. In an object container it is the text of the member's value |
| `$line` of an inserted record | missing, so `$line != 5` is true and `$line > 5` is false. In the preview it has the number of the record beside it |
| Bytes that are not UTF-8 | the record is broken. For `$raw` and text search each bad sequence is read as U+FFFD; `$bytes` counts the bytes of the file |
| `\ud800` without its partner in a JSON string | the record stays valid; the escape is read as U+FFFD. The preview keeps the half |
| Very deep nesting of parentheses, calls, `not` or unary minus | more than 200 levels is the error `This filter has too many levels`, at the token that goes too deep. The preview has no limit but its stack |
| Very long text | more than 1 MiB is the error `This filter is too long` (code `filter`), without a span. The text is not read. The preview has no limit |
| Error offsets | stay UTF-16 units, because the browser uses them on its own text |

### 14.7 Dates must exist in the calendar

The day must exist in its month. February has 29 days in a leap year: a year that 4 divides, but not 100, or that 400 divides (the Gregorian rule, for all years). `2028-02-29` is real, `2026-02-29` is not.

| Place | Rule |
|---|---|
| Date literal (2.5) | a day that does not exist is the error `"2026-02-30" is not a real date` |
| Text read as a moment (5.3) | only a real date gives a moment. For `"2026-02-30"` all comparisons with a date literal are false, except `!=`, which is true |
| Kind `date` | the expression of 6.2, and the day must exist |
| Kind `date-time` | the expression of 6.2, the day must exist, and the zone is at most `23:59`: `[+-]([01]\d\|2[0-3]):[0-5]\d`. Second 60 stays allowed |

(In the table, `\|` stands for a plain `|`.) The other limits of 2.5 do not change.

### 14.8 `ipv4` without leading zeros

Four parts with dots between them. Each part is `0`, or starts with 1 to 9 and is at most 255. The expression is `^(?:P\.){3}P$`, where `P` stands for `(?:25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)`. `0.0.0.0` is an address, `01.2.3.4` is not.

### 14.9 `$record`

The record that is tested. Path steps follow it as they follow a name: `$record.user.id`, `$record."user-agent"`, `$record.tags[0]`, `$record.items[*].sku`, `$record[0]`. The parts must touch, as in 2.2, and case is ignored, as for every `$` name.

- Outside of `any`, `all`, `count` and `sum` it is the same as `.`. Its use is inside of them, where every other path begins at the item: `any(items, owner == $record.user)`. In calls inside of each other it is always the record, never the item of the outer call.
- It is a path in every rule about paths. `exists($record.user)` is allowed, `$record` alone is a value that is there, and a test with it is unknown on a broken record and on one too large to test.
- In a stage it is the record of the list that the stage is about, not the one around it. In a query it is the record of the file, in every step (Queries reference, 6.4).

| Condition | On `{"user": "ann", "items": [{"owner": "bob"}, {"owner": "ann"}]}` |
|---|---|
| `any(items, owner == $record.user)` | true |
| `any(items, owner == user)` | false: `user` is looked for in the item |
| `all(items, owner == $record.user)` | false |

### 14.10 `$index` and `$name`

Inside of `any`, `all`, `count` and `sum`, for the innermost of them:

| Name | Value |
|---|---|
| `$index` | the position of the item, from 0, as in `items[0]` |
| `$name` | over an object: the key, as text, after its escapes are read. Over a list, and over a fan, it is missing |

- Over a fan (7.3) the position is that of the value in the fan; missing values count. Over an object it is that of the member, by 14.11.
- "Inside" is everything behind the first `,` of the call. The first argument belongs to what is around the call: in `any(rows, any(cells, …))` a `$index` in the first argument of the inner call would be the position of the row.
- In every other place they are errors at the name, also in the first argument of the outermost call: `"$index" stands only inside any, all, count and sum`, and the same with `"$name"`. The error comes when the name is read, so before the arguments of the call around it are counted. **[filled in]** The message has the name in lower case.
- They are values like `$line`: no steps, and not for `exists` and `missing`.
- `$key` stays the name of the record in its container.

| Condition | On `{"env": {"PATH": "x", "HOME": "y"}, "tags": ["a", "b"]}` |
|---|---|
| `any(tags, $index == 1 and . == "b")` | true |
| `any(env, $name == "HOME")` | true |
| `any(env, $index == 1 and $name == "HOME")` | true |
| `any(tags, $name is string)` | false: a list has no names |

### 14.11 Objects in `any`, `all`, `count` and `sum`

They go over the values of its members: `any(prices, . > 100)`. Every path starts at the value.

- A name that occurs twice counts once, at its first place, with its last value.
- `{}` is as `[]`: `any` is false, `all` is true, `count` and `sum` are 0.
- For every value that is neither a list nor an object the table of 7.2 stays: `any` and `all` are false, `count` and `sum` are missing.
- `[*]` still opens lists only: `any(prices[*], …)` is false for an object. The values of a fan are the items themselves, so an object among them is an item and is not opened.
- Text search in a member looks at its value, by the table of section 9, and not at its name.

### 14.12 `sum(array, value)`

`sum(items, price * qty) > 1000`. The second argument is a value of the item, not a condition: a lone string is no text search, and a whole test gives a boolean, which is no number.

- The values are added from left to right by the rules of `+` (14.1), starting at 0. When the value is a fan, each of its values is added; an empty fan adds nothing.
- One value that is missing or no number makes the whole sum "no number", so every test on it is false, also `!=`. A sum that left it out would look right and be wrong. `sum(items, number(price))` adds up numbers in texts.
- An empty list or object: 0. Neither a list nor an object: missing, as for `count`. So `sum(x, …) != 0` is true when `x` is missing.
- The average is `sum(items, price) / count(items, true)`.

| Condition | `[{"price": 10}, {"price": 20}]` | `[{"price": 10}, {}]` | `[]` | `items` missing |
|---|---|---|---|---|
| `sum(items, price) == 30` | true | false | false | false |
| `sum(items, price) != 30` | false | false | true | true |
| `sum(items, price) == 0` | false | false | true | false |

### 14.13 `number(value)`, `text(value)`, `json(value)`

| Function | Result | Otherwise |
|---|---|---|
| `number` | a number as it is; a text, without white space around it, that has the format `numeric` (6.2), as that number, exact as 14.3 says; `true` is 1, `false` is 0 | missing, also for `""`, `null`, and a text whose number is too large for a double |
| `text` | a text as it is; a number of the record as it is written; `"true"`, `"false"`, `"null"`; a list or an object as its compact JSON: without white space outside of texts, and otherwise as it is written, with its digits, its escapes and its doubled names | missing for missing |
| `json` | the value of a text that is valid JSON, white space around it allowed; its numbers keep their digits | missing |

These are `Number`, `String` and `JSON.parse` of the Queries reference, 9.

- **[filled in]** A calculated number, one of a `$` name and one that stands in the condition are written as a calculated number of a query (Queries reference, 5): `text(1.0)` is `"1"`, `text(price * 2)` is `"3"` for `1.5`.
- **Steps behind `json`.** Path steps can touch the `)` of `json`, and of no other function: `json(payload).status == 500`, `any(json(payload).items, qty > 1)`, `json(payload)[0]`. Behind any other `)` they give `Expected "and" or "or" before "."`, and so do steps that do not touch.
- **`exists` and `missing`** take such a path: `missing(json(payload).status)` is true when `payload` is missing, is no JSON, or has no such member. **[filled in]** They take `json(…)` without steps too: `exists(json(payload))` asks whether the text is JSON.
- **[filled in] Broken records.** A test is unknown when a path stands in the argument of `json`, as in that of every function. The steps behind it read nothing of the record, so `json($raw).level` can be asked: `json($raw)` is missing for a broken record.
- On a fan each of the three gives a new fan, as `len` does, and the steps behind `json` go on from each value. "No number" (14.1) goes through all three, and through the steps behind `json`.
- A regular expression or a date literal as the argument counts as missing (14.6). A lone string is a value: `number("5")` is 5.
- Without a `(` behind them `sum`, `number`, `text` and `json` are field names, as `len` is.

### 14.14 Steps behind `.`

`.[0]`, `.[-1]`, `.[*]` and `.[]` are allowed, and further steps behind them: `any(pairs, .[0] == "a" and .[1] > 1)`. The `[` must touch the `.`. `[0]` at the start of a path stays an error.

## 15. Preview and product

| # | Point | Preview | Product | Section |
|---|---|---|---|---|
| 1 | `+ - * / %`, unary minus | error | arithmetic | 14.1 |
| 2 | `-` before a digit | part of the number; `a -1` is an error | operator | 14.1 |
| 3 | `/` after a value | starts a regular expression | division | 14.1 |
| 4 | a hyphen that touches a letter, digit or `_` before it: `user-agent`, `n-1`, `2026-12-1` | error with a general message | error that tells how to write it | 14.1 |
| 5 | `(a) == 5` | parentheses give true or false | parentheses keep a value | 14.2 |
| 6 | integers above 2^53 | compared as doubles | exact in 64 bits | 14.3 |
| 7 | `is integer` | judged after rounding; `9007199254740992.5` is, `1e400` is not | judged as written; the reverse | 14.3 |
| 8 | order of text | UTF-16 units | code points | 14.3 |
| 9 | `$key` | error | the key | 14.4 |
| 10 | message for an unknown `$` name | four names | eight names | 12.2 |
| 11 | regular expression syntax | JavaScript, with look-around and back-references | Rust `regex` | 14.5 |
| 12 | regular expression flags | `i m s u v d`; `g` and `y` ignored; `x` an error | `i m s x`; all others an error | 14.5 |
| 13 | characters in patterns | UTF-16 units, ASCII `\d \w` | code points, Unicode `\d \w` | 14.5 |
| 14 | messages for patterns | one | five | 14.5 |
| 15 | regular expression or date literal as a value | an object, or a boolean | missing | 14.6 |
| 16 | text search in a missing item | whole condition false | that item false | 14.6 |
| 17 | JSON text of an item | `JSON.stringify` | order and numbers of the file | 14.6 |
| 18 | `$raw`, `$bytes` | compact JSON of generated records | text of the file, or the current text of a changed record | 8, 14.6 |
| 19 | half surrogates, bytes that are not UTF-8 | kept; cannot occur | U+FFFD | 14.6 |
| 20 | nesting limit | none | 200 levels | 14.6 |
| 21 | date literal with a day that does not exist | runs on into the next month | error | 14.7 |
| 22 | text with a day that does not exist, compared with a date | runs on into the next month | no moment | 14.7 |
| 23 | `is date`, `is date-time` | every month has 31 days; any zone | the day must exist; zone at most `23:59` | 14.7 |
| 24 | `is ipv4` | `01.2.3.4` is accepted | no leading zeros | 14.8 |
| 25 | `$line` of an inserted record | the number of the record beside it | missing | 8, 14.6 |
| 26 | records too large to test | do not occur | only `$line`, `$bytes` and `$key` are known | 11 |
| 27 | `$record` | error | the record, also inside `any`, `all`, `count`, `sum` | 14.9 |
| 28 | `$index`, `$name` | errors | position of the item, the key | 14.10 |
| 29 | `any`, `all`, `count` over an object | "not an array" | they go over the values of its members | 14.11 |
| 30 | `sum(array, value)` | unknown function | adds up a value of each item | 14.12 |
| 31 | `number(value)`, `text(value)`, `json(value)` | unknown functions | turn a value into another one | 14.13 |
| 32 | steps behind the `)` of `json` | error | a path from the value of the JSON | 14.13 |
| 33 | `.[0]`, `.[*]` | errors | an item, or every item, of the record or the item | 14.14 |

Decided rules on which the two already agree: `len` in code points, items and members; `1 == 1.0`; `1.0` and `1e2` are integers; no normalization; default Unicode case mapping; `matches` searches anywhere; the last of two equal keys counts; `x != v` is true when `x` is missing.

## 16. Appendix: JSON Schema and validator.js

Mind one difference. A JSON Schema keyword passes when the value is missing or has another type: `minimum` says nothing about text. A condition fails then. The tables give the condition for a value that is present and of the right type. The exact translation of `{"minimum": 0}` on `price` is `missing(price) or price is not number or price >= 0`. To find the records that **violate** a rule, put `not (…)` around it.

### 16.1 JSON Schema validation keywords

Rows marked **P** need arithmetic or a rule of 14.9 to 14.14, and run only in the product.

| Keyword | Condition |
|---|---|
| `type` | `price is number` |
| `type` with a list | `note is string or note is null` |
| `const` | `kind == "order"` |
| `enum` | `status in ["paid", "shipped"]` |
| `minimum`, `maximum` | `price >= 0 and price <= 100` |
| `exclusiveMinimum`, `exclusiveMaximum` | `price > 0 and price < 100` |
| `multipleOf` **P** | `qty % 5 == 0` |
| `minLength`, `maxLength` | `len(name) >= 1 and len(name) <= 80` |
| `pattern` | `sku matches /^[A-Z]{2,3}-[0-9]{4}$/` |
| `format` | `contact is email` |
| `minItems`, `maxItems` | `len(tags) >= 1 and len(tags) <= 10` |
| `uniqueItems` | `tags is unique` |
| `contains` | `any(items, price > 100)` |
| `minContains`, `maxContains` | `count(items, price > 100) >= 2 and count(items, price > 100) <= 4` |
| `items` | `all(items, price is number and qty >= 1)` |
| `prefixItems` | `point[0] is number and point[1] is number` |
| `minProperties`, `maxProperties` | `len(user) >= 1 and len(user) <= 20` |
| `propertyNames` **P** | `all(user, $name matches /^[a-z_]+$/)` |
| `patternProperties` **P** | `all(env, not ($name startswith "N_") or . is number)` |
| `additionalProperties: false` **P** | `all(user, $name in ["id", "email"])` |
| `additionalProperties` with a schema **P** | `all(user, $name in ["id", "email"] or . is string)` |
| `required` | `exists(id) and exists(user.email)` |
| `dependentRequired` | `missing(card) or exists(address)` |
| `dependentSchemas` | `missing(card) or address.zip is string` |
| `properties` | `user.id is uuid and user.age >= 18` |
| `allOf` | `price > 0 and price < 100` |
| `anyOf` | `id is integer or id is uuid` |
| `oneOf`, two schemas | `(id is integer) != (code is string)` |
| `not` | `not (status == "draft")` |
| `if`, `then`, `else` | `(kind == "card" and exists(last4)) or (kind != "card" and missing(last4))` |

`multipleOf` with fractions follows IEEE arithmetic: `0.3 % 0.1 == 0` is false.

For the record itself `.` stands in the place of `user`: `all(., $name in ["id", "email"])`. Beside `patternProperties` the patterns stand in the condition for `additionalProperties` too: `all(user, $name in ["id"] or $name startswith "N_")`.

Conditions cannot say `unevaluatedProperties` and `unevaluatedItems`: a condition does not know which members and items another part of it has looked at. Neither can they say a schema that refers to itself (`$ref` to a part that holds it), because no condition goes down to every depth. The formats that have no kind (`time`, `duration`, `hostname`, `ipv6`, `uri-reference`, `iri`, `json-pointer`, `regex` and others) need `matches`.

### 16.2 validator.js

| Check | Condition |
|---|---|
| `equals` | `code == "A1"` |
| `isIn` | `country in ["DE", "VN"]` |
| `contains`, `contains` with `ignoreCase` | `msg contains "x"`, `msg icontains "x"` |
| `matches` | `code matches /^[a-z]+$/i` |
| `isEmpty` | `name is empty` |
| `isLength` | `len(name) >= 2 and len(name) <= 40` |
| `isInt` | `qty is int` (text), `qty is integer` (number) |
| `isInt`, `isFloat` with `min` and `max` | `qty >= 1 and qty <= 9` (number) |
| `isNumeric`, `isFloat`, `isDecimal` | `price is numeric` (text) |
| `isDivisibleBy` **P** | `qty % 5 == 0` (number) |
| `isBoolean` | `flag in ["true", "false", "0", "1"]` (text), `flag is boolean` |
| `isEmail` | `contact is email` |
| `isURL` | `link is url` |
| `isURL` with `protocols` | `link is url and link startswith "https://"` |
| `isUUID` | `id is uuid` |
| `isIP` version 4 | `ip is ipv4` |
| `isISO8601`, `isRFC3339` | `ts is date-time` |
| `isDate` | `day is date` |
| `isAfter`, `isBefore` | `ts > 2026-12-15 and ts < 2026-12-16` |
| `isJSON` | `payload is json`; what stands in it: `json(payload).status == 500` **P** |
| `isAlpha`, `isAlphanumeric` | `code matches /^[A-Za-z]+$/`, `code matches /^[A-Za-z0-9]+$/` |
| `isLowercase`, `isUppercase` | `code == lower(code)`, `code == upper(code)` |
| `isHexadecimal` | `hash matches /^[0-9a-f]+$/i` |
| `isHexColor` | `color matches /^#?([0-9a-f]{3,4}\|[0-9a-f]{6}\|[0-9a-f]{8})$/i` |
| `isMD5`, `isMongoId` | `hash matches /^[0-9a-f]{32}$/i`, `id matches /^[0-9a-f]{24}$/i` |
| `isSlug` | `slug matches /^[a-z0-9]+(-[a-z0-9]+)*$/` |
| `isPort` | `port is integer and port >= 0 and port <= 65535` (number) |

(In the table, `\|` stands for a plain `|`.)

The kinds follow section 6, not the options and details of validator.js. Checks that calculate a check digit (`isCreditCard`, `isIBAN`, `isISBN`, `isEAN`) or hold a table for each country (`isMobilePhone`, `isPostalCode`) cannot be written in Conditions.

### 16.3 What only Conditions can say

| Need | Condition |
|---|---|
| compare two fields | `shipped_at < created_at` |
| calculate with fields **P** | `total != price * qty` |
| compare two parts of a record | `count(items, qty > 1) == len(items)` |
| compare an item with its record **P** | `any(items, owner == $record.user)` |
| add up the items **P** | `total != sum(items, price * qty)` |
| the order of items **P** | `all(steps, no == $index + 1)` |
| search everything | `"connection reset"`, `/time ?out/i` |
| find broken records | `$valid == false` |
| size and place of a record | `$bytes > 1000000`, `$line > 500000` |
| moments in different zones | `ts >= 2026-12-15T00:00+07:00` |

## 17. Test cases

[2026-12-23-bigjson-conditions-cases.json](2026-12-23-bigjson-conditions-cases.json) is an array of cases. A Rust test loads the file and must pass every case.

| Field | Meaning |
|---|---|
| `condition` | the text of the condition |
| `record` | the raw text of one record, valid JSON or not. It is run as record 1 of a list, so `$line` is 1 and `$key` is missing |
| `expect` | `true` or `false`: whether the record matches. `"error"`: the condition does not parse |
| `note` | what the case shows; for most errors, the message |
| `preview` | `true`: the approved preview gives this result too. `false`: the case rests on a product rule, which the note names |
| `tree` | the shape of the tree that the filter popup shows, see 17.2. `null` for an error |

For an error, `preview: true` says only that both refuse the condition. The messages can differ; the note says so.

| `expect` | `preview: true` | `preview: false` | Total |
|---|---|---|---|
| `true` | 133 | 139 | 272 |
| `false` | 97 | 66 | 163 |
| `"error"` | 64 | 7 | 71 |
| Total | 294 | 212 | 506 |

All 294 `preview: true` cases were run against the preview on 2026-12-29, and all passed. The `preview: false` cases cannot be confirmed there. The cases from `any(items, owner == $record.user)` on came with [one filter syntax](2026-12-29-bigjson-one-filter-syntax-design.md); of the older ones `any(user, . == 1)` changed then, by 14.11. Object containers, records with pending changes, inserted records and records too large to test do not fit this form; they need tests of their own.

### 17.1 Each case inside of a query

A condition means the same in the filter bar and in a query, and the cases prove it: the program and the demo server run each case twice, as a condition, and as the query `$.filter(` + the condition + `)` on the same record.

- **A result.** The query writes one output when the case expects `true`, and none when it expects `false`. The output is the record as compact JSON.
- **An error.** The message is the same. The place in the query is `start + 9` to `end + 9`, with two exceptions, where L is the length of the condition, white space at its end included:
  1. An error at the end of the condition, one with `start == end`, stands in the query at the `)`: L + 9 to L + 10.
  2. `Missing closing quote` and `Missing closing "/"` run to the end of the query: `start + 9` to L + 10.
- **Left out** are only these:
  1. Records that are not valid JSON. The query must skip them: no output, and `skipped` is 1.
  2. Conditions whose `(` and `)` do not close one another, counted over the tokens of section 2.
  3. **[filled in]** Texts that begin as the old form of a query does, `r => …`: a query has a message of its own for them (Queries reference, 6.3).
  4. **[filled in]** Conditions beyond a limit that only queries have: more than 16 regular expressions, one of more than 8 KiB, or a query of more than 256 KiB with the condition in it (Queries reference, 14). No case is one.

Random conditions on random records are compared in the same way in both programs: the filter, `$.filter(…)`, and `$.map(r => [r].some(…))`, the method on a list that holds the record; the name of the function is one that no path of the condition begins with. The method leaves out text search, which looks at the text of the record in one place and at compact JSON in the other, and `$index` and `$name` outside of the four functions.

### 17.2 The tree of a condition

The filter popup shows a condition as levels of `and` and `or` with one test in each row ([design](2026-12-30-bigjson-filter-popup-design.md), section 5). The program gives this tree, and a text that is written from it is the same condition. It is cut from the tokens of section 2, of a text that parses:

- **Levels.** The text is cut at each `or` that stands in no bracket, else at each `and`. Two or more parts are a level. A level inside of a level with the same word is a part of it, unless it has a `not`. The top is always a level: one that has a single node says `and`.
- **`not` and parentheses.** Two `not` are none. Parentheses around a whole part are left out.
- **A row** is `exists` or `missing` of a path; or a field, an operator, and what stands at its right. A field is a path, a `$` name, or a call of `len type lower upper number text json` around one of them. At the right stands one literal, one regular expression, one kind or one field; after `in` and `not in` a list of literals.
- **Code** is every other part, without its `not` and the parentheses around it.
- Each level, row and piece of code is one node, counted before levels are joined. **More than 500 give no tree.**

The cases write the shape so:

| Node | Text |
|---|---|
| level | `and[…]` or `or[…]`, with `, ` between the nodes |
| row | `{field op value}`: the field as it is written; the operator in small letters, with `==` for `=`; each value as it is written, behind its kind, with `, ` between them. `{a exists}`, `{a in}` for an empty list |
| code | `<…>`, as it is written |
| any of them with a `not` | `not ` before it |

The kinds of a value are `text`, `number`, `bool`, `null`, `date`, `pattern`, `kind` and `field`. So `a = 1 and not (b in ["x", -2] or c + 1 > 2)` is `and[{a == number 1}, not or[{b in text "x", number -2}, <c + 1 > 2>]]`.
