# bigjson phase 1, package 1d: task list

**Package:** "1d: Server" of `2026-12-23-bigjson-phase-1-viewer.md`. Branch `claude/p1-1d-server`.

**Goal:** `bigjson big.jsonl` starts, prints a link, and answers every request of phase 1 over the WebSocket, for that link and for nobody else.

Work is test-first: the tests of a task, see them fail, the code, see them pass, one commit for each task. The tests in the tables below exist under exactly these names. Tests marked "added" are not in the phase plan. Inputs and results that the phase plan gives in full are not repeated here: "as planned" means its table.

Before each commit: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

## Files

| Task | Files |
|---|---|
| 1 | `crates/bigjson/src/assets.rs`, `crates/bigjson/build.rs`, `crates/bigjson/tests/assets.rs`, `crates/bigjson/tests/support/mod.rs`, `.github/workflows/ci.yml`, `README.md` |
| 2 | `src/server.rs`, `src/server/{access,addresses,http,upload,work,testing}.rs`, manifests and lock file, `tests/security.rs`, `tests/start.rs` |
| 3 | `src/files.rs`, `src/files/{hub,track,profiles,convert}.rs`, `src/session.rs`, `src/session/{tab,message,requests}.rs`, `tests/requests.rs` |
| 4 | `src/session/{windows,records}.rs`, `tests/windows.rs` |
| 5 | `src/files/watch.rs`, `tests/watch.rs` |
| 6 | `src/main.rs`, `src/server/program.rs`, `tests/version.rs`, the program tests of `tests/start.rs` |
| 7 | the two comments in `src/protocol/{events,files}.rs`, `web/src/protocol/index.ts` |

The names of private files can change while they are written.

## How it is built

```text
            HTTP request
                 |
   Host -> token or cookie -> Origin          server/access.rs, server/http.rs
                 |
      page, assets, /upload, /ws
                              |
                     one session per tab      session.rs
        reads messages  <-----+----->  writes the outbox
              |                             ^
              v                             |
       one task per request ----------------+
              |        (work of the core on blocking threads)
              v
           Files: one lock for open files, tabs and views      files.rs
              |
        Track: one container, its index thread, its profile    files/track.rs
              |
        the watcher marks files; one task looks at them        files/watch.rs
```

- **One lock, the hub**, holds the list of open files, the tabs and the views. It is held for a few assignments and for putting messages in line, never while a file is read and never across an await. Whatever has to arrive in a fixed order (an answer, `files.updated`, `index.progress`) is put in line under it.
- **A request ends once.** Each tab keeps the requests that run. Whoever takes a request out of that table (its own work, `cancel`, the end of its view) sends its last message. Everything after that is dropped.

## Task 1: assets and CI

- [x] Tests in `tests/assets.rs`: `the_page_is_embedded`, `the_theme_is_written_into_the_page`, `assets_have_their_type`, `no_path_leads_out`, as planned
- [x] `ci.yml`: the page is built once in `web` and handed to `rust`; `BIGJSON_REQUIRE_PAGE`; the tests of `npm/`
- [x] Commit: `feat: embed the page`

## Task 2: start, access, page safety

- [x] Unit tests in `src/server/`

| Test | Input | Result |
|---|---|---|
| `links_of_an_open_host` | as planned | as planned |
| `only_names_of_this_computer_are_hosts` (added) | `localhost`, `LOCALHOST:1`, `127.0.0.1:4190`, `[::1]`; `127.0.0.1.example.com`, `localhost.`, `127.1`, `[::1`, `localhost:x`, `localhost:70000`, `a@localhost`, an empty text | the port (80 without one); nothing |

- [x] Tests in `tests/security.rs`: `the_link_gives_the_page_and_the_cookie`, `no_token_is_refused`, `a_wrong_token_is_refused`, `the_link_works_again`, `static_files_need_no_cookie`, `a_foreign_host_is_refused`, `a_forwarded_port_is_accepted`, `a_foreign_origin_is_refused`, `every_answer_has_the_safety_headers`, `an_upload_is_not_limited_to_2_mb`, as planned
- [x] Tests in `tests/start.rs`: `the_first_free_port_is_taken`
- [x] Commit: `feat: serve the page to its link and answer its requests`, with the code of the tasks 3 to 6, which does not work without each other

## Task 3: open files and requests

- [x] Tests in `tests/security.rs`: `a_path_outside_the_root_is_refused`, `changes_are_refused_in_read_only_mode`
- [x] Tests in `tests/requests.rs`, as planned: `hello_says_what_the_page_needs`, `opening_puts_the_file_on_every_list`, `an_open_file_is_not_opened_twice`, `each_failure_has_its_code`, `a_copy_shows_the_name_it_was_dropped_with`, `a_first_profile_is_announced_to_the_other_tabs`, `a_better_profile_is_announced`, `closing_ends_the_views`, `reload_changes_the_kind`, `a_failed_reload_keeps_the_file`, `progress_ends_with_done`, `progress_is_not_too_frequent`, `preferences_and_browsing_are_passed_on`, `an_unreadable_message_is_a_bad_request`, `requests_of_later_phases_are_refused`, `a_panic_is_an_internal_error`

