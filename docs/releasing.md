# How bigjson is released

The first release is `0.2.0`: the viewer, the filter, sessions, field indexes, stages, and exports with queries. It offers no editing.

A version consists of six npm packages: `bigjson`, which holds a small launcher, and one with the program for each platform, `@bigjson/darwin-arm64`, `@bigjson/darwin-x64`, `@bigjson/linux-x64`, `@bigjson/linux-arm64` and `@bigjson/win32-x64`.

**Checked and not checked.** Everything about the packages and the commands was tried on Linux on 2026-12-29. The pages of npm and GitHub could not be opened from there. What this document says about them is from memory and carries the mark **(not checked)**: where the page says something else, the page is right.

## For the owner: about an hour, in this order

### 1. Look the names up on npm (5 minutes)

Open each address in the browser. "404" means that nobody has the name.

- `https://www.npmjs.com/package/bigjson`
- `https://www.npmjs.com/org/bigjson`: the scope `@bigjson`
- `https://www.npmjs.com/package/big-json`: from memory this one exists. npm refuses a new name that differs from an existing one by punctuation alone, and says so only when the package is published **(not checked)**.

What follows from it:

| Found | Do |
|---|---|
| Both names are free, and there is no `big-json` | Go on |
| `big-json` exists | Go on. Step 3 begins with the package `bigjson`, so a refusal comes before anything is published |
| `bigjson` is taken | Tell the coordinator before step 6: the package becomes `@bigjson/bigjson`. It installs the same command, and is started with `npx @bigjson/bigjson`. It is one line in `npm/names.json`, and the README files name it |
| The scope `@bigjson` is taken | Tell the coordinator before step 6 which scope it is to be: also one line in `npm/names.json` |

### 2. The npm account and the scope (15 minutes)

1. `https://www.npmjs.com/signup`, or sign in.
2. Your picture → **Account** → **Two-Factor Authentication** → enable it, with a security key or the fingerprint of the Mac. Save the recovery codes. Publishing asks for it **(not checked)**.
3. Your picture → **Add an Organization** → name `bigjson` → the free plan, "Unlimited public packages" **(not checked)**. This is the scope `@bigjson`, and it is yours from then on.

### 3. How the very first version is published (read now, 2 minutes)

