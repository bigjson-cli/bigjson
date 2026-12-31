# SearchBar

The bar above the records is the only thing that always stands between them and the top bar: search, `Filter` and the menu with three dots. The button `Schema` comes with the schema check in Release 3 and is not shown before.

- It is 45px high with its hairline, on `bg-raised`. For a finger it is 55px, and each button in it 40px.
- **The search field** takes the room. The count stands at its right end, 12px in `text-muted`, then a cross that empties it. While it counts the number climbs, and a 2px line in `accent` below the bar says how far it is.
- The count is empty while it would not be that of what was typed. An old number is never shown beside a new text.
- **In an object** it is a search of its own, and its placeholder says so: `Search the keys and values`.
- **A search in one field** has the field before the text: 22px high, on `bg-raised` with `border-strong` and a radius of 4px, its name in `font-data` at 12px. The name takes 45% of the search at most, is cut with `…`, and has all of it in the tooltip. Its cross is a button of 20px, `Search everything`. The placeholder says `Search in colour`. For a finger the field is 32px high and its cross 30px. At 480px and less the count makes room for it and is only heard.
- **`Filter`** has the accent while a filter is applied: border, word and a tint on `bg`. While its popup is open it has `bg-active`.
- **At 520px and less** `Filter` is its icon. The name stays for a reader.

Below it stand lines of 34px, only while they have something to say:

- **The filter,** on one line in the colours of the data. What does not fit is cut at the end. A click opens the popup, the cross removes the filter. `Changes not applied` stands there when the popup holds another one.
- **The place,** inside of a list and in an object: the trail, with the last part in `text`, and in an object a menu of the lists to zoom into.
