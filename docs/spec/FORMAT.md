# Feature documentation: the format

Every fact comes from the code at the commit in the line `release`. A fact that is not in the code is left out. Texts of the product are copied exactly, with their placeholders, from `crates/bigjson-text/texts/`. Everything else is short, plain English.

- One fact per line. No prose, dates, notes about reviews, open questions, or line numbers of code.
- No personal data, no path of a home folder, no key.
- Whoever wrote a file does not approve it.

## Files

| Path | What |
|---|---|
| `docs/spec/<feature>/map.md` | the map of a feature: the source of everything below |
| `docs/spec/<feature>/map.lock` | a fingerprint of the body of each function that the map names; written by a tool |
| `docs/spec/skill/` | `SKILL.md` and `lookup.mjs`: answers from the maps |
| `docs/spec/tools/` | the checkers, their tests, and the script that builds the flow page |
| `docs/flows/<flow>.json` | one flow, by hand |
| `docs/flows/pictures/` | the pictures of the flows, from made-up data |
| `docs/flows/<flow>.lock` | what each picture can show, as it was when somebody looked at it; written by a tool |
| `docs/flows/index.html` | the flow page, built by a script and never by hand |

## Map

The first lines are `# map: <feature>` and `release bigjson=<full commit>`. Then the sections, each `## <name>`, in this order. A section without a line is left out. Fields stand between ` | `, items inside of a field between `; `.

| Section | One line |
|---|---|
| about | `<id> \| <what it is, where it is on the screen, option of the command line>` |
| options | `<--option> \| <what it changes here>` |
| objects | `<other object> \| <how it relates>` |
| collections | `<name used in this map>=<file or folder on the disk, with <placeholders>>` |
| statuses | `<code> "<label>" open` or `closed` |
| kinds | `<code> "<label>" \| <what decides it>`; the code is a name of the code: a variant of an enum as it travels, or a field |
| terms | `"<word on the screen>" \| <name in the code> \| <meaning>` |
| codes | `<error code> \| "<message>" \| text <area>.<id>`; a reason that stands inside of another message (`{reason:text}`) has its own line, under the code of the message around it |
| transitions | blocks, see below |
| actions | the same block with the id `A-<n>`: writes that keep the status, and reads that can be refused. The head has the statuses in which it can be done and no arrow: `### A-1 free,open "Rename…"`, or `### A-3 none "…"` when it needs no session |
| rules | `R-<n> \| <rule> \| fn <functions>`, and `\| at <ids>` when it matters for steps: `at T-5; T-7; A-6` |
| effects | `E-<n> \| <trigger> \| <effect, and on which other feature> \| fn <functions>`, and `\| at <ids>` as for a rule |
| fields | `<collection or type>.<field> \| <type> \| <meaning>`; a field has the name under which it is written: serde's, `usedAt` |
| events | `<event of the protocol> \| "<a message of the catalogue that the page shows>"` or `nothing` `\| <when it is sent>` |

bigjson has no accounts, roles, permissions, web addresses for actions, or database. In their places stand:

- **who may:** whoever has the link may do everything, so `perm:` is `any`.
- **address:** the name of the request, such as `session.rename`.
- **tables:** the files of bigjson on the disk, in `collections`; and the answers of requests.
- **a status without a label** on the screen has `-` in place of `"<label>"`. A code with several messages has one line for each. `open` is a status from which a transition leads on, `closed` one from which none does.

### A transition

```
### T-2 free>open "Open"
actor: person
api: session.open
perm: any
who: any tab
screen: the list of sessions; the menu of a session
fn: session::switch::open; saved_sessions::SavedSessions::open
read: session.list [id, name, state]
look: the word behind the name in the list of sessions
g1 * not_found | the session is still there | SessionInfo.id | text sessions.no_such_session | fn saved_sessions::SavedSessions::session_folder
g2 …
w: session.usedAt=<now>
ev: session.updated
fx: closes the files that were open (files)
```

This shows the form; the map of sessions has the facts.

- The head is `### T-<n> <from>><to> "<button or menu item>"`. A status that begins from nothing is `none>…`, and one that ends is `…>none`. Several beginnings are several blocks, unless every line is the same: then `free,damaged>none`.
- `actor:` `person`, `command line`, or `system`. A block of the system has `when: <trigger>` in place of `api:`, and no label. A block of the command line has its option as address: `api: --session`.
- `perm:` `any`. If an option forbids a step, `not --<option>` stands here; there is none now.
- `fn:` where the request comes in, then the function that does it.
- `read:` a request whose answer shows what the guards ask, with the fields in `[ ]`. `look:` where a person sees the same thing. One of the two is enough.
- **Guards** `g1` … `gn` stand in the order in which the server checks them: the first that fails is the message that the user sees. One line is: `g<n> <* or kinds> <error code> | <what must be true> | <data it looks at> | text <area>.<id> | fn <function that decides>`. When the page shows other words than the server, `page <area>.<id>` stands behind `text`. Several messages of one guard are several ids, separated by `; `, behind `text` and behind `page`. A check that only the page makes has the word `page` where the error code stands; a refusal on the command line has `cli` there: the program ends with the message. A guard whose failure tells nothing has `text -`, which only `page` and `cli` can have.
- The error code of a guard is that of its text, unless a function in its `fn` has the other variant in its body (`ErrorCode::BadRequest`).
- A question ("Stop it and switch") is a guard too: what must be true is "nothing runs, or the user has said yes". `text` is the sentence of the server and `page` the title of the dialog.
- `w:` what is written, `ev:` the events, `fx:` what happens in other features, with the feature in `( )`. A line that has nothing is left out.
- The transitions of the system are there too, and so are cancel, undo and failure in the middle.

### Names of functions

