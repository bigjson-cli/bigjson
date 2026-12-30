# What is decided where

| Question | Place |
|---|---|
| How does it look: colour, type, size, corner, state, build of a part | This design system. In the repository: `design/system/`, with the values in `web/src/styles/tokens.css` |
| How does a whole screen look | `design/index.html` in the repository |
| What does it do: keys, order of steps, what happens when | The UI reference in the repository |
| What does it say | The catalogue of texts and its dictionary in the repository |

When two places differ about the look, this design system holds.

**This design system and the screens are always up to date.** A change of the look, or of what a screen shows, changes them in the same piece of work. `design/README.md` says how.

## How to add or change a part

1. Look for a part here that does it already.
2. Build it from tokens. A value that no token has is a question, not a new value.
3. Show each state that it has: at rest, pointer, focus, chosen, cannot be used, wrong, on its way.
4. Check it in both themes, at 380px, without colour, and from the keyboard.
5. Bring it here before it is built, with a preview and its rules.
