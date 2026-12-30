# The large-file job

- Day: 2026-12-30
- Commit: 52ec4a1b945e
- Machine: Intel(R) Xeon(R) Processor @ 2.30GHz, cores: 4, memory: 15.7 GiB, system: linux 6.18.44 x86_64
- Build: shipped (static Linux program)
- Disk: a virtual one
- Result of `cargo xtask large --size 10GB`: **passed**, 442 s

| Step | Seen | Time | Peak | Own | Result |
|---|---|---|---|---|---|
| make the file | 29533087 records, 14823 of them broken, 10000000256 bytes, out of memory | 37.7 s | – | – | passed |
| open and jump | longest answer 3.0 ms, while the index ran | 6.4 s | 24 MB | 8 MB | passed |
| wait for the index | 29533087 records, 6.4 s after the start | 0.0 s | 19 MB | 8 MB | passed |
| count what the generator knows | `$valid == false` 14823, `latency_ms is string` 88829, `missing(user.id)` 355554 | 20.1 s | 27 MB | 15 MB | passed |
| scroll while counting | 1837165 matches in 9.2 s, 3102 windows meanwhile, the longest 8.7 ms | 9.2 s | 34 MB | 21 MB | passed |
| cancel a count | stopped after 297091 records; the next count tested all 29533087 | 8.1 s | 38 MB | 21 MB | passed |
| find the last line | record 29533087 found in 1.4 s | 1.4 s | 33 MB | 17 MB | passed |
| export matches | 915840 lines, 391 MB, 3.9 s | 6.0 s | 32 MB | 20 MB | passed |
| export with a query | 915840 lines, 58 MB, 1.6 s | 1.7 s | 34 MB | 20 MB | passed |
| a session with field indexes | two fields in 9.4 s; `level == "warn" and latency_ms > 900` 54084 with and without, 575.1 ms and 1955.7 ms; `latency_ms <= 20` 10494289 with and without, 622.3 ms and 8663.9 ms; `level == "error" and msg contains "timed out"` 182642 with and without, 1593.4 ms and 1339.5 ms; `latency_ms is string` 88829 with and without, 518.0 ms and 7796.0 ms | 34.0 s | 33 MB | 18 MB | passed |
| 50 stages, killed | all 50, the shown one with 17325440 records and its place | 26.1 s | 29 MB | 16 MB | passed |
| change one value and save | one value at byte 5000000420 in 12238.5 ms, every other byte is the same | 49.1 s | 29 MB | 9 MB | passed |
| save a bulk change | 915840 records with another level in 10611.7 ms, every other byte is the same | 52.9 s | 39 MB | 21 MB | passed |
| save it again, killed five times | after 1856, 3965, 5115, 8812, 11305 ms: 5 times the old file, 0 times the new one, and 5 unfinished files, gone after the next save | 161.7 s | 39 MB | 28 MB | passed |
| save on a disk without room | refused, the file as before, and 1806 changes saved when there was room | 0.3 s | 22 MB | 9 MB | passed |
| a document | 2.0 GB, 4230101 orders, 16981 with long notes | 15.2 s | 33 MB | 8 MB | passed |
| long records | 32 records of up to 60.0 MiB; the filter 2.6 s, the field list 4.7 s | 9.7 s | 184 MB | 6 MB | passed |

"Peak" is the highest memory of the program in this step, `VmHWM`, set back before it. The limit is 300 MB. "Own" is what it had asked for itself at the end of the step, `RssAnon`. The numbers of records come from the generator, or from a second way to the same answer.

Files that were edited are compared byte by byte with the one that they are a copy of. A program that is killed while it saves shows that the rename is the only step that counts. What a power failure leaves on a disk is not shown by it.
