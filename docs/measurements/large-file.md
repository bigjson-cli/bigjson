# The large-file job

- Day: 2026-12-29
- Commit: 59cf173dc560
- Machine: Intel(R) Xeon(R) Processor @ 2.10GHz, cores: 4, memory: 15.7 GiB, system: linux 6.18.44 x86_64
- Build: shipped (static Linux program)
- Disk: a virtual one
- Result of `cargo xtask large --size 10GB`: **passed**, 191 s

| Step | Seen | Time | Peak | Own | Result |
|---|---|---|---|---|---|
| make the file | 29533087 records, 14823 of them broken, 10000000256 bytes, out of memory | 40.1 s | – | – | passed |
| open and jump | longest answer 3.6 ms, while the index ran | 6.2 s | 24 MB | 7 MB | passed |
| wait for the index | 29533087 records, 6.2 s after the start | 0.0 s | 18 MB | 7 MB | passed |
| count what the generator knows | `$valid == false` 14823, `latency_ms is string` 88829, `missing(user.id)` 355554 | 23.9 s | 27 MB | 15 MB | passed |
| scroll while counting | 1837165 matches in 9.4 s, 2814 windows meanwhile, the longest 8.8 ms | 9.4 s | 34 MB | 23 MB | passed |
| cancel a count | stopped after 272328 records; the next count tested all 29533087 | 9.6 s | 37 MB | 20 MB | passed |
| find the last line | record 29533087 found in 1.7 s | 1.7 s | 32 MB | 16 MB | passed |
| export matches | 915840 lines, 391 MB, 4.4 s | 6.4 s | 32 MB | 21 MB | passed |
| export with a query | 915840 lines, 58 MB, 1.6 s | 1.6 s | 34 MB | 21 MB | passed |
| a session with field indexes | two fields in 10.1 s; `level == "warn" and latency_ms > 900` 54084 with and without, 623.3 ms and 1849.4 ms; `latency_ms <= 20` 10494289 with and without, 672.8 ms and 8454.6 ms; `level == "error" and msg contains "timed out"` 182642 with and without, 1698.9 ms and 1646.5 ms; `latency_ms is string` 88829 with and without, 521.9 ms and 8256.7 ms | 35.5 s | 33 MB | 17 MB | passed |
| 50 stages, killed | all 50, the shown one with 17325440 records and its place | 28.8 s | 28 MB | 16 MB | passed |
| a document | 2.0 GB, 4230101 orders, 16981 with long notes | 17.2 s | 33 MB | 8 MB | passed |
| long records | 32 records of up to 60.0 MiB; the filter 3.3 s, the field list 4.8 s | 9.8 s | 184 MB | 6 MB | passed |

"Peak" is the highest memory of the program in this step, `VmHWM`, set back before it. The limit is 300 MB. "Own" is what it had asked for itself at the end of the step, `RssAnon`. The numbers of records come from the generator, or from a second way to the same answer.
