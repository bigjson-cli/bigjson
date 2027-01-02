# How bigjson is released

The first release is `0.2.0`: the viewer, the filter, editing and saving, sessions, and exports with queries. The schema check comes later, and so do indexes on fields: the program has them, the page does not. A session of an earlier version can have stages: each list opens with them as one filter. On Windows, Save in place is off, and `Save as…` takes its place: only automated tests have saved files there.

A version consists of six npm packages: `@bigjson/cli`, which holds a small launcher and gives the command `bigjson`, and one with the program for each platform, `@bigjson/darwin-arm64`, `@bigjson/darwin-x64`, `@bigjson/linux-x64`, `@bigjson/linux-arm64` and `@bigjson/win32-x64`.

**Checked and not checked.** The packages and the commands were tried on Linux on 2026-12-29. The rules of npm and GitHub were looked up in their documents on the same day. Where to click is from memory: where a page looks different, the page is right. What nobody has looked up carries the mark **(not checked)**.

## For the owner: about an hour, in this order

### 1. Sign in to npm and see that the scope is yours (5 minutes)

The names were looked up on 2026-12-29. No package has the name `bigjson`, but `big-json` exists since 2017, and npm most likely refuses a new name that differs from another one by punctuation alone. So the plain name is not used: the package is `@bigjson/cli`, and it is started with `npx @bigjson/cli`. The scope `@bigjson` exists, with no public package in it, and is yours. An organization that has public packages only is free. Nobody has checked yet that you may publish there:

1. In a terminal, with Node 22 or later (`node --version`):

   ```sh
   npm login
   npm org ls bigjson     # your name, and "owner" or "admin" behind it
   ```

2. The page `https://www.npmjs.com/settings/bigjson/members` says the same **(not checked)**. If `bigjson` is the name of your account and not of an organization, the scope is yours without that, and the command says that there is no such organization.
3. If neither is so, stop and tell the coordinator before step 6. The names stand in `npm/names.json`; the two README files and `web/src/banner.ts` repeat the first one, and tests and the row `names` of the check say where one was forgotten.

### 2. The second factor (10 minutes)

On npm: your picture → **Account** → **Two-Factor Authentication** → enable it, with a security key or the fingerprint of the Mac. Save the recovery codes. npm lets nobody publish by hand without it. A token is not needed: make none.

### 3. How the very first version is published (read now, 2 minutes)

npm can take packages from GitHub without a password ("trusted publishing"). That can be set up only for a package that **exists already**. So there are two ways:

