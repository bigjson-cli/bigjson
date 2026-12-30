# Phase 4, package b: Inference

**Goal:** a profile gives a schema that its sample fits (Schema reference, section 12).

**Files:** `crates/bigjson-core/src/profile.rs`, `src/profile/fields.rs`, new `src/profile/shape.rs`, new `tests/usage_inference.rs`, and one line in `crates/bigjson/src/files/convert.rs`.

**Decisions left to the package:** none in the plan. Points found while reading, and what is done:

| Point | Decision |
|---|---|
| The field list drops the different values of a field after 50 of them, or for a number above 4 KiB. A field with a few texts and many rare numbers would then lose its `enum`, which the reference gives it | The texts are kept beside when the list is dropped that way, as far as they can still be an `enum`. A dropped list for a long text or for the memory of all lists gives no `enum` |
| `most` below the size of the text with `$schema` alone (the test uses 0) | The text is empty and `is_partly` is true. No JSON is that short. `schema.infer` passes 1 MiB |
| `partly` of the field list (limits of fields, values of a record that were not looked at) | The shape keeps it, and `is_partly` says it too |
| Which prefix of the fields has room | The longest one, found by halving: the text only grows with each field. A text is given up as soon as it is longer than `most` |

**Tasks**

- [ ] Task 1: the rules. `tests/usage_inference.rs`, `shape.rs`, the shape in `taken`. Commit `feat: keep the shape of the sample in a profile`
- [ ] Task 2: the whole text: the limit, the property test, the cases of the reference. Commit `feat: infer a schema from a profile`
- [ ] Join `main` or the head of `claude/p3-f2-views`, all checks, time and memory, push, report
