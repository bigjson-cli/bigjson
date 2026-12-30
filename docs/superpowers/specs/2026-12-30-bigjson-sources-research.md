# Extensions and other file formats: research

Two items of the roadmap, asked for by the owner on 2026-12-30:

1. **Extensions:** open data from other places, such as AWS or MongoDB.
2. **Import:** open CSV and other structured files as JSON.

**Nothing here is built before the owner asks for it.** This document is the research and a proposal, not a design. Each item gets its own design first.

## 1. In short

- Most places that hold JSON have an official program that prints JSON or JSONL. bigjson can show that already with `--from-pipe`. So an extension does not have to speak to a database. It has to start the right program, and to say what it prints.
- **Advice for extensions:** a small description file for each source, and no code. bigjson shows a form, starts the program that the user has installed, and shows the records while they arrive. The program does the login, so bigjson never keeps a password.
- **Advice for import:** turn the file into a JSONL copy when it is opened. Then filters, stages, indexes, editing and export work on it without a change.
- **Compressed files (`.gz`, `.zst`) come first.** The exports of DynamoDB and the log files of CloudTrail are compressed, and exports of BigQuery can be, so both items need it.

## 2. What works today

| Source | Command |
|---|---|
| MongoDB | `mongoexport --config=mongo.yaml --collection=orders \| bigjson --from-pipe` |
| A file on S3 | `aws s3 cp s3://bucket/events.jsonl - \| bigjson --from-pipe` |
| The same, compressed | `aws s3 cp s3://bucket/events.jsonl.gz - \| gunzip \| bigjson --from-pipe` |
| GitHub | `gh api --paginate 'repos/OWNER/REPO/issues' --jq '.[]' \| bigjson --from-pipe` |
| Kubernetes | `kubectl logs -f my-pod \| bigjson --from-pipe` |
| The Linux journal | `journalctl -o json \| bigjson --from-pipe` |

What a pipe cannot do, and an extension could:

- start from the page, not from the terminal
- open more than one source at a time (standard input can be read once)
- have a name: today it is always `stdin`
- read again with one click, and remember in a session how the data came
- say that the other program failed, and why: today "killed" and "finished" look the same

## 3. Sources

**Checked:** *docs* = in the documentation of the maker. *other* = found elsewhere only. *run* = tried here. *no* = known, but not confirmed; to be checked in the design.

### Databases

