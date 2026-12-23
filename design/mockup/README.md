# bigjson UI preview

An interactive design preview of bigjson, a viewer, filter and editor for JSON and JSONL files of any size. Plain HTML, CSS and ES modules, no dependencies.

- Run: `node design/mockup/serve.mjs`, then open http://localhost:4173
- Test: `npm test` in this folder (Node 20 or later, nothing to install)

**Works for real:** scrolling, folding, filters with completion, counting, schema check, pending edits with undo, bulk edits.

**Simulated:** the four files are generated from a record number. Indexing, saving, exporting, opening and dropping only pretend: no file is read or written.

**Preview limits:** counting stops after 1,000,000 records, one search after 2,000,000. Schema check knows the keywords listed in its drawer.
