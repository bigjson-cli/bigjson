# bigjson phase 4, package s1: The Schema reference and its cases — Task list

**Goal:** what a check says about any schema and any record is written down once, with cases that both engines run.

**Spec:** sections 9 and 20 of the [design](../specs/2026-12-23-bigjson-design.md). Rules, decisions and "The language of a check": the [plan of phase 4](2026-12-26-bigjson-phase-4-schema.md). Words: "The texts from now on" in the [plan of the language packages](2026-12-26-bigjson-language-packages.md#the-texts-from-now-on).

This package starts before phase 3 is on `main`: it writes a document, a file of cases and one test file, and touches no product code.

## Files

| File | What it is | Task |
|---|---|---|
| `docs/superpowers/specs/2026-12-26-bigjson-schema-reference.md` | The reference | 1 |
| `docs/superpowers/specs/2026-12-26-bigjson-schema-cases.json` | The cases | 2 |
| `crates/bigjson-core/tests/schema/cases.json` | An equal copy | 2 |
| `crates/bigjson-core/tests/schema_files.rs` | The tests of the file | 3 |

## Task 1: the reference

- [x] The 14 sections that the plan names. Every rule can be built without a question: what the plan leaves open is decided there.
- [x] Every sentence for refused schemas and every message, in the words of the dictionary.
- [x] Commit: `docs: write the Schema reference`

## Task 2: the cases

- [x] At least 400, in the form of the plan. Kinds, paths and messages are written by hand.
- [x] `says` is compared with the crate `jsonschema`, and everything with the engine of the trial after it was changed to the rules of the reference. Both run outside of the repository and are thrown away.
- [x] Commit: `docs: add the cases of the Schema reference`, with the copy

## Task 3: the file is sound

| Test (`tests/schema_files.rs`) | Input | Result |
|---|---|---|
| `the_copy_is_equal` | both `cases.json` | the same bytes |
| `the_cases_have_their_form` | each case | only known fields; `kinds`, `others` and `violations` only with `breaks`; no case twice; the number of cases, written into the test |
| `every_keyword_has_cases` | the list of decision 2 | each fits once and breaks once |

- [x] Each test is seen to fail: a changed byte, a wrong field, a case twice, a keyword without a case.
- [x] Commit: `test: check the cases of the Schema reference`

## Decisions left to the package

**The twelve formats that are not shared.** Each is a regular expression with at most a few lines beside it, written out in section 5 of the reference. They follow the grammar that the standard names; where one of them is wider or narrower, the table says so. All were compared with the oracle on texts that were changed at random.

| Format | Rule in short | Against the oracle |
|---|---|---|
| `time` | The time of `date-time` in the module `formats`, zone included | wider: second 60 in every minute |
| `duration` | RFC 3339, appendix A: weeks alone, or a date, a time or both; none left out between two units; no fractions | equal |
| `hostname` | Labels of 1 to 63 letters, digits and `-`, no `-` at an end, at most 253 characters | wider: what `xn--` stands for is not looked at, and `--` can stand anywhere inside a label |
| `ipv6` | RFC 4291, 2.2, with an `ipv4` at the end; no zone | equal |
| `uri`, `uri-reference` | The grammar of RFC 3986 | equal |
| `iri`, `iri-reference` | The same with the characters of RFC 3987 | equal |
| `uri-template` | The grammar of RFC 6570, with `'` | equal |
| `json-pointer` | RFC 6901 | equal |
| `relative-json-pointer` | A whole number without zeros before it, then `#` or a pointer | equal |
| `regex` | What `pattern` takes | other: Rust and not JavaScript |

**The border of `multipleOf`:** 30 digits in both numbers, counted without the zeros at both ends, and no limit for the powers. Up to there the answer is exact.

**A text under the format `regex`** counts as 1,000,000 steps of work: compiling 10 bytes can take 22 ms, and 7 KiB 200 ms.

## Checks before the push

`cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test -p bigjson-core --no-fail-fast`. No code of the page changes, so its checks do not run.