| Source | Program | What it prints | Take care | Checked |
|---|---|---|---|---|
| MongoDB | `mongoexport` | JSONL on standard output | Types are written as `{"$oid": …}`, `{"$date": …}`. The password belongs into the file of `--config`: in the command, other users of the computer can see it | docs; one record on a line: other |
| DynamoDB, small | `aws dynamodb scan` | one document with a list `Items` | Values are written as `{"S": "text"}`, `{"N": "5"}` | no |
| DynamoDB, large | export to S3 | compressed JSONL in many files | The same way of writing values, each record inside `Item` | docs |
| PostgreSQL 19 | `COPY … TO STDOUT (FORMAT json)` | JSONL | New in version 19 | other |
| PostgreSQL before 19 | `psql -At -c "SELECT row_to_json(t) FROM …"` | JSONL | Not through plain `COPY`: it doubles each `\` and breaks the JSON | other |
| MySQL | `mysqlsh --sql --result-format=ndjson` | JSONL | | docs |
| SQLite | `sqlite3` with `.mode json` | one list | | docs |
| ClickHouse | `clickhouse-client`, `FORMAT JSONEachRow` | JSONL | | docs |
| DuckDB | `.mode jsonlines` | JSONL | Also reads many other formats, see section 6 | docs |
| Elasticsearch | `esdump`, `elasticdump` | JSONL | No program of the maker. The maker advises `search_after` with a point in time, not `scroll` | docs, other |
| CouchDB | `_changes?feed=continuous` over HTTP | JSONL, without an end | Empty lines come in between | docs |
| Cosmos DB | the desktop data migration tool | JSON | One report says that it fails above 50,000 records | docs, other |
| BigQuery | `bq extract`, format `NEWLINE_DELIMITED_JSON` | JSONL files on Cloud Storage, not on standard output | Whole numbers of 64 bits are written as texts | docs |
| Snowflake, Firestore, Redis | | | | no |

### Logs and streams

| Source | Program | What it prints | Take care | Checked |
|---|---|---|---|---|
| CloudWatch Logs | `aws logs filter-log-events` | one document with a list `events` | The record of the program is a text inside `message`. The filter reads it already: `json(message).status == 500` | no |
| CloudTrail | files on S3 | compressed documents with a list `Records` | Many small files | docs |
| Google Cloud Logging | `gcloud logging read --format=json` | JSON | Only the last day, if nothing is said | docs |
| Loki | `logcli query --output=jsonl` | JSONL | Only 30 lines, if nothing is said | docs |
| Kafka | `kcat -C -J -e` | JSONL with topic, offset and `payload` | Without `-e` it goes on without an end | docs, each option for itself |
| The Linux journal | `journalctl -o json` | JSONL | A field that is not text becomes a list of numbers | docs |
| Kubernetes, Docker | `kubectl logs`, `docker logs` | what the program in it writes | Often JSON and other lines together | no |

### Files and services

| Source | Program | What it prints | Take care | Checked |
|---|---|---|---|---|
| S3 | `aws s3 cp <address> -` | the file as it is | Not for a whole folder | docs |
| Google Cloud Storage, Azure Blob Storage | `gcloud storage cat`, `az storage blob download` | the file as it is | | no |
| GitHub | `gh api --paginate … --jq '.[]'` | JSONL | Without `--jq` one list for each page | run |
| Hugging Face | their download program | JSONL files | Private data needs a key | other |
| A web address | `curl` | what the address gives | | no |
| Services with a Singer "tap", such as shops or CRMs | the tap | JSONL: lines of the kinds `SCHEMA`, `RECORD`, `STATE` | Only the lines `RECORD` hold data | docs |

**Three shapes are enough for all of them:** JSONL; one document with the list at a known place; JSONL where the record is inside a field.

**A limit of the AWS program:** it builds the whole answer in memory before it prints JSON. For a large table the export to S3 is the right way.

## 4. Ways to build extensions

| Way | For | Against |
|---|---|---|
| **A. A description file that names a program** | No code to trust. Uses the login that is there. A new source is a file of ten lines | The user has to install the program |
| B. Own programs named `bigjson-source-…`, as `kubectl` and `gh` have them | Can also list tables and buckets | Code of others runs with all rights of the user. Kubernetes warns that such programs are not checked |
| C. Everything built into bigjson | Nothing to install | bigjson keeps passwords, follows each change of each service, and grows: it is 6.6 MB compressed now, of 10 MB allowed |
| D. WebAssembly in a closed box | Safe for code of others | It cannot start the programs of section 3, and logins would have to be handed in |

**Advice: A.** B comes for free later, because a description file can name any program that prints JSON.

How such a file could look (not decided):

```toml
name = "MongoDB"
program = "mongoexport"
arguments = ["--config={login}", "--collection={collection}", "--query={query}"]
output = "jsonl"

[fields.login]
label = "File with the connection"
kind = "file"

[fields.collection]
label = "Collection"

