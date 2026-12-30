# The large-file job

- Day: 2026-12-30
- Commit: be6dddb713a2
- Machine: Intel(R) Xeon(R) Processor @ 2.30GHz, cores: 4, memory: 15.7 GiB, system: linux 6.18.44 x86_64
- Build: shipped (static Linux program)
- Disk: a virtual one
- Result of `cargo xtask large --size 10GB`: **passed**, 450 s

| Step | Seen | Time | Peak | Own | Result |
|---|---|---|---|---|---|
| make the file | 29533087 records, 14823 of them broken, 10000000256 bytes, out of memory | 31.3 s | – | – | passed |
| open and jump | longest answer 3.6 ms, while the index ran | 6.1 s | 24 MB | 8 MB | passed |
| wait for the index | 29533087 records, 6.1 s after the start | 0.0 s | 18 MB | 8 MB | passed |
| count what the generator knows | `$valid == false` 14823, `latency_ms is string` 88829, `missing(user.id)` 355554 | 21.1 s | 27 MB | 16 MB | passed |
| scroll while counting | 1837165 matches in 8.4 s, 3311 windows meanwhile, the longest 8.0 ms | 8.4 s | 33 MB | 21 MB | passed |
| cancel a count | stopped after 309473 records; the next count tested all 29533087 | 7.3 s | 37 MB | 20 MB | passed |
| find the last line | record 29533087 found in 1.4 s | 1.4 s | 32 MB | 17 MB | passed |
| export matches | 915840 lines, 391 MB, 3.6 s | 5.2 s | 31 MB | 20 MB | passed |
| export with a query | 915840 lines, 58 MB, 1.6 s | 1.7 s | 33 MB | 20 MB | passed |
| a session with field indexes | two fields in 8.4 s; `level == "warn" and latency_ms > 900` 54084 with and without, 468.0 ms and 1795.2 ms; `latency_ms <= 20` 10494289 with and without, 572.2 ms and 7834.0 ms; `level == "error" and msg contains "timed out"` 182642 with and without, 1491.1 ms and 1188.0 ms; `latency_ms is string` 88829 with and without, 470.0 ms and 6502.7 ms | 30.4 s | 33 MB | 17 MB | passed |
| 50 stages, killed | all 50, the shown one with 17325440 records and its place | 21.3 s | 29 MB | 17 MB | passed |
| change one value and save | one value at byte 5000000420 in 11029.8 ms, every other byte is the same | 44.7 s | 29 MB | 9 MB | passed |
| save a bulk change | 915840 records with another level in 10639.0 ms, every other byte is the same | 50.7 s | 39 MB | 21 MB | passed |
| save it again, killed five times | after 1861, 3975, 5128, 8835, 11334 ms, and once behind the answer: 5 times the old file, 1 times the new one, and 5 unfinished files, gone after the next save | 197.4 s | 39 MB | 28 MB | passed |
| save on a disk without room | refused, the file as before, and 1806 changes saved when there was room | 0.5 s | 24 MB | 11 MB | passed |
| a document | 2.0 GB, 4230101 orders, 16981 with long notes | 13.2 s | 33 MB | 8 MB | passed |
| long records | 32 records of up to 60.0 MiB; the filter 2.1 s, the field list 3.7 s | 7.3 s | 184 MB | 6 MB | passed |

"Peak" is the highest memory of the program in this step, `VmHWM`, set back before it. The limit is 300 MB. "Own" is what it had asked for itself at the end of the step, `RssAnon`. The numbers of records come from the generator, or from a second way to the same answer.

Files that were edited are compared byte by byte with the one that they are a copy of. A program that is killed while it saves shows that the rename is the only step that counts. What a power failure leaves on a disk is not shown by it.
