# bigjson language, package l2: task list

**Package:** "Package l2: The dictionary" of `2026-12-26-bigjson-language-packages.md`. Branch `claude/lang-l2-dictionary`.

**Goal:** the dictionary, the forbidden words, the plain words and the style guide are in the repository, and a test holds every new text to them. No text of the product changes.

Work is test-first where the plan does not bring the code. The files of the plan come with their tests; each rule and each test is seen to fail with its guard broken by hand. Tests marked "added" are not in the plan.

Before each commit that touches Rust: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test -p bigjson-text-tools`. Before the push: all checks, the page first.

## Decisions

- **The meaning of a term** where the research has two: "copy" and "delete" each stand twice, with the kind behind the second, as the plan has them. "kind" has only the meaning of the schema check; for a file, "format" is the word. The other meanings are those of the plan.
- **Each check is a function over texts that it is given,** and the test calls it twice: with the files of the repository, and with a small catalogue or list that breaks the rule. So the failure stays tested. `Words::load` reads the two files, `Words::of` takes them as text.
- **The words of a unit are checked too.** `{count:member}` shows "members", and the reader of a message sees only a place. The id is `units.<name>`.
- **A failure says** the message, the word, what to say in its place and the rule. A word that is not known and stands in the column `not` leads to its term. A fault of style shows the text.
- **Every hit counts,** not the first of each rule: else a second "condition" in one line of the README is not seen.
- **The README is read by sentences,** not by lines, because it breaks its lines anywhere: "takes it / out".
- **A hyphen inside a word begins no option.** The pattern for code took the end of "non-member" for an option. The parts of such a word are checked one by one.
- **A sentence can begin with a quotation mark or an option,** and a reason with a word in capitals: `JSON has no comments`.
- **The rule `take-out` reads only the thing between the two words.** "Records that take too much work are left out" is right.
- **Which words are plain** is not decided here. The list is that of the plan. The report proposes removals.

## Task 1: the files and the checker

Files: `crates/bigjson-text/{words.toml,plain.txt,old.txt,old-elsewhere.txt}`, `crates/bigjson-text-tools/tests/words.rs`, `crates/bigjson-text-tools/tests/support/words.rs`.

- [x] `every_text_keeps_to_the_dictionary`: the catalogue passes; a message with "Cancelled" fails with the id, the word, the rule and what to say; one with a word that nobody knows fails with `is not known`; one with "directory" is told to say "folder"; a unit "members" fails
- [x] `the_plain_words_are_sorted_and_not_forbidden`: the list passes; a word twice; two in the wrong order; "colour" in the list
- [x] `an_old_text_is_a_text`: the list passes; an id that is gone and an id of a text that breaks no rule are named; so is a list that is not sorted
- [x] `the_readme_and_the_log_have_no_forbidden_word`: passes with `old-elsewhere.txt`; one more "condition", in a line of its own and in a line that has one; one more `could not` in a `warn!`; words on two lines
- [x] `each_word_not_to_use_is_held`: the column `not` passes; a word of it in the plain words, with no rule and no reason, is named with its term
- [x] `each_rule_finds_its_word`: one sentence for each of the 29 rules, and no rule without a sentence; those that must pass: `Cancel` as an `action`, "standard input" in `terminal`, "drop a file", "a list of patterns" in `schema`, "take too much work are left out"
- [x] `the_outside_of_a_text`: one sentence with and without a full stop, two sentences, a question without `?`, a `reason` with a capital, `{name} was deleted. bigjson still shows what it had open.`, `{name} exists. Replace it?`, a `part` with a capital
- [x] `quoted_words_are_not_ours`: `Use $line, $bytes`, `--from-pipe`, `"matches"`, `a.jsonl`, `#/minLength`, `Use Object.entries(r)`; "non-member" is ours
- [x] `a_rule_is_not_against_itself`: what `say` of each rule proposes passes all rules
- [x] Commit `feat: hold texts to one dictionary`

## Task 2: the style guide

File: `docs/superpowers/specs/2026-12-26-bigjson-style-guide.md`.

- [x] Section 4 of the research with the owner's answers, at most two pages; how a text is born; where the dictionary is; for each rule the test that holds it, or "a reviewer"
- [x] Commit `docs: say how a text of bigjson is written`

## At the end

- [x] Each of the 29 rules and each rule of style taken out by hand: a test fails
- [x] `origin/main` merged; messages of the movers that break a rule go into `old.txt`
- [x] All checks on the merged tree, then the one push

## After the first review

- [x] The failure of `every_text_keeps_to_the_dictionary` says what to do with a text that was moved: change no word, put its id into `old.txt`. The style guide has the same as a step
- [x] `old-elsewhere.txt` only shrinks: `the_readme_and_the_log_have_no_forbidden_word` fails when a number is higher than what is found, and when a line has no hit
