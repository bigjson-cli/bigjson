# Dialog

A dialog asks for what an action needs, or asks before something is lost.

- 480px wide, 560px with a form. Title 14px and 600, cross at the right, buttons at the bottom right with the main one last.
- **Before a loss** the title asks and names the thing. The text says what is lost and what stays. The button repeats the verb and is destructive; the other one is `Cancel`.
- **A form** shows what it will do before it does it: how many records, and the first of them before and after. While the count still runs, the button says so and cannot be used.
- An error stands beside the field it is about, in `danger`, and the dialog stays open.
- `Esc`, the cross and a press beside it close it, and the focus goes back to where it came from. Only a question may lie on top of another dialog.
