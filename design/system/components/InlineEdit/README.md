# InlineEdit

One value is edited in its place, as JSON.

- The field covers the value and grows with it. Text around it stays where it is.
- `Enter` applies, `Esc` cancels. Leaving the field applies a valid value and drops one that is not.
- While the text is not JSON, the border is `danger` and one line below says why. It never turns itself into a string.
