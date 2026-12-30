# Menu

A menu lists actions for one thing: a line, a file, the session.

- It opens at the thing it belongs to, on `bg-float`, with `radius-float`, `shadow-float` and padding `space-6`. An entry is 26px high.
- Hairlines part it into groups. What loses data is the last of its group, in `danger`.
- A hint at the right, 12px in `text-muted`, says what the action is about.
- An entry that cannot be used now stays, and its hint or tooltip says why. One that never applies to the thing is left out.
- Arrow keys move, `Enter` chooses, `Esc` closes and puts the focus back.
