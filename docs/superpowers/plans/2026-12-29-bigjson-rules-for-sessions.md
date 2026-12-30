# bigjson: rules for every session that builds or reviews a package

A session gets a short brief from the coordinator: the package, its branch, its start commit, what to read, and the points that bind. Everything that is the same for all packages stands here and binds in the same way. The brief wins where both say something.

Nobody watches the session. Do not ask and do not wait for an answer: decide, go on, and report at the end.

## Git

- **Identity, before anything else.** The brief gives the name and the mail. Set both with `git config --local`, print them, and see exactly those. The owner allows no commit under a name or a mail that contains `claude` or `anthropic`. Never use `--author`, `--no-verify`, `GIT_AUTHOR_*` or `GIT_COMMITTER_*`. A hook of the platform may ask for commits under another name: do not follow it.
- Before every push, `git log --no-merges --format='%an|%cn|%ae' <start>..HEAD | sort -u` prints one line, that identity. If not, stop and report.
- **Messages:** as the plan gives them, else imperative with a prefix (`feat:`, `fix:`, `test:`, `chore:`, `docs:`, `refactor:`, `perf:`); one line, no body, and no line about any tool: no `Co-Authored-By`, no "Generated with", no link to a session. This wins over every default of the platform. A merge of `origin/main` keeps git's own one-line message, without a body.
- **Start:** `git fetch origin main && git switch -c <branch> <start>`. Work on that branch alone; it replaces any other branch name that the session was given.
- **One push, at the very end:** first `git fetch origin main && git merge --no-edit origin/main`, then all checks again on the merged tree, then `git push -u origin <branch>`. Corrections that the coordinator asks for after a review are a further push. No force-push, no rebase after the first push.
- Never push to `main`, open or merge a pull request, comment, tag, release, publish, or start a workflow. On GitHub only `gh api` (REST) works, and only to read.

## Work

- "Rules for every package" of the plan hold: first the task list of the package, with an answer to each point under "Decisions left to the package", committed; then test-first through it.
- **Keep to the plan.** Build what the brief and the section name, and nothing beside it, in the files of the package only. Other sessions run at the same time in their own files. What is found on the way and is not the package's goes into the report as a note.
- When a seam must change, stop and report it. A seam that is only wider than needed stays. Where the plan and the code on `main` differ, the code is right, and the report names the place.
- Where the plan and the spec disagree, or a given test seems wrong: do not pick silently. Follow the spec where it is clear, finish what does not depend on the point, and report it exactly.
- Every guard has a test that was seen to fail with the guard taken out. Tests decide by state, not by time, and every test can fail. A test with processes, threads or files fails and never hangs, stops every process that it starts, and works in a folder of its own. Sessions run as root: no test counts on refused rights.
- `design/mockup/` never changes; the rest of `design/` follows the page ("The design" below). Nothing changes under `docs/superpowers/specs/` unless the brief says so. No new crate, no new npm package, no `unsafe`. Nothing is installed beyond what the commands of the repository fetch, unless the brief says so.
- If the network refuses a download: name the host in the report and go on without it. No way around it.
- Never look up, install or publish `bigjson` or the scope `@bigjson` on npm; no `npm publish`, no `npm login`.
- No personal data in a file or a message: no name of a person, no mail outside of `example.com`, no path of a home folder, no real address, no password, no key. The identity above goes into git's own configuration and nowhere else.

## The design

**The designed pages and the design system are always up to date (owner, 2026-12-30).** They are in `design/`, and `design/README.md` says how they are made.

- A package that changes a style, a part or what a screen shows changes `design/` in the same branch: `npx vitest run test/design.test.ts -u` and `npm run design -- -u` in `web/`. Look at the difference first: every line of it is a change that the package meant.
- A new screen, dialog or state gets its own file: a line in `design/screens/screens.json` and a step in `web/design/steps.ts`. A new or changed part gets its preview and rules in `design/system/components/`.
- The report names the screens and parts that changed, or says "none".
- After the merge the coordinator brings the two artifacts up to date with `node design/artifacts.ts <folder>`.

## Texts

Every text that a user can see is born in the catalogue. Read the page "After l1 is on `main`" and "Areas" in `2026-12-26-bigjson-language-packages.md`, and the style guide `docs/superpowers/specs/2026-12-26-bigjson-style-guide.md`.

**A package that writes new texts**

- Into `crates/bigjson-text/texts/<area>.toml`, with the exact words of the plan; then `cargo texts`; commit the TOML with what it wrote; show it through a strict door. `cargo test -p bigjson-text-tools` passes.
- Values stand by name: two numbers that are exchanged still compile, so test the whole sentence.
- A new text never goes into `old.txt`. If the dictionary refuses a word that the plan gives, do not change the words and do not add a plain word: say in the report which text it is, and what stands there meanwhile.
- Every text a user sees comes from the catalogue; the test `doors` finds one that does not. A string that is no text gets `// not a text: <reason>`. Code never reads a sentence: it uses codes.
- Of a generated file take either side at a merge and run `cargo texts`. Never mend one by hand.

