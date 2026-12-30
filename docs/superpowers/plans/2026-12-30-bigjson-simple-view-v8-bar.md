# bigjson simple view, package v8: task list

**Package:** "Package v8: The bar and its menu" in [the plan](2026-12-30-bigjson-simple-view.md). Branch `claude/v8-bar`, from `53d47cb`.

The package has two halves. The first has files of its own and changes nothing that a user sees. The second takes the old bars away. It begins after a word of the coordinator, when the popup is there.

## First half: the two modules

- [x] 1. `FoldState.isAnyOpen` in `folds.ts`, for `Collapse all`
- [x] 2. `searchbar.ts`: the field and its count, `Filter`, `Schema` (off), the second line, the line of the breadcrumb
- [x] 3. `viewmenu.ts`: the menu with its entries, the levels, `Colours` and `Wrap long lines`
- [x] 4. `styles/bar.css`: 45px, 34px, 520px and less, a finger
- [x] 5. The guards taken out one by one, the checks, `v8 BAR` to the coordinator

## Second half: the old bars go

- [x] 6. `layout.ts`: the hosts of the new parts and the symbols `i-search`, `i-schema` and `i-dots`; the markup of `.filterbar`, `.suggest` and `.toolbar` goes. The chain and the button of the stages get a place until `v10`
- [x] 7. `panels.ts`: the popup, the bar and the menu are mounted; `sidebar.ts`, `help.ts`, `bulk.ts`, `bulkedit.ts`, `statusbar.ts` and `rowactions.ts` follow the tables below
- [x] 8. `filterbar.ts`, `suggestbar.ts`, `viewbar.ts` and their tests go; what is only theirs in `filter.css`, `layout.css` and `panels.css` goes with them
- [x] 8a. `stripFolded` goes from `Prefs` and `PrefsSet`, the session and the demo, with a line in `crates/bigjson/src/prefs.rs` that leaves it out of the settings file at the next write
- [x] 9. `web/e2e/` by `applyFilter` and `search` of `page.ts`; `every old control has a new place` tries each row of the first table
- [x] 10. `web/design/steps.ts` and `design/`

## Every old control has a new place

| Old control | Id | New way |
|---|---|---|
| Filter input | `query` | `Filter` or `F`, then Code or Tree |
| Its placeholder, colours, errors, completion | `query-mirror`, `filter-error` | Code in the popup; the foot of the popup |
| Result summary | `filter-summary` | The count in the search field. `Enter to apply` is `Not applied yet` in the popup and `Changes not applied` in the second line |
| Clear `×` | `filter-clear` | `×` in the second line; `Clear` in the popup empties the draft alone |
| Recent filters | `filter-history` | `Recent` in the popup |
| Filter syntax | `filter-help` | `Syntax` in the popup |
| Next stage, the chain | `next-stage`, `stage-chain` | They stay until `v10` |
| `Export…` | `bulk-edit` | The menu: `Export…`, `Export N records…` |
| `Bulk edit` | `bulk-menu` | The menu: `Bulk edit`, with its four entries. `Export matching records…` in it is the entry above |
| Chips of suggested filters | `chips` | `Suggested` in the popup |
| `More…` | in `chips` | `Suggested` in the popup lists all of them |
| Chips to zoom into a list | in `chips` | `Zoom into a list` in the line of the breadcrumb |
| Fold the strip | `fold-strip` | None: there is no strip. The setting `stripFolded` is read by nobody any more |
| Breadcrumb | `crumbs` | The line of the breadcrumb, inside a list and in an object |
| Collapse all | `collapse-all` | The menu: `Collapse all` |
| Expand all | `expand-all` | The menu: the level that was used last. It opens every record to that depth, as the button did |
| Depth `1` `2` `3` `All` | `depth` | The menu: `Expand levels` |
| `Colours`, `Wrap` | `toggle-colours`, `toggle-wrap` | The menu: `Colours`, `Wrap long lines` |
| The line of the count | `count-progress` | The same line below the new bar |
| `/` | | Selects the search. `F` opens the filter |
| `Enter` in the input | | `Enter` in the search; `Ctrl Enter` in the popup |
| `Esc` in the input | | `Esc` in the search; `Esc` in the popup leaves the draft |
| `Shift` click on a chip, an entry of the history or an example | | Every click in the lists of the popup adds |

## Every user of the three old modules