| Test (added) | Input | Result |
|---|---|---|
| `a_profile_that_panics_ends_only_its_request` | a profile hook that panics | `profile.get` gets `internal`; no event; a window is still answered |
| `too_many_requests_are_refused_and_answered` | more waiting windows than a tab may have | each gets an answer; `cancel` still works |
| `a_tab_that_reads_nothing_holds_up_nobody` | one tab sends requests and reads no answer | another tab is answered; the first gets all its answers when it reads again |

- [x] Commit: `test: check the requests about files, folders and preferences`

## Task 4: views and windows

- [x] Tests in `tests/windows.rs`, all as planned. `the_profile_of_a_file` is switched off: `#[ignore = "package 1c"]`
- [x] Added: `a_record_of_a_closed_container_can_be_read`: `record.get` in a nested container on which no tab has a view gives the record
- [x] Commit: `test: check views, windows and records`

## Task 5: changes on disk

- [x] Tests in `tests/watch.rs`, all as planned

| Test (added) | Input | Result |
|---|---|---|
| `a_file_that_grows_before_it_is_indexed` | the index is held, 5 lines are appended, the index goes on | `files.updated` has 15 records; `grown` has no `added` |
| `a_state_is_told_once` | the file is replaced, then the page gets the focus twice | one `file.changed` |

- [x] Commit: `test: check changes on disk`

## Task 6: the program

- [x] Tests in `tests/start.rs`, as planned: `a_port_in_use_is_named`, `a_folder_opens_the_dialog`, `one_bad_file_does_not_stop_the_others`, `only_bad_files_end_the_program`, `clear_cache_alone_ends`, `an_open_host_prints_a_warning`, `an_interrupt_ends_the_program`, `verbose_never_logs_a_record`
- [x] Test in `tests/security.rs`: `a_file_outside_the_root_on_the_command_line`
- [x] Added: `a_second_interrupt_changes_nothing` (Unix): two interrupts at once; it ends within 2 seconds with code 0
- [x] Test in `tests/version.rs`
- [x] Commit: `test: check the start and the end of the program`

## Task 7: two comments of the protocol

- [x] `FilesUpdated` and `OpenFile.name`, then `cargo protocol-types`
- [x] Commit: `docs: say when files.updated is sent and what name holds`

## Task 8: what the review asked for

- [x] Each point is one commit, with its test

| Test | Input | Result |
|---|---|---|
| `a_later_tab_learns_of_a_changed_file` | an open file is cut off, then a second tab connects | it gets `file.changed`; after a reload the next tab does not |
| `a_saved_index_that_does_not_fit_is_built_again` | a saved index, then other content with the same identity | a number gives `pending`, then the right record and the new count, also a lower one; `record.get` starts the index, too |
| `a_drive_that_hangs_holds_up_only_folders` | 80 hanging `fs.list` | `/`, `prefs.*` and the look at the disk still answer |
| `an_upload_that_sends_nothing_is_ended` | 20 uploads that stall | `upload` for each, no copy stays, and another upload has its turn |
| `an_index_that_fails_is_reported` | an index that ends with an error of the system | the event `error` with `file` in all tabs |
| `what_waits_for_a_slow_tab_is_bounded` | 160 MB of answers that nobody reads | at most 8 MiB and the answers at work wait; no further request begins |
| `a_tab_has_a_limit_of_views` | 4,097 views | the last one is refused |

## Decisions left to the package

- **A slow page.** Each tab has an outbox. When it holds more than 8 MiB that were not sent, no request of that tab starts its work, and at most one further message of it is taken from the network, so its own connection slows it down. At most 8 requests of a tab work at the same time for each kind of work (windows; records and zooming; folders; preferences; opening files), so that a drive that hangs or a very large record does not hold up scrolling. At most 256 requests are unfinished; one more is answered with `internal`. So memory stays bounded. No answer is dropped. Events that a newer one replaces are dropped while they wait: `index.progress` of the same container, `files.updated`, `profile.ready` of the same container, and `file.changed` of the same file, where `added` is summed.
- **Changes on disk** are collected for 200 ms before the file is looked at.
- **Threads that answer requests:** 8 for one tab and one kind of work. For the whole server: 64 for windows, 64 for records and zooming, 64 for browsing, 16 for preferences, 16 for the page, 32 for looking at open files on the disk, 16 for opening files, 16 for uploads, 2 searches for a dropped file, 2 profiles. A request about folders is given up after 10 seconds with `read_failed`; its thread is left to the system.
- **Indexes.** One thread for each running index. Large JSONL files share one rayon pool of all cores but one. A JSONL file under 64 MiB uses a pool of one thread, so that it does not wait for a large file. Containers in documents need no pool: their pass is sequential.
