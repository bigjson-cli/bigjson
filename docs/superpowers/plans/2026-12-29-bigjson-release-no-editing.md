# rel-hide: no editing in the page until it can save

The first release comes before phase 3 is whole: the server cannot save yet. So the page of the program shows nothing of editing. Viewer, filter, sessions, indexes, stages and exports stay as they are.

## Decisions

- **The switch** is one constant, `EDITING_OFFERED` in `crates/bigjson/src/server.rs`, `false`. It goes when the last package of phase 3 is merged. `BIGJSON_EDITING=yes` switches editing on in one run; no other value does.
- **The server says it** in the answer to `hello`, field `editing`. The demo server says `true`.
- **The page asks** `Session.canEdit`: editing is offered and not `--read-only`. Before `hello` it is `false`.
- **Requests are not refused.** No page sends them.
- **No new guard for what only pending changes lead to** (the questions on close and reload, "leave the page?", the banner after a save): without editing no page makes a change, and pending changes are not kept from one run to the next.
- **`keys.spec.ts`** lists every key, those of editing too, so it starts its program with the variable.

## Tasks

- [x] 1. `hello.editing`: Rust, `cargo protocol-types`, demo server; unit test of the switch.
- [x] 2. `Session.canEdit`, with a test of its four cases.
- [x] 3. The page asks `canEdit`; a page test through menus, dialogs, keys and help, also with editing on, so that it is known to find what it looks for.
- [x] 4. End-to-end test against the program without the variable.
- [x] 5. Texts: both READMEs, the descriptions, `--help`.
- [x] 6. Take each guard out once, see a test fail. All checks, push once, report.
