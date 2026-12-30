---
name: bigjson-features
description: Use when someone asks why bigjson does or refuses something, what a button or menu item changes, or what a message that they saw means. Answers from the maps of docs/spec/.
---

# Answers about bigjson from the feature maps

Run the tool from the root of the repository:

```
node docs/spec/skill/lookup.mjs features
node docs/spec/skill/lookup.mjs steps <feature>
node docs/spec/skill/lookup.mjs step <feature> <id or label>
node docs/spec/skill/lookup.mjs code <feature> "<message as the user saw it>"
node docs/spec/skill/lookup.mjs find <feature> "<text>" [--full]
node docs/spec/skill/lookup.mjs find-all "<text>" [--full]
```

`not documented` (exit code 1) means that the maps do not have it.

## Method

1. Find the step. With a message: `code <feature> "<message>"`, with the real names and
   numbers as the user saw them; paste all lines of a dialog as one, and go on from the
   sentences that are found. Else by what the user did: `steps`, then `step`. With a command
   that the user typed: a step of the command line counts only when its option (`api:`) stands
   in that command. When it does not, say so first, and answer for the command as it is.
2. Read the whole step: `step <feature> <id>`, and the rules and effects below it before
   you answer: they can change the answer.
3. Look at what the guards look at. `look:` says where a person sees it, `read:` which
   request shows it. Ask the user for it when you cannot see it yourself.
4. Walk the guards in their order, `g1` first. A guard with a kind in the place of `*`
   counts for that kind only. The first guard that is not met is the cause. Its message has
   to be the one that the user saw; if it is another, say that the map and what the user
   saw do not fit.
5. A vague question ("it does not open", "my files are gone") has no message: go through all
   guards of the step, also those with the code `page` (a button that is off, or nothing
   happens) and those that are a question, and ask which of them the user sees.
6. A block of `actions` is read in the same way. When no guard fails, say what the step
   changes (`w:`) and what else happens (`fx:`, `ev:`).

## The answer

- In plain words, and short: what is not met, what the data says now, what to do.
- No names from the code (functions, fields, error codes, request names) unless a
  developer asks for them.
- What is not in the map is "not documented". Before you write that of a part of the answer,
  look for it with `find-all` and two or three words of its own: a rule without `at` does not
  stand below its step. Never guess, and never fill a gap from
  memory.
- Never put a password, a token or personal data into an answer, also when the user showed
  it: no file contents, no full paths with the name of a person.
