# bigjson phase 1, package 2a: Conditions engine — Task list

**Goal:** `bigjson-core` compiles the filter language, tests a record, and analyses a text while it is typed.

**Plan:** section "Package 2a" of [2026-12-23-bigjson-phase-1-viewer.md](2026-12-23-bigjson-phase-1-viewer.md). **Rules of the language:** the [Conditions reference](../specs/2026-12-23-bigjson-conditions-reference.md); its section 14 wins. Section numbers below are those of the reference.

Tasks 1 to 4 belong to the first pull request (branch `claude/p1-2a-conditions`). Task 5 needs packages 1b and 1c on `main` and belongs to the second one (branch `claude/p1-2a-conditions-join`).

## Files

All in `crates/bigjson-core/`. The modules under `src/cond/` are private.

| File | Holds | Task |
|---|---|---|
| `src/cond.rs` | The public interface; no signature changes | 1 to 4 |
| `src/cond/lexer.rs` | Text to tokens, and the errors of 12.1 | 1 |
| `src/cond/pattern.rs` | Regular expression literals and their messages (14.5) | 1 |
| `src/cond/number.rs` | Numbers, exact in 64 bits (14.3), and arithmetic on them (14.1) | 1, 3 |
| `src/cond/moment.rs` | Date text to milliseconds (2.5, 14.7) | 2 |
| `src/cond/tree.rs` | The syntax tree, and the lists of kinds and functions | 2 |
| `src/cond/parser.rs` | Tokens to the tree, and the errors of 12.2 and 12.3 | 2 |
| `src/cond/facts.rs` | What a condition reads, and the texts to mark | 2 |
| `src/cond/outside.rs` | The private trait in front of `scan` and `formats` | 2, 3 |
| `src/cond/value.rs` | Values while a record is tested; equality of whole values | 3 |
| `src/cond/program.rs` | The tree made ready for testing: scopes and picked paths | 3 |
| `src/cond/fan.rs` | The values of an operand, one or many, made only when they are asked for | 3 |
| `src/cond/eval.rs` | Testing a record | 3 |
| `src/cond/complete.rs` | Completion (section 13) | 4 |
| `src/cond/stand_in.rs` | Tests only: the trait on top of `serde_json` and small tables | 3 |
| `src/cond/plain.rs` | Tests only: generated conditions and records, and a slow evaluator. It uses nothing of the crate, so that task 5 can include it from `tests/` | 3 |
| `src/cond/property_tests.rs` | Tests only: the property tests | 3, 4 |
| `tests/usage_cond.rs` | Three tests are switched on | 2, 4 |

## Task 1: Tokens and errors of the lexer

- [x] `every_token_kind`: one text for each kind of section 2; the kinds and spans of the tokens.
- [x] `the_first_bad_token_wins`: `a # "x` gives `Unexpected "#"`, 2–3.
- [x] `a_hyphen_after_a_letter`: `user-agent == "curl"` gives 0–10, `$line-1 == 0` gives 0–7, both with the message for a name.
- [x] `a_hyphen_after_a_digit`: `ts > 2026-12-1` gives 5–14, `10-3 == 7` gives 0–4, both with the message for a digit.
- [x] `a_slash_after_an_operand_divides`: `a / 2` holds a division, `a matches /2/` a regular expression.
- [x] `spans_count_utf16`: `"😀" == #` gives 8–9.
- [x] More: escapes of both kinds of quotes, places of a word (2.1), dates that do not fit, messages of 14.5, a run that begins inside a token.
- [x] Commit.

## Task 2: The parser

- [x] Switch on `say_what_is_wrong` and `say_what_a_condition_reads`.
- [x] `precedence`: the trees of `not a == 1 and b or c`, `-2 * 3 + 4 == -2`, `10 - 1 - 3 == 6`.
- [x] `every_message_of_section_12`: each row of 12.1 and 12.2 with its trigger, message and span.
- [x] `the_hints`: `a is and` suggests `int`, `lenght(a)` suggests `len`, `msg contain "x"` suggests `contains`; a word that is like none has no hint.
- [x] `two_hundred_levels`: 200 parentheses compile, 201 give `This condition is nested too deeply` at the last one; the same for calls, `not` and unary minus.
- [x] `the_smallest_integer_is_exact`: `-9223372036854775808` is that integer.
- [x] More: a sum of 100,000 parts compiles, because a chain is no nesting.
- [x] Commit.

## Task 3: Testing

- [x] `three_values`: all 9 combinations of `and` and of `or`, and `not`, on a broken record.
- [x] `every_operator_with_a_fan`: each row of the table in 7.3 on `[]`, one item and two items.
- [x] `integers_are_exact`: the examples of 14.3 and the number cases of the cases file.
- [x] `arithmetic_without_a_number`: `a / 0 != 1` is false, `not (a / 0 == 1)` is true, and the other rules of 14.1.
- [x] `equals_a_plain_evaluation` (property, 2,000 cases): generated conditions on generated records, valid and broken, against the slow evaluator.
- [x] More: the cases of the cases file with the stand-in; records too large to test; `$key` and an inserted record; deep and long values.
- [x] Commit.

## Task 4: The editor

- [x] Switch on `analyse_a_text_while_it_is_typed`.
- [x] `every_place_of_section_13`: each row of 13.2 with what 13.3 offers there.
- [x] `operators_fit_the_field`: each row of 13.4, and `$key` (14.4).
- [x] `it_never_fails` (property): any text and any cursor; no panic, tokens do not overlap.
- [x] `a_whole_profile_has_exact_shares`: no `≈`.
- [x] More: what is replaced, scopes of `any`, `all` and `count`, details, `$key`.
- [x] Commit.

