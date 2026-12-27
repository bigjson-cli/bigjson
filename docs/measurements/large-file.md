# The large-file job

- Day: 2026-12-27
- Commit: 4a7c1c4b83ea
- Machine: Intel(R) Xeon(R) Processor @ 2.10GHz, cores: 4, memory: 15.7 GiB, system: linux 6.18.44 x86_64
- Build: shipped (static Linux program)
- Disk: a virtual one
- Result of `cargo xtask large --size 10GB`: **passed**, 215 s

| Step | Seen | Time | Peak | Own | Result |
|---|---|---|---|---|---|
| make the file | 29533087 records, 14823 of them broken, 10000000256 bytes, out of memory | 38.1 s | – | – | passed |
| open and jump | longest answer 3.7 ms, while the index ran | 5.9 s | 23 MB | 7 MB | passed |
| wait for the index | 29533087 records, 5.9 s after the start | 0.0 s | 17 MB | 7 MB | passed |
| count what the generator knows | `$valid == false` 14823, `latency_ms is string` 88829, `missing(user.id)` 355554 | 21.9 s | 25 MB | 14 MB | passed |
| scroll while counting | 1837165 matches in 9.8 s, 3031 windows meanwhile, the longest 8.1 ms | 9.8 s | 31 MB | 21 MB | passed |
| cancel a count | stopped after 284698 records; the next count tested all 29533087 | 8.5 s | 35 MB | 18 MB | passed |
| find the last line | record 29533087 found in 1.3 s | 1.3 s | 29 MB | 15 MB | passed |
| export matches | 915840 lines, 391 MB, 4.1 s | 6.0 s | 30 MB | 18 MB | passed |
| export with a query | 915840 lines, 58 MB, 1.6 s | 1.6 s | 31 MB | 19 MB | passed |
| a session with field indexes | two fields in 9.8 s; `level == "warn" and latency_ms > 900` 54084 with and without, 622.0 ms and 1851.1 ms; `latency_ms <= 20` 10494289 with and without, 626.5 ms and 8308.7 ms; `level == "error" and msg contains "timed out"` 182642 with and without, 1440.4 ms and 1443.8 ms; `latency_ms is string` 88829 with and without, 520.6 ms and 7846.1 ms | 34.1 s | 31 MB | 16 MB | passed |
| 50 stages, killed | all 50, the shown one with 17325440 records and its place | 27.1 s | 27 MB | 16 MB | passed |
| a document | 2.0 GB, 4230101 orders, 16981 with long notes | 19.0 s | 31 MB | 7 MB | passed |
| long records | 32 records of up to 60.0 MiB; the filter 2.1 s, the field list 36.2 s | 41.2 s | 229 MB | 6 MB | passed |

"Peak" is the highest memory of the program in this step, `VmHWM`, set back before it. The limit is 300 MB. "Own" is what it had asked for itself at the end of the step, `RssAnon`. The numbers of records come from the generator, or from a second way to the same answer.
