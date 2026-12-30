# A file on a server

[Open files](files.md) · [limits](limits.md)

```sh
cargo xtask gen --records 1000 --out events.jsonl
```

## What is sent where

**Nothing leaves your computer.** bigjson has no accounts, no telemetry and no update check, and makes no connection to anywhere. The page talks only to the bigjson that served it.

With `--host`, you let other computers on a network reach it. See below.

## Through SSH (recommended)

Run bigjson on the server with `--no-open`, forward its port with SSH, and open the printed link on your own computer.

```sh not run: needs a server
ssh -t -L 4191:127.0.0.1:4191 user@example.com 'bigjson --read-only --no-open --port 4191 /var/log/app.jsonl'
```

With `-t`, bigjson on the server ends when the connection does, also when the network fails. Leave out `--read-only` when you want to edit, and save often: **pending changes are lost with the connection.** The server needs bigjson: see [how to build it](files.md#start). The link holds a token, so use the whole link. When the port on your computer is another one, change the port in the link.

```sh
bigjson --no-open --port 4191 events.jsonl
```

Everything about files then means the disks of the server: paths, the dialog that opens files, and the search for a dropped file. A file that you drop from your own computer is not found there, so bigjson offers to open a copy. The whole file then goes to the server, where bigjson deletes the copy after 7 days.

## The port

bigjson takes the first free port from 4191 to 4290 on `127.0.0.1`, or the port of `--port` (`-p`). Each run has a new random token in its link. The page removes the token from the address bar and keeps a cookie, so open the link that bigjson printed.

## `--host`

`--host <ADDR>` binds that address instead of `127.0.0.1`. It takes an IP address, not a name. **Anyone on the network who has the link can then reach your files**, and the connection is not encrypted. With `--host 0.0.0.0` bigjson prints a link for each network address of the computer. Use SSH instead when you can.

```sh not run: opens a port to the network
bigjson --host 0.0.0.0 --no-open events.jsonl
```

Over such a link, a dropped file is matched by name, size and time only, and you confirm it.

## Limit what the page can reach

`--root <DIR>` limits everything to that folder: browsing, opening, saving and exporting. Give it more than once for more folders. A symbolic link that leads outside does not open. bigjson's own copies and the open session are always allowed.

```sh
bigjson --root . events.jsonl
```

`--read-only` means that bigjson writes to none of your files, and an export can only be downloaded. bigjson still writes its own: settings with the recent files, and for large files the index cache (`--no-cache` turns that off).

```sh
bigjson --read-only --root . events.jsonl
```

## The terminal

bigjson runs until you press Ctrl+C. `-v` or `--verbose` says what it does, never the content of records. With pending changes, the first Ctrl+C names the files and a second one ends without saving them.

| Exit code | When |
|---|---|
| 0 | bigjson was ended, or `--clear-cache` was given alone |
| 1 | None of the given files can be opened and there is no `--session`, or bigjson cannot start, for example because the port of `--port` is in use |
| 2 | A wrong option, too many files, or `--from-pipe` without piped data |