| File | What it uses | What becomes of it |
|---|---|---|
| `src/panels.ts` | `mountFilterBar`, `showNotices`, `mountSuggestBar`, `mountViewbar` | `mountFilterPopup`, `mountSearchBar`, `mountViewMenu`. A notice is always a toast: `session.on('notice')` in `panels.ts` itself, before everything else, as `showNotices` stands today |
| `src/sidebar.ts` | `insertPath`: a click on a field writes its path into the input | `popup.open({ field })`; in an object `session.zoomTo`, as today. `mountSidebar` gets the popup |
| `src/sidebar.ts` | `applyFilter` and the focus in `#query`: the card of a field | `session.useCondition`, with a toast for a refusal, and the focus goes to the records |
| `src/sidebar.ts` | `shareWriter`, `totalOf` of `suggestbar.ts` | They go to where `v7` has them (`filterlists.ts`), or into `format.ts` when it has made its own |
| `src/suggestbar.ts` | `applyFilter` | goes with the file |
| `src/help.ts` | `#query` for `/` | `#search`; `F` opens the popup; the three lines of the dialog |
| `src/statusbar.ts` | `#count-progress` | the same id, in the new bar |
| `src/bulk.ts` | the button `#bulk-edit` | `mountExport` gives `open` alone; the menu calls it. `viewLines` says `Search: …` |
| `src/bulkedit.ts` | the button `#bulk-menu` and its menu | `mountBulkEdit` gives `open(kind)`; the menu calls it |
| `src/rowactions.ts` | `session.useCondition` for `Filter by this`; a refusal stood in the bar | a toast with the reason |
| `src/stagebar.ts`, `stagespanel.ts` | `#query`, `#query-box`, `#next-stage`, `#stage-chain` | They live until `v10`. **The input of a stage that is edited has no place any more:** see "Open" |
| `src/indexpanel.ts` | `#crumbs` as a text | the same id |
| `src/viewbar.ts` | the classes `wrap` and `plain` of `#viewport` | nothing: `dataview.ts` sets them too |
| `src/filterbar.ts` | the class `stale` of `#viewport` | nothing: `dataview.ts` sets it too, but for a refusal that was about no place in the text. That one is a toast now |
| `test/layout.test.ts` | stand-ins of the three modules | stand-ins of the new ones |
| `test/filter-session.test.ts`, `test/stages-session.test.ts` | `applyFilter` | `session.setFilter`, `useCondition`, `enterFilter` |
| `test/{filterbar,suggestbar,viewbar}.test.ts` | the modules | go. Each case has its row in `searchbar`, `viewmenu`, `codefield`, `filterpopup` or `filterlists.test.ts`, or is named in the report |
| `test/{banner,bulk,bulkedit,completion,drawers,editing,help,pending,read-only,rowactions,saved-session,sidebar,stagebar,stagepage-random,stagespanel,statusbar}.test.ts` | ids of the old bars | the new ids |
| `e2e/page.ts` | `query`, `answered`, `applyTyped`, `filterBy`, `matches` | `applyFilter(text)` and `search(text)`; `matches` waits for the count alone |
| `e2e/{accessibility,bulk,editing,export,filter,keys,open,queries,safety,saving,sessions,stages,stages-queries,zoom}.spec.ts` | ids of the old bars, or `page.ts` | the helpers and the new ids |
| `design/steps.ts` | `#query`, `#filter-history`, `#filter-help`, `#bulk-edit`, `#bulk-menu`, `#expand-all`, `#toggle-wrap`, `#next-stage` | the new ways; the screens `Simple*` and `Filter*` become steps |
| `design/system/components/{FilterBar,SuggestionStrip,ViewBar}`, `{Page,SchemaCheck,StageTree}`, `where.md` | the parts, or a drawing of them | the first three go; `SearchBar`, `FilterPopup` and `ViewMenu` get their rules; the others draw the new bar |

## Decisions

- **The modules make their own elements.** The page gives two hosts, `#search-bar` and `#lines`; everything in them is made at the mount. So nothing of `layout.ts` is needed before the second half.
- **`More` is made by `viewmenu.ts`**, which puts it at the end of `#search-bar`.
- **The count is empty until the records are those of what was typed or applied:** while a search waits for its pause, and while a view is being opened. That of the view before would stand beside a search to which it does not belong. The new words have no `Applying…`.
- **A reader hears the count when it is done**, not each step on the way: `aria-busy` while it counts.
- **The second line takes the words of the filter from the draft**, when that is the filter. Else it asks for them itself, straight from the client and without `tree`: the program has that in the lane of the lists (`Kind::List`), so it never ends the question of a draft. When a list ends the one of the bar, it is asked again after 200 ms. The demo keeps the two lanes apart in the same way.
- **While its words are not known, the filter stands there without colours**, drawn as one line.
- **`×` in the second line removes the applied filter and empties the draft**, as the preview does. That is one step, which the popup can take back.
- **`Export N records…` and `Bulk edit N records` name a number only when the count is done.** Before that they stand without one.
- **`Bulk edit` can be used as soon as something is found**, as today. `still counting` stands there while nothing is found yet.
- **An entry that is off can have the focus** (`aria-disabled`), so that a reader hears the reason. `Collapse all` has to keep the focus anyway.
- **No level is pressed while everything is collapsed.** The old bar had `2` pressed at the start, although nothing was open.
- **The menu to zoom into a list has the objects too**, as the chips of today.

- **The fourth entry of `Bulk edit` says `Delete matching records…`**, the words of today. They stay (coordinator); the design follows when it is drawn from the page.
- **The accent of `Filter` lies on the ground of the page.** On that of the bar the word has 4.33 to 1 in the light look, and 4.5 is needed.

- **`Filter` stays on in an object container** (coordinator): it can be filtered by its names, `$key startswith "user_"`. Only the search and `Schema` are off there.
- **`Edit` is hidden in the menu of a stage** until `v10`, which is merged together with this package.
- **A refusal while no popup is open is a toast**, and the text goes into the draft, so that it is there when the popup is opened.
- **A record shown in context stays where it is on the screen**, although the line above the records goes with the filter.

- **A search above 50,000 characters is not sent** (coordinator). It stays in the field, the one before stays applied, and a toast says so. The same when the server refuses a shorter one: it is remembered and not asked for again.
- **Code does not isolate its words.** The field below the coloured copy cannot, so with two values in Arabic the caret would stand beside its letter. A sign that turns the text around does so in the field and in the copy alike.

- **The bar has no button `Schema` in Release 1** (the owner, 2026-12-30). It is taken out with its icon and its two texts, and not only hidden: a text needs a user. The package of the schema check puts it between `Filter` and the menu again; how it looked is in the last commit before this line, and `design/screens/SimpleSchema.html` shows it.
