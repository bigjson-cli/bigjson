# bigjson simple view, part v2a: task list

**Part:** "Package v2: Protocol and server" in [the plan](2026-12-30-bigjson-simple-view.md) without the state of a session, which `v2b` has. Branches `claude/v2-messages`, then `claude/v2-server`.

- [x] 1. All messages of the seam "Protocol", for both parts of the plan, with `web/src/protocol/` and the forms in the demo
- [x] 2. `analyze` with the tree, and a lane of its own for the lists under the boxes
- [x] 3. The search as a link: view, counts, marks, names, `stages.text`, the drawer
- [x] 4. `change.undo` with `seq`
- [x] 5. `OpenFile.holds`
- [x] 6. A filter on a file that was replaced: point 4 of the brief
- [x] 7. `claude/simple` merged, all checks

## Decisions

- **`Prefs.stripFolded` stays** beside `filterView`. The plan takes it out, but the page of today reads and stores it, and has to go on working until `v8`, which takes it out with the strip.
- **An `analyze` with the tree is the filter, one without it is a list under a box.** So the page needs no further field, and the page of today asks in the second lane alone.
- **A blank search is no link at all.** It is left out when the chain is made, so it is neither in the name of the pass nor in the drawer. An error still names the place of its link as the page has sent it.
- **What a search takes of the memory is guessed as for `/…/i`** with every sign escaped. Read as the text of a filter, a search such as `/(\w{20}){20}/` would be refused as too heavy.
- **A fault of the page, not of the server:** after a file was replaced, a view whose count is done refuses records with `changed`, and the server opens and counts the same filter anew, before the file is read again and after it. The page does not ask: `isSame` in `setFilter` of `web/src/session.ts` looks at `isBroken`, which nobody sets for a count that is done. `v4c` has that file. A test over the socket holds the side of the server.
