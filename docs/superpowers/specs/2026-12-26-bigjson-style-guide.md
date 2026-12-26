# bigjson: how a text is written

For everybody who writes something that a user can see: a button, a tooltip, an error, a line in the terminal, a text for screen readers. It comes from the [research](2026-12-26-bigjson-language-research.md), section 4, with the owner's answers.

## Where the words are

| File in `crates/bigjson-text/` | What it has |
|---|---|
| `words.toml` | **The dictionary:** each term, what it means, and the words not to use for it. Below it the forbidden words, each with what to say in its place, and the words that only a reviewer can judge |
| `plain.txt` | Plain words that a text may use beside the terms |
| `texts/<area>.toml` | The catalogue: every text, once |
| `old.txt` | Ids of texts that were moved from the code as they were and still break a rule. Only a move adds one; a new text never |
| `old-elsewhere.txt` | The hits in the README and the log lines, with their numbers. Who mends one lowers its number or takes its line out: the test asks for it |

`cargo test -p bigjson-text-tools` holds every text to them. A failure names the message, the word, what to say in its place and the rule.

## How a text is born

1. Look for a message in the catalogue that says it already. The page, the program and the demo use the same one.
2. Write it into `texts/<area>.toml`, with its kind. Its values stand by name: `{name}` for data, `{count:record}` for a number with its unit. When a message with the forms `one` and `other` has several whole numbers, `by = "count"` names the one that chooses the form. A new unit is a line in `units.toml`.
3. Run `cargo texts` and commit the TOML file together with what it wrote. Never edit a written file by hand.
4. Show it through a door that takes a `Text`.
5. The test does not know a word? Look for a term that says the same. If there is none and it is a plain word, put it into `plain.txt` at its place, and name it with its sentence in your report: a reviewer says yes or no. A thing of the product needs a term, and the owner.

**A text that moves from the code into the catalogue is not new.** Change no word of it. If the test names it, put its id into `old.txt`, sorted. The same holds when its only fault is a word that the test does not know: a mover adds no word to `plain.txt`. Its words change later, all at once.

## The rules

What holds a rule stands behind it. **Words** is `every_text_keeps_to_the_dictionary` with the rules of `words.toml`; `each_rule_finds_its_word` tries each of them. **Outside** is the same test with the rules that `the_outside_of_a_text` tries. **Reviewer** is a person.

1. **One thing has one word:** that of the dictionary, also when it comes twice in a sentence. American spelling. *Words; for what stands under `[reviewer]`, a reviewer.*
   Good: `No record matches the filter`. Bad: `false for broken lines`.
2. **Short, plain sentences.** One idea in each, in the active form, without idioms. *Words, for words that are not plain; else a reviewer.*
   Good: `This file has 500 stages. Delete one to add another.`
3. **An error says what happened, why, and what to do,** in this order, and names the thing. *Reviewer.*
   Good: `Port {port} is in use. Choose another with --port.` Bad: `This was cancelled`.
4. **"Cannot" for what does not work;** "is not allowed to" for a missing permission. Not "could not", "failed to", "unable to", "may not". *Words.*
   Good: `The file cannot be read: {reason}`.
5. **The words of the system stand at the end, behind a colon,** as they are. *Reviewer.*
6. **A question before a loss** has a title that asks and names the thing. The text says what is lost and what stays, and is a warning, not a question. The button repeats the verb; the other one is `Cancel`. *Outside, for the `?`; else a reviewer.*
   Good: `Delete {name}?` · `This deletes the session, its filters, indexes and copies ({size}). Your files stay as they are.` · `Delete`.
7. **A button is a verb,** with its noun when it is not clear, and with `…` when a dialog follows. Never `OK` or `Yes`. *Reviewer.*
   Good: `Export…`, `Stop it and switch`. Bad: `Go on`.
8. **A notification says what is done,** in one short sentence that names the thing. *Reviewer.*
   Good: `Session {name} was saved`.
9. **Capital letters as in a sentence.** The first letter is a capital. What stands behind a colon (`reason`) or behind `·` (`part`) begins small. *Outside; for the kind `help`, and for capitals inside a text, a reviewer.*
   Good: `Reading a sample…`. Bad: `searching…`.
10. **One sentence alone has no full stop; two or more all have one.** A question ends with `?`. Buttons, titles, labels and placeholders have no full stop. Nothing has `!`; `…` is one sign. *Outside, and Words for `!` and `...`; for the kinds `help` and `reader`, a reviewer.*
    Good: `No file at {path}`. Bad: `This list is empty.`
11. **Numbers go through the catalogue:** `1,204`, `62 matches`, `1 match`, `<0.1%`. 1 KB is 1,000 bytes. A size has one decimal below 100, and none when it is 0: `3 MB`, `41.3 MB`, `310 MB`. *`numbers_are_written_as_in_the_page`; that a text has no number or plural made by hand, a reviewer. The format `3 MB` comes with package l6b; until then `3.0 MB` is written.*
    Good: `{count:record}`. Bad: `{count} records`.
12. **What the user wrote stands apart.** Names, files and paths stand bare. Words from a filter or a query stand in `"…"`. No backquotes. *Reviewer. The checker does not read what is quoted, so a word of ours is never put in quotes.*
    Good: `Unknown function "{name}"`.
13. **bigjson calls itself "bigjson" and the user "you".** Never "we", "the program", "the server" or "the user". No "please", no "sorry". *Words, for "please", "sorry", "we" and "user"; else a reviewer.*
14. **Text for screen readers has the words of the page.** A button with only an icon has the same label and tooltip. *Reviewer.*
15. **Keys have one name each:** `Ctrl`, `Shift`, `Alt`, `Enter`, `Esc`, `Space`, `Tab`, with a blank between them: `Ctrl Enter`, `Shift click`, not `Shift-click`. On a Mac `⌘`, `⇧`, `⌥`. In the terminal, `Ctrl+C`. *Reviewer.*
16. **A text is whole.** No code joins sentences or reads one to decide something: it uses the code of the error. *`no_words_stand_outside_of_the_catalogue`, for pieces with words; else a reviewer.*

## Outside of the catalogue

Log lines and the README keep to the forbidden words (`the_readme_and_the_log_have_no_forbidden_word`), but may use words that are not plain. The commands of `xtask`, the words of the system and of clap, and the syntax of the two languages are free.