[fields.query]
label = "Query"
optional = true
```

In the page: `Open` gets a second way beside files. It lists the sources and says which programs are installed. Then come the form, the finished command to read, and `Open`. The records arrive as they do from a pipe. The file has the name of the source, and the buttons `Stop` and `Read again`.

## 5. Safety

Today the page can ask the server to read and write files. With extensions it can ask it to start programs. That is a new power, so these rules belong into the design:

- **No shell.** The program gets a list of arguments. What the user types is always one argument.
- **What is typed cannot become an option.** A value stands behind `--name=`, or it may not begin with `-`.
- **The command is shown before it runs,** and nothing runs by itself: not when a session opens, and not when a project folder brings a description file. Such a file from a project is asked about first, with its command.
- **Only from this computer.** With `--host` for others, no program is started.
- **No password** in a session, in the history or in the log. A field for one names a file, or a variable of the environment.
- **Only reading.** Changes stay in the copy. Nothing is written back to the source.
- **A limit is filled in** where a source can be large or costs money for each question.
- **Before and while it reads:** room on the disk is checked, and `Stop` ends the program.

## 6. Other file formats

"Library" is the state on crates.io on 2026-12-30.

| Format | Becomes | Library | Step |
|---|---|---|---|
| `.gz`, `.zst` around any other format | the file inside | `flate2` 1.2 (MIT/Apache), `zstd` 0.14 (BSD) | 1 |
| CSV, TSV and other separators | one record for each line | `csv` 1.4 (Unlicense/MIT) | 1 |
| Excel `.xlsx` | one list for each sheet | `calamine` 0.41 (MIT) | 2 |
| SQLite | one list for each table | `rusqlite` 0.44 (MIT) | 2 |
| YAML, also with several documents | one record for each document | `saphyr` 0.5 (MIT/Apache); young, to be looked at | 2 |
| Log lines `key=value` | one record for each line | small, own code | 2 |
| Parquet | one record for each row | `parquet` 60 (Apache); large, its size must be measured | 3 |
| Avro | one record for each row | `apache-avro` 0.23 (Apache) | 3 |
| BSON from `mongodump` | one record for each document | `bson` 3.1 (MIT) | 3 |
| XML | needs rules for attributes and repeated names | `quick-xml` 0.43 (MIT) | 3 |

A format that makes bigjson too large can be an extension: its program is then, for example, DuckDB, and its field is a file.

### How a file is imported

- **A copy as JSONL,** beside the copies of piped data. The file itself is never changed. To read CSV without a copy would touch the index, the filter, editing and saving, so it is not advised.
- The copy is larger than the table, because each record repeats the names. bigjson says how much room it needs before it begins.
- **The way back** is the export, which writes CSV and TSV already.
- **In a session** the file is named with its import. If it changed, the page offers to import it again.

### Simple steps while importing

**Wish of the owner (2026-12-30):** simple operations on the way in, first of all **flatten**. And it could work in stages: import, choose one file, flatten it, then the next stage, with other files added.

So an import is a short list of stages. Each stage takes files, or the result of the stage before it, does one thing, and shows the first records of its result. `{"user": {"id": 7}}` becomes `{"user.id": 7}` in a flatten stage.

| Stage | What it does | |
|---|---|---|
| Flatten | A field inside an object becomes a field of the record: `user.id` | asked for |
| Add files | Puts the records of other files behind those of the stage before | asked for |
| Filter | Keeps the records that match. The stage that exists today | proposal |
| Build objects | The way back: `user.id` becomes an object again | proposal |
| One record for each item | A list of 3 items gives 3 records, each with the other fields | proposal |
| Fields | Keep, leave out, rename | proposal |
| Type | Text to number and the like. What does not fit stays, and is counted | proposal |

What to take care of:

- **It is not the stage of today.** A stage today only filters, keeps no copy, and shows records of the file itself. These stages make new records, so the end of the list is written as one JSONL copy, like every import. The files themselves are never changed.
- **The stages are kept** with the copy and in the session. If a file changed, the page offers to run them again. A stage can be changed later; everything after it is made anew.
- **For JSON and JSONL too,** not only for CSV.
- **Two fields with one name.** `{"user.id": 1, "user": {"id": 2}}` flattens to the same name twice. The page counts such records and asks once which value stays. Nothing is lost without a word.
- **Lists stay lists** when a record is flattened. `One record for each item` is a stage of its own, because it changes the number of records.
- **A name with a dot is filtered in quotes:** `."user.id" == 7`. That works today, but nobody guesses it. A click on the field writes it, and `user.id` alone, which means `id` inside `user`, should offer it.
- **Its place on the page.** The simple view does not show stages. The stages of an import belong into the dialog of the import, not into the bar above the records.

### Rules for CSV and TSV

A dialog shows the first 20 lines as records, and follows each change of the settings.

| Point | Advice |
|---|---|
| Separator, quotes, line of names | Found from the first lines, as DuckDB does it. Can be set |
| Numbers | **No character is lost.** `42` and `1.10` become numbers, written as they are. `007`, `+49 …` and `1,5` stay texts |
| A column with both | A column is a number if all looked-at cells are. A later cell that is none stays a text, and the page says how many there are |
| `true`, `false` | Become truth values |
| Dates | Stay texts |
| An empty cell | `null`, as the export writes it. `""` in quotes is an empty text |
| Names with a dot | The export writes `who.id` for an object inside. A switch makes objects of such names again. It is off, because other tables have names such as `Nr.` |
| A list or an object in a cell | A switch reads it as JSON |
| The `'` that the export puts before `=`, `+`, `-`, `@` | A switch takes it away |
| Lines with too few or too many cells | Kept. What is too much goes into a field of its own, and the page says how many there are |
| Other encodings | UTF-16 and Windows-1252 are read here, because the file is written anew anyway |