- **The first version** goes up from your own computer, by hand: step 8. The files are those that GitHub has built and tested.
- **Every later version** goes up from GitHub, after you have done [this once](#later-versions-trusted-publishing).

### 4. The repository is public (nothing to do)

So GitHub said on 2026-12-30. A run of the workflow costs nothing, everybody can follow the links in the package, and npm can show where a package was built, from the second version on. Everybody can also read all code, all plans, every branch, and every commit with its name and its mail address. Were it private again, a run would cost about $4, and the approval of step 5 would need GitHub Enterprise.

### 5. The environment `npm` and the variable `NPM_PUBLISH` (5 minutes)

On GitHub, in the repository:

1. **Settings → Environments → New environment** → name `npm` → **Configure environment**.
2. **Not needed; the owner decided on 2026-12-30 to go without it.** Then the coordinator asks before each tag, and nothing is published without a yes. Who wants GitHub to ask as well: tick **Required reviewers**, add yourself, leave "Prevent self-review" off, **Save protection rules**. **Without that box nobody is asked before a version is published: the variable `NPM_PUBLISH` and the tag are the only gates.** Whoever may push a tag may then publish.
3. Under **Deployment branches and tags** choose **Selected branches and tags** and add the tag rule `v*`, if it is offered.
4. **Do not make the variable yet.** Without `NPM_PUBLISH` the workflow publishes nothing, which is what the first version needs. Later: **Settings → Secrets and variables → Actions → Variables → New repository variable**, name `NPM_PUBLISH`, value `yes`.

### 6. Tell the coordinator to go on, then start the run (2 minutes, and one to two hours of waiting)

The coordinator first does [its part](#for-the-coordinator) and gives you the full hash of the commit. Then:

1. **Actions → Release → Run workflow** → the branch that the coordinator names → **Run workflow**. It publishes nothing. That branch stays on the commit of the release, so that work can go on elsewhere.
2. It is good when every box but `publish` is green. `publish` is grey: skipped.
3. If a box is red, stop here and give the coordinator the address of the run. When a box says that no machine was found for it, **Re-run failed jobs** is enough.

How long the builds took on 2026-12-30: Linux 18 to 21 minutes, the Mac with an Apple chip 21 to 25, Windows 25 to 37, the Mac with an Intel chip 44 to 55. They run side by side.

**How far the runs have come (2026-12-31).** The [test build of a18cd9a6](https://github.com/bigjson-cli/bigjson/actions/runs/52883369018) was green on all five systems at the first attempt, in 59 minutes:

| System | Rust tests passed | Failed | Ignored | Minutes of the job |
|---|---|---|---|---|
| linux-x64 | 3,518 | 0 | 3 | 26 |
| linux-arm64 | 3,518 | 0 | 3 | 23 |
| win32-x64 | 3,290 | 0 | 3 | 25 |
| darwin-x64 | 3,461 | 0 | 3 | 46 |
| darwin-arm64 | 3,461 | 0 | 3 | 25 |

In `assemble` every row was `ok`, `no network` too, but for `documents`, which said `look`. The largest package has 7,312,980 bytes. The start test was green on all five. `publish` was skipped. The job checks out one commit only, so `documents` cannot tell the age of a table of an earlier commit: it will say `look` in the build of the release, too, and that stops nothing.

The [test build of b7ac0df9](https://github.com/nullseal/bigjson/actions/runs/52875598453) before it was green at its second attempt, because GitHub had no Mac with an Apple chip free at the first.

### 7. Look at the result (3 minutes)

1. **The commit.** At the top of the page of the run stands the commit that was built, in seven letters and digits. Click on it: the full hash must be the one that the coordinator gave you in step 6. If it is another one, **stop**: somebody has merged meanwhile, and these packages are not the ones that were looked at. Tell the coordinator.
2. Open the job `assemble` → the step **Check the packages**. No row says `FAILED` or `not run`. The rows with `look` are for you: old measurements are expected there, see [below](#what-the-check-says). The row `versions` says `0.2.0`.

### 8. Publish the first version by hand (10 minutes, and twice up to 15 of waiting)

The files stay on GitHub for 7 days only. **What is published from point 3 on cannot be taken back.**

1. On the page of the run, below **Artifacts**, download `packages`. Unpack it. It holds the folders `main` and `platforms`.
2. Start the program from these files once, on your Mac, in that folder (with an Intel chip it is `darwin-x64`):

   ```sh
   mkdir try && tar -xzf platforms/bigjson-darwin-arm64-0.2.0.tgz -C try
   xattr -cr try                          # a browser marks what it loads, and macOS then refuses it
   ./try/package/bigjson --version        # bigjson 0.2.0
   ./try/package/bigjson <a file of yours>
   ```

   The page opens and shows your file; Ctrl+C ends it. If not, stop: nothing is published yet.
3. In a terminal, in that folder, with Node 22 or later. npm asks for your fingerprint or key:

   ```sh
   npm login
   npm whoami                       # your name on npm
   ls main platforms                # one file, and five
   for file in ./platforms/*.tgz; do npm publish "$file" --access public || break; done
   ```

4. **Wait.** npm looks through each new version for malware before anybody can install it. That takes about 5 minutes, sometimes 15 and more, and a package can be held until a person has looked at it. Until then "not found" is no fault. Open the page of each of the five, such as `https://www.npmjs.com/package/@bigjson/linux-x64`.
5. Only when all five can be seen, the main one:

   ```sh
   npm publish ./main/*.tgz --access public
   ```

   In this order nobody can install a `@bigjson/cli` that finds no program. This holds for every version.
6. Wait for its page too, up to 15 minutes. Then try it, in an empty folder:

   ```sh
   npx --yes @bigjson/cli@0.2.0 --version    # bigjson 0.2.0
   ```

### 9. The tag (3 minutes)

A tag `v…` starts the workflow once more, for nothing. So:

1. **Actions → Release → `…` → Disable workflow.**
2. `git fetch origin && git tag v0.2.0 <the hash of steps 6 and 7> && git push origin v0.2.0`
3. **Enable workflow** in the same place.

Then tell the coordinator that it is out.

## Later versions: trusted publishing

Once, for each of the six packages, on npm: the package → **Settings → Trusted publishing → GitHub Actions**. With npm 11.10 or later `npm trust` does it from the terminal: `npm trust --help` says how.

| Field | Value |
|---|---|
| Organization or user | `bigjson-cli` |
| Repository | `bigjson` |
| Workflow filename | `release.yml` |
| Environment name | `npm` |

Then make the variable `NPM_PUBLISH` of step 5. Publishing like this needs npm 11.5.1 and Node 22.14 or later. The workflow takes Node 24, which brings one that is new enough **(not checked)**.

From then on a version is: the coordinator raises it, you push the tag, GitHub builds, tests and checks, and it goes up. Without required reviewers (step 5) nobody asks: the tag alone publishes. With them you approve `publish` on the page of the run, and compare its commit before that, as in step 7. Tag only the hash that the coordinator gave you. The order is: the platforms first, then the workflow waits until npm shows all five, for 30 minutes at most, and `@bigjson/cli` last. No run by hand is needed before, but it is wise after large changes.

## For the coordinator

### What must be true before

| What | Who | Where the proof is |
|---|---|---|
| All checks of the rules for sessions pass on the commit | a session on Linux | its report |
| The Rust tests pass for the shipped Linux program, too: `cargo test --workspace --release --no-fail-fast --target x86_64-unknown-linux-musl`. It has another allocator than the normal build | a session on Linux | its report |
| The maps of the features are true: `node docs/spec/tools/check.mjs` and `node --test docs/spec/tools/*.test.mjs` name no error on the commit | coordinator | `docs/contributing.md`, "The feature maps" |
| No fault is open that the release must not have | coordinator | the hand-off in the workspace repository, "Held faults" |
| The tests pass on macOS and Windows | GitHub | step 6 |
| The packages are right | `node npm/check.mjs`, here and in the run | step 7 |
| The owner may publish in the scope | owner | step 1 |
| 15 minutes with a screen reader | owner | before 1.0; not needed for 0.2.0 |

### Raise the version

On a branch, and merged like everything else:

```sh
sed -i 's/^version = ".*"$/version = "0.2.0"/' Cargo.toml             # the one in [workspace.package]
(cd web && npm version 0.2.0 --no-git-tag-version)                    # package.json and package-lock.json
cargo metadata --format-version 1 > /dev/null                         # Cargo.lock
(cd fuzz && cargo metadata --format-version 1 > /dev/null)            # its Cargo.lock
git diff --stat                                                       # these five files and no other
cargo test -p xtask --test npm                                        # all_versions_are_the_same
```

On a Mac `sed` is `sed -i ''`.

### Try it on Linux

```sh
(cd web && npm ci && npm run build)
rustup target add x86_64-unknown-linux-musl     # and musl-tools from apt
export RUSTFLAGS="--remap-path-prefix=$HOME/.cargo=cargo"
cargo build --release -p bigjson --target x86_64-unknown-linux-musl
unset RUSTFLAGS
mkdir -p target/npm-in/linux-x64
cp target/x86_64-unknown-linux-musl/release/bigjson target/npm-in/linux-x64/
node npm/check.mjs --write-licences target/npm-in
cargo xtask npm --binaries target/npm-in --out target/npm --only linux-x64
node npm/check.mjs
```

Without the flag the program names the home folder of whoever built it, in the messages of its crates, and the check says so.

### What the check says

`ok`; `FAILED`; `not run`, when this machine should be able to do it and could not, which also ends with code 1; and `look`, which is for a person and stops nothing.

| Row | Looks at |
|---|---|
| versions | the repository and all packages have one version |
| names | the README files and the page name the package of `npm/names.json` |
| licences | each crate has one that fits, and `THIRD-PARTY.txt` in each platform package is that of these sources. The three fonts have OFL-1.1, and their texts are in it |
| contents | exactly the files that belong there; each program is for its system; those for Linux need nothing of the computer. `look` when platforms are missing: only GitHub has them all |
| size | at most 10 MB for each package |
| secrets | no home folder, no build folder, no user name, host name or address of this machine. A folder of GitHub's own machines is `look`: everybody knows them |
| no network | the program opens a file and shows its page in a network with nothing in it but 127.0.0.1 |
| smoke | `npm/smoke.mjs`, both levels, for the platform of this machine |
| documents | the tables of `docs/measurements/` were taken on this program. **For 0.2.0 this is a warning only**: the tables are being made anew, and any later change below `crates/` makes them old again. For 1.0 it is to be a failure, and `cargo xtask guide` comes to it |
| tree | everything is committed |

### After the release

- Set the hand-off in the workspace repository and "State" in the README right: from then on there is something to install.
- Set the new `release` line in each map of `docs/spec/`, and build the page of the flows again: `node docs/spec/tools/page.mjs`.
- Raise the version for the next one only when it is due.

## What can be undone, and what not

| Step | Undo |
|---|---|
| The environment, the variable | delete them |
| A run of the workflow | nothing stays. Its files go after 7 days |
| The repository is public | it can be made private again, but copies of it remain |
| The tag | `git push --delete origin v0.2.0`, as long as nobody uses it |
| **A version on npm** | **no.** A number that was used once is used for ever, also after a deletion |

A version can be deleted (`npm unpublish <name>@0.2.0`) within 72 hours, and only while no other public package depends on it. The name of a package that was deleted whole is closed for 24 hours. While npm still looks through a version, neither `npm unpublish` nor `npm deprecate` works. `@bigjson/cli` needs the five others, so they cannot go before it. Better in nearly every case:

```sh
npm deprecate @bigjson/cli@0.2.0 "It has a fault. Use 0.2.1."
```

It stays there, and everybody who installs it sees the sentence. `npm deprecate @bigjson/cli@0.2.0 ""` takes it back. Then release `0.2.1`. To let everybody get the version before it again at once: `npm dist-tag add @bigjson/cli@<version> latest`.

## When it breaks in the middle

**The run is red before `publish`.** Nothing is out. When one job failed for a reason that is not ours (no network, no machine): **Re-run failed jobs** on the page of the run; what has passed does not run again. Otherwise it needs a mend, a merge and a new run. A tag that stands on the wrong commit is deleted and set anew; that is allowed as long as nothing with that version is on npm.

**Some of the packages are out and one failed.** Read the sentence of npm first: it is mostly the login or the scope. Never raise the version for this, and never build again: the six files belong together, and the missing ones are still in the artifact `packages`.

- By hand: publish only the missing files, one command for each. The loop of step 8 would stop at the first file that is there already ("cannot publish over the previously published versions"), which is harmless.
- From GitHub: **Re-run failed jobs does not help here**, for the same reason. Download `packages`, and publish what is missing by hand: the platforms first, `@bigjson/cli` last.
- `@bigjson/cli` goes last, so nobody notices the gap: the old version still works, and before the first one there is nothing to install.
- The step **Wait until npm shows the platform packages** has given up after 30 minutes: it names the packages that npm does not show yet. Wait until their pages are there, and then publish `@bigjson/cli` by hand, as in step 8.
- When the 7 days are over, the files are gone. Then a new run and a new patch version for all six.

**npm does not find a package that was just published.** Wait 15 minutes and look at its page: npm is still looking through it. This holds for all six. If it takes longer, a person at npm may be looking at it: read your mail from npm, and do not publish again or raise the version. While a platform package is held, do not publish `@bigjson/cli`: on that system it would find no program. `npm deprecate` and `npm unpublish` do not work on the held version until it is through.

**All six are out, and it does not start on one system.** `npm deprecate`, mend, and a patch version for all six. The packages of one version belong together: there is no way to renew a single one.
