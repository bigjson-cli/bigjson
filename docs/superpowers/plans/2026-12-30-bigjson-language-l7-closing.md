# Language package l7: closing, there is no old door any more

**Branch:** `claude/lang-l7-close`, from `bf77af0b54ee2f6556d44c3ecb716cc62ab6ed89` (the head of
`claude/simple`, which holds l6a, l6b and l6d). It goes to `main` together with the simple view.
The plan is `2026-12-26-bigjson-language-packages.md`, "Package l7".

## Uses at the start

Counted with `grep` over the source, the tests in the files among them.

| Door | Uses |
|---|---|
| `Failure::new` | 10, of them 9 in tests |
| `Failure::said` | 105 |
| `complain` | 5 calls and 5 as a value |
| `say_problem` | 5 |
| `new Refusal` | 91 |
| `new QueryError` (two classes of the demo) | 15 |
| `new RequestError` | 23 |
| `h`, `toast`, `openDialog`, `openMenu`, `openPopover` of `dom.ts` and `layers.ts`, imported in `web/src` | by `doors.ts` and `layers.ts` alone |
| `doors.ts` | 36 imports |
| `Text::data` in Rust | 11, about half of them in tests |
| `data(` in the page | 192 |
| `told(` in the page | 28 |
| messages | 1,370: 14 are named nowhere, 37 pairs or threes have the same words and kind |

## Decisions left to the package

- **The one way to build a `Failure` is `Failure::said`; `new` goes.** The plan says both that
  `said` goes and that who builds one uses `said`. The packages beside this one write `said`.
  In the same way `say_problem` stays and `complain` goes.
- **`say_problem` shows every sign that turns the direction as `U+FFFD`,** as `complain` did: that is
  what users see today of a file name with such a sign. The question at the end of the program is
  the only text with names set apart, and it takes those signs out itself, as today.
- **The message inside of a `Failure` is a `Text`,** so that it can go on through a strict door
  without being made into data.
- **What makes a door is named line by line** in the test, with the reason. A line that is not there
  any more, or that stands twice, fails. This takes the places of `MAKERS` and `not-moved.txt`.
- **A message is used when code names it.** Tests do not count.
- **Two messages with the same words** become one when they say the same thing. They stay two, in the
  short list, when one is a piece of another sentence, when two languages or crates each have their
  own, or when the words only happen to be the same.
- **`indexes.not_in_a_session` stays.** The program answers both cases of "no session" before it, so its
  arm there went. The page shows it: `ContainerIndexes.refused` is `session` then.
- **Parts of a line that are texts** (`1,204 matches · 3.2%`) go through `joined`, which takes texts
  and one of three signs, and not through `data`.
- **`sidebar.open_missing` stays beside `common.open`,** and `sidebar.kind_and_state` stands in `LATER`:
  `sidebar.toml` is in the hands of l6b. `banners.start_again` and `export_dialog` "Where " are still
  sentences that go on in an element; `around` of `dom.ts` can make them whole.
- **Maps in `docs/spec/`:** ids and names that this package changes are corrected. `check.mjs` has 122
  errors at the start, from the simple view. They are not of this package, and no lock of a function
  that was out of date before is written.

## Tasks

- [x] 1. The doors of the page are strict in place; then `doors.ts` goes
- [x] 2. `Refusal` and both `QueryError` take a `Text`
- [x] 3. `Failure`, `say_problem`, `Refused` and the notices take a `Text`; the fields are private
- [x] 4. `data()` and `told()` where a text is there already; the places that were noted
- [x] 5. Messages that nobody uses, messages that say the same, sentences in pieces
- [x] 6. The four tests; `not-moved.txt`, `cargo not-moved` and `MAKERS` go. Each is seen to fail
- [x] 7. Maps, merge, all checks, the output of the program before and after
