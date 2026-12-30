# Schema check: reference

Date: 2026-12-26. Test cases: [2026-12-26-bigjson-schema-cases.json](2026-12-26-bigjson-schema-cases.json), described in section 14. Everything that is not the check itself (the views, the counts, the drawer, the protocol, sessions) is in [2026-12-23-bigjson-design.md](2026-12-23-bigjson-design.md), section 9, and in the [plan of phase 4](../plans/2026-12-26-bigjson-phase-4-schema.md). The filter language is in [2026-12-23-bigjson-conditions-reference.md](2026-12-23-bigjson-conditions-reference.md), called "Conditions reference" here.

How to read this document:

- All of it is normative. Two programs are built on it, the core in Rust and the demo server in TypeScript. Both must give the same answer, the same kinds, the same violations in the same order, and the same sentences. Section 13 lists where the demo may differ.
- The language is JSON Schema, draft 2020-12: ["Core"](https://json-schema.org/draft/2020-12/json-schema-core) and ["Validation"](https://json-schema.org/draft/2020-12/json-schema-validation), called "the standard" here. This document says what the standard leaves open, and where bigjson differs from it.
- The sentences are those that the user sees. Field names of the cases and of the protocol (`violations`, `kinds`, `breaks`) are codes and are never shown.

| Word | Meaning |
|---|---|
| schema | The whole text that the user gives, and each schema inside it |
| record | One line of a JSONL file, one item of an array, or the value of one key of an object |
| value | What a schema looks at: the record or something inside it |
| text | A JSON string |
| key, item | What an object and an array have inside. The standard says "property" and "element" |
| violation | One way in which a record does not fit: a path and a message (section 8) |
| kind | The group that a violation is counted under (section 9) |
| untested | Nobody knows whether the record fits, because it is too large or takes too much work (section 10) |
| oracle | The Rust crate `jsonschema`, another program's opinion. It is in the tests only |

## 1. What a check is

A check takes a schema and a record and says one of four things:

| Answer | When |
|---|---|
| fits | The record follows all rules of the schema |
| breaks | It does not. The answer has the kinds, and the first violations: at most 20 |
| broken | The record is not one valid JSON value. It has the one kind `not valid JSON` |
| untested | It is above a limit of section 10 |

- `broken` does not depend on the schema: a broken record is broken under `{}` and under `false` too.
- White space around a record is allowed. A key that is there twice in an object counts **once, with its last value, at the place of the last one**. The earlier values are not looked at.
- A record that is above a limit is `untested`, also when a violation was found before the limit was reached. A record that is not JSON and has more than 4,000,000 values before its fault is `untested` too.
- A schema without a rule for a type says nothing about values of that type: `{"minimum": 5}` takes every text. Only `type`, `enum`, `const` and the keywords that join schemas ask about every value.
- The check looks at the record as it is now, with its pending changes. A record that is not in the file yet is checked like any other.
- A check opens nothing: no file and no connection, whatever a schema says.

## 2. Reading a schema

- The text is one JSON value: an object, `true` or `false`. `true` and `{}` take everything, `false` takes nothing. Another value is refused.
- White space around it is allowed. What is not JSON is refused with the reason, the line and the column (section 11).
- **Keywords** are told apart by small and capital letters: `Type` is an unknown keyword. A name can be written with escapes: `"\u0074ype"` is `type`.
- **A name that is there twice** in an object of the schema counts once: the last value, at the place of the last one. The earlier value is not looked at, not even when it is wrong.
- **Unknown keywords ask nothing**, and nothing inside them is looked at, unless a reference leads there (section 3). That holds for the words for people (`title`, `description`, `default`, `examples`, `deprecated`, `readOnly`, `writeOnly`, `$comment`), for `contentEncoding`, `contentMediaType` and `contentSchema`, for `$vocabulary`, and for keywords of older drafts: `dependencies`, `additionalItems`, `id`, `$recursiveRef`, `divisibleBy`. The form of their values is not checked: `{"title": 5}` is read.
- **`$schema`** is not followed, not refused and not looked at. Every schema is read as draft 2020-12, whatever it says there. **A list in `items`**, which older drafts allow, is refused: read as nothing it would let every list pass.
- **`definitions`**, the older name, is the same as `$defs`.
- Each known keyword must have a value of its form (section 11), also in a schema that nothing uses.

**Where schemas stand.** The whole text is a schema. Inside a schema there are schemas

- as the value of `items`, `contains`, `additionalProperties`, `propertyNames`, `not`, `if`, `then`, `else`, `unevaluatedItems`, `unevaluatedProperties`;
- as the items of `prefixItems`, `allOf`, `anyOf`, `oneOf`;
- as the values of all keys of `properties`, `patternProperties`, `dependentSchemas`, `$defs`, `definitions`;
- at any other place that a reference leads to.

So a name is a keyword only directly inside a schema. In `{"properties": {"$id": {"type": "string"}}}` `$id` is the name of a key. What stands in `enum`, `const` and unknown keywords is data.

**One fault is told.** A text with several faults is refused for one of them. Which one is not fixed, except that a text that is not JSON is refused for that. No case has two faults.

## 3. References

`$ref` and `$dynamicRef` lead to a schema inside the same text. They are resolved when the schema is read, before any record is looked at, also in schemas that nothing uses.

A reference has two parts: what stands before the first `#`, its **address**, and what stands behind it, its **fragment**. Without a `#` the fragment is empty.

### 3.1 Names: `$id`

`$id` gives a schema a name and starts a **resource**: that schema with all in it, up to the next schemas with an `$id`. The whole text is a resource too, with or without `$id`.

- Everything from the `#` on is left out: `"https://example.com/a#"` is `https://example.com/a`. When nothing stands before it, `$id` says nothing and starts no resource. Tools for older drafts write `"$id": "#/properties/name"` everywhere; the standard forbids it, bigjson reads past it.
- The rest is resolved against the name of the resource around it (3.2). The name of the whole text is resolved against nothing.
- Only the first three points of "Where schemas stand" count. An `$id` or an anchor in a place that only a reference knows says nothing: that schema belongs to the resource around it.
- A name that is there twice means the schema that stands first in the text. The other one is a resource all the same, and its own `#…` work.

### 3.2 How an address is resolved

The rules of RFC 3986, section 5.2, on texts. An `$id` is resolved in the same way. `base` is the name of the resource around, which can be empty. Its part from the `?` on is cut off first.

| The address | Result |
|---|---|
| empty | The resource itself |
| begins with a scheme: a letter, then letters, digits, `+`, `.`, `-`, then `:` | The address |
| begins with `//` | The scheme of `base` and the address |
| begins with `?` | `base` and the address |
| begins with `/` | The scheme and the host of `base`, and the address |
| anything else | The scheme and the host of `base`, its path up to and with the last `/`, and the address. When `base` has a host and no path, a `/` stands between them |

In every row but that of `?` and the empty one the path of the result loses its points, also behind a scheme: `https://example.com/a/../b` is `https://example.com/b`. The path is what stands behind the host, or behind the scheme when there is no host, up to a `?`. In it a part `.` goes away, a part `..` goes away with the part before it, if there is one; as the last part both leave the `/` before them. The scheme ends with the first `:`, the host begins with `//` behind it and ends before the next `/`. What follows a `?` in the address stays as it is.

| `base` | Address | Result |
|---|---|---|
| `https://example.com/a/root.json` | `item.json` | `https://example.com/a/item.json` |
| `https://example.com/a/root.json` | `../x/./item.json` | `https://example.com/x/item.json` |
| `https://example.com` | `item.json` | `https://example.com/item.json` |
| empty | `item.json` | `item.json` |
| `folder/outer.json` | `inner.json` | `folder/inner.json` |
| `urn:example:a` | `urn:example:b` | `urn:example:b` |

Two names are equal when they are the same letter for letter: `https://EXAMPLE.com/a` is another name than `https://example.com/a`, and `%41` another one than `A`.

**An address that is the name of no resource in the text leads outside.** The schema is refused with the code `schema_ref`, and nothing is opened. That holds for relative paths, `file:`, `http:`, `https:`, `//host/…`, and for the address of the standard itself.

### 3.3 Fragments

In the resource that the address names:

| Fragment | Leads to |
|---|---|
| empty | Its root |
| begins with `/` | The value at this JSON pointer, from the root of the resource. It may go through other resources |
| anything else | The schema with this `$anchor` or `$dynamicAnchor` |

- `%` with two hexadecimal digits is decoded first, as UTF-8; bytes that are not UTF-8 become U+FFFD, and a `%` without two digits stays. Then a pointer is split at each `/`, then `~1` becomes `/`, and last `~0` becomes `~`.
- In an array a part is a position from 0: `0`, or digits that do not begin with `0`.
- An anchor belongs to the resource that it stands in. One that is there twice in a resource means the schema that stands first in the text. Any text is taken as a name.
- A pointer can lead to any place, also inside a keyword that is not known. A value there that is no schema is refused: `#/title must be a schema`.
- A fragment that finds nothing is refused: `#/$ref leads to nothing`. The standard leaves that open for a reference that is not used, and the oracle takes it.

### 3.4 `$ref`

The value has to fit the schema that it leads to. Keywords beside `$ref` count as well, unlike in draft 7.

### 3.5 `$dynamicRef`

It works like `$ref`, with one exception. When its fragment is the name of a `$dynamicAnchor` in the resource that the address names, then the **outermost** resource on the way that has a `$dynamicAnchor` of this name is taken, and the schema with that anchor in it. "On the way" are the resources that the check has entered to reach this place and not left, from the first one on: the whole text, and each resource that a reference or a keyword led into. An ordinary `$anchor` of the same name does not count. When the resource that the address names has an `$anchor` and a `$dynamicAnchor` of one name, `$dynamicRef` takes the dynamic one.

`$dynamicAnchor` is also an `$anchor`: `$ref` finds it, and stays there.

### 3.6 Schemas that lead back to themselves

`{"$ref": "#"}` says nothing about anything and never ends. A schema that comes back to itself through `$ref`, `$dynamicRef`, `allOf`, `anyOf`, `oneOf`, `not`, `if`, `then`, `else` or `dependentSchemas` alone is refused: these keywords look at the same value again. The place that is named is that of the schema in the circle that stands first in the text. Here `$dynamicRef` counts with the schema that it names, not with the outermost one; `then` and `else` count only beside an `if`.

All other keywords go into the value, so a circle through them ends: a tree is written `{"properties": {"children": {"items": {"$ref": "#"}}}}`.

A circle that only the outermost schema of a `$dynamicRef` closes is not seen when the schema is read. Its records are untested (section 10, nesting).

## 4. The keywords, in the order of the check

For one value the keywords are asked in the order of this table, whatever their order in the schema. That makes the first violation the same everywhere. **When `type` does not fit, nothing else is asked about this value,** and under `false` nothing at all. Otherwise every keyword is asked, also after a violation.

| # | Keyword | Asks | The violation is at |
|---|---|---|---|
| 1 | `false` in place of a schema | Never fits | the value |
| 2 | `type` | The value has the type, or one of the types | the value |
| 3 | `enum` | It is equal to one of the values | the value |
| 4 | `const` | It is equal to the value | the value |
| 5 | `format` | A text has the format (section 5) | the value |
| 6 | `minLength`, `maxLength` | A text has at least, at most so many characters | the value |
| 7 | `pattern` | The regular expression finds something in a text (section 7) | the value |
| 8 | `minimum`, `exclusiveMinimum`, `maximum`, `exclusiveMaximum`, `multipleOf` | A number (section 6) | the value |
| 9 | `minItems`, `maxItems`, `uniqueItems` | An array has at least, at most so many items; no two are equal | the array |
| 10 | `prefixItems`, `items` | The item at each position fits the schema at this position in `prefixItems`; each item behind them fits `items`. The items are gone through in their order | the item |
| 11 | `contains`, `minContains`, `maxContains` | At least `minContains` items fit `contains`, or 1 without it; at most `maxContains` do | the array |
| 12 | `minProperties`, `maxProperties` | An object has at least, at most so many keys | the object |
| 13 | `required`, in the order of the schema | The object has the key | the object |
| 14 | `dependentRequired`, in the order of the schema | When the object has the first key, it has the others | the object |
| 15 | `properties`, `patternProperties`, `additionalProperties` | See below | the value of the key |
| 16 | `propertyNames`, for each key in the order of the record | The name, as a text, fits the schema | the value of the key |
| 17 | `dependentSchemas`, in the order of the schema | When the object has the key, the object fits the schema | what that schema finds |
| 18 | `$ref`, then `$dynamicRef`, then `allOf` in its order | The value fits each of them | what they find |
| 19 | `anyOf` | It fits at least one | the value |
| 20 | `oneOf` | It fits exactly one | the value |
| 21 | `not` | It does not fit | the value |
| 22 | `if` with `then` or `else` | When the value fits `if`, it has to fit `then`, otherwise `else` | what `then` or `else` finds |
| 23 | `unevaluatedItems`, `unevaluatedProperties` | Each item, each key that nothing has looked at fits the schema | the item, the value of the key |

**2. `type`.** The names are `string`, `number`, `integer`, `boolean`, `null`, `array`, `object`. A number is an `integer` when it has no fraction, judged by its digits and not after rounding: `1.0`, `1e2` and `1e400` are, `9007199254740992.5` is not. A type that is named twice counts once.

**3, 4. Equal.** As in the filter: values of different types are never equal. Numbers are equal by their value (section 6), texts letter for letter after their escapes are read, without any other change; arrays item by item in their order; objects when they have the same keys with equal values, in any order. An `enum` without a value takes nothing.

**6. Characters** are Unicode characters, not units of 16 bits: `"😀"` has length 1, and a letter with a separate mark on it has length 2. A key or a text with half a surrogate pair has U+FFFD there.

**9. `uniqueItems`** asks only when it is `true`. However many items are equal, it is one violation.

**11.** `minContains` and `maxContains` without `contains` ask nothing. With `minContains` 0 an array without any such item fits. What is wrong with each item is not told.

**12.** A key that is there twice counts once.

**13.** A key with the value `null` is there. A name that is there twice in the list gives two violations of one kind.

**15.** The keys are gone through **in the order of the record**. For each one: the schema with this name in `properties`; then each entry of `patternProperties` whose regular expression finds something in the name, in the order of the schema; then `additionalProperties`, when neither of the two knew the name. All that a value breaks is told, with all that is inside it, before the next key. `additionalProperties` knows only the two keywords beside it, not what stands in `allOf` or behind a reference.

**16.** What is wrong with the name is not told.

**19, 20, 21.** What each branch would have said is not told: it would be a list of things of which only one has to be mended.

**22.** `if` itself never gives a violation. It is asked also without `then` and `else`, because what it has looked at counts for row 23. Without `if`, `then` and `else` are ignored; they still have to be schemas.

**23.** Looked at are

- in the same schema: the items that `prefixItems` has a schema for, all others when `items` is there, and the items that fit `contains`; the keys that `properties` and `patternProperties` know, all others when `additionalProperties` is there. This holds whether the value fitted or not;
- in the schemas behind `$ref`, `$dynamicRef`, `allOf`, `anyOf`, `oneOf`, `if`, `then` or `else` as it applies, and `dependentSchemas` whose key is there: the same, **when the value fits that schema**. If it does not, what that schema looked at does not count. All branches of `anyOf` that fit count, not only the first. An `if` that fits counts also without `then` and `else`;
- in such a joined schema, everything, when it has `unevaluatedItems` for an array or `unevaluatedProperties` for an object itself.

What stands below `not` never counts. `unevaluatedItems` says nothing about keys, and `unevaluatedProperties` nothing about items.

**`false` itself.** `additionalProperties`, `unevaluatedItems` and `unevaluatedProperties` have a message and a kind of their own when their value is written as `false` (sections 8 and 9). A schema that leads to `false`, such as `{"$ref": "#/$defs/no"}`, is asked like any other.

## 5. Formats

`format` asks only about texts. The standard leaves it open whether a format is checked; bigjson checks these 17. The names are written in small letters. **Every other name asks nothing**, also `idn-email` and `idn-hostname`, which need tables of Unicode that bigjson does not have, and `url`, `int`, `numeric` and `json`, which are words of the filter language alone.

The whole text has to have the format, without white space around it. In the expressions `[0-9]` are the ten digits of ASCII, `^` is the start of the text and `$` its end.

**Five are shared with the filter**: `email`, `uuid`, `date-time`, `date`, `ipv4`. They are defined in the Conditions reference, sections 6.2, 14.7 and 14.8, and both use the module `formats`.

**Twelve are defined here.**

`time`, the time of a `date-time`. Second 60 is taken in every minute, as there:

```regex time
^([01][0-9]|2[0-3]):[0-5][0-9]:([0-5][0-9]|60)(\.[0-9]+)?([Zz]|[+-]([01][0-9]|2[0-3]):[0-5][0-9])$
```

`duration`, the grammar of RFC 3339, appendix A: weeks alone, or a date, a time or both. Between two units none is left out, and there are no fractions. `<clock>` stands for the second line:

```regex duration
^P([0-9]+W|([0-9]+Y([0-9]+M([0-9]+D)?)?|[0-9]+M([0-9]+D)?|[0-9]+D)(<clock>)?|<clock>)$
```
```regex clock
T([0-9]+H([0-9]+M([0-9]+S)?)?|[0-9]+M([0-9]+S)?|[0-9]+S)
```

`hostname`, and beside the expression: **at most 253 characters**. What `xn--` stands for is not looked at:

```regex hostname
^[A-Za-z0-9]([A-Za-z0-9-]{0,61}[A-Za-z0-9])?(\.[A-Za-z0-9]([A-Za-z0-9-]{0,61}[A-Za-z0-9])?)*$
```

`ipv6`, RFC 4291, section 2.2. No zone (`%eth0`). In steps:

1. When the text ends with an `ipv4` behind a `:`, that address is replaced by `0:0`.
2. A group is `[0-9A-Fa-f]{1,4}`. Without `::` the text is 8 groups with `:` between them.
3. With `::`, which is there once: before it and behind it stand groups with `:` between them, or nothing, together at most 7.

`uri` and `uri-reference`, the grammar of RFC 3986. The names in `<…>` stand for the lines above; `<wide>` and `<private>` are empty here:

```regex-parts uri
<pct>       %[0-9A-Fa-f]{2}
<user>      (?:[A-Za-z0-9._~!$&'()*+,;=:<wide>-]|<pct>)
<host>      (?:[A-Za-z0-9._~!$&'()*+,;=<wide>-]|<pct>)
<char>      (?:[A-Za-z0-9._~!$&'()*+,;=:@<wide>-]|<pct>)
<first>     (?:[A-Za-z0-9._~!$&'()*+,;=@<wide>-]|<pct>)
<query>     (?:[A-Za-z0-9._~!$&'()*+,;=:@/?<wide><private>-]|<pct>)*
<fragment>  (?:[A-Za-z0-9._~!$&'()*+,;=:@/?<wide>-]|<pct>)*
<below>     //(?:<user>*@)?(?:\[([^\]]*)\]|<host>*)(?::[0-9]*)?(?:/<char>*)*
<rooted>    /(?:<char>+(?:/<char>*)*)?
<end>       (?:\?<query>)?(?:#<fragment>)?
uri         ^[A-Za-z][A-Za-z0-9+.-]*:(?:<below>|<rooted>|<char>+(?:/<char>*)*)?<end>$
relative    ^(?:<below>|<rooted>|<first>+(?:/<char>*)*)?<end>$
```

A `uri-reference` is what `uri` or `relative` takes. Beside both: what stands between `[` and `]` is an `ipv6`, or it fits `^[Vv][0-9A-Fa-f]+\.[A-Za-z0-9._~!$&'()*+,;=:-]+$`.

`iri` and `iri-reference`, RFC 3987: the same, with

- `<wide>`: U+00A0 to U+D7FF, U+F900 to U+FDCF, U+FDF0 to U+FFEF, U+10000 to U+1FFFD, the same without the last two characters in each plane from 2 to 13 (U+20000 to U+2FFFD, …, U+D0000 to U+DFFFD), and U+E1000 to U+EFFFD;
- `<private>`: U+E000 to U+F8FF, U+F0000 to U+FFFFD, U+100000 to U+10FFFD.

`uri-template`, RFC 6570, of any level. An apostrophe is taken, as a later correction of that document says. `<var>` stands for the second line, `<name>` for the third, `<pct>` is as above:

```regex uri-template
^(?:[^\x00-\x20\x7F-\x9F"%<>\\^`{|}]|<pct>|\{[+#./;?&=,!@|]?<var>(?:,<var>)*\})*$
```
```regex var
<name>(?::[1-9][0-9]{0,3}|\*)?
```
```regex name
(?:[A-Za-z0-9_]|<pct>)(?:\.?(?:[A-Za-z0-9_]|<pct>))*
```

`json-pointer`, RFC 6901, and `relative-json-pointer`, of the draft that the standard names (without the later `+1`):

```regex json-pointer
^(?:/(?:[^~/]|~[01])*)*$
```
```regex relative-json-pointer
^(?:0|[1-9][0-9]*)(?:#|(?:/(?:[^~/]|~[01])*)*)$
```

`regex`: **what `pattern` takes** (section 7): at most 8 KiB, and a regular expression that bigjson can use. The standard means the expressions of JavaScript here; bigjson has one meaning of "regular expression" everywhere. Each such text is compiled, so it counts as 1,000,000 steps of work (section 10). Its length says little about that work: with the crate on Linux, 10 bytes such as `(\w{9}){9}` took 22 ms, and the worst of the texts that were tried, 7 KiB of `(?i)\pL`, 200 ms. So the texts of one record take 2 seconds at most, and the signal to stop is asked between two of them.

**Ten texts or more for each format** are in the cases, group `format …`:

| Format | Has it | Has it not |
|---|---|---|
| `email` | `ada@example.com` · `first.last+tag@mail.example.com` · `ä@example.com` · `o'neil@example.org` · `a..b@example.com` | `ada` · `ada@example` · `"a b"@example.com` · `a b@example.com` · `ada@[127.0.0.1]` · `ada@-example.com` |
| `uuid` | `123e4567-e89b-12d3-a456-426614174000` · `123E4567-E89B-12D3-A456-426614174000` · `00000000-0000-0000-0000-000000000000` · `ffffffff-ffff-ffff-ffff-ffffffffffff` · `123e4567-e89b-02d3-0456-426614174000` | `{123e4567-e89b-12d3-a456-426614174000}` · `urn:uuid:123e4567-e89b-12d3-a456-426614174000` · `123e4567e89b12d3a456426614174000` · `123e4567-e89b-12d3-a456-42661417400` · `123e4567-e89b-12d3-a456-42661417400g` |
| `date-time` | `2026-12-15T08:30:00Z` · `2026-12-15t08:30:00.123456z` · `2026-12-15T08:30:00+05:30` · `2028-02-29T23:59:60Z` · `2026-12-15T08:30:60Z` | `2026-12-15T08:30:00` · `2026-12-15 08:30:00Z` · `2026-02-29T08:30:00Z` · `2026-12-15T24:00:00Z` · `2026-12-15T08:30Z` · `2026-12-15T08:30:00+24:00` |
| `date` | `2026-12-15` · `2028-02-29` · `2000-02-29` · `0001-01-01` · `9999-12-31` | `2026-02-29` · `1900-02-29` · `2026-13-01` · `2026-1-5` · `20261215` · `2026-12-15T08:30:00Z` |
| `ipv4` | `127.0.0.1` · `0.0.0.0` · `255.255.255.255` · `10.1.20.200` · `1.2.3.4` | `01.2.3.4` · `256.1.1.1` · `1.2.3` · `1.2.3.4.5` · `1.2.3.4 ` · `0x7f.0.0.1` |
| `time` | `08:30:00Z` · `08:30:00.5z` · `23:59:60Z` · `08:30:00+05:30` · `08:30:60Z` | `08:30:00` · `08:30Z` · `24:00:00Z` · `8:30:00Z` · `08:30:61Z` · `08:30:00.Z` |
| `duration` | `P1Y2M3DT4H5M6S` · `P4W` · `PT0S` · `P1M` · `PT36H` · `P0D` | `P` · `PT` · `P1DT` · `P1Y2W` · `PT0.5S` · `1D` · `P1D2M` · `PT1D` · `p1d` · `P1Y1D` · `PT1H1S` |
| `hostname` | `example.com` · `localhost` · `a-b.example` · `1.example` · 63 characters in a label · 253 characters · `xn--a.example` | `-a.example` · `a-.example` · `a_b.example` · `example.com.` · `a..b` · 64 characters in a label · 254 characters · the empty text · `ä.example` |
| `ipv6` | `::1` · `::` · `2001:db8::8a2e:370:7334` · `1:2:3:4:5:6:7:8` · `::ffff:192.0.2.1` · `1:2:3:4:5:6:1.2.3.4` · `1:2:3:4:5:6:7::` | `1:2:3:4:5:6:7` · `1::2::3` · `12345::` · `fe80::1%eth0` · `1:2:3:4::5:6:7:8` · `::1.2.3` · `::01.2.3.4` · `1.2.3.4` · `:::` · `1.2.3.4::` |
| `uri` | `https://example.com/a?b=c#d` · `mailto:ada@example.com` · `urn:isbn:0451450523` · `http://[2001:db8::1]:8080/` · `http://user@example.com:80/a%20b` · `file:///data/a` · `a:` · `http://example.com/a//b` | `example.com/a` · `/a/b` · `http://example.com/a b` · `http://example.com/%zz` · `http://example.com/é` · `http://[::1` · `http://[1.2.3.4]/` · `1a:b` · `http://example.com:80a/` · `http://a/<b>` · `http://a/{b}` · `http://a#b#c` |
| `uri-reference` | `https://example.com/a` · `/a/b` · `../a` · `a?b` · `#c` · the empty text · `//example.com/a` · `./a:b` | `1a:b` · `a b` · `é` · `a\b` · `%` · `//[x]/` · `#a#b` |
| `iri` | `https://example.com/é` · `https://例え.example/パス` · `mailto:ä@example.com` · a private character behind the ? · `https://example.com/%C3%A9` | `é/a` · a private character in the path · `http://example.com/a b` · `http://é/<` · a character that is none |
| `iri-reference` | `é` · `/é/ü` · `#é` · the empty text · `https://example.com/é` | `é b` · `é\a` · `é^` · `ä:b` · `é%` |
| `uri-template` | `https://example.com/{id}` · `{a,b}` · `{/var:3,x*}` · `{+path}/here` · `a/b` · the empty text · `{#x}{?y,z}{&w}` · `{a.b%20c}` · `it's` | `{id` · `id}` · `{}` · `{a:0}` · `{a:10000}` · `{a b}` · `a b` · `{a,}` · `{$a}` · `{{a}}` · `<a>` · `%` |
| `json-pointer` | the empty text · `/` · `/a/b` · `/a~1b/c~0d` · `//` · `/é b` | `a` · `#/a` · `/~` · `/~2` · `/a~` · `a/b` |
| `relative-json-pointer` | `0` · `1/a` · `0#` · `12/a/b` · `2#` · `0/` | the empty text · `-1` · `/a` · `01/a` · `1a` · `0##` · `+1/a` |
| `regex` | `^a+$` · `[a-z]{2,3}` · the empty text · `(a\|b)` · `\d\p{L}` · `(?i)a` | `(a` · `[a` · `(?=a)` · `(a)\1` · `*` · above 8 KiB; the oracle has no limit |

**Where the oracle differs.** All 17 rules were compared with it on texts that were changed at random, 400,000 for each format and 20,000 for `regex`. In `date`, `uuid`, `ipv4`, `duration`, `ipv6`, `uri`, `uri-reference`, `iri`, `iri-reference`, `uri-template`, `json-pointer` and `relative-json-pointer` there was no difference. The others:

| Format | bigjson | The oracle |
|---|---|---|
| `time`, `date-time` | Second 60 in every minute | Only where it is 23:59 in UTC |
| `hostname` | Any letters, digits and `-` behind `xn--`; `--` anywhere inside a label | Decodes them and refuses what stands for no name; `--` as third and fourth character only behind `xn` |
| `email` | A point in the name behind the `@`; letters of all scripts and points in any place before it; no quotes, no address in brackets | The grammar of RFC 5321 |
| `regex` | The syntax of the crate `regex` | That of JavaScript |

## 6. Numbers

- **Compared as in the filter** (Conditions reference, 14.3): two whole numbers from -2^63 to 2^64 - 1 exactly, also when they are written `1.0` or `1e2`; every other pair as doubles. `-0` is `0`.
- A number above every double, such as `1e400`, is above every other number and equal to others like it. `1e-400` is read as 0.
- So `9007199254740993` is above `9007199254740992`, and two numbers of 200 digits that round to one double are equal.
- A count in a schema (`minLength` and the seven like it) is a whole number from 0, in any form: `2`, `2.0`, `2e0`. One above 9,007,199,254,740,991 counts as that number.

**`multipleOf` counts in decimals**, so 0.3 is a multiple of 0.1. The border is **30 digits**:

1. The digits of a number are those of its written form without the point, the sign and the zeros at both ends. `1.50e3` has the digits `15` and the power 2: 15 · 10^2.
2. A value without digits is 0, and 0 is a multiple of everything.
3. **When both numbers have at most 30 digits,** the answer is exact, whatever their powers are. Let the value be `a · 10^p` and the step `b · 10^q`. For `p < q` it is no multiple, because `a` does not end with a zero. Otherwise it is one when `b` divides `a · 10^(p - q)`. A power above 100 may be cut to 100: `b` has fewer than 100 factors of 2 and of 5, so the answer is the same. No step of this needs more than 128 bits, when one digit is brought in at a time.
4. **When one of them has more than 30 digits,** the double of the value is divided by the double of the step. It is a multiple when the result has no fraction. A result that is above every double has none. When the result is no number, it is no multiple.

| Value | Step | Digits | Multiple |
|---|---|---|---|
| `12345678901234567890123456789.5` | 1 | 30 | no, exactly |
| `123456789012345678901234567890.5` | 1 | 31 | yes: as a double it has no fraction |
| `100000000000000000000000000000` | `100000000000000000000000000001` | 1 and 30 | no, exactly |
| `1000000000000000000000000000000` | `1000000000000000000000000000001` | 1 and 31 | yes: both are the same double |
| `1e400` | 3 | 1 and 1 | no, exactly |

## 7. Regular expressions

`pattern`, the names in `patternProperties`, and the format `regex`. They are those of the filter: the syntax of the Rust crate `regex`, with its limits (Conditions reference, 14.5). There are no slashes and no flags around them; a flag stands inside, `(?i)`.

- They **search** the text. Only `^` and `$` bind them to its start and end.
- They work on characters, not on units of 16 bits: `^.$` fits `"😀"`.
- `\d`, `\w`, `\s` and `\b` mean the characters of all scripts.
- `.` matches everything but a line feed, so also a carriage return. Without the flag `m`, `^` and `$` are the start and the end of the text, and not of a line.
- Look-around and back-references do not exist. A schema that uses them is refused.

The standard recommends the expressions of JavaScript. The oracle with its engine `regex` differs in this: `\d` and `\w` are those of ASCII, and `.` does not match a carriage return.

## 8. Messages

A violation has a path and a message. The path has the keys and the positions from the record to the place that section 4 names; the record itself has the empty path. For a missing key it is the object around it.

The message stands beside the line of that place, so it does not repeat the place. It begins with a small letter and has no full stop.

| Keyword | Message |
|---|---|
| `false` | `nothing is allowed here` |
| `type` | `expected TYPES, got ACTUAL` |
| `enum` | `not one of VALUES`; with more than five values the first five and `, …`; without a value `nothing is allowed here` |
| `const` | `expected VALUE` |
| `format` | `does not fit the format FORMAT` |
| `minLength` | `shorter than 1 character`, `shorter than N characters` |
| `maxLength` | `longer than 1 character`, `longer than N characters` |
| `pattern` | `does not match the regular expression PATTERN` |
| `minimum` | `less than NUMBER` |
| `exclusiveMinimum` | `not more than NUMBER` |
| `maximum` | `more than NUMBER` |
| `exclusiveMaximum` | `not less than NUMBER` |
| `multipleOf` | `not a multiple of NUMBER` |
| `minItems` | `fewer than 1 item`, `fewer than N items` |
| `maxItems` | `more than 1 item`, `more than N items` |
| `uniqueItems` | `two items are the same` |
| `contains`, `minContains` | `fewer than 1 item fits "contains"`, `fewer than N items fit "contains"` |
| `maxContains` | `more than 1 item fits "contains"`, `more than N items fit "contains"` |
| `minProperties` | `fewer than 1 key`, `fewer than N keys` |
| `maxProperties` | `more than 1 key`, `more than N keys` |
| `required` | `missing key NAME` |
| `dependentRequired` | `missing key NAME, because there is the key OTHER` |
| `additionalProperties: false`, `unevaluatedProperties: false` | `unexpected key NAME` |
| `propertyNames` | `the key NAME is not allowed` |
| `anyOf` | `fits none of the schemas in "anyOf"` |
| `oneOf` | `fits none of the schemas in "oneOf"`, `fits more than one of the schemas in "oneOf"` |
| `not` | `fits the schema in "not"` |
| `unevaluatedItems: false` | `unexpected item` |

`properties`, `patternProperties`, `prefixItems`, `items`, `dependentSchemas`, `$ref`, `$dynamicRef`, `allOf`, `then`, `else`, and `additionalProperties`, `unevaluatedItems` and `unevaluatedProperties` with a schema have no message: their schemas have.

What stands for what:

- **TYPES:** the names in the order `string`, `number`, `integer`, `boolean`, `null`, `array`, `object`, whatever the order in the schema, with ` or ` between them. **ACTUAL** is one of them, and never `integer`: `1.5` and `7` are both a `number`.
- **N:** the count of the schema, with commas: `longer than 1,000 characters`. The first form is for the number 1 alone; 0 has the second.
- **NUMBER:** as the schema writes it, `1.50e1`.
- **VALUE** and each of **VALUES:** as the schema writes it, digits and escapes included, but without white space between the parts of an array or an object. A key that is there twice in it stands there twice, though it counts once when values are compared. VALUES has `, ` between two of them.
- **NAME, OTHER:** the name in quotes, with the escapes that `JSON.stringify` writes: `\"`, `\\`, `\b`, `\f`, `\n`, `\r`, `\t`, `\u001f`. Everything else stays as it is.
- **PATTERN:** the regular expression after the escapes of JSON are read, without quotes or slashes.

**Cut.** NUMBER, each VALUE, NAME and OTHER have at most 60 characters, their quotes counted; of a longer one the first 60 stay, and a `…` stands behind them. An escape is never cut: when it would be, the text ends before it. The two halves of a pair, `\ud83d\ude00`, are two escapes, so the first one can stay alone. A PATTERN is not cut by itself. A **whole message** has at most 400 characters: of a longer one the first 399 stay, and a `…`.

A name can hold markup, line breaks and marks that turn the direction of the text. Messages and kinds are text: the page puts them into a text node inside `bdi`.

When a window has too much to look at (section 10), the row says in place of a message: `too much to look at here to say what is wrong`.

## 9. Kinds

A kind is the place in the record, then ` · `, then the keyword: `user.email · format`.

**The place** is the names on the way from the record to the value, written as the filter writes a path (Conditions reference, 2.2):

- `user.email`. A name that is no word stands in quotes behind a point: `."user-agent"`, `a."b c".d`. A name in quotes has the escapes of NAME in section 8, `\b` and `\f` among them. A word of the filter language at the start gets a point: `.and`.
- **Positions are left out**: the items of `tags` and `tags` itself have the place `tags`. The path of the violation has them.
- **A name that the schema does not write is `*`**: that of a key found by `patternProperties`, by `additionalProperties` or by `unevaluatedProperties`, when these have a schema: `labels.* · type`. Otherwise an object with a million keys would have a million kinds. A key whose name is `*` and that the schema writes is `."*"`.
- The record itself is `.`: `. · type`.
- `$ref`, `allOf` and the others that join schemas are not in it.

**The keyword** is that of the table in section 8, with these to know:

| Case | Kind |
|---|---|
| `false` in place of a schema | The word `not allowed`: `a · not allowed` |
| `required`, `dependentRequired` | The missing key is part of the place: `user.id · required` |
| `additionalProperties: false`, `unevaluatedProperties: false`, `propertyNames` | The place is that of the object: `labels · additionalProperties` |
| `unevaluatedItems: false` | The place is that of the array: `tags · unevaluatedItems` |
| Too few items for `contains` | `minContains` when the schema has it, otherwise `contains` |
| A broken record | Only `not valid JSON`, without a place |

**Counting.** A record counts once for each of its kinds. They are listed in the order in which they are found.

- A kind whose place has more than 256 bytes in UTF-8 has no name of its own: it counts under `other kinds`. Its violation is there like any other.
- At most 1,000 kinds of a schema are counted separately: the first that any thread finds. All others count as `other kinds`, once for each record. With more than 1,000 kinds, which of them have a name can differ from one run to the next; the number of records cannot.
- In one record too, at most 1,000 kinds are noted. The others are `other kinds`.

## 10. Limits

Each is a constant in `crates/bigjson-core/src/limits.rs`.

**The schema.** One above a limit is refused (section 11).

| Limit | |
|---|---|
| Its text | 1 MiB. Whoever takes the text from outside asks for it, before it is read |
| Regular expressions | 100: each `pattern` and each name in `patternProperties`, in all schemas that are read, also those that nothing uses |
| One of them | 8 KiB of UTF-8, after the escapes of JSON are read. This is asked before it is compiled |
| All of them together | 16 KiB |
| A compiled one | 10 MiB, as in the filter |

The expression that goes over a limit is the one that is named: counted in the order in which the schemas are read, which is not fixed. A schema can be nested in any way.

**One record.** One above a limit is untested.

| Limit | |
|---|---|
| Its text | 64 MiB, as for a filter |
| Its values | 4,000,000: every text, number, `true`, `false`, `null`, array and object, the record included. Names are none |
| Its work | 10,000,000 steps, and 10 more for each of its values |
| Its searches with regular expressions | 100,000,000 units, beside the steps |
| Schemas inside one another | 1,000 |

- **A step** is each of these: a schema that looks at a value; 1 KiB of text gone through; an entry of an `enum`; a name in `required`; a name on either side of `dependentRequired`; a name in `dependentSchemas`; a regular expression that is tried on a name. **An item under `uniqueItems` is 20 steps**, because it is kept while the array is looked at, so an array of about 1,000,000 items or more is untested there. **A text under the format `regex` is 1,000,000 steps**, because it is compiled (section 5), so a record with more than 10 of them is untested.
- **These count, too:**
  - A text that is gone through is at least one step, a name of the record as well.
  - 64 bytes of a number are one step, each time that it is read, and so are 64 bytes of an array under `uniqueItems`. A shorter number belongs to the step of the schema that looks at it.
  - 8 powers of ten that `multipleOf` divides are one step.
  - 8 items of an array are one step when they are counted for `minItems`, `maxItems` or `uniqueItems`.
  - 8 resources that a `$dynamicRef` asks on the way are one step.
  - Each value inside an array or an object of `enum` or `const` that is compared is one step.
  - 64 bytes of a text under any other format than `regex` are one step more.
- **Searches** have an allowance of their own: what `pattern` and `patternProperties` search in one record takes at most 100,000,000 units, and the record is untested when they are used up. A unit is about 1,024 looks at a part of the expression. The first 65,536 units of a record are counted by the most that a search can take, the length of the text times the size of the expression; behind that the work is counted as it is done. The same record takes the same units each time. Usual expressions never come near it. Where several records have steps together, 10 units are one step.
- **Nesting:** each schema that is applied counts until it is done, one that has only a `$ref` too. `{"items": {"$ref": "#"}}` needs two for each level, so it can check an array that is 500 deep and not one that is 501 deep. Where the schema does not go, a record can be nested in any way.
- A schema can multiply the work: 28 levels of `anyOf` with two references each are 2^28 looks at one value. Such a record is untested soon, and the next one is checked from 0 again.

**Violations.** At most 20 for each record are listed, the first ones. At most 32 MiB of records and 100,000,000 steps are looked at again for the reasons in one window; the rows behind that say so (section 8). The bytes of the names in a path that is sent are at most 4 KiB; a longer path ends earlier.

## 11. Refused schemas

A schema that is refused has a code and a sentence. PLACE is a JSON pointer from the root of the text, behind a `#`: `#/properties/a/type`; the root is `#`. In it `~` is `~0` and `/` is `~1`; everything else stays as it is, without percent signs. A place of more than 200 bytes of UTF-8 is cut after 200, never inside a character, and `…` stands behind it. It names the value of the keyword that is wrong. Below that it names only a schema in a list or in an object of schemas (`#/allOf/1`, `#/$defs/a`), an entry of `dependentRequired` and an entry of `patternProperties`. For `type` and `required` it is always the keyword, also when only one item is wrong: `#/type`, not `#/type/1`.

| Code | Sentence |
|---|---|
| `schema` | `Not valid JSON: REASON (line L, column C)` |
| `schema` | `Not a valid schema: ` and one of the reasons below |
| `schema_ref` | `References to other files or URLs are not followed: REFERENCE` |

REASON is that of the scanner: `empty line`, `not valid UTF-8`, `the value is not complete`, `unexpected character`, `escape that JSON does not allow`, `control character in a string`, `text after the end of the value`. L and C count from 1, C in units of 16 bits; a line ends with a line feed.

REFERENCE is the text of the reference as it is meant, after the escapes of JSON are read, and not what it is resolved to. It is cut after 200 characters with `…`.

| Reason | When |
|---|---|
| `a schema is a JSON object` | The text is JSON and neither an object nor `true` or `false` |
| `a schema has at most 1,048,576 bytes` | The text is above 1 MiB |
| `PLACE must be a schema` | Something else than an object, `true` or `false` stands where a schema stands. The place is that of the value, also when a reference led there |
| `PLACE must be a list of schemas` | `allOf`, `anyOf`, `oneOf`, `prefixItems`: no array, or an empty one |
| `PLACE must be an object of schemas` | `properties`, `patternProperties`, `dependentSchemas`, `$defs`, `definitions`: no object |
| `PLACE must be the name of a type or a list of such names` | `type`: neither a text nor an array of texts, or an empty array |
| `PLACE names the unknown type NAME` | `type`: another name than the seven. NAME as in section 8 |
| `PLACE must be a list` | `enum`: no array |
| `PLACE must be a text` | `format`, `pattern`, `$ref`, `$dynamicRef`, `$id`, `$anchor`, `$dynamicAnchor`: no text |
| `PLACE must be a list of texts` | `required`, and each value in `dependentRequired`: no array, or one with something else in it |
| `PLACE must be an object` | `dependentRequired`: no object |
| `PLACE must be a number` | `minimum`, `maximum`, `exclusiveMinimum`, `exclusiveMaximum`: no number. So the `true` of draft 4 is refused |
| `PLACE must be a number above 0` | `multipleOf`: no number, or 0 or less, judged by its digits |
| `PLACE must be a whole number from 0` | `minLength`, `maxLength`, `minItems`, `maxItems`, `minContains`, `maxContains`, `minProperties`, `maxProperties`: anything else |
| `PLACE must be true or false` | `uniqueItems`: anything else |
| `PLACE leads to nothing` | `$ref`, `$dynamicRef`: nothing in the text has this name or stands at this place |
| `PLACE leads back to itself` | A schema of section 3.6 |
| `PLACE is not a valid regular expression` | The crate refuses it for another reason than the next three |
| `PLACE uses look-around such as (?=…), which is not supported` | `(?=`, `(?!`, `(?<=`, `(?<!` |
| `PLACE uses back-references such as \1, which are not supported` | `\1` and the like |
| `PLACE is a regular expression that is too large` | Above 8 KiB, or above the limit once it is compiled |
| `PLACE is one regular expression too many: a schema has at most 100` | The 101st |
| `PLACE is one regular expression too many: together they have at most 16,384 bytes` | The one with which all together are above 16 KiB |

For a regular expression in `patternProperties` the place is that of the entry: `#/patternProperties/^a`.

**What is not refused**, though the standard forbids it: a name that is there twice in `required` or `type`, an empty `enum`, an `$id` with a fragment, an `$anchor` of any form, a wrong value of a keyword that asks nothing, a name or an anchor that is there twice. **What is refused**, though the standard allows it or leaves it open: a reference to nothing that nothing uses, a schema that leads back to itself, a regular expression that only JavaScript knows, and what is above a limit.

## 12. Inference

`schema.infer` makes a schema from the sample that the field list is made from (design, section 8), and that sample fits it, but for rare types and formats. The records are taken with the pending changes that they had when the sample was taken. A single edit does not start a new sample (design, section 8, says what does), so the schema can be a little older than the records on the screen. Records that are not in the file yet are in it only when the sample holds every record of the list. Records that are marked deleted, broken or too large to read are not in it. For an object container the values of its keys are the records.

**The text** is written with the spacing and the escapes of `JSON.stringify(schema, null, 2)`: two blanks for each level, one line for each value, `\n` as line end and none after the last `}`. For each schema the keywords stand in this order: `type`, `enum` or `format`, `properties`, `required`, `items`. At the top `$schema` stands first, always `https://json-schema.org/draft/2020-12/schema`.

A **field** is a key at its place, or the items of all arrays at one place together. For the values of a field, and for the records themselves:

| Keyword | Rule |
|---|---|
| `type` | The one type that at least 99% of the values have, as a text. Otherwise all types that were seen, as an array: the more frequent first, and of two that are equally frequent the one that was seen first |
| | Whole numbers (section 4, `type`) are `integer`. When there is any number with a fraction, all are `number`: their shares count together, and their place is that of their sum. `number` and `integer` are never both there |
| `enum` | When every type in `type` is `string` or `null` and `string` is among them, and there are at most 12 different texts, none with more than 200 characters: these texts in the order in which they were seen, then `null` when `type` has it. **The records themselves never get one** |
| `format` | Without an `enum`, and when `string` is in `type`: `email`, `uuid` or `date-time`, the first of them that at least 99% of the texts have. Values of other types do not count here |
| `properties` | When `object` is in `type` and some object there has a key: every key that was seen, in the order in which they were seen, also when they look like numbers: an object of JavaScript would put `"1"` before `"b"` |
| `required` | Those of `properties` that are in every object there, in the same order. It is left out when there is none. "There" is directly around the field: a key can be required inside an object that not every record has |
| `items` | When `array` is in `type` and some array there has an item |

- At least 99% means `count >= 0.99 * all`: 99 of 100, and not 98 of 100. A type that is left out this way takes part in nothing else: a rare `null` is not in the `enum`.
- `null` is a value: a key with `null` is there.
- A key that is there twice in an object counts once, with its last value.
- A field that was only empty arrays has `"type": "array"` alone, one that was only empty objects `"type": "object"` alone.
- `additionalProperties` is never inferred: a field that the sample missed would become a violation. Numbers, truth values, dates and lengths get no further rule.
- When no record was read, the schema is `$schema` alone.

**At most 1 MiB.** The fields are taken level by level, those of the upper levels first, and in a level in the order in which they would be written. The first one with which the text would be too long ends it: this field and all behind it are left out, with all that is inside them. `required` names only what is in `properties`. Fields that the field list leaves out because of its own limits (design, section 20) are left out here too. In both cases `partly` is said.

The same sample gives the same text. Another sample can give another one, so an inferred schema can change when a file has grown or bigjson was started again.

## 13. The demo server

The demo server runs in a browser. It passes every case of section 14 but those with `"demo": false`. What stays different:

| About | In the program | In the demo |
|---|---|---|
| REASON in `Not valid JSON: …` | One of the seven of section 11 | One for all faults. Line and column are the same. Group `not JSON` |
| A regular expression that is small and is too large once it is compiled | `is a regular expression that is too large` | Guessed, so a large one can be too large in one of the two only. Group `regular expressions` |
| The forms of regular expressions in the table of the [Queries reference](2026-12-25-bigjson-queries-reference.md), 16.1 | Allowed | Refused with `PLACE is not a valid regular expression` |
| Letters that are new in Unicode | The version of the crate | The version of the browser |
| Steps of work | Section 10 | Counted in its own way: a record near the limit can be untested in one of the two only |
| The sample of an inferred schema | Up to 20,000 records | Smaller, so the schema can differ on long files |

No case rests on a row of this table without `"demo": false`.

## 14. The cases

[2026-12-26-bigjson-schema-cases.json](2026-12-26-bigjson-schema-cases.json) is an array of cases, one on each line. `crates/bigjson-core/tests/schema/cases.json` is an equal copy, for the core. A field that is not needed is left out.

| Field | Meaning |
|---|---|
| `group` | What the case is about: the name of a keyword, `format NAME`, or another word |
| `note` | What it shows |
| `schema` | The text of the schema, so that digits and names that are there twice stay |
| `record` | The text of the record, valid JSON or not |
| `says` | `fits`, `breaks`, `broken` or `untested` |
| `kinds` | Only with `breaks`: all kinds, in their order |
| `others` | Only with `breaks`: whether there are other kinds |
| `violations` | Only with `breaks`: the first 20, each with `path` and `message` |
| `refused` | In place of `record` and `says`: the `code` and the whole `message` |
| `records`, `inferred` | Only in the group `inference`, in place of all from `schema` on: the texts of the records of a list, and the text of the schema that is inferred from them |
| `demo` | `false`: the demo server cannot give this (section 13) |

```json
{"group": "required", "note": "a missing key names itself", "schema": "{\"required\":[\"id\"]}", "record": "{}", "says": "breaks", "kinds": ["id · required"], "others": false, "violations": [{"path": [], "message": "missing key \"id\""}]}
{"group": "references", "note": "a file", "schema": "{\"$ref\":\"other.json\"}", "refused": {"code": "schema_ref", "message": "References to other files or URLs are not followed: other.json"}}
{"group": "inference", "note": "empty objects", "records": ["{}", "{}"], "inferred": "{\n  \"$schema\": \"https://json-schema.org/draft/2020-12/schema\",\n  \"type\": \"object\"\n}"}
```

| What the case gives | Number |
|---|---|
| `fits` | 351 |
| `breaks` | 380 |
| `broken` | 7 |
| `untested` | 4 |
| `refused` | 143 |
| `inferred` | 42 |
| Total | 927 |

**Where they come from.** Kinds, paths, messages and sentences are written by hand, from this document. `says` and `refused` were compared with the oracle, outside of the repository: `jsonschema` 0.67.0, draft 2020-12, formats on, its engine `regex`. It was asked for all cases but `broken`, `untested` and `inference`. Where it says otherwise or cannot read a number, the note names the oracle. Everything was also compared with the trial engine of phase 4 after it was changed to the rules of this document.

| Where the oracle differs | bigjson |
|---|---|
| Rounds a number before it asks whether it is whole; cannot read `1e400` and half a surrogate pair; reads at most 128 levels of nesting | Judges the digits; reads both; section 10 |
| Divides doubles in `multipleOf` when the numbers are large | Exact up to 30 digits |
| Refuses a name that is there twice in `type` and `required`, `$id` with a fragment, wrong values of `title` and `$schema`, a letter outside of ASCII and a `%` without two digits in a reference | Takes them |
| Takes a reference to nothing and a wrong regular expression that nothing uses, a schema that leads back to itself, the position `01`, a host in capital letters, the address of the standard; has no limits for regular expressions | Refuses them |
| Follows `$schema`, and knows `dependencies` | Reads 2020-12 without it |
| `\d`, `\w` and `.` (section 7), and four formats (section 5) | As there |

A schema above 1 MiB, records above 64 MiB, more than 4,000,000 values, more than 1,000 kinds, records with pending changes, object containers, cancelling and an inferred schema above 1 MiB do not fit this form. They need tests of their own.