## 7. Order

Both items wait until the owner asks. If they are built, this order has the fewest detours:

1. **Import, step 1:** `.gz`, `.zst`, CSV, TSV, with the stages Flatten and Add files.
2. **Extensions:** the description file, the form, and four sources: MongoDB, a file on S3, CloudWatch Logs, DynamoDB. And "Any command", for everything else in section 3.
3. **Import, step 2:** Excel, SQLite, YAML, log lines.
4. **The rest** by wish: Parquet, Avro, BSON, XML, and more sources. Each source is one more description file.

## 8. To decide when it begins

| Question | Advice |
|---|---|
| Description files only, or also code of others? | Description files only |
| Which sources first? | The four of section 7 and "Any command" |
| Values such as `{"$oid": …}` and `{"S": …}`: as they are, or plain? | As they are, with a switch "Plain values" |
| "Next stage + other files": put their records behind, or also join two files by a field? | Behind first; joining is much more work |
| Which other stages, beside Flatten and Add files? | Fields, then One record for each item |
| Write changes back to the source? | No |
| May a project folder bring its own sources? | Yes, after a question that shows the command |

This changes two decisions of the [design spec](2026-12-23-bigjson-design.md): limit 3 of section 2 ("No compressed files") and "plugins" in the list of section 1.

## 9. Links

- MongoDB: [mongoexport](https://mongodb.com/docs/database-tools/mongoexport), [bsondump](https://www.mongodb.com/docs/manual/reference/program/bsondump/)
- AWS: [`s3 cp`](https://docs.aws.amazon.com/cli/latest/userguide/using-s3-commands.html), [output of the AWS program](https://docs.aws.amazon.com/cli/latest/userguide/cli-usage-output-format.html), [export of DynamoDB](https://docs.aws.amazon.com/amazondynamodb/latest/developerguide/S3DataExport.Output.html)
- Google: [BigQuery export](https://docs.cloud.google.com/bigquery/docs/exporting-data), [`gcloud logging read`](https://docs.cloud.google.com/sdk/gcloud/reference/logging/read)
- SQL: [PostgreSQL 19 and JSON](https://neon.com/postgresql/postgresql-19/json-copy-to), [plain `COPY` and `\`](https://www.postgresql.org/message-id/553E6000.4050702%40joh.to), [MySQL Shell](https://dev.mysql.com/doc/mysql-shell/8.4/en/mysql-shell-json-output.html), [SQLite](https://sqlite.org/climode.html), [ClickHouse](https://clickhouse.com/docs/interfaces/formats/JSONEachRow), [DuckDB](https://www.duckdb.org/docs/current/clients/cli/output_formats)
- Others: [Elasticsearch, reading all results](https://www.elastic.co/docs/reference/elasticsearch/rest-apis/paginate-search-results), [CouchDB `_changes`](https://docs.couchdb.org/en/3.5.1/api/database/changes.html), [`logcli`](https://grafana.com/docs/loki/latest/query/logcli/getting-started/), [`kcat`](https://github.com/edenhill/kcat), [journal format](https://systemd.io/JOURNAL_EXPORT_FORMATS), [`gh api`](https://cli.github.com/manual/gh_api), [Cosmos DB tool](https://learn.microsoft.com/en-us/azure/cosmos-db/how-to-migrate-desktop-tool), [Singer](https://hub.meltano.com/singer/spec/)
- How others do extensions: [GitHub CLI](https://docs.github.com/en/github-cli/github-cli/creating-github-cli-extensions), [kubectl](https://www.kubernetes.io/docs/tasks/extend-kubectl/kubectl-plugins/), [DuckDB](https://duckdb.org/docs/lts/operations_manual/securing_duckdb/securing_extensions), [Datasette](https://docs.datasette.io/en/1.0a8/plugins.html)
- CSV: [how DuckDB finds the separator and the types](https://duckdb.org/docs/2.0/data/csv/auto_detection), [Miller on leading zeros](https://miller.readthedocs.io/en/6.21.0/reference-main-data-types/)
