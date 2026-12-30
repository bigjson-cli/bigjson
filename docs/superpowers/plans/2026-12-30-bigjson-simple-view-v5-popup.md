# bigjson simple view, package v5: task list

**Package:** "Package v5: The popup with Code" in [the plan](2026-12-30-bigjson-simple-view.md). Branch `claude/v5-popup`.

- [x] 1. `codefield.ts`: colours, errors, the list of completions, `Enter` with its indentation, a text that somebody else has changed
- [x] 2. The frame, `filterpopup.ts` and `popup.css`: place, views, foot, keys, `Apply`, closing, the focus
- [x] 3. The real draft and the session of `v4a` and `v4c`
- [x] 4. The real tree and lists of `v6` and `v7`: a test opens the whole popup in the demo page
- [x] 5. Merge, all checks, pictures at 1280, 700 and 390px, report

## Decisions

- **The foot tells what is wrong, and Code only marks its place.** So the 800 ms for an error at the end are a matter of the foot, for both views. Meanwhile it says `Not applied yet`, and `Apply` is off at once.
- **`Reading the filter…` comes after the same 800 ms.** Until then the sentence of before stays: otherwise it would come and go, and be read out, with every key.
- **The code wraps**, as in the preview. `completion.ts` places its list for a field that does not wrap, so `codefield.ts` places it anew by the coloured copy.
- **`Apply` sends the text as it stands in the draft**, with its lines: the session compares both texts to know whether the draft is applied, and the second line of v8 shows it on one line. A draft with the words of the applied filter sends the applied text, so a layout alone opens no view anew and makes no second entry in Recent.
- **`Ctrl Z`, `Ctrl Shift Z` and `Ctrl Y`** belong to the draft everywhere in the popup, also in the search of the help (Popup 7 and 9).
- **The keys of the page rest** because no key leaves the popup. `Esc` is asked for last: whoever takes it inside, such as a list, calls `preventDefault`.
- **After `Apply` the focus is on `Filter`.** After `×` and `Esc` it goes where it was, as with every popover.
- **`filterLists` is the whole right side**, with its three tabs: so v7 has decided.
- **The button `Filter`** is found by its id, `filter-button`. v8 makes it. Without one the popup stands at the top of the records.
- **A second `Apply` for another text takes the place of the first.** A tree whose answer is missing is not applied: its text can say something else than the tree shows. Code is sent after 800 ms, because it is what the user sees.
- **While the popup is open and the focus is on nothing,** every key belongs to the popup.
- **Half of a pair of UTF-16** becomes U+FFFD where it enters the draft.
