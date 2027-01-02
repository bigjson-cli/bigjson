# Measurements

This folder says where bigjson stands against the targets of the design spec (section 18), and how the numbers were taken. Each file is written by a command, with the day, the commit, the machine and the build above its table. No name of a user, no host and no path is in it.

| Command | What it does | Writes |
|---|---|---|
| `cargo xtask measure` | Measures each target through the protocol, as a page would. A target that is missed is written down; it does not make the command fail | `targets.md` |
| `cargo xtask large` | Does with a file of 10 GB what a user does with it. Fails when an answer is wrong or a limit of memory is passed | `large-file.md` |
| `cargo xtask fuzz` | Runs each fuzz target for some minutes. Fails when one finds something | `fuzzing.md` |
| `cargo bench` | Says why a number has moved. Its numbers are not written here | nothing |

[`part-one.md`](https://github.com/bigjson-cli/bigjson/blob/main/docs/measurements/part-one.md) sums up what the tables say against each target and each acceptance point. It is written by hand. [`acceptance.md`](acceptance.md) has every acceptance point of Release 1 with the test that proves it, and what only a person can check.

Their options (`--help` has all of them):

| Option | Meaning |
|---|---|
| `--program <PATH>` | `measure`, `large`: the program to measure. Without it: the shipped one, and the command ends if that is not built |
| `--size <SIZE>` | `measure`, `large`: the size of the test file, 10GB by default. `large --size 300MB` tries the command itself in about ten seconds |
| `--only <WORD>` | `measure`, `fuzz`: a part of the rows, or one fuzz target |
| `--minutes <N>` | `fuzz`: how long each fuzz target runs |
| `--write <FILE.md>` | Where the table goes. Without it: to the terminal alone |

`large` needs 35 GB of free disk for 10 GB, because it edits a copy, and a save writes a new file beside that. It looks before it begins. `measure` needs the size of its files (16 GB), and 22 GB more for the rows about Save, which are left out without them. All files lie below `target/`. `large` deletes its own at the end; those of `measure` stay in `target/gen/measure`, for the next time: delete them afterwards.

One step of `large`, the save on a disk without room, needs a small disk in memory. Linux gives one to root alone. For any other user the step is left out, and the table says so.

Either command can be ended with `Ctrl+C` or `kill`: on Linux and macOS the bigjson that it has started ends with it. What was not deleted then goes when the same command runs again: all files of `large`, and the copies that `measure` edits. The test files of `measure` stay, as after every run.

`fuzz` needs a toolchain and a tool of its own. It names the two lines that install them when they are not there:

```sh
rustup toolchain install nightly-2026-12-26 --profile minimal
cargo install cargo-fuzz --version 0.13.2 --locked
```

## The program to measure

What counts is the program that npm installs. On Linux that is the static one. It behaves unlike the normal build in places, so numbers of the normal build stand beside it at most.

```sh
rustup target add x86_64-unknown-linux-musl
sudo apt-get install musl-tools   # a C compiler for this target

(cd web && npm ci && npm run build)   # first: the program takes the page in when it is compiled
cargo build --release -p bigjson --target x86_64-unknown-linux-musl
```

It is then `target/x86_64-unknown-linux-musl/release/bigjson`. The line "Build" above each table says which kind it was. It is read from the program itself.

On macOS and Windows, `cargo build --release -p bigjson` makes the kind that is shipped: name it with `--program`. The rows of memory are empty there, because only Linux tells the highest memory of a program.

## Rules

- **One heavy job at a time.** No build, no test suite and no fuzzer runs beside a measurement.
- **At least three runs**, and all of them count: the table shows the middle one, the best and the worst. bigjson keeps the results of a filter, so the same filter again is answered from memory: each run changes a constant in it, or starts a new program.
- **Say whether the file was in memory.** "Cold" means that the system was asked to forget the file before the run. The host of a virtual machine can still have it. Without that, the file was in memory.
- **Before and after are measured on one machine, in turns**: old, new, old, new. Numbers of two machines are not compared.
- **The commit is the one that was measured.** A `+` behind it means that files were changed: such a table is for yourself and is not checked in.
- **Memory is judged by its peak**, `VmHWM` of `/proc/<pid>/status`, set back before each step. About 10 MB of it are the file of the program. `RssAnon` beside it is what the program itself asked for.
- **A speed is never a test** in `cargo test` or `npm test`: a machine that is busy would make it fail.
- **A result that misses its target is written down as it is.**

## 100 GB, by hand

A file of 100 GB fits on a disk with 14 GB free, when ten copies of one of 10 GB share their blocks. This needs Linux, root, `mkfs.xfs` (`xfsprogs`) and `python3`. The program reads the file as any other.

Make a file system that can share blocks, and a file of 10 GB in it:

```sh
mkdir -p target/gen/xfs
truncate -s 14G target/gen/xfs.img
mkfs.xfs -m reflink=1 target/gen/xfs.img
sudo mount -o loop target/gen/xfs.img target/gen/xfs
sudo chown "$(id -u)" target/gen/xfs
cargo xtask gen --size 10GB --out target/gen/xfs/e10.jsonl
```

Only whole blocks can be shared. So this script, `target/gen/clone.py`, first fills the last line up with blanks before its line end, to a multiple of 4,096 bytes. Then it puts the file ten times behind itself:

```python
import fcntl, os, struct, sys

FICLONERANGE = 0x4020940D
with open(sys.argv[1], "r+b") as one, open(sys.argv[2], "wb") as many:
    end = one.seek(-1, os.SEEK_END)
    assert one.read(1) == b"\n"
    one.seek(end)
    one.write(b" " * (-(end + 1) % 4096) + b"\n")
    size = one.tell()
    one.flush()
    for copy in range(10):
        fcntl.ioctl(many, FICLONERANGE, struct.pack("qQQQ", one.fileno(), 0, size, copy * size))
```

```sh
python3 target/gen/clone.py target/gen/xfs/e10.jsonl target/gen/xfs/e100.jsonl
ls -l target/gen/xfs     # e100.jsonl has ten times the size of e10.jsonl
df -h target/gen/xfs     # and takes no room of its own
```

Then measure, with the shipped program:

```sh
# Take the file out of memory. Ten copies are ten times 10 GB there: nothing is shared.
dd of=target/gen/xfs/e100.jsonl oflag=nocache conv=notrunc,fdatasync count=0
# Folders of its own, not yours.
BIGJSON_DATA_DIR=target/gen/data \
  target/x86_64-unknown-linux-musl/release/bigjson --no-cache target/gen/xfs/e100.jsonl &
pid=$!     # of this program, also when another bigjson is running
```

In the page: jump while it is being indexed, wait for the index, then filter on two fields. The memory, in the same terminal:

```sh
echo 5 > "/proc/$pid/clear_refs"                  # the peak begins anew
grep -E 'VmHWM|RssAnon' "/proc/$pid/status"       # when the filter is done
```

At the end:

```sh
kill "$pid" && wait "$pid"
sudo umount target/gen/xfs
rm -r target/gen/xfs.img target/gen/xfs target/gen/clone.py target/gen/data
```