npm can take packages from GitHub without a password ("trusted publishing"). As far as is known, that can be set up only for a package that **exists already** **(not checked: npm's page "Trusted publishing for npm packages" says it)**. So there are two ways:

- **The first version** goes up from your own computer, by hand: step 8. The files are those that GitHub has built and tested.
- **Every later version** goes up from GitHub, after you have done [this once](#later-versions-trusted-publishing).

If npm's page says that a package need not exist, set it up now and leave step 8 to the workflow.

### 4. The environment `npm` and the variable `NPM_PUBLISH` (5 minutes)

On GitHub, in the repository:

1. **Settings → Environments → New environment** → name `npm` → **Configure environment**.
2. Tick **Required reviewers**, add yourself, leave "Prevent self-review" off, **Save protection rules**. In a private repository this may need a paid plan **(not checked)**. If the box is not there, go on without it: publishing then still needs the variable below and a tag.
3. Under **Deployment branches and tags** choose **Selected branches and tags** and add the tag rule `v*`, if it is offered.
4. **Do not make the variable yet.** Without `NPM_PUBLISH` the workflow publishes nothing, which is what the first version needs. Later: **Settings → Secrets and variables → Actions → Variables → New repository variable**, name `NPM_PUBLISH`, value `yes`.

### 5. Decide whether the repository becomes public (10 minutes)

| | Public | Stays private |
|---|---|---|
| A run of the workflow | costs nothing **(not checked)** | about $3 |
| Approval before publishing | on every plan **(not checked)** | may need a paid plan |
| Proof on npm of where a package was built | yes, from the second version on | no |
| The links in the package, "Source and issues" and "report it at" | work | lead nowhere for everybody else |
| What everybody can read | all code, all plans, every branch, every commit with its name **and its mail address** | nothing |

Advice: public, because the package names the address for faults. Look at the last row first: what was public once can be copied and does not come back. To do it: **Settings → General → Danger Zone → Change visibility**. It is best done before step 6.

### 6. Tell the coordinator to go on, then start the run (2 minutes, and one to two hours of waiting)

The coordinator first does [its part](#for-the-coordinator) and gives you the full hash of the commit. Then:

1. If the repository is private: your picture → **Settings → Billing and licensing**: a budget for Actions of at least $10, or the run stops in the middle.
2. **Actions → Release → Run workflow** → branch `main` → **Run workflow**. This is the run that costs about $3. It publishes nothing.
3. It is good when every box but `publish` is green. `publish` is grey: skipped.
4. If a box is red, stop here and give the coordinator the address of the run. bigjson has never run on Windows, and its Rust tests never on macOS, so the first run may well find something. Nothing is lost but the price.

### 7. Look at the result (3 minutes)

Open the job `assemble` → the step **Check the packages**. No row says `FAILED` or `not run`. The rows with `look` are for you: old measurements are expected there, see [below](#what-the-check-says). The row `versions` says `0.2.0`.

### 8. Publish the first version by hand (10 minutes)

**From here on it cannot be taken back.** The files stay on GitHub for 7 days only.

1. On the page of the run, below **Artifacts**, download `packages`. Unpack it. It holds the folders `main` and `platforms`.
2. In a terminal, in that folder, with Node 22 or later:

   ```sh
   npm login
   npm whoami                       # your name on npm
   ls main platforms                # one file, and five
   npm publish ./main/*.tgz --access public
   ```

   npm asks for your fingerprint or key. `bigjson` goes first **this one time**, because its name is the one that npm may refuse; if it does, stop: nothing is published, and step 1 says how it goes on.
3. At once the other five, because `bigjson` finds no program until they are there:

   ```sh
   for file in ./platforms/*.tgz; do npm publish "$file" --access public || break; done
   ```

4. Try it, in an empty folder:

   ```sh
   npx --yes bigjson@0.2.0 --version    # bigjson 0.2.0
   ```

### 9. The tag (3 minutes)

A tag `v…` starts the workflow once more, which would cost another $3 for nothing. So:

1. **Actions → Release → `…` → Disable workflow.**
2. `git tag v0.2.0 <the hash of step 6> && git push origin v0.2.0`
3. **Enable workflow** in the same place.

Then tell the coordinator that it is out.

## Later versions: trusted publishing

Once, for each of the six packages, on npm: the package → **Settings → Trusted publishing → GitHub Actions** **(not checked)**:

| Field | Value |
|---|---|
| Organization or user | `nullseal` |
| Repository | `bigjson` |
| Workflow filename | `release.yml` |
| Environment name | `npm` |

Then make the variable `NPM_PUBLISH` of step 4. From memory it needs npm 11.5.1 or later, which Node 24 of the workflow brings **(not checked)**.

From then on a version is: the coordinator raises it, you push the tag, GitHub builds, tests and checks, you approve `publish` on the page of the run, and it goes up: the platforms first, `bigjson` last. No run by hand is needed before, but it is wise after large changes.

## For the coordinator

### What must be true before

| What | Who | Where the proof is |
|---|---|---|
| The page offers no editing | the package that hides it | its pull request |
| All checks of the rules for sessions pass on the commit | a session on Linux | its report |
| No fault is open that the release must not have | coordinator | `docs/HANDOFF.md`, "Held faults" |
| The tests pass on macOS and Windows | GitHub | step 6 |
| The packages are right | `node npm/check.mjs`, here and in the run | step 7 |
| The names, the scope, public or private (questions a and d of the design spec) | owner | steps 1, 2 and 5 |
| 15 minutes with a screen reader | owner | before 1.0; not needed for 0.2.0 |

### Raise the version

On a branch, and merged like everything else:

```sh
sed -i 's/^version = "0.0.0"$/version = "0.2.0"/' Cargo.toml          # [workspace.package]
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
| licences | each crate has one that fits, and `THIRD-PARTY.txt` in each platform package is that of these sources. The three fonts have OFL-1.1, and their texts are in it |
| contents | exactly the files that belong there; each program is for its system; those for Linux need nothing of the computer. `look` when platforms are missing: only GitHub has them all |
| size | at most 10 MB for each package |
| secrets | no home folder, no build folder, no user name, host name or address of this machine. A folder of GitHub's own machines is `look`: everybody knows them |
| no network | the program opens a file and shows its page in a network with nothing in it but 127.0.0.1 |
| smoke | `npm/smoke.mjs`, both levels, for the platform of this machine |
| documents | the tables of `docs/measurements/` were taken on this program. **For 0.2.0 this is a warning only**: the tables are being made anew, and any later change below `crates/` makes them old again. For 1.0 it is to be a failure, and `cargo xtask guide` comes to it |
| tree | everything is committed |

### After the release

- Set `docs/HANDOFF.md` and "State" in the README right: from then on there is something to install.
- Raise the version for the next one only when it is due.

## What can be undone, and what not

| Step | Undo |
|---|---|
| The organization on npm, the environment, the variable | delete them |
| A run of the workflow | its price is spent; nothing else stays. Its files go after 7 days |
| The repository is public | it can be made private again, but copies of it remain |
| The tag | `git push --delete origin v0.2.0`, as long as nobody uses it |
| **A version on npm** | **no.** A number that was used once is used for ever, also after a deletion |

From memory, a version can be deleted (`npm unpublish <name>@0.2.0`) for 72 hours and while no other package needs it, and the name of a package that was deleted whole is closed for a day **(not checked)**. `bigjson` needs the five others, so they cannot go before it. Better in nearly every case:

```sh
npm deprecate bigjson@0.2.0 "It has a fault. Use 0.2.1."
```

It stays there, and everybody who installs it sees the sentence. `npm deprecate bigjson@0.2.0 ""` takes it back. Then release `0.2.1`. To let everybody get the version before it again at once: `npm dist-tag add bigjson@<version> latest`.

## When it breaks in the middle

**The run is red before `publish`.** Nothing is out. When one job failed for a reason that is not ours (no network, no machine): **Re-run failed jobs** on the page of the run; what has passed is not paid for again. Otherwise it needs a mend, a merge and a new run. A tag that stands on the wrong commit is deleted and set anew; that is allowed as long as nothing with that version is on npm.

**Some of the packages are out and one failed.** Read the sentence of npm first: it is mostly the login or the scope. Never raise the version for this, and never build again: the six files belong together, and the missing ones are still in the artifact `packages`.

- By hand: publish only the missing files, one command for each. The loop of step 8 begins with the first again, and npm refuses what is there already ("cannot publish over the previously published versions"): that is harmless, but it stops the loop.
- From GitHub: **Re-run failed jobs does not help here**, for the same reason. Download `packages`, and publish what is missing by hand: the platforms first, `bigjson` last.
- In the usual order, with `bigjson` last, nobody notices the gap: the old version still works. In the first release `bigjson` is out already, and says that there is no program for the system until its package is there. If a package cannot be published the same day, deprecate `bigjson@0.2.0` until it is.
- When the 7 days are over, the files are gone. Then a new run and a new patch version for all six.

**All six are out, and it does not start on one system.** `npm deprecate`, mend, and a patch version for all six. The packages of one version belong together: there is no way to renew a single one.
