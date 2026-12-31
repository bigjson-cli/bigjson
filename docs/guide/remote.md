# A file on a server

[Open files](files.md) · [limits](limits.md)

```sh
cargo xtask gen --records 1000 --out events.jsonl
```

## What is sent where

**Nothing leaves your computer.** bigjson has no accounts, no telemetry and no update check, and makes no connection to anywhere. The page talks only to the bigjson that served it.

With `--host`, you let other computers on a network reach it. Use [SSH](#through-ssh-recommended) instead when you can.

## Through SSH (recommended)

Run bigjson on the server with `--no-open`, forward its port with SSH, and open the printed link on your own computer.

```sh not run: needs a server
ssh -t -L 4191:127.0.0.1:4191 user@example.com 'bigjson --no-open --port 4191 /var/log/app.jsonl'
```

With `-t`, bigjson on the server ends when the connection does, also when the network fails. Save often: **pending changes are lost with the connection.** The server needs bigjson: see [how to build it](files.md#start). The link holds a token, so use the whole link. When the port on your computer is another one, change the port in the link.

```sh
bigjson --no-open --port 4191 events.jsonl
```

Everything about files then means the disks of the server: paths, the dialog that opens files, and the search for a dropped file. A file that you drop from your own computer is not found there, so bigjson offers to open a copy. The whole file then goes to the server, where bigjson deletes the copy after 7 days.

## The port

bigjson takes the first free port from 4191 to 4290 on `127.0.0.1`, or the port of `--port` (`-p`). Each run has a new random token in its link. The page removes the token from the address bar and keeps a cookie, so open the link that bigjson printed.

## `--host`

The safer way to reach bigjson from another computer is the SSH tunnel above: bigjson then listens on `127.0.0.1` alone.

`--host <ADDR>` binds that address instead of `127.0.0.1`. It takes an IP address, not a name. With `--host 0.0.0.0` bigjson prints a link for each network address of the computer.

- **Nothing but the key in the link keeps other computers out. There is no password.** Whoever has the link can list every folder, open every file that you can read, and change or write files wherever you can write. No option limits that.
- **The link is `http://`, and not encrypted.** Whoever can read the traffic of the network can read the key and the records.

```sh not run: opens a port to the network
bigjson --host 0.0.0.0 --no-open events.jsonl
```

Over such a link, a dropped file is matched by name, size and time only, and you confirm it.

## What the page can reach

The page can open every file that your user can read, and save to every file that your user can write. No option limits that. To allow less, start bigjson as a user who may do less.

bigjson starts two kinds of programs: the browser at the start, unless `--no-open` is given, and what [shows a file in its folder](files.md#show-a-file-in-its-folder). On macOS it also asks `mdfind` for a file that you dropped. The page only names a file that is open, never a path or a program, and a page on another computer cannot ask for it, unless it comes through a tunnel or a proxy that ends on the computer of bigjson: such a page looks like one from there. bigjson that was started over SSH does not offer it at all.

bigjson also writes files of its own: settings with the recent files, and for large files the index cache (`--no-cache` turns that off).

## The terminal

bigjson runs until you press Ctrl+C. `-v` or `--verbose` says what it does, never the content of records. With pending changes, the first Ctrl+C names the files and a second one ends without saving them.

| Exit code | When |
|---|---|
| 0 | bigjson was ended, or `--clear-cache` was given alone |
| 1 | None of the given files can be opened and there is no `--session`, or bigjson cannot start, for example because the port of `--port` is in use |
| 2 | A wrong option, too many files, or `--from-pipe` without piped data |