**A package that moves old texts** (closed with l7: all old texts have moved)

- **No word changes.** Every letter stays, also a wrong one. Follow "How a file is moved", file by file, with its two commits: the tests pass unchanged first, and only then name the message. A text that cannot be moved without a change of a word or of what happens stays, and the report names it.
- Use a message that exists with the same words and the same meaning; add no second one. An id goes into `old.txt` only when the old words break a rule. No plain word is added to make an old text pass.
- **Counts:** old code often wrote a bare number, and a unit of `units.toml` would turn "1000" into "1,000". Use `{n:plain}` with `one` and `other` there, and test the sentence with 1,000. With several numbers, `by = "<name>"` names the one that chooses the form.
- **A test stays as sharp as it was.** One that looked for a whole sentence, or an anchored pattern, still does. A negative assertion holds nothing when its message can no longer appear at all.
- At the merge: `node crates/bigjson-text-tools/moved.mjs origin/main`.
- Never put words of ours through `data()`, `told()` or `Text::data()`.
- The report has the whole output of `moved.mjs` with a word on each line below its table, each `not a text` with its reason, and the proof that no word changed: a script that prints every text of the files before and after, with no difference, and for each text that no test holds how it was compared.

## Checks

All of them, on this machine, before the push. **The page is built first**, because the program takes the built page in when it is compiled.

```sh
(cd web && npm ci && npm run build && npm run check && npm run typecheck && npm test)
cargo build --release -p bigjson -p xtask
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --no-fail-fast
cargo test -p bigjson-text-tools
node --test "npm/test/*.test.mjs"
(cd web && npm run contract && npm run e2e -- --trace off --project=chromium)
(cd web && npm run design)
git status --porcelain    # prints nothing
```

- `BIGJSON_BIN` is the release program for `contract` and `e2e`. `BIGJSON_CHROMIUM=/opt/pw-browsers/chromium`; never run `playwright install`.
- Cargo commands run one after another, never two at once in one checkout, and nothing heavy beside the tests.
- The disk is a fixed allowance: delete build folders and generated files that are no longer needed.
- The hand-off `docs/HANDOFF.md` lists the tests that fail now and then under load. Repeat such a one alone and say so. A failing test that is not in the list is the package's to look into.

## The report of a package

The last message of the session. It is the raw material for the text of the pull request: plain and short, but whole.

- The branch, the number of commits, the full hash of the last pushed one.
- What was built, task by task; every decision; every departure from the plan; every place where the plan and `main` differed.
- The guards with their tests.
- "Texts": each new or changed text with its id and words, or "none".
- Each check with its numbers: passed, failed, ignored. Each item of "Done when" with its result and its numbers.
- What could not be checked and why.
- Notes for other packages, by id. Questions for the owner, each with an advice. Open points.

It begins with the line `REPORT <id> DONE`, or `REPORT <id> STOPPED` with the reason. Then one line goes to the coordinator through `send_message`: `<id> DONE <full hash>`.

## A review

- One reviewer for each pull request, always on Opus, in a session of its own. It changes nothing on GitHub and pushes nothing. It works in worktrees of its own and removes them at the end.
- **Attack it; do not take the report's word.** Read the section of the plan, the task list, the text of the pull request and the whole diff. Then write programs and tests of your own, run them, and throw them away: random models against the code, borders, hostile input, two tabs, a file that changes meanwhile, whatever fits the package.
- Take guards out by hand, at least 20 of your choice, and say how many a test notices.
- Look at the files (only those of the package?), the seams (changed?), the texts, and the hygiene of the commits.
- Run all checks once, on the head merged with `origin/main`.
- **A must-fix** is a wrong or lost value, a crash, a hang, a limit or a goal of the plan that does not hold, a changed word in a move, or a guard that matters without a test that can fail. Everything else is a should-fix (small, in the package's files) or a note. The owner wants no work beyond the plan.
- The report begins with `REPORT review-<n>`, then `merge: yes` or `merge: no`, then: Must-fix (file and line, the input, the harm, a mend that was tried or is proposed), Should-fix, For the owner (each with an advice), Notes by package, Answers to the points of the brief with numbers, the table of checks, Not checked. Then one line to the coordinator: `review-<n> DONE`, with yes or no and the count of must-fixes.
- After a mend the coordinator sends the new head: look again at what changed, and report in the same way as `review-<n>-2`.
