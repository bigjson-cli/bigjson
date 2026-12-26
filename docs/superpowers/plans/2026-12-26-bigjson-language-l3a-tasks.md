# bigjson language, package l3a: task list

**Package:** "Packages l3a, …: Moving" of `2026-12-26-bigjson-language-packages.md`, what it says for l3a. Branch `claude/lang-l3a-languages`.

**Goal:** every error and hint of the filter language and the query language comes from the catalogue (`filters.toml`, `queries.toml`), with the same words. No user sees a difference.

## Decisions

- **Before the first change**, a program outside of the repository prints every error of both languages for a corpus and a million random texts, through the public functions of the core. It runs again at the end; the two outputs are compared.
- **The type first, then the words.** `ConditionError::message` and `QueryError::message` become a `Text` in one commit of its own, where the words are still made as before and cross into a `Text` with `Text::data`. The tests change only where the type forces them. After that each file is moved with its two commits, and its `Text::data` goes.
- **A hint** is no message of its own: the two `hint` functions give the known word, and each error that can have one is two messages (three for an unknown name).
- **Syntax is data** (`is not`, the signatures, the names of fields). The pieces that `chain/text.rs` writes are syntax and get `not a text`.
- **`pattern.rs` is not a file of this package.** Its words cross into a `Text` with `Text::data` until l3c moves them.
- **Both languages have their own message** where the words are the same: their codes differ.

## Tasks

- [ ] The type: `message` of the two errors is a `Text`
- [ ] `cond/lexer.rs`: move, then tests
- [ ] `cond/parser.rs`: move, then tests
- [ ] `cond/chain.rs`, `cond/chain/text.rs`: move, then tests
- [ ] `cond/columns.rs`: move, then tests
- [ ] `query/lexer.rs`: move, then tests
- [ ] `query/parser.rs`, `query/hint.rs`: move, then tests
- [ ] `query.rs`, `query/columns.rs`, `query/analysis/first.rs`: move, then tests
- [ ] `record.rs`: mark what is no text
- [ ] The proof, `moved.mjs`, merge of `main`, all checks, one push