- Rust: the path of the module below `crates/bigjson/src/`, then the type if there is one, then the name: `saved_sessions::names::checked_name`, `saved_sessions::SavedSessions::rename`. For the core crate `core::` stands in front.
- The page: the path of the file below `web/src/`, `#`, and the name: `sessionspanel#tellRefusal`; for a method `<file>#<Class>.<name>`.
- A private method of the page is written with its sign: `session#Session.#sendView`. A function inside of another one has no name of its own: the outer one is named. A Rust method has the module of the file in which it stands: `files::switch::Files::switch_to`.
- A name is one function and no more. If the code has two of that name in one place, the checker says so.

## Flow

`docs/flows/<flow>.json`:

```
{
  "id": "session", "name": "Life of a session", "root": "start",
  "nodes": [{ "id": "free", "name": "Free", "types": ["session"], "actor": "person",
              "status": "session:free", "detail": "In the list, not open anywhere",
              "transitions": ["sessions:T-2"], "picture": "session-free.png" }],
  "edges": [{ "from": "free", "to": "open", "label": "Open" }],
  "not_shown": [{ "value": "session:<status>", "reason": "other flow" }]
}
```

- `transitions` are the blocks of the map that a person or the system can run at this node, written as `<feature>:<id>`. Statuses, labels, who, guards and effects are taken from there by the script and never written a second time.
- Every status is a node of its own, and every case a branch of its own with a label. No "or", no "maybe".
- A decision is a node with `"decision": true`, and has at least two branches, each with a label.
- `types` are features: `session`, `file`, `index`, `filter`, `export`. The page filters by them.
- `picture` is a file of that very state, or `"no_shot": "<reason>"` stands there.
- `not_shown` names each status of the features of this flow that has no node, with the reason `other flow`, `never set by the code` or `not this kind`.
- A case of a status, such as the open session with files that cannot be saved, is a node without `status`. It needs a `name` and a `detail`, as every such node that is no decision.
- `detail` has at most 60 characters, the main thing first.
- A `name`, `detail` or `label` that is a text of the product is written as its id, `"@pending.switch_anyway"`; the page shows the words of the catalogue. The id is wanted for two words or more that are word for word a text, and for one word only as the label of an edge that is the word of a button (kind `action`). A single word as the name of a step, and a text of the kinds `reader`, `part` and `reason`, stay plain.

## Checks

`node docs/spec/tools/check.mjs` ends with an error, and names file and line, when

1. a status, kind, option, request, event, file, field, error code or message of a map or a flow is not in the code;
2. a status of the code is in no map, or in no flow and without a reason;
3. a function that is named does not exist, or its name fits several;
4. the numbers of guards, transitions, actions, rules or effects have gaps; a node cannot be reached from the root; a decision has fewer than two branches with labels; an edge or a transition leads nowhere;
5. a function that is named has changed since the lock was written: it prints the lines of the map that name it;
6. `index.html` is not what the script builds from the data;
7. a picture of a flow can be old: what it can show has changed since `docs/flows/<flow>.lock` was written. That is: the functions of the page and the texts, with their words, of the steps that its node names, and the constants of the page in the files of these functions and of the functions of the rules and effects of these steps.

`node docs/spec/tools/lock.mjs <feature>` writes the lock. Read the function again first, and correct the lines that name it.

`node docs/spec/tools/lock.mjs <flow> <picture> …` locks the pictures that it names. A picture is never locked again without looking at it; take it again first when it is old. A picture of a node that names no step is watched by nothing. A step that has no function of the page and no text shows nothing that can be watched either.


## How to use the tools

Node 22, no package. From the root of the repository:

| Command | What |
|---|---|
| `node docs/spec/tools/check.mjs [--ref <commit>]` | all checks; `--ref` reads the code of that commit |
| `node docs/spec/tools/lock.mjs <feature>` | writes `map.lock` |
| `node docs/spec/tools/lock.mjs <flow> <picture> …` | writes `docs/flows/<flow>.lock` for pictures that were looked at |
| `node docs/spec/tools/page.mjs [--single <file>]` | builds `docs/flows/index.html`, or one file with the pictures inside |
| `node docs/spec/skill/lookup.mjs …` | answers for agents, see `skill/SKILL.md` |
| `node --test docs/spec/tools/` | the tests of the tools |

After a change of a map or a flow: `lock.mjs`, `page.mjs`, then `check.mjs`. Lock a picture only after looking at it.

How the checker reads a line:

- The status codes of a feature are the variants of the enum that is named after it, `SessionState` for `sessions`. Two have another name: `opening` has `InputState` and `file-changes` has `FileChange` (`OTHER_ENUMS` in `lib/facts.mjs`). A flow writes `session:<code>`, `input:<code>`, `change:<code>`.
- An option is every `--word` of a map or a flow. Every `"<label>"` and event message is a whole text of the catalogue; the word of a term stands inside of one.
- A line of `codes` has the code of its text, or that of a guard with the same text. A guard line that cannot be read still counts its number.
- A name of `collections` is a string constant of the code, or the whole text of a `.join("…")`, both outside of tests.
- A dotted name in `w:`, in the data of a guard or in `fields` is a field: after a collection, a field of any struct; after a type, a field of that type. In `read:`, the fields in `[ ]` are those of the answer.
- A function is named once in one place, outside of tests. In the page a method is `<file>#<Class>.<name>`.
- A node with a `status` has a `picture` or a `no_shot`.
- A line of a map that does not fit its form is an error.

Not checked, because the code does not say it: what a sentence claims (`about`, `objects`, what a guard demands, `who`, `screen`, `look`, `when`, the meaning of a term and its name in the code, `fx`, the effects, the meaning and type of a field), that the guards are all there and in the order of the server, and that a picture shows its state.