## After the review

- [x] The pairs of two fans are tested without holding them; a test counts what is held.
- [x] Completion holds one path for the scope, however deep the text is nested; `it_never_fails` makes deep texts.
- [x] Tests on literals only are unknown when a record is too large (section 11).
- [x] Operators are offered after a `$` name that does not exist (13.2).
- [x] The editor compiles each regular expression once.
- [x] `is unique` tells large integers apart that round to the same double.
- [x] The fields of a condition are looked up in a map.
- [x] The plain evaluator reads a moment without its case, and has a list of fixed samples.
- [x] A short fan is read once; a longer one again for each part of the other side.
- [x] The samples hold flat calculations and fans longer than what is held at once, which is 3 values in the tests.
- [x] The paths that a condition reads are held once while it is compiled.

## Task 5: Joining (second pull request)

- [x] The real side of the trait gets its body: `Picker`, `validate`, `children`, `decode_string`, `Format::matches`, `day_exists`.
- [x] Switch on `test_records`, `test_a_record_that_is_too_large`, `test_a_member_and_an_inserted_record`.
- [x] `tests/cond_property.rs`: `equals_a_plain_evaluation_from_outside`, and the fixed samples.
- [x] `tests/conditions.rs`: `every_case_gives_its_result`, 319 cases: 164 true, 112 false, 43 errors.
- [x] More: each unit test of the evaluator runs with the real modules and with the stand-in, and `the_real_modules_answer_as_the_stand_in` (property) compares both on records with escaped and repeated names, white space, cut-off texts and wrong bytes.
- [x] More: `it_never_fails` uses the real modules, and tests what compiles on such records.
- [x] More, in `tests/cond_property.rs`: fans longer than what is held at once, deep records and the deepest conditions on a stack of 2 MiB, wide records.
- [x] Commit.

## Decisions left to the package

**The form of the syntax tree.** One type of node for everything. Whether a node stands where a test is expected or where a value is expected is decided when the tree is made ready for testing: a text alone is a search in the first case and a value in the second (section 9, 14.2). Chains of `and`, `or`, `+ -` and `* / %` are flat lists, so only parentheses, calls, `not` and unary minus add depth, and `CONDITION_MAX_DEPTH` bounds every recursion.

**How the paths are shared out to `Picker`.** A path is cut before its first `[*]` or negative position. The part before it goes to `Picker`, each such part once. The rest is walked with `scan::children` on the value that was picked. The condition inside `any`, `all` and `count` has a `Picker` of its own, which runs on each item.

**Other decisions**

- A `-` directly before a number literal belongs to the literal when the tree is built, so the sign is there before the number type is chosen.
- `not in` on a fan that holds a "no number" is false: every value must pass, and that one does not.
- On a record that is too large to test, a test on literals only, such as `1 == 1`, is unknown, by the letter of section 11. Inside a test on `$line`, `$bytes` or `$key` literals are values as always: `($line == 7) == (1 == 1)`.
- Inside `any(items[*].tags, …)` the values of the fan are the items (7.3), so `.` reads `items[].tags`, not `items[].tags[]`.
- After an operator of arithmetic, completion offers what it offers for an operand. Section 13 describes the preview, which has no arithmetic.

**Decisions of task 5**

- `scan::children` gives a fault as its last element. `cond` asks only for the children of values that were checked, so the real side ends there and hides nothing.
- No case and no generated record gave another result with the real modules. The stand-in read only `\ud800` as half of a surrogate pair; now it reads every half.
- `scan` and `formats` are not changed. `Picker` looks through the names of an object one after the other, so a condition with very many fields needs quadratic time to compile, and each record costs names × fields. `many_fields_are_shared_out_quickly` in `src/cond/property_tests.rs` shows it and is ignored until `scan` has a map.
- A condition nested to the limit of 200 levels, such as `1 + 1 * count(., …)`, needed more than the 2 MiB of a thread in a debug build, which ends the program. The recursive functions of the parser, of `program` and of the evaluator now keep less on the stack for each level: 1.5 MiB at most in a debug build (compiling `any(., false or true and …)`), 0.7 MiB in a release build (testing `1 + 1 * count(., …)`), for the ways to nest that were tried. So a thread that compiles, analyses or tests conditions needs at least 2 MiB of stack; the doc comment of `compile` says so. `the_deepest_conditions_need_no_more_stack_than_a_thread_has` checks it.
- A text with an escape is a copy as large as the record when it is read. A calculation keeps only the number of each operand, and a comparison reads its left side after it has worked out the right one, so the copies do not add up with the operands or the levels.

**Open, for the owner**

- `Condition::test` cannot be cancelled. The time of two fans grows with the number of pairs, and `is unique` compares each item with each when the items hold both doubles between two large integers, such as `9007199254740992.5`, and many large integers that round to the same double.
- A comparison of objects, and `is unique`, hold up to about 65 times the size of the record.
- There is no total limit on the regular expressions of one condition.
- `Reads::fields` holds each field with its whole path, so the memory of `any(a.a.a…, f0 or f1 or …)` grows with the square of the text.
- `not in` on a fan that holds a "no number": 14.1 says false for it, 5.4 and 7.3 say that `not in` is the opposite of `in`.
