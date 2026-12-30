# Instructions for agents that work on bigjson

## The feature maps stay true to the code

`docs/spec/<feature>/map.md` and `docs/flows/*.json` say what bigjson does, from the code alone.
Their form is in `docs/spec/FORMAT.md`. To answer a question about a feature, use
`docs/spec/skill/SKILL.md`.

1. A change to the logic of a feature updates its map and its flow in the same change.
2. Before every release run all checkers against the release candidate. Any error blocks the release:

   ```
   node docs/spec/tools/check.mjs
   node --test docs/spec/tools/*.test.mjs
   ```

3. When a function changed: read it again, correct the lines that name it, then write the lock
   again with `node docs/spec/tools/lock.mjs <feature>`. For a flow, look at each picture first and
   name it: `node docs/spec/tools/lock.mjs <flow> <picture>`. Never write a lock without reading.
4. After the release set the new `release` line in each map, and build the page again with
   `node docs/spec/tools/page.mjs`.
